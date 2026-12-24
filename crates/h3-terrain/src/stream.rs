//! The streamer: everything about the world that does not need to happen in the
//! frame — solid generation, the field index, tube meshes, voxel level-of-detail and
//! meshing jobs — running on its own thread, so the game's frame never waits for it.
//!
//! The main thread sends the player's position, edits and settings; the streamer
//! sends back mesh events, the draw list, stats, and a `Snapshot` of the terrain field
//! and gravity sources around the player, which physics reads without waiting.

use crate::edits::{EditLayer, EditOp};
use crate::field::{CellField, FieldIndex, BLEND};
use crate::frame::Position;
use crate::gravity::CUTOFF;
use crate::lorentz::*;
use crate::mesh::{mesh_piece, MeshData};
use crate::params::*;
use crate::solid::{spawn_slot, Capsule, Solid};
use crate::terrain::{Ctx, Terrain};
use crate::tiling::*;
use crate::tree::generate;
use crate::visibility::{candidate_slots, SlotCand, VISIBLE_REACH};
use crate::voxel::NodeKey;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How far the field index tracks each capsule's influence (R). Sphere traces never
/// step farther than this, since the field is only exact within it.
pub const FIELD_MARGIN: f64 = 0.12 + BLEND;
/// Radius around the player whose cell fields go into the physics snapshot (R).
const SNAP_FIELD_RADIUS: f64 = 0.3;
/// The same around every other anchor (see `Cmd::Pos::others`), and how far one
/// moves before its fields are looked up again.
const SNAP_OTHER_RADIUS: f64 = 0.12;
const SNAP_OTHER_MOVE: f64 = 0.04;
/// Tubes are drawn slightly thinner than the terrain, so voxels cover them where
/// both exist and tubes only show where voxels are missing.
const TUBE_SCALE: f64 = 0.97;

/// Size the rayon pool from `H3_WORKERS` once, if it is set (`h3-cli --workers`).
/// Without it, rayon uses every core, as before.
pub fn init_workers() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Ok(v) = std::env::var("H3_WORKERS") else {
            return;
        };
        let Ok(n) = v.parse::<usize>() else { return };
        // Another library may have built the global pool first; that is fine.
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(n.max(1))
            .build_global();
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshKind {
    Tube,
    Voxel,
    /// Debug overlay, drawn as lines (its triangles' edges).
    Debug,
}

pub enum MeshEvent {
    /// `priority`: upload order, smallest first (the mesh's distance from the player, R).
    Add {
        id: u64,
        kind: MeshKind,
        data: MeshData,
        priority: f32,
    },
    Remove {
        id: u64,
    },
}

/// One mesh to draw, and the cell whose chart its vertices are in.
#[derive(Clone, Copy, Debug)]
pub struct Draw {
    pub id: u64,
    pub cell: Cell,
}

#[derive(Clone, Debug, Default)]
pub struct StreamStats {
    pub solids: usize,
    pub candidates: usize,
    pub tube_meshes: usize,
    pub voxel_nodes: usize,
    pub voxel_targets: usize,
    /// Chunks looked at, left out, and meshed for nothing (`Terrain::considered`...).
    pub nodes_considered: usize,
    pub nodes_skipped: usize,
    pub nodes_empty: usize,
    pub jobs_in_flight: usize,
    pub triangles: usize,
    pub loop_ms: f64,
    pub lmax: u8,
    /// Every voxel node closer than this (R) to `covered_from` is built, so tubes
    /// can hide inside it.
    pub covered: f64,
    /// Where the player was when the voxel nodes behind `covered` were chosen.
    pub covered_from: Option<(Cell, V4)>,
}

impl StreamStats {
    /// The radius around `p` (in `cell`'s chart) inside which every voxel node is
    /// built. The player keeps moving after the nodes were chosen, so the radius
    /// shrinks by the distance moved since; otherwise tubes would vanish just ahead
    /// of terrain that is not there yet.
    pub fn covered_at(&self, cell: Cell, p: &V4) -> f64 {
        match self.covered_from {
            Some((c, q)) if self.covered > 0.0 => {
                (self.covered - Position::new(c, q).dist(&Position::new(cell, *p))).max(0.0)
            }
            _ => 0.0,
        }
    }
}

/// The terrain and gravity around the player, for physics on the main thread.
#[derive(Default)]
pub struct Snapshot {
    /// The chart `gravity` is expressed in.
    pub center: Cell,
    pub fields: HashMap<Cell, Arc<CellField>>,
    /// Gravity sources: capsules of nearby chaines, each chain contiguous.
    pub gravity: Vec<Capsule>,
    /// How many edits (from the start of the edit list) the fields include.
    pub ops_seen: usize,
    /// The cells in `fields` that hold edits.
    pub edited: Vec<Cell>,
    /// Whether every solid that reaches these fields is in them. Right after a
    /// start, a load or a long jump some are still being generated, and an empty
    /// place only means "not known yet".
    pub complete: bool,
}

pub enum Cmd {
    Pos {
        cell: Cell,
        p: V4,
        speed_m_s: f64,
        /// Others that need the physics fields around them: the body while the
        /// camera leads, and every active entity.
        others: Vec<Position>,
    },
    /// A player's edit: applied, then small pieces it cut loose are found.
    Edit(EditOp),
    /// Edits the world adopted from `Out::auto_edits`, applied as they are.
    AutoEdits(Vec<EditOp>),
    SetParams(WorldParams),
    SetEdits(Vec<EditOp>),
    Regenerate,
    /// Mesh ids the front end has uploaded since the last message.
    Uploaded(Vec<u64>),
    /// The scenario runner's per-tick barrier: everything sent before it is
    /// processed, then one full `step` runs, and only then the sender gets `()`.
    /// Timeout steps between barriers are harmless — a step indexes every
    /// candidate for its position, so an extra step never changes the field
    /// state, only when the work happens.
    Sync(std::sync::mpsc::Sender<()>),
    Shutdown,
}

#[derive(Default)]
pub struct Out {
    pub events: Vec<MeshEvent>,
    pub draws: Option<Vec<Draw>>,
    pub snapshot: Option<Arc<Snapshot>>,
    pub stats: StreamStats,
    /// Digs that remove small pieces a dig cut loose. The world adds them to its
    /// edit list and sends them back as `Cmd::AutoEdits`, so both lists keep the
    /// same order.
    pub auto_edits: Vec<EditOp>,
    /// How many `SetEdits` and `Regenerate` commands this answers. What was sent
    /// before the last one describes a world that is gone.
    pub epoch: u64,
}

struct Built {
    id: u64,
    tris: usize,
}

pub struct Streamer {
    params: WorldParams,
    cell: Cell,
    p: V4,
    /// Speed for level of detail: follows speed-ups at once and slow-downs over a few
    /// seconds, so hovering around a threshold does not flip detail back and forth.
    speed_m_s: f64,
    speed_at: Instant,
    have_pos: bool,
    others: Vec<Position>,
    /// How far (R) the farthest of `others` is, and was when `cands` was chosen.
    others_far: f64,
    cands_far: f64,
    solids: HashMap<Cell, Arc<Solid>>,
    cands: Vec<SlotCand>,
    cand_from: Option<(Cell, V4)>,
    cand_dirty: bool,
    index: FieldIndex,
    edits: EditLayer,
    tubes: HashMap<(Cell, usize), Built>,
    tube_draw: Vec<(u64, Cell)>,
    /// Tube pieces touched by edits: drawn without bark, and their cells get voxel
    /// terrain at any distance, so what you dig stays dug from far away.
    edited: HashMap<(Cell, usize), Vec<Cell>>,
    tube_from: Option<(Cell, V4)>,
    /// What a sphere or plane world shows out to the view distance, and where that was
    /// worked out.
    whole_cells: Vec<Cell>,
    whole_from: Option<(Cell, V4)>,
    whole_view: f64,
    tube_dirty: bool,
    /// Voxel chunks: selection, nearest-first meshing, what is on screen.
    pub(crate) terrain: Terrain,
    tick: u64,
    next_id: u64,
    snap_from: Option<(Cell, V4)>,
    snap_others: Vec<Position>,
    snap_complete: bool,
    snap_dirty: bool,
    events: Vec<MeshEvent>,
    auto_edits: Vec<EditOp>,
    /// Loose pieces found by island searches, tagged with the edit list generation
    /// they were searched in (a loaded save discards older results).
    islands_tx: Sender<(u64, Vec<EditOp>)>,
    islands_rx: Receiver<(u64, Vec<EditOp>)>,
    edit_gen: u64,
    /// See `Out::epoch`.
    epoch: u64,
    draws_dirty: bool,
    stats: StreamStats,
}

impl Streamer {
    pub fn new(params: WorldParams) -> Streamer {
        init_workers();
        let (islands_tx, islands_rx) = channel();
        let index = Self::new_index(&params, &EditLayer::default());
        Streamer {
            params,
            cell: spawn_slot(),
            p: ORIGIN,
            speed_m_s: 0.0,
            speed_at: Instant::now(),
            have_pos: false,
            others: vec![],
            others_far: 0.0,
            cands_far: 0.0,
            solids: HashMap::new(),
            cands: vec![],
            cand_from: None,
            cand_dirty: true,
            index,
            edits: EditLayer::default(),
            tubes: HashMap::new(),
            tube_draw: vec![],
            edited: HashMap::new(),
            tube_from: None,
            whole_cells: vec![],
            whole_from: None,
            whole_view: 0.0,
            tube_dirty: true,
            terrain: Terrain::new(),
            tick: 0,
            next_id: 1,
            snap_from: None,
            snap_others: vec![],
            snap_complete: false,
            snap_dirty: true,
            events: vec![],
            auto_edits: vec![],
            islands_tx,
            islands_rx,
            edit_gen: 0,
            epoch: 0,
            draws_dirty: true,
            stats: StreamStats::default(),
        }
    }

    /// An empty field index with `edits` to bake as cells are read.
    fn new_index(params: &WorldParams, edits: &EditLayer) -> FieldIndex {
        let mut index = FieldIndex::new(FIELD_MARGIN);
        let (level, band) = crate::bake::bake_grid(params);
        index.set_bake_grid(level, band);
        for op in &edits.ops {
            index.push_edit_later(*op);
        }
        index
    }

    /// Start the streamer on its own thread.
    pub fn spawn(params: WorldParams) -> (Sender<Cmd>, Receiver<Out>, std::thread::JoinHandle<()>) {
        let (ctx, crx) = channel::<Cmd>();
        let (otx, orx) = channel::<Out>();
        let h = std::thread::Builder::new()
            .name("world-streamer".into())
            .spawn(move || {
                let mut s = Streamer::new(params);
                loop {
                    let mut cmds = vec![];
                    match crx.recv_timeout(Duration::from_millis(4)) {
                        Ok(c) => cmds.push(c),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    while let Ok(c) = crx.try_recv() {
                        cmds.push(c);
                    }
                    let mut ack = None;
                    for c in cmds {
                        match c {
                            Cmd::Shutdown => return,
                            Cmd::Sync(tx) => ack = Some(tx),
                            c => s.handle(c),
                        }
                    }
                    if !s.have_pos {
                        // ack anyway: the runner must not hang before the first pos
                        if let Some(tx) = ack {
                            let _ = tx.send(());
                        }
                        continue;
                    }
                    let out = s.step();
                    if otx.send(out).is_err() {
                        return;
                    }
                    if let Some(tx) = ack {
                        let _ = tx.send(());
                    }
                }
            })
            .expect("spawn streamer thread");
        (ctx, orx, h)
    }

    pub fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::Pos {
                cell,
                p,
                speed_m_s,
                others,
            } => {
                let at = Position::new(cell, p);
                self.others_far = others.iter().map(|o| at.dist(o)).fold(0.0, f64::max);
                self.others = others;
                self.cell = cell;
                self.p = p;
                let dt = self.speed_at.elapsed().as_secs_f64();
                self.speed_at = Instant::now();
                self.speed_m_s = speed_m_s.max(self.speed_m_s * (-dt / 3.0).exp());
                self.have_pos = true;
            }
            Cmd::Edit(op) => {
                // look for loose pieces on another thread (from the field before the
                // dig, which the job applies itself): the dig shows meanwhile
                let job = crate::islands::IslandJob::prepare(
                    &mut self.index,
                    &self.solids,
                    &op,
                    self.params.r_meters,
                );
                self.apply_edit(op);
                if let Some(job) = job {
                    let tx = self.islands_tx.clone();
                    let gen = self.edit_gen;
                    std::thread::spawn(move || {
                        let _ = tx.send((gen, job.run()));
                    });
                }
            }
            Cmd::AutoEdits(ops) => {
                for op in ops {
                    self.apply_edit(op);
                }
            }
            Cmd::SetParams(p) => {
                self.params = p;
                let (level, band) = crate::bake::bake_grid(&self.params);
                self.index.set_bake_grid(level, band);
                self.cand_dirty = true;
                self.tube_dirty = true;
                self.terrain.select_dirty = true;
                self.snap_dirty = true;
            }
            Cmd::SetEdits(ops) => {
                self.auto_edits.clear();
                self.edit_gen += 1;
                self.edits.clear();
                for op in ops {
                    self.edits.push(op);
                }
                self.regenerate();
            }
            Cmd::Regenerate => self.regenerate(),
            Cmd::Uploaded(ids) => self.terrain.uploaded(&ids, &mut self.events, self.tick),
            // the spawn loop acks a `Sync` after the round's step; it never
            // reaches here, but the match must stay exhaustive
            Cmd::Sync(_) => {}
            Cmd::Shutdown => {}
        }
    }

    fn apply_edit(&mut self, op: EditOp) {
        self.edits.push(op);
        // bake it in: re-meshing reads values, never the edit list
        self.index.push_edit(&self.solids, op);
        self.terrain
            .invalidate_region(op.cell, &op.center, op.radius);
        self.terrain.select_dirty = true;
        self.snap_dirty = true;
        let slots: Vec<Cell> = self.solids.keys().cloned().collect();
        for s in slots {
            self.mark_edited(s, std::slice::from_ref(&op));
        }
    }

    /// Mark the pieces of solid `slot` that any of `ops` touches as edited.
    fn mark_edited(&mut self, slot: Cell, ops: &[EditOp]) {
        let Some(t) = self.solids.get(&slot).cloned() else {
            return;
        };
        if t.caps.is_empty() {
            return;
        }
        // capsule index of each chain's first segment
        let mut first = Vec::with_capacity(t.chains.len());
        let mut acc = 0;
        for ch in &t.chains {
            first.push(acc);
            acc += ch.pts.len() - 1;
        }
        let mut newly = false;
        for op in ops {
            let at = Position::new(op.cell, op.center);
            if at.dist(&Position::new(slot, t.root)) > SOLID_REACH + 0.6 + op.radius {
                continue;
            }
            let c = at.in_chart(slot);
            for (pi, pc) in t.pieces.iter().enumerate() {
                if self.edited.contains_key(&(slot, pi)) {
                    continue;
                }
                let hit = pc.runs.iter().any(|&(ci, i0, i1)| {
                    (i0..i1).any(|k| t.caps[first[ci] + k].sdf(&c) < op.radius)
                });
                if !hit {
                    continue;
                }
                let mut cells: HashSet<Cell> = HashSet::new();
                for &(ci, i0, i1) in &pc.runs {
                    for k in i0..i1 {
                        let (mid, rb) = t.caps[first[ci] + k].bound();
                        cells.extend(crate::field::cells_near(slot, &mid, rb + 0.02));
                    }
                }
                self.edited.insert((slot, pi), cells.into_iter().collect());
                if let Some(b) = self.tubes.remove(&(slot, pi)) {
                    self.events.push(MeshEvent::Remove { id: b.id });
                }
                newly = true;
            }
        }
        if newly {
            let cells = self.index.add_solid(&t);
            self.terrain.invalidate(&cells);
            self.tube_dirty = true;
            self.terrain.select_dirty = true;
        }
    }

    fn regenerate(&mut self) {
        self.epoch += 1;
        for b in self.tubes.values() {
            self.events.push(MeshEvent::Remove { id: b.id });
        }
        self.terrain.clear(&mut self.events);
        self.tubes.clear();
        self.solids.clear();
        self.cands.clear();
        self.tube_draw.clear();
        self.edited.clear();
        self.whole_cells.clear();
        self.whole_from = None;
        self.stats.covered = 0.0;
        self.index = Self::new_index(&self.params, &self.edits);
        self.cand_dirty = true;
        self.tube_dirty = true;
        self.snap_dirty = true;
        self.draws_dirty = true;
    }

    /// One round of work. Returns what changed.
    pub fn step(&mut self) -> Out {
        let t0 = Instant::now();
        self.tick += 1;
        while let Ok((gen, ops)) = self.islands_rx.try_recv() {
            // the world adopts them and sends them back as `Cmd::AutoEdits`
            if gen == self.edit_gen {
                self.auto_edits.extend(ops);
            }
        }
        self.stream_solids();
        self.update_tubes();
        self.update_voxels();
        let snapshot = self.make_snapshot();
        let draws = if self.draws_dirty {
            self.draws_dirty = false;
            Some(self.make_draws())
        } else {
            None
        };
        self.stats.loop_ms = t0.elapsed().as_secs_f64() * 1000.0;
        Out {
            events: std::mem::take(&mut self.events),
            draws,
            snapshot,
            stats: self.stats.clone(),
            auto_edits: std::mem::take(&mut self.auto_edits),
            epoch: self.epoch,
        }
    }

    fn moved(from: &Option<(Cell, V4)>, cell: Cell, p: &V4, by: f64) -> bool {
        match from {
            Some((c, q)) => Position::new(*c, *q).dist(&Position::new(cell, *p)) > by,
            None => true,
        }
    }

    fn voxel_range(&self) -> f64 {
        self.params.voxel_range * (1.0 - self.speed_m_s / 2000.0).clamp(0.5, 1.0)
    }

    /// Solids rooted within this distance (R) of the player can reach the physics
    /// fields around it and around `others`.
    fn field_reach(&self) -> f64 {
        let other = if self.others.is_empty() {
            0.0
        } else {
            self.others_far + SNAP_OTHER_RADIUS
        };
        SNAP_FIELD_RADIUS.max(other) + SOLID_REACH + FIELD_MARGIN
    }

    fn stream_solids(&mut self) {
        let (cell, p) = (self.cell, self.p);
        let near = self.field_reach();
        if self.cand_dirty
            || Self::moved(&self.cand_from, cell, &p, 0.2)
            || (self.others_far - self.cands_far).abs() > 0.2
        {
            self.cand_dirty = false;
            self.cands_far = self.others_far;
            self.cand_from = Some((cell, p));
            let lim = (self.params.view + VISIBLE_REACH)
                .max(self.params.voxel_range + SOLID_REACH + FIELD_MARGIN + 0.3)
                .max(near + 0.3);
            let lim = if self.params.test.is_whole() {
                // slots matter as far as their boxes are seen, and no further
                self.params.view.max(self.others_far + 1.0) + 0.3
            } else {
                lim
            };
            self.cands = candidate_slots(&self.params, cell, &p, lim, 200_000);
            self.tube_dirty = true;
            self.snap_dirty = true;
            // forget solids that are no longer candidates (with some slack)
            if self.solids.len() > self.cands.len() + 150 {
                let keep: HashSet<Cell> = self.cands.iter().map(|c| c.slot).collect();
                let drop: Vec<Cell> = self
                    .solids
                    .keys()
                    .filter(|s| !keep.contains(s) && **s != spawn_slot())
                    .cloned()
                    .collect();
                for s in drop {
                    self.solids.remove(&s);
                    self.index.remove_solid(s);
                    self.edited.retain(|(sl, _), _| *sl != s);
                    let ids: Vec<(Cell, usize)> = self
                        .tubes
                        .keys()
                        .filter(|(sl, _)| *sl == s)
                        .cloned()
                        .collect();
                    for k in ids {
                        if let Some(b) = self.tubes.remove(&k) {
                            self.events.push(MeshEvent::Remove { id: b.id });
                        }
                    }
                }
            }
        }
        let t0 = Instant::now();
        loop {
            let missing: Vec<Cell> = self
                .cands
                .iter()
                .filter(|c| !self.solids.contains_key(&c.slot))
                .take(16)
                .map(|c| c.slot)
                .collect();
            if missing.is_empty() {
                break;
            }
            let params = &self.params;
            let made: Vec<Solid> = missing.par_iter().map(|s| generate(params, *s)).collect();
            let new_slots: Vec<Cell> = made.iter().map(|t| t.slot).collect();
            self.whole_from = None;
            for t in made {
                self.solids.insert(t.slot, Arc::new(t));
            }
            if !self.edits.is_empty() {
                let ops = self.edits.ops.clone();
                for s in new_slots {
                    self.mark_edited(s, &ops);
                }
            }
            self.tube_dirty = true;
            self.snap_dirty = true;
            if t0.elapsed().as_secs_f64() > 0.02 {
                break;
            }
        }
        let lim = (self.params.voxel_range + SOLID_REACH + FIELD_MARGIN + 0.5).max(near);
        let todo: Vec<Cell> = self
            .cands
            .iter()
            .filter(|c| !self.index.is_indexed(c.slot))
            .filter(|c| {
                c.d < lim
                    || self
                        .solids
                        .get(&c.slot)
                        .is_some_and(|t| t.whole().is_some())
            })
            .map(|c| c.slot)
            .collect();
        // indexing is cheap (tens of ms for every solid in range), so do it all now:
        // chunks are only meshed from complete fields, and a solid indexed later
        // re-meshes the chunks it touches
        for s in todo {
            if let Some(t) = self.solids.get(&s).cloned() {
                let cells = self.index.add_solid(&t);
                if !cells.is_empty() {
                    self.terrain.invalidate(&cells);
                    self.terrain.select_dirty = true;
                    self.snap_dirty = true;
                }
            }
        }
        self.stats.solids = self.solids.len();
        self.stats.candidates = self.cands.len();
    }

    fn update_tubes(&mut self) {
        let (cell, p) = (self.cell, self.p);
        if !(self.tube_dirty || Self::moved(&self.tube_from, cell, &p, 0.03)) {
            return;
        }
        self.tube_dirty = false;
        self.tube_from = Some((cell, p));
        let ph = to_half(&p);
        let mut want: Vec<(Cell, usize, f64)> = vec![];
        for c in self
            .cands
            .iter()
            .filter(|c| c.d < self.params.view + VISIBLE_REACH)
        {
            let Some(t) = self.solids.get(&c.slot) else {
                continue;
            };
            for (pi, pc) in t.pieces.iter().enumerate() {
                let d = block_dist(ph, cell, pc.chunk, 1.0 / 8.0, 2.0) - pc.margin;
                let big_enough = d < 0.5 || pc.margin.sinh() / (d + pc.margin).sinh() > 0.01;
                if d < self.params.view + 0.2 && big_enough {
                    want.push((c.slot, pi, d));
                }
            }
        }
        want.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
        let t0 = Instant::now();
        let missing: Vec<(Cell, usize, f64)> = want
            .iter()
            .filter(|w| !self.tubes.contains_key(&(w.0, w.1)))
            .cloned()
            .collect();
        for batch in missing.chunks(32) {
            let solids = &self.solids;
            let edited = &self.edited;
            let meshes: Vec<((Cell, usize), f64, MeshData)> = batch
                .par_iter()
                .map(|&(s, pi, d)| {
                    let t = &solids[&s];
                    let bark = !edited.contains_key(&(s, pi));
                    (
                        (s, pi),
                        d,
                        mesh_piece(t, &t.pieces[pi], bark, true, TUBE_SCALE),
                    )
                })
                .collect();
            for (k, d, m) in meshes {
                let id = self.next_id;
                self.next_id += 1;
                let tris = m.tris();
                if !m.is_empty() {
                    self.events.push(MeshEvent::Add {
                        id,
                        kind: MeshKind::Tube,
                        data: m,
                        priority: d.max(0.0) as f32,
                    });
                }
                self.tubes.insert(k, Built { id, tris });
            }
            if t0.elapsed().as_secs_f64() > 0.02 {
                self.tube_dirty = true;
                break;
            }
        }
        let keep: HashSet<(Cell, usize)> = want.iter().map(|w| (w.0, w.1)).collect();
        let stale: Vec<(Cell, usize)> = self
            .tubes
            .keys()
            .filter(|k| !keep.contains(k))
            .cloned()
            .collect();
        for k in stale {
            if let Some(b) = self.tubes.remove(&k) {
                self.events.push(MeshEvent::Remove { id: b.id });
            }
        }
        self.tube_draw = want
            .iter()
            .filter_map(|w| {
                self.tubes
                    .get(&(w.0, w.1))
                    .filter(|b| b.tris > 0)
                    .map(|b| (b.id, self.solids[&w.0].pieces[w.1].chunk))
            })
            .collect();
        self.stats.tube_meshes = self.tube_draw.len();
        self.draws_dirty = true;
    }

    fn update_voxels(&mut self) {
        let (cell, p) = (self.cell, self.p);
        let range = self.voxel_range();
        let lmax = Terrain::finest_level(self.params.r_meters, self.params.voxel_m, self.speed_m_s);
        // cells of edited chaines get chunks out to the view distance
        let ph0 = to_half(&p);
        let view = self.params.view;
        let mut forced: Vec<(Cell, f64)> = vec![];
        let mut seen: HashSet<Cell> = HashSet::new();
        for list in self.edited.values() {
            for &c in list {
                if seen.insert(c) && cell_dist(ph0, cell, c) < view {
                    forced.push((c, view));
                }
            }
        }
        if Self::moved(&self.whole_from, cell, &p, 0.1) || self.whole_view != view {
            (self.whole_from, self.whole_view) = (Some((cell, p)), view);
            self.whole_cells = self.cells_of_whole(cell, &p, view);
            self.terrain.select_dirty |= !self.whole_cells.is_empty();
        }
        forced.extend(self.whole_cells.iter().map(|&c| (c, view)));
        let mut ctx = Ctx {
            index: &mut self.index,
            solids: &self.solids,
            next_id: &mut self.next_id,
            events: &mut self.events,
            tick: self.tick,
        };
        self.terrain.limit_workers(self.params.mesh_workers);
        if self.terrain.update(
            &mut ctx,
            cell,
            &p,
            range,
            lmax,
            &forced,
            self.params.r_meters,
        ) {
            self.draws_dirty = true;
        }
        self.stats.covered = self.terrain.covered;
        self.stats.covered_from = self.terrain.covered_from;
        self.stats.voxel_nodes = self.terrain.shown.len();
        self.stats.voxel_targets = self.terrain.targets.len();
        self.stats.nodes_considered = self.terrain.considered;
        self.stats.nodes_skipped = self.terrain.skipped;
        self.stats.nodes_empty = self.terrain.empty();
        self.stats.jobs_in_flight = self.terrain.in_flight();
        self.stats.lmax = lmax;
    }

    /// The cells within `view` that the surface of a sphere or plane world may cross.
    /// It has no tubes to be seen by from afar, so these get coarse terrain instead.
    fn cells_of_whole(&self, cell: Cell, p: &V4, view: f64) -> Vec<Cell> {
        let Some(whole) = self
            .solids
            .get(&block_of(cell, SLOT))
            .and_then(|t| t.whole())
            .map(|w| w.transformed(&chart_map(block_of(cell, SLOT), cell)))
        else {
            return vec![];
        };
        let (d, _, q) = whole.closest(p);
        let foot = exp_map(p, &toward(p, &q), d.abs() - whole.r0);
        if (d - whole.r0).abs() >= view {
            return vec![];
        }
        let root = NodeKey::root(Cell::default());
        let (mid, r) = (root.center(), root.radius());
        let near = |c: Cell| whole.sdf(&chart_map(c, cell).apply(&mid)).abs() < r;
        let ph = to_half(p);
        crate::field::cells_from(cell, &foot, |c| cell_dist(ph, cell, c) < view && near(c))
    }

    /// Terrain fields near the player, and gravity sources around it.
    fn make_snapshot(&mut self) -> Option<Arc<Snapshot>> {
        let (cell, p) = (self.cell, self.p);
        let others_moved = self.others.len() != self.snap_others.len()
            || self
                .others
                .iter()
                .zip(&self.snap_others)
                .any(|(a, b)| a.dist(b) > SNAP_OTHER_MOVE);
        let lim = self.field_reach();
        let complete = !self.cand_dirty
            && self
                .cands
                .iter()
                .take_while(|c| c.d < lim)
                .all(|c| self.index.is_indexed(c.slot));
        if !(self.snap_dirty
            || others_moved
            || complete != self.snap_complete
            || Self::moved(&self.snap_from, cell, &p, 0.08))
        {
            return None;
        }
        self.snap_complete = complete;
        self.snap_dirty = false;
        self.snap_others = self.others.clone();
        self.snap_from = Some((cell, p));
        let mut fields = HashMap::new();
        for c in crate::field::cells_near(cell, &p, SNAP_FIELD_RADIUS) {
            fields.insert(c, self.index.cell_field(&self.solids, c));
        }
        for o in &self.snap_others {
            for c in crate::field::cells_near(o.cell, &o.p, SNAP_OTHER_RADIUS) {
                fields
                    .entry(c)
                    .or_insert_with(|| self.index.cell_field(&self.solids, c));
            }
        }
        // gravity sources: every chain whose surface is within reach of gravity
        let reach = CUTOFF.min(1.5);
        let mut gravity = vec![];
        for c in self
            .cands
            .iter()
            .filter(|c| c.d < self.others_far + SOLID_REACH + reach + self.params.rules.girth + 0.3)
        {
            let Some(t) = self.solids.get(&c.slot) else {
                continue;
            };
            let m = chart_map(t.slot, cell);
            if let Some(whole) = t.whole() {
                // the same one from every slot: the nearest has the most digits
                if gravity.is_empty() {
                    gravity.push(whole.transformed(&m));
                }
                continue;
            }
            let mut from = vec![chart_map(cell, t.slot).apply(&p)];
            from.extend(self.snap_others.iter().map(|o| o.in_chart(t.slot)));
            for cap in &t.caps {
                let (mid, rb) = cap.bound();
                if from.iter().any(|q| hdist(q, &mid) - rb < reach) {
                    gravity.push(cap.transformed(&m));
                }
            }
        }
        let edited = fields
            .iter()
            .filter(|(_, f)| f.edits.is_some())
            .map(|(c, _)| *c)
            .collect();
        Some(Arc::new(Snapshot {
            center: cell,
            fields,
            gravity,
            ops_seen: self.edits.len(),
            edited,
            complete,
        }))
    }

    fn make_draws(&mut self) -> Vec<Draw> {
        let (vox, mut tris) = self.terrain.draws();
        let mut draws = Vec::with_capacity(self.tube_draw.len() + vox.len());
        for &(id, chunk) in &self.tube_draw {
            draws.push(Draw { id, cell: chunk });
        }
        for t in self.tubes.values() {
            tris += t.tris;
        }
        for (id, cell) in vox {
            draws.push(Draw { id, cell });
        }
        self.stats.triangles = tris;
        draws
    }
}

/// A stand-in for the Godot front end: meshes become drawable only after an
/// upload, only `budget` uploads happen per frame (like the 3 ms budget), and
/// the nearest (smallest priority) go first.
pub struct FakeFront {
    pub queue: Vec<(f32, u64)>,
    uploaded: HashSet<u64>,
    budget: usize,
    /// Temporary diagnostic: simulated upload cost per mesh (ms), like Godot's
    /// mesh creation inside its per-frame budget. 0 keeps uploads free.
    pub cost_ms: f64,
}

impl FakeFront {
    pub fn new(budget: usize) -> FakeFront {
        FakeFront {
            queue: Default::default(),
            uploaded: HashSet::new(),
            budget,
            cost_ms: 0.0,
        }
    }
    /// Apply one frame's events; returns the ids uploaded this frame.
    pub fn frame(&mut self, events: Vec<MeshEvent>) -> Vec<u64> {
        for e in events {
            match e {
                MeshEvent::Add { id, priority, .. } => self.queue.push((priority, id)),
                MeshEvent::Remove { id } => {
                    self.uploaded.remove(&id);
                    self.queue.retain(|q| q.1 != id);
                }
            }
        }
        self.queue.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut done = vec![];
        for _ in 0..self.budget {
            let Some((_, id)) = self.queue.pop() else {
                break;
            };
            self.uploaded.insert(id);
            done.push(id);
            if self.cost_ms > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(self.cost_ms / 1000.0));
            }
        }
        done
    }
}

/// Voxel nodes the streamer shows inside the "complete" radius (where tube bark is
/// hidden) whose mesh the front end does not have: visible holes.
#[cfg(test)]
fn holes(s: &Streamer, front: &FakeFront) -> usize {
    let covered = s.stats.covered_at(s.cell, &s.p);
    s.terrain
        .shown
        .iter()
        .filter(|k| {
            let Some(b) = s.terrain.built.get(k) else {
                return false;
            };
            if b.tris == 0 || front.uploaded.contains(&b.id) {
                return false;
            }
            let ph = to_half(&chart_map(s.cell, k.cell).apply(&s.p));
            k.dist(ph) < covered
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::EditMode;

    /// The Deck preset leaves threads for the game: no more than it says mesh at once,
    /// and the terrain still gets finished.
    #[test]
    fn meshing_keeps_to_its_thread_limit() {
        let mut s = Streamer::new(WorldParams {
            mesh_workers: 1,
            voxel_range: 0.15,
            view: 1.0,
            ..WorldParams::default()
        });
        let t = generate(&s.params, spawn_slot());
        let c = t.caps[t.caps.len() / 3];
        let (cell, m) = locate(spawn_slot(), &exp_map(&c.a, &c.n0, c.r0 + 0.002));
        let p = m.apply(&exp_map(&c.a, &c.n0, c.r0 + 0.002));
        let mut front = FakeFront::new(200);
        let (mut acks, mut busy) = (vec![], 0);
        // long, for a machine busy with other tests; on its own it takes seconds
        let end = Instant::now() + Duration::from_secs(120);
        for f in 0.. {
            if Instant::now() > end {
                break;
            }
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: 0.0,
                others: vec![],
            });
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            acks = front.frame(s.step().events);
            for _ in 0..20 {
                busy = busy.max(s.terrain.busy_workers());
                std::thread::sleep(Duration::from_micros(100));
            }
            if f > 5 && s.terrain.in_flight() == 0 && s.terrain.settled() {
                assert_eq!(busy, 1, "threads meshing at once");
                return;
            }
        }
        panic!("the terrain was never finished");
    }

    #[test]
    fn edited_chaines_keep_voxels_far_away_and_lose_their_tube_bark() {
        let params = WorldParams {
            view: 3.0,
            voxel_range: 0.4,
            voxel_m: 32.0,
            ..WorldParams::default()
        };
        let mut s = Streamer::new(params);
        // stand next to the spawn solid's main chain
        let t = generate(&s.params, spawn_slot());
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let mid = hnorm(&add(&cap.a, &cap.b));
        let p = exp_map(&mid, &cap.n0, cap.r0 + 0.05);
        let (cell, m) = locate(spawn_slot(), &p);
        s.handle(Cmd::Pos {
            cell,
            p: m.apply(&p),
            speed_m_s: 0.0,
            others: vec![],
        });
        for _ in 0..200 {
            s.step();
            if s.stats.covered > 0.0 && s.solids.contains_key(&spawn_slot()) {
                break;
            }
        }
        // dig into the chain
        let surf = exp_map(&mid, &cap.n0, cap.r0);
        let (ec, em) = locate(spawn_slot(), &surf);
        s.handle(Cmd::Edit(EditOp::ball(
            ec,
            em.apply(&surf),
            0.01,
            EditMode::Dig,
        )));
        assert!(
            !s.edited.is_empty(),
            "the dug piece should be marked edited"
        );
        // move 2R away: beyond the voxel range, within the view distance
        let far = exp_map(&p, &cap.n0, 2.0);
        let (fc, fm) = locate(cell, &m.apply(&far));
        s.handle(Cmd::Pos {
            cell: fc,
            p: fm.apply(&m.apply(&far)),
            speed_m_s: 0.0,
            others: vec![],
        });
        for _ in 0..60 {
            s.step();
        }
        let forced: HashSet<Cell> = s.edited.values().flatten().cloned().collect();
        let far_targets = s
            .terrain
            .targets
            .iter()
            .filter(|k| forced.contains(&k.cell))
            .count();
        assert!(
            far_targets > 0,
            "edited cells should still get voxel nodes from 2R away"
        );
        // the edited piece's tube mesh has no bark: only leaves (or nothing)
        let (slot, pi) = *s.edited.keys().next().unwrap();
        let mesh = mesh_piece(
            &s.solids[&slot],
            &s.solids[&slot].pieces[pi],
            false,
            true,
            TUBE_SCALE,
        );
        assert!(
            mesh.ex.iter().all(|e| e[2] > 0.25),
            "edited pieces must not draw bark"
        );
    }

    #[test]
    fn moving_never_shows_holes_while_meshes_upload() {
        let params = WorldParams {
            view: 2.5,
            voxel_range: 0.5,
            voxel_m: 4.0,
            ..WorldParams::default()
        };
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let p0 = exp_map(&cap.a, &cap.n0, cap.r0 + 0.03);
        let (mut cell, m) = locate(spawn_slot(), &p0);
        let mut p = m.apply(&p0);
        let mut dir = chart_map(spawn_slot(), cell).apply(&cap.t0);
        let mut front = FakeFront::new(6);
        let mut acks: Vec<u64> = vec![];
        // settle, then fly along the chain at 60 m/s for 8 s of 60 Hz frames
        let mut bad_frames = 0;
        let mut worst = 0;
        for frame in 0..(60 * 14) {
            let moving = frame >= 60 * 6;
            if moving {
                let step = 0.06 / 60.0;
                let q = exp_map(&p, &dir, step);
                let d2 = tangent_at(&q, &lin(&p, step.sinh(), &dir, step.cosh()));
                let (c2, m2) = locate(cell, &q);
                p = m2.apply(&q);
                dir = snorm(&tangent_at(&p, &m2.apply(&d2)));
                cell = c2;
            }
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: if moving { 60.0 } else { 0.0 },
                others: vec![],
            });
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let out = s.step();
            acks = front.frame(out.events);
            if moving {
                let h = holes(&s, &front);
                if h > 0 {
                    bad_frames += 1;
                    worst = worst.max(h);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            s.stats.voxel_nodes > 0 && s.stats.covered > 0.0,
            "{:?}",
            s.stats
        );
        assert_eq!(
            bad_frames, 0,
            "frames with holes: {bad_frames}, worst {worst} nodes missing"
        );
    }

    /// The "dug terrain still shows" bug: a batch waits for every chunk it
    /// recorded, but the scheduler used to queue only chunks still in
    /// `targets`, and it reclaims queued jobs of chunks that left them.
    /// Walking changes the targets, so a dug chunk could lose its mesh mid
    /// flight and never get it back: the batch then sat on its ~1 s timeout
    /// with the old mesh on screen. Slow the mesh workers, fly along a chain
    /// while digging, and no batch may wait that long, nor survive the
    /// digging stopping.
    #[test]
    fn digging_while_moving_never_stalls_a_batch() {
        struct SlowMesh;
        impl Drop for SlowMesh {
            fn drop(&mut self) {
                std::env::remove_var("H3_SLOW_MESH_MS");
            }
        }
        let r_m = WorldParams::default().r_meters;
        let mut s = Streamer::new(WorldParams::default());
        let t = generate(&s.params, spawn_slot());
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let p0 = exp_map(&cap.a, &cap.n0, cap.r0 + 0.03);
        let (mut cell, m) = locate(spawn_slot(), &p0);
        let mut p = m.apply(&p0);
        let mut front = FakeFront::new(8);
        let mut acks: Vec<u64> = vec![];
        // settle at full speed first, so the slow phase isolates digging
        let mut f = 0;
        loop {
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: 0.0,
                others: vec![],
            });
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let out = s.step();
            acks = front.frame(out.events);
            f += 1;
            if (s.terrain.in_flight() == 0 && s.terrain.settled() && f > 2) || f >= 60 * 30 {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        assert!(s.terrain.settled(), "the world should settle within 30 s");
        // now the loaded machine: 20 Hz frames, slow mesh jobs; fly along the
        // chain at 60 m/s while digging, and watch the oldest batch's age
        std::env::set_var("H3_SLOW_MESH_MS", "50");
        let _slow = SlowMesh;
        let mut dir = chart_map(spawn_slot(), cell).apply(&cap.t0);
        let stop_dig_at = 180;
        let mut worst_age = 0.0f64;
        let mut scoops = 0;
        for frame in 0..(stop_dig_at + 30) {
            if frame < stop_dig_at {
                let step = 0.06 / 20.0;
                let q = exp_map(&p, &dir, step);
                let d2 = tangent_at(&q, &lin(&p, step.sinh(), &dir, step.cosh()));
                let (c2, m2) = locate(cell, &q);
                p = m2.apply(&q);
                dir = snorm(&tangent_at(&p, &m2.apply(&d2)));
                cell = c2;
                s.handle(Cmd::Pos {
                    cell,
                    p,
                    speed_m_s: 60.0,
                    others: vec![],
                });
                // every third frame: a dig rate whose batch backlog drains in
                // well under the timeout even on a handful of workers
                if frame % 3 == 0 {
                    s.handle(Cmd::Edit(EditOp::ball(cell, p, 2.0 / r_m, EditMode::Dig)));
                    scoops += 1;
                }
            }
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let out = s.step();
            acks = front.frame(out.events);
            let (_batches, age, _need) = s.terrain.batch_wait();
            worst_age = worst_age.max(age);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(scoops >= 60, "only {scoops} scoops landed");
        assert_eq!(
            s.terrain.batch_wait().0,
            0,
            "batches should all finish after the digging stops"
        );
        assert!(
            worst_age < 0.9,
            "a batch waited {worst_age:.2}s: dug chunks left the targets and \
             nothing re-queued them (the timeout is 1 s)"
        );
    }
}
/// Headless probes. Each returns named numbers for `h3-cli probe`; set
/// `H3_PROBE_VERBOSE=1` to also get the per-frame log the old ignored tests printed.
pub mod probes {
    use super::*;
    use crate::edits::EditMode;
    use crate::params::{Preset, DECK_MILLION_TRIS};

    fn say(args: std::fmt::Arguments<'_>) {
        if std::env::var_os("H3_PROBE_VERBOSE").is_some() {
            eprintln!("{args}");
        }
    }

    /// Cold start, then a 15 s walk at 30 m/s with default settings: how much of
    /// the view is covered and how much is still being built.
    pub fn loading_default_settings() -> Vec<(String, f64)> {
        let params = WorldParams::default();
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let p0 = exp_map(&cap.a, &cap.n0, cap.r0 + 0.002);
        let (mut cell, m) = locate(spawn_slot(), &p0);
        let mut p = m.apply(&p0);
        let mut dir = chart_map(spawn_slot(), cell).apply(&cap.t0);
        let mut front = FakeFront::new(8);
        let mut acks = vec![];
        let t0 = Instant::now();
        let (mut stand_min, mut stand_end) = (f64::INFINITY, 0.0);
        let (mut move_min, mut move_end) = (f64::INFINITY, 0.0);
        let mut frames = 0;
        let mut full_s = -1.0;
        let mut nodes = [0.0; 4];
        for frame in 0..(60 * 30) {
            let moving = frame >= 60 * 15;
            if moving {
                let step = 0.03 / 60.0; // 30 m/s
                let q = exp_map(&p, &dir, step);
                let d2 = tangent_at(&q, &lin(&p, step.sinh(), &dir, step.cosh()));
                let (c2, m2) = locate(cell, &q);
                p = m2.apply(&q);
                dir = snorm(&tangent_at(&p, &m2.apply(&d2)));
                cell = c2;
            }
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: if moving { 30.0 } else { 0.0 },
                others: vec![],
            });
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let out = s.step();
            acks = front.frame(out.events);
            let covered = s.stats.covered_at(cell, &p) * WorldParams::default().r_meters;
            if moving {
                move_min = move_min.min(covered);
                move_end = covered;
            } else {
                stand_min = stand_min.min(covered);
                stand_end = covered;
            }
            frames += 1;
            if full_s < 0.0 && frame > 5 && s.terrain.in_flight() == 0 && s.terrain.settled() {
                full_s = t0.elapsed().as_secs_f64();
                let n = &s.stats;
                nodes = [
                    n.nodes_considered,
                    n.nodes_skipped,
                    n.voxel_nodes,
                    n.nodes_empty,
                ]
                .map(|x| x as f64);
            }
            if frame % 30 == 0 {
                say(format_args!(
                    "{:5.1}s {} covered {:6.1} m, targets {}, built {}, shown {}, pending {}, incoming {}, solids {}, upload queue {}",
                    t0.elapsed().as_secs_f64(),
                    if moving { "move" } else { "stand" },
                    covered,
                    s.terrain.targets.len(),
                    s.terrain.built.len(),
                    s.terrain.shown.len(),
                    s.terrain.pending.len(),
                    s.terrain.incoming.len(),
                    s.stats.solids,
                    front.queue.len()
                ));
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        vec![
            ("frames".into(), frames as f64),
            ("seconds".into(), t0.elapsed().as_secs_f64()),
            ("stand_covered_min_m".into(), stand_min),
            ("stand_covered_end_m".into(), stand_end),
            ("move_covered_min_m".into(), move_min),
            ("move_covered_end_m".into(), move_end),
            ("solids".into(), s.stats.solids as f64),
            ("full_view_s".into(), full_s),
            ("nodes_considered".into(), nodes[0]),
            ("nodes_skipped".into(), nodes[1]),
            ("nodes_meshed".into(), nodes[2]),
            ("nodes_meshed_empty".into(), nodes[3]),
        ]
    }

    /// How much of what is loaded a camera has to draw: from the bark, a little
    /// above it and high up, looking eight ways and up, level and down, with the
    /// game's default field of view.
    pub fn culling() -> Vec<(String, f64)> {
        cull_run(WorldParams::default())
    }
    /// The Deck preset's triangles, against its budget. Machines differ, triangles
    /// don't: this is what can be judged anywhere.
    pub fn deck() -> Vec<(String, f64)> {
        let mut params = WorldParams::default();
        params.use_preset(Preset::Deck);
        let mut out = cull_run(params);
        let worst = out
            .iter()
            .find(|(k, _)| k == "million_tris_drawn_worst")
            .map_or(f64::INFINITY, |x| x.1);
        out.push(("budget_million_tris".into(), DECK_MILLION_TRIS));
        out.push((
            "over_budget".into(),
            (worst > DECK_MILLION_TRIS) as i32 as f64,
        ));
        out
    }

    fn cull_run(params: WorldParams) -> Vec<(String, f64)> {
        use h3_space::cull::{Ball, Frustum};
        let (view, r_m) = (params.view, params.r_meters);
        let (tan_x, tan_y) = (
            50f64.to_radians().tan(),
            50f64.to_radians().tan() * 9.0 / 16.0,
        );
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let cap = *t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        let mid = hnorm(&add(&cap.a, &cap.b));
        let mut front = FakeFront::new(200);
        let mut meshes: HashMap<u64, (Ball, usize)> = HashMap::new();
        let (mut kept, mut all, mut worst, mut views) = (0.0, 0.0, 0.0f64, 0);
        let (mut most, mut us) = (0, 0.0);
        for height in [2.0, 60.0, 600.0] {
            let p0 = exp_map(&mid, &cap.n0, cap.r0 + height / r_m);
            let (cell, m) = locate(spawn_slot(), &p0);
            let (p, up) = (m.apply(&p0), m.apply(&toward(&p0, &mid)));
            let (mut acks, mut draws) = (vec![], vec![]);
            for f in 0..3000 {
                s.handle(Cmd::Pos {
                    cell,
                    p,
                    speed_m_s: 0.0,
                    others: vec![],
                });
                s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
                let out = s.step();
                for e in &out.events {
                    match e {
                        MeshEvent::Add { id, data, .. } => {
                            if let Some(b) = Ball::around(&data.pos) {
                                meshes.insert(*id, (b, data.tris()));
                            }
                        }
                        MeshEvent::Remove { id } => {
                            meshes.remove(id);
                        }
                    }
                }
                draws = out.draws.unwrap_or(draws);
                acks = front.frame(out.events);
                if s.terrain.in_flight() == 0 && s.terrain.settled() && f > 5 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let up = scale(&up, -1.0);
            let [ahead, side] = {
                let b = complete_basis(&p, &[up]);
                [b[0], b[1]]
            };
            for yaw in 0..8 {
                for pitch in [-0.6f64, 0.0, 0.6] {
                    let a = yaw as f64 * std::f64::consts::FRAC_PI_4;
                    let level = add(&scale(&ahead, a.cos()), &scale(&side, a.sin()));
                    let look = add(&scale(&level, pitch.cos()), &scale(&up, pitch.sin()));
                    let y = add(&scale(&up, pitch.cos()), &scale(&level, -pitch.sin()));
                    let z = scale(&look, -1.0);
                    let x = complete_basis(&p, &[y, z])[2];
                    let cam = M4::from_cols([x, y, z, p]);
                    let t0 = Instant::now();
                    let f = Frustum::new(&cam.linv(), tan_x, tan_y, 0.02, view);
                    let mut near: HashMap<Cell, Frustum> = HashMap::new();
                    let (mut k, mut n) = (0, 0);
                    for d in &draws {
                        let Some((ball, tris)) = meshes.get(&d.id) else {
                            continue;
                        };
                        let f = near
                            .entry(d.cell)
                            .or_insert_with(|| f.in_chart(&chart_map(d.cell, cell)));
                        n += tris;
                        k += tris * f.visible(ball) as usize;
                    }
                    us += t0.elapsed().as_secs_f64() * 1e6;
                    kept += k as f64;
                    all += n as f64;
                    worst = worst.max(k as f64 / n.max(1) as f64);
                    most = most.max(k);
                    views += 1;
                }
            }
            say(format_args!("{height} m: {} meshes", draws.len()));
        }
        vec![
            ("visible_fraction".into(), kept / all),
            ("visible_fraction_worst".into(), worst),
            ("million_tris_loaded".into(), all / views as f64 / 1e6),
            ("million_tris_drawn".into(), kept / views as f64 / 1e6),
            ("million_tris_drawn_worst".into(), most as f64 / 1e6),
            ("cull_us".into(), us / views as f64),
        ]
    }

    /// How long the initial load and then digs take to show, with default settings.
    pub fn edit_latency() -> Vec<(String, f64)> {
        let params = WorldParams::default();
        let r_m = params.r_meters;
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let mid = hnorm(&add(&cap.a, &cap.b));
        let p0 = exp_map(&mid, &cap.n0, cap.r0 + 2.0 / r_m);
        let (cell, m) = locate(spawn_slot(), &p0);
        let p = m.apply(&p0);
        let mut front = FakeFront::new(8);
        let mut acks = vec![];
        let mut frame = 0;
        let mut settle = |s: &mut Streamer,
                          front: &mut FakeFront,
                          acks: &mut Vec<u64>,
                          max: usize|
         -> (usize, usize, f64) {
            let t0 = Instant::now();
            let mut adds = 0;
            for f in 0..max {
                s.handle(Cmd::Pos {
                    cell,
                    p,
                    speed_m_s: 0.0,
                    others: vec![],
                });
                s.handle(Cmd::Uploaded(std::mem::take(acks)));
                let out = s.step();
                adds += out
                    .events
                    .iter()
                    .filter(|e| matches!(e, MeshEvent::Add { .. }))
                    .count();
                *acks = front.frame(out.events);
                frame += 1;
                if s.terrain.in_flight() == 0 && s.terrain.settled() && f > 2 {
                    return (f, adds, t0.elapsed().as_secs_f64());
                }
                std::thread::sleep(Duration::from_millis(16));
            }
            (max, adds, t0.elapsed().as_secs_f64())
        };
        let mut out = vec![];
        let (f, a, secs) = settle(&mut s, &mut front, &mut acks, 60 * 60);
        say(format_args!(
            "initial load: {f} frames, {a} meshes, {secs:.2}s"
        ));
        out.push(("initial_frames".into(), f as f64));
        out.push(("initial_meshes".into(), a as f64));
        out.push(("initial_seconds".into(), secs));
        // hold-to-dig in one spot: a scoop every 5 frames (12 a second) for a while,
        // reporting how long each batch of 100 scoops takes to show
        let scoops: usize = std::env::var("PROBE_SCOOPS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(48);
        let mut worst_step: f64 = 0.0;
        let mut lag_frames = 0;
        let t_hold = Instant::now();
        let mut t_block = Instant::now();
        for n in 0..scoops * 5 {
            if n % 5 == 0 {
                let k = n / 5;
                if k > 0 && k % 100 == 0 {
                    say(format_args!(
                        "scoops {}..{}: {:.1}s, worst step {:.0} ms",
                        k - 100,
                        k,
                        t_block.elapsed().as_secs_f64(),
                        worst_step * 1000.0
                    ));
                    t_block = Instant::now();
                    worst_step = 0.0;
                }
                // wander around a 4 m circle 1 m deep, like digging out a room
                let a = k as f64 * 0.7;
                let off = lin(
                    &exp_map(&mid, &cap.n0, cap.r0 - 1.0 / r_m),
                    1.0,
                    &[0.0; 4],
                    0.0,
                );
                let surf = exp_map(
                    &off,
                    &snorm(&tangent_at(&off, &lin(&cap.t0, a.cos(), &cap.n0, 0.0))),
                    (2.0 * a.sin()) / r_m,
                );
                let (ec, em) = locate(spawn_slot(), &surf);
                s.handle(Cmd::Edit(EditOp::ball(
                    ec,
                    em.apply(&surf),
                    3.0 / r_m,
                    EditMode::Dig,
                )));
            }
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: 0.0,
                others: vec![],
            });
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let t0 = Instant::now();
            let out = s.step();
            worst_step = worst_step.max(t0.elapsed().as_secs_f64());
            acks = front.frame(out.events);
            if s.terrain.editing() {
                lag_frames += 1;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        say(format_args!(
            "hold dig: {} scoops in {:.1}s, frames with a dig pending {lag_frames}/{}",
            scoops,
            t_hold.elapsed().as_secs_f64(),
            scoops * 5
        ));
        out.push(("hold_scoops".into(), scoops as f64));
        out.push(("hold_seconds".into(), t_hold.elapsed().as_secs_f64()));
        out.push(("hold_frames".into(), (scoops * 5) as f64));
        out.push(("hold_worst_step_ms".into(), worst_step * 1000.0));
        out.push(("hold_lag_frames".into(), lag_frames as f64));
        for n in 0..4 {
            let surf = exp_map(&mid, &cap.n0, cap.r0 - n as f64 * 1.5 / r_m);
            let (ec, em) = locate(spawn_slot(), &surf);
            let t0 = Instant::now();
            s.handle(Cmd::Edit(EditOp::ball(
                ec,
                em.apply(&surf),
                2.0 / r_m,
                EditMode::Dig,
            )));
            let handle = t0.elapsed().as_secs_f64();
            let (f, a, secs) = settle(&mut s, &mut front, &mut acks, 60 * 30);
            say(format_args!(
                "dig {n}: handle {:.0} ms, shown after {f} frames ({secs:.2}s), {a} meshes",
                handle * 1000.0
            ));
            out.push((format!("dig{n}.handle_ms"), handle * 1000.0));
            out.push((format!("dig{n}.shown_frames"), f as f64));
            out.push((format!("dig{n}.shown_seconds"), secs));
            out.push((format!("dig{n}.meshes"), a as f64));
        }
        out
    }

    /// The "dug terrain still shows" bug on a loaded machine: the player flies
    /// along a chain while digging, and the engine is artificially slowed — 20 Hz
    /// frames, slow mesh workers, and a 3 ms-per-frame upload budget like
    /// Godot's. Movement keeps changing which chunks are targets, which the
    /// stationary probe never does. A batch that waits past `BATCH_WAIT_S`
    /// installs on timeout: everything it covers stays stale that long. Reports
    /// the worst batch age and how long the dig backlog takes to drain after
    /// digging stops.
    pub fn edit_walk_slow() -> Vec<(String, f64)> {
        let params = WorldParams::default();
        let r_m = params.r_meters;
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let p0 = exp_map(&cap.a, &cap.n0, cap.r0 + 0.03);
        let (mut cell, m) = locate(spawn_slot(), &p0);
        let mut p = m.apply(&p0);
        let mut dir = chart_map(spawn_slot(), cell).apply(&cap.t0);
        let mut front = FakeFront::new(8);
        let mut acks = vec![];
        let mut out = vec![];
        // initial load at full speed, so the slow phase isolates digging
        let t0 = Instant::now();
        let mut f = 0;
        loop {
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: 0.0,
                others: vec![],
            });
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let o = s.step();
            acks = front.frame(o.events);
            f += 1;
            if (s.terrain.in_flight() == 0 && s.terrain.settled() && f > 2) || f >= 60 * 30 {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        std::env::set_var("H3_SLOW_MESH_MS", "20");
        say(format_args!(
            "initial load: {f} frames in {:.1}s",
            t0.elapsed().as_secs_f64()
        ));
        out.push(("initial_frames".into(), f as f64));
        // now the loaded machine: 20 Hz frames, three 1 ms uploads per frame
        front.budget = 3;
        front.cost_ms = 1.0;
        let stop_dig_at = 12 * 20;
        let max_frames = 20 * 20;
        let mut frame = 0;
        let mut scoops = 0usize;
        let mut worst_step = 0.0f64;
        let mut worst_age = 0.0f64;
        let mut stale_frames = 0usize;
        let mut drain_frames = usize::MAX;
        let t1 = Instant::now();
        loop {
            // one geodesic step along the chain, like the holes test
            let step = 0.06 / 20.0;
            let q = exp_map(&p, &dir, step);
            let d2 = tangent_at(&q, &lin(&p, step.sinh(), &dir, step.cosh()));
            let (c2, m2) = locate(cell, &q);
            p = m2.apply(&q);
            dir = snorm(&tangent_at(&p, &m2.apply(&d2)));
            cell = c2;
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: 60.0,
                others: vec![],
            });
            if frame < stop_dig_at && frame % 2 == 0 {
                s.handle(Cmd::Edit(EditOp::ball(cell, p, 3.0 / r_m, EditMode::Dig)));
                scoops += 1;
            }
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let tw = Instant::now();
            let o = s.step();
            worst_step = worst_step.max(tw.elapsed().as_secs_f64());
            acks = front.frame(o.events);
            let (batches, age, _need) = s.terrain.batch_wait();
            worst_age = worst_age.max(age);
            if batches > 0 && age > 0.5 {
                stale_frames += 1;
            }
            frame += 1;
            if frame >= stop_dig_at && batches == 0 {
                drain_frames = frame - stop_dig_at;
                break;
            }
            if frame >= max_frames {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        std::env::remove_var("H3_SLOW_MESH_MS");
        let secs = t1.elapsed().as_secs_f64();
        say(format_args!(
            "walk+dig: {scoops} scoops in {frame} frames ({secs:.1}s), \
             worst batch age {worst_age:.2}s, {stale_frames} stale frames, \
             drain {} frames, worst step {:.0} ms",
            if drain_frames == usize::MAX {
                "no".into()
            } else {
                drain_frames.to_string()
            },
            worst_step * 1000.0
        ));
        out.push(("frames".into(), frame as f64));
        out.push(("seconds".into(), secs));
        out.push(("scoops".into(), scoops as f64));
        out.push(("worst_batch_age_s".into(), worst_age));
        out.push(("stale_frames".into(), stale_frames as f64));
        out.push(("drain_frames".into(), drain_frames as f64));
        out.push(("worst_step_ms".into(), worst_step * 1000.0));
        out
    }
}

#[cfg(test)]
mod ignored_probes {
    #[test]
    #[ignore]
    fn probe_loading_default_settings() {
        super::probes::loading_default_settings();
    }
    #[test]
    #[ignore]
    fn probe_edit_latency() {
        super::probes::edit_latency();
    }
}
