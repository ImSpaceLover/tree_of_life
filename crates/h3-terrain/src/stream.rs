//! The streamer: everything about the world that does not need to happen in the
//! frame — solid generation, the field index, tube meshes, voxel level-of-detail and
//! meshing jobs — running on its own thread, so the game's frame never waits for it.
//!
//! The main thread sends the player's position, edits and settings; the streamer
//! sends back mesh events, the draw list, stats, and a `Snapshot` of the terrain field
//! and gravity sources around the player, which physics reads without waiting.

use crate::cuts::Cuts;
use crate::edits::{EditLayer, EditOp};
use crate::field::{CellField, FieldIndex, BLEND};
use crate::frame::Position;
use crate::gravity::CUTOFF;
use crate::growing::Growing;
use crate::helpers::{init_workers, with_crew, Helpers};
use crate::lorentz::*;
use crate::materials::Tally;
use crate::mesh::MeshData;
use crate::params::*;
use crate::shine::{Shine, GLOW_SIGHT};
use crate::solid::{spawn_slot, Capsule, Solid};
use crate::terrain::{Ctx, Forced, Terrain};
use crate::tiling::*;
use crate::tree::{generate, seed_of, Lattice, Outline};
use crate::tubes::{self, Suspects, Tubes};
use crate::uploads::Uploads;
use crate::visibility::{candidate_slots, coming_within, SlotCand};
use crate::voxel::NodeKey;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Up to this speed (m/s) you may be swinging to and fro: the ground around you is made for
/// how fast you were a moment ago, or its detail would come and go. Whoever stops after a
/// faster flight wants to see where they are.
const SWING: f64 = 120.0;

/// How far the field index tracks each capsule's influence (R). Sphere traces never
/// step farther than this, since the field is only exact within it.
pub const FIELD_MARGIN: f64 = 0.12 + BLEND;
/// Radius around the player whose cell fields go into the physics snapshot (R).
const SNAP_FIELD_RADIUS: f64 = 0.3;
/// The same around every other anchor (see `Cmd::Pos::others`), and how far one
/// moves before its fields are looked up again.
const SNAP_OTHER_RADIUS: f64 = 0.12;
const SNAP_OTHER_MOVE: f64 = 0.04;
/// Outlines of trees nobody is near are kept up to this many balls (24 MB).
const SPARE_OUTLINES: usize = 500_000;
/// Dug trees are loaded, and their holes drawn, when rooted this near (R). Those farther
/// out are drawn whole: by then a hole is far under a pixel.
fn dug_reach(lattice: &Lattice) -> f64 {
    TERRAIN_SIGHT + lattice.visible
}
/// Trees are chosen anew each time the player has moved this far (R), and this much
/// farther out than they are needed: they can grow while the player gets there.
const CHOOSE_AGAIN: f64 = 0.2;
const AHEAD: f64 = 0.3;
/// Trees nobody needs any more are kept until there are so many, or until they have so
/// many capsules, about 0.5 KB each.
const SPARE_SOLIDS: usize = 150;
const SPARE_CAPS: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshKind {
    Tube,
    Voxel,
    /// Debug overlay, drawn as lines (its triangles' edges).
    Debug,
}

/// When a mesh goes to the graphics card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Before all that is farther away than this (R): what was just dug or put there.
    Now(f32),
    /// The nearer the sooner. Its vertices are in this cell's chart.
    Near(Cell),
}

// there are few, and nearly all of them carry a mesh
#[allow(clippy::large_enum_variant)]
pub enum MeshEvent {
    Add {
        id: u64,
        kind: MeshKind,
        data: MeshData,
        order: Order,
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
    /// What shines, tree by tree, each in the chart of its slot.
    pub shine: Vec<(Cell, Arc<Shine>)>,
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
    /// An edit and who made it: applied, then small pieces it cut loose are found.
    Edit(Digger, EditOp),
    /// Edits the world adopted from `Out::auto_edits`, applied as they are.
    AutoEdits(Vec<(Digger, EditOp)>),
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

/// Whoever digs: a number of the sender's, handed back with what they dug out.
pub type Digger = u64;

/// What an edit dug out.
#[derive(Clone, Copy, Debug)]
pub struct Yield {
    pub by: Digger,
    pub at: Position,
    pub what: Tally,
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
    pub auto_edits: Vec<(Digger, EditOp)>,
    /// What came of each edit sent, in order, whether or not it dug anything out.
    pub yields: Vec<Yield>,
    /// How many `SetEdits` and `Regenerate` commands this answers. The snapshot sent
    /// before the last one describes a world that is gone.
    pub epoch: u64,
    /// How many `SetEdits` this answers: what came of edits still counts after a
    /// `Regenerate`, which keeps them.
    pub edit_gen: u64,
}

/// A tree with all that is asked of it later on.
pub(crate) fn grow_whole(params: &WorldParams, slot: Cell) -> Arc<Solid> {
    let t = generate(params, slot);
    if t.whole().is_none() {
        t.by_cell();
    }
    Arc::new(t)
}

/// Find out where the wood of these trees is, as far as it isn't known.
pub(crate) fn outline(params: &WorldParams, known: &mut Outlines, slots: &HashSet<Cell>) {
    let new = slots.iter().filter(|s| !known.contains_key(s));
    let new: Vec<Cell> = new.cloned().collect();
    let made: Vec<_> = new
        .par_iter()
        .map(|s| (*s, Outline::of(params, *s)))
        .collect();
    known.extend(made);
}
pub(crate) type Outlines = HashMap<Cell, Outline>;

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
    /// How far (R) the farthest of `others` is.
    others_far: f64,
    /// Where they were when `cands` was chosen.
    cands_others: Vec<Position>,
    solids: HashMap<Cell, Arc<Solid>>,
    /// Trees to generate in full, nearest first: what physics, terrain and gravity
    /// around the player need, and dug ones.
    cands: Vec<SlotCand>,
    /// Where the wood of the trees around is.
    outlines: Outlines,
    /// Every tree that may be seen, nearest first.
    slots: Vec<SlotCand>,
    cand_from: Option<(Cell, V4)>,
    cand_dirty: bool,
    /// Trees that grow one after the other on another thread: each takes a quarter of a
    /// second, and a dig can't wait for that. It stops when nobody listens any more.
    growing: Growing,
    /// The trees someone stands near that haven't grown yet.
    waits_for: Vec<Cell>,
    index: FieldIndex,
    edits: EditLayer,
    pub(crate) tubes: Tubes,
    /// Limbs with holes: what you dig stays dug from farther away.
    pub(crate) cuts: Cuts,
    /// Trees that have or had some, and those that may have to.
    dug: HashSet<Cell>,
    suspects: Suspects,
    /// What a sphere or plane world shows out to the view distance, and where that was
    /// worked out.
    whole_cells: Vec<Cell>,
    whole_from: Option<(Cell, V4)>,
    whole_view: f64,
    /// Voxel chunks: selection, nearest-first meshing, what is on screen.
    pub(crate) terrain: Terrain,
    tick: u64,
    next_id: u64,
    snap_from: Option<(Cell, V4)>,
    snap_others: Vec<Position>,
    snap_complete: bool,
    snap_dirty: bool,
    events: Vec<MeshEvent>,
    auto_edits: Vec<(Digger, EditOp)>,
    yields: Vec<Yield>,
    /// Loose pieces found by island searches, tagged with the edit list generation
    /// they were searched in (a loaded save discards older results).
    islands_tx: Sender<(u64, Digger, Vec<EditOp>)>,
    islands_rx: Receiver<(u64, Digger, Vec<EditOp>)>,
    edit_gen: u64,
    /// See `Out::epoch`.
    epoch: u64,
    draws_dirty: bool,
    stats: StreamStats,
    /// The threads that grow trees and look for loose pieces. The last field: when it goes,
    /// nobody listens to them any more.
    helpers: Helpers,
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
            cands_others: vec![],
            solids: HashMap::new(),
            cands: vec![],
            outlines: HashMap::new(),
            slots: vec![],
            cand_from: None,
            cand_dirty: true,
            growing: Growing::default(),
            waits_for: vec![],
            index,
            edits: EditLayer::default(),
            tubes: Tubes::default(),
            cuts: Cuts::default(),
            dug: HashSet::new(),
            suspects: Suspects::default(),
            whole_cells: vec![],
            whole_from: None,
            whole_view: 0.0,
            terrain: Terrain::new(),
            tick: 0,
            next_id: 1,
            snap_from: None,
            snap_others: vec![],
            snap_complete: false,
            snap_dirty: true,
            events: vec![],
            auto_edits: vec![],
            yields: vec![],
            islands_tx,
            islands_rx,
            edit_gen: 0,
            epoch: 0,
            draws_dirty: true,
            stats: StreamStats::default(),
            helpers: Helpers::default(),
        }
    }

    /// An empty field index with `edits` to bake as cells are read.
    fn new_index(params: &WorldParams, edits: &EditLayer) -> FieldIndex {
        let mut index = FieldIndex::new();
        index.set_world(params);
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
                with_crew("world-crew", move || {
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
                        loop {
                            if otx.send(s.step()).is_err() {
                                return;
                            }
                            // who waits for this round gets all the ground around them,
                            // so that nothing depends on how fast it is made
                            if ack.is_none() || s.snap_complete {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        if let Some(tx) = ack {
                            let _ = tx.send(());
                        }
                    }
                })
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
                let slower = if self.speed_m_s > SWING { 0.4 } else { 3.0 };
                self.speed_m_s = speed_m_s.max(self.speed_m_s * (-dt / slower).exp());
                self.have_pos = true;
            }
            Cmd::Edit(by, op) => {
                // look for loose pieces on another thread (from the field before the
                // dig, which the job applies itself): the dig shows meanwhile
                let job = crate::islands::IslandJob::prepare(
                    &mut self.index,
                    &self.solids,
                    &op,
                    self.params.r_meters,
                );
                self.apply_edit(by, op);
                if let Some(job) = job {
                    let tx = self.islands_tx.clone();
                    let gen = self.edit_gen;
                    self.helpers.run(move || {
                        let _ = tx.send((gen, by, job.run()));
                    });
                }
            }
            Cmd::AutoEdits(ops) => {
                for (by, op) in ops {
                    self.apply_edit(by, op);
                }
            }
            Cmd::SetParams(p) => {
                if (p.view, p.detail) != (self.params.view, self.params.detail) {
                    self.tubes.remake();
                }
                if p.r_meters != self.params.r_meters {
                    // pockets, bark and heartwood are measured in metres
                    self.terrain.invalidate_all();
                }
                if p.see_through != self.params.see_through {
                    self.terrain.invalidate_all();
                }
                self.params = p;
                self.index.set_world(&self.params);
                self.cand_dirty = true;
                self.terrain.select_dirty = true;
                self.snap_dirty = true;
            }
            Cmd::SetEdits(ops) => {
                self.auto_edits.clear();
                self.yields.clear();
                self.edit_gen += 1;
                self.edits.clear();
                for op in ops {
                    self.edits.push(op);
                }
                self.regenerate();
                self.edits.ops.iter().for_each(|op| self.suspects.add(op));
            }
            Cmd::Regenerate => self.regenerate(),
            Cmd::Uploaded(ids) => {
                self.tubes.uploaded(&ids, &mut self.events);
                self.terrain.uploaded(&ids, &mut self.events, self.tick);
            }
            // the spawn loop acks a `Sync` after the round's step; it never
            // reaches here, but the match must stay exhaustive
            Cmd::Sync(_) => {}
            Cmd::Shutdown => {}
        }
    }

    fn apply_edit(&mut self, by: Digger, op: EditOp) {
        self.edits.push(op);
        let glow = self.glow_near(&op);
        let stood: Vec<bool> = glow.iter().map(|g| self.stands(g)).collect();
        // bake it in: re-meshing reads values, never the edit list
        let what = self.index.push_edit(&self.solids, op);
        // the light of a mushroom goes out all around it
        for (g, stood) in glow.iter().zip(stood) {
            if stood && !self.stands(g) {
                self.terrain.relight(g.0, &g.1, GLOW_SIGHT);
            }
        }
        let at = Position::new(op.cell, op.center);
        self.yields.push(Yield { by, at, what });
        // baked values change this far around it, and what lies between two of them
        let (_, band) = crate::bake::bake_grid(&self.params);
        self.terrain
            .invalidate_region(op.cell, &op.center, op.radius + 1.5 * band);
        self.terrain.select_dirty = true;
        self.snap_dirty = true;
        let slots: Vec<Cell> = self.solids.keys().cloned().collect();
        for s in slots {
            self.mark_edited(s, std::slice::from_ref(&op));
        }
        self.suspects.add(&op);
    }

    /// The mushrooms an edit may take the ground from or bury: where each stands, and which
    /// way is up there.
    fn glow_near(&self, op: &EditOp) -> Vec<(Cell, V4, V4)> {
        let mut all = vec![];
        for (slot, t) in &self.solids {
            if t.shine.glow.is_empty() {
                continue;
            }
            let c = chart_map(op.cell, *slot).apply(&op.center);
            let near = (op.radius + 0.003).cosh();
            for g in t.shine.glow.iter().filter(|g| -mdot(&g.at, &c) < near) {
                let (cell, m) = locate(*slot, &g.at);
                all.push((cell, m.apply(&g.at), m.apply(&g.up)));
            }
        }
        all
    }

    fn stands(&mut self, (cell, at, up): &(Cell, V4, V4)) -> bool {
        self.index.cell_field(&self.solids, *cell).stands(at, up)
    }

    /// Note what `ops` do to the limbs of the tree in `slot`.
    fn mark_edited(&mut self, slot: Cell, ops: &[EditOp]) {
        let Some(t) = self.solids.get(&slot).cloned() else {
            return;
        };
        if self.cuts.add(&t, ops) {
            self.dug.insert(slot);
            let cells = self.index.add_solid(&t);
            self.terrain.invalidate(&cells);
            self.terrain.select_dirty |= !cells.is_empty();
        }
    }

    fn regenerate(&mut self) {
        self.epoch += 1;
        self.terrain.clear(&mut self.events);
        self.tubes.clear(&mut self.events);
        self.solids.clear();
        self.growing = Growing::default();
        self.cands.clear();
        self.outlines.clear();
        self.slots.clear();
        self.cuts.clear();
        self.dug.clear();
        self.suspects.clear();
        self.whole_cells.clear();
        self.whole_from = None;
        self.stats.covered = 0.0;
        self.index = Self::new_index(&self.params, &self.edits);
        self.cand_dirty = true;
        self.snap_dirty = true;
        self.draws_dirty = true;
    }

    /// One round of work. Returns what changed.
    pub fn step(&mut self) -> Out {
        let t0 = Instant::now();
        self.tick += 1;
        while let Ok((gen, by, ops)) = self.islands_rx.try_recv() {
            // the world adopts them and sends them back as `Cmd::AutoEdits`
            if gen == self.edit_gen {
                self.auto_edits.extend(ops.into_iter().map(|op| (by, op)));
            }
        }
        self.stream_solids();
        self.update_cuts();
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
            yields: std::mem::take(&mut self.yields),
            epoch: self.epoch,
            edit_gen: self.edit_gen,
        }
    }

    /// Whether everything in view is built and on screen.
    /// Where you are.
    pub fn here(&self) -> Position {
        Position::new(self.cell, self.p)
    }

    pub fn settled(&self) -> bool {
        let grown = self.cands.iter().all(|c| self.solids.contains_key(&c.slot));
        let drawn = self.terrain.in_flight() == 0 && self.terrain.settled() && self.tubes.settled();
        grown && drawn && self.cuts.settled()
    }

    fn moved(from: &Option<(Cell, V4)>, cell: Cell, p: &V4, by: f64) -> bool {
        match from {
            Some((c, q)) => Position::new(*c, *q).dist(&Position::new(cell, *p)) > by,
            None => true,
        }
    }

    /// Whether one of `others` came, went or moved further than `by` since `before`.
    fn others_moved(&self, before: &[Position], by: f64) -> bool {
        let pairs = || self.others.iter().zip(before);
        self.others.len() != before.len() || pairs().any(|(a, b)| a.dist(b) > by)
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
            || Self::moved(&self.cand_from, cell, &p, CHOOSE_AGAIN)
            || self.others_moved(&self.cands_others, CHOOSE_AGAIN)
        {
            self.cand_dirty = false;
            self.cands_others = self.others.clone();
            self.cand_from = Some((cell, p));
            self.choose_solids();
            self.tubes.look_again();
            self.snap_dirty = true;
            self.forget_solids();
        }
        let grown = self.growing.grown();
        if !grown.is_empty() {
            self.take_in(grown);
        }
        // What someone stands near first, on all threads but one; the others are for later.
        let missing = self.missing();
        let (now, later): (Vec<Cell>, Vec<Cell>) =
            missing.into_iter().partition(|s| self.needed_now(*s));
        let threads = match self.params.mesh_workers {
            _ if now.is_empty() => 1,
            0 => rayon::current_num_threads().saturating_sub(1).max(1),
            n => n,
        };
        let order = [&now[..], &later].concat();
        self.growing
            .want(&self.params, &order, threads, &mut self.helpers);
        self.waits_for = now;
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
                    self.snap_dirty |= self.needed_now(s);
                }
            }
        }
        self.stats.solids = self.solids.len();
        self.stats.candidates = self.cands.len();
    }

    /// The trees that are wanted in full and not there, nearest first.
    pub(crate) fn missing(&self) -> Vec<Cell> {
        let slots = self.cands.iter().map(|c| c.slot);
        slots.filter(|s| !self.solids.contains_key(s)).collect()
    }

    /// Add trees that have grown.
    fn take_in(&mut self, made: Vec<Arc<Solid>>) {
        let ops = self.edits.ops.clone();
        self.whole_from = None;
        for t in made {
            let slot = t.slot;
            // A snapshot is made for where you are. One more for every tree that arrives far
            // away would make physics depend on when that is.
            self.snap_dirty |= self.needed_now(slot);
            self.suspects.cleared(slot);
            if self.solids.insert(slot, t).is_none() {
                self.mark_edited(slot, &ops);
            }
        }
        self.tubes.look_again();
    }

    /// Forget trees nobody needs any more, with some slack.
    fn forget_solids(&mut self) {
        let keep: HashSet<Cell> = self.cands.iter().map(|c| c.slot).collect();
        let spare = |s: &&Arc<Solid>| !keep.contains(&s.slot) && s.slot != spawn_slot();
        let drop: Vec<Arc<Solid>> = self.solids.values().filter(spare).cloned().collect();
        let caps: usize = drop.iter().map(|s| s.caps.len()).sum();
        if drop.len() <= SPARE_SOLIDS && caps <= SPARE_CAPS {
            return;
        }
        for s in drop {
            self.solids.remove(&s.slot);
            self.index.remove_solid(&s);
            self.cuts.forget(s.slot);
        }
    }

    /// How far (R) from someone the wood of trees matters: to physics and gravity around
    /// anyone, and to terrain too around the player.
    fn reaches(&self) -> (f64, f64) {
        let around = SNAP_FIELD_RADIUS.max(SNAP_OTHER_RADIUS) + FIELD_MARGIN;
        let around = around.max(self.pull_reach() - SOLID_REACH);
        (around, around.max(self.params.voxel_range + FIELD_MARGIN))
    }

    /// Whether the tree in `slot` matters where someone is now.
    fn needed_now(&self, slot: Cell) -> bool {
        let Some(tree) = self.outlines.get(&slot) else {
            return true;
        };
        let (around, full) = self.reaches();
        tree.comes_within(full, &Position::new(self.cell, self.p))
            || self.others.iter().any(|o| tree.comes_within(around, o))
    }

    /// Find the trees around, and which of them are needed in full: those that reach what
    /// physics, terrain and gravity look at, and dug ones in sight.
    fn choose_solids(&mut self) {
        let (cell, p) = (self.cell, self.p);
        if self.params.test.is_whole() {
            // slots matter as far as their boxes are seen, and no further
            let lim = self.params.sight().max(self.others_far + 1.0) + 0.3;
            self.cands = candidate_slots(&self.params, cell, &p, lim, 200_000);
            self.slots.clear();
            return;
        }
        // these trees matter to anyone who stands somewhere, and stay the same while they
        // move 0.2 R
        let (around, full) = self.reaches();
        let (around, full) = (around + AHEAD, full + AHEAD);
        let view = self.params.view;
        let mut slots = coming_within(&self.params, cell, &p, |l| {
            (full + l.solid).max(view + l.visible).max(dug_reach(l))
        });
        let at = Position::new(cell, p);
        let mut asked: HashSet<Cell> = HashSet::new();
        asked.extend(
            slots
                .iter()
                .filter(|c| c.d < full + c.lattice.solid)
                .map(|c| c.slot),
        );
        outline(&self.params, &mut self.outlines, &asked);
        // in sight, those that edits may have touched
        let some = slots
            .iter()
            .filter(|c| c.d < dug_reach(c.lattice))
            .map(|c| c.slot);
        let some: Vec<Cell> = some.filter(|s| !self.solids.contains_key(s)).collect();
        let suspects = self.suspects.among(&self.params, &mut self.outlines, &some);
        asked.extend(some.iter().filter(|s| self.outlines.contains_key(s)));
        self.cands = slots
            .iter()
            .filter(|c| {
                let near = |o: &Outline| o.comes_within(full, &at);
                (c.d < full + c.lattice.solid && near(&self.outlines[&c.slot]))
                    || (c.d < dug_reach(c.lattice)
                        && (self.dug.contains(&c.slot) || suspects.contains(&c.slot)))
            })
            .cloned()
            .collect();
        slots.retain(|c| c.d < view + c.lattice.visible);
        self.slots = slots;
        // a place of its own for each of `others`: one that held them all would grow like
        // e^2d, to tens of thousands of trees. Those close together share one.
        const SHARE: f64 = 0.1;
        let mut places = vec![at];
        let mut known: HashSet<Cell> = self.cands.iter().map(|c| c.slot).collect();
        for o in &self.others.clone() {
            if places.iter().any(|q| q.dist(o) < SHARE) {
                continue;
            }
            places.push(*o);
            let far = |l: &Lattice| around + l.solid + SHARE;
            let here = coming_within(&self.params, o.cell, &o.p, far);
            asked.extend(here.iter().map(|c| c.slot));
            outline(&self.params, &mut self.outlines, &asked);
            for c in here {
                let near = self.outlines[&c.slot].comes_within(around + SHARE, o);
                if near && known.insert(c.slot) {
                    let root = Position::new(c.slot, seed_of(&self.params, c.slot).0);
                    let d = at.dist(&root);
                    self.cands.push(SlotCand { d, ..c });
                }
            }
        }
        self.cands.sort_by(|a, b| a.d.total_cmp(&b.d));
        // forget those nobody was near this time, with some slack
        let size = |o: &mut dyn Iterator<Item = (&Cell, &Outline)>| -> usize {
            o.map(|o| o.1.size()).sum()
        };
        let now = size(&mut self.outlines.iter().filter(|o| asked.contains(o.0)));
        if size(&mut self.outlines.iter()) > 2 * now + SPARE_OUTLINES {
            self.outlines.retain(|s, _| asked.contains(s));
        }
    }

    /// Trees rooted within this distance (R) of someone can pull at them.
    fn pull_reach(&self) -> f64 {
        SOLID_REACH + CUTOFF.min(1.5) + self.params.rules.girth
    }

    /// Trees rooted within this distance (R) can pull at the player or at `others`.
    fn gravity_reach(&self) -> f64 {
        self.others_far + self.pull_reach() + 0.3
    }

    /// Which holes are to be seen from here.
    fn update_cuts(&mut self) {
        let here = Position::new(self.cell, self.p);
        let (terrain, tubes) = (&self.terrain, &self.tubes);
        let whole = |slot, piece, stretch| tubes.whole(slot, piece, stretch);
        let sight = self.params.sight();
        let range = self.voxel_range();
        if self
            .cuts
            .update(here, range, sight, || terrain.missing(), whole)
        {
            self.tubes.cuts_changed();
            self.terrain.select_dirty = true;
        }
    }

    fn update_tubes(&mut self) {
        let mut ctx = tubes::Ctx {
            params: &self.params,
            cell: self.cell,
            p: self.p,
            speed_m_s: self.speed_m_s,
            near: &self.cands,
            slots: &self.slots,
            solids: &self.solids,
            cuts: &self.cuts,
            next_id: &mut self.next_id,
            events: &mut self.events,
        };
        if self.tubes.update(&mut ctx) {
            self.draws_dirty = true;
        }
    }

    /// How much of `covered` (R) is around you before a tree comes that hasn't grown yet: the
    /// ground there doesn't have it, so it has to be seen from afar.
    fn up_to_unknown(&self, covered: f64) -> f64 {
        let Some((cell, p)) = self.terrain.covered_from else {
            return covered;
        };
        let from = Position::new(cell, p);
        let meets = |d: f64| {
            let mut trees = self.waits_for.iter();
            trees.any(|s| {
                self.outlines
                    .get(s)
                    .is_none_or(|t| t.comes_within(d, &from))
            })
        };
        if self.waits_for.is_empty() || !meets(covered) {
            return covered;
        }
        let (mut clear, mut met) = (0.0, covered);
        for _ in 0..6 {
            let mid = 0.5 * (clear + met);
            if meets(mid) {
                met = mid;
            } else {
                clear = mid;
            }
        }
        clear
    }

    fn update_voxels(&mut self) {
        let (cell, p) = (self.cell, self.p);
        let range = self.voxel_range();
        let lmax = Terrain::finest_level(self.params.r_meters, self.params.voxel_m, self.speed_m_s);
        let view = self.params.sight();
        let some = |cell, ball| Forced {
            cell,
            range: view,
            ball,
        };
        if Self::moved(&self.whole_from, cell, &p, 0.1) || self.whole_view != view {
            (self.whole_from, self.whole_view) = (Some((cell, p)), view);
            self.whole_cells = self.cells_of_whole(cell, &p, view);
            self.terrain.select_dirty |= !self.whole_cells.is_empty();
        }
        // holes are ground as far away as they can be seen. There may be tens of thousands,
        // so they are only listed when chunks are chosen.
        let (cuts, whole) = (&self.cuts, &self.whole_cells);
        let forced = || {
            let holes = cuts.ground().into_iter();
            let holes = holes.map(|(c, p, r)| some(c, Some((p, r))));
            holes.chain(whole.iter().map(|&c| some(c, None))).collect()
        };
        let mut ctx = Ctx {
            index: &mut self.index,
            solids: &self.solids,
            next_id: &mut self.next_id,
            events: &mut self.events,
            tick: self.tick,
            see_through: self.params.see_through,
        };
        self.terrain.limit_workers(self.params.mesh_workers);
        if self.terrain.update(
            &mut ctx,
            cell,
            &p,
            range,
            lmax,
            forced,
            self.params.r_meters,
        ) {
            self.draws_dirty = true;
        }
        self.stats.covered = self.up_to_unknown(self.terrain.covered);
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
        let others_moved = self.others_moved(&self.snap_others, SNAP_OTHER_MOVE);
        let lim = self.field_reach();
        // (those that only pull at someone are in `waits_for` too)
        let complete = !self.cand_dirty
            && self.waits_for.is_empty()
            && self
                .cands
                .iter()
                .take_while(|c| c.d < lim)
                .all(|c| self.index.is_indexed(c.slot) || !self.needed_now(c.slot));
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
        for c in self.cands.iter().filter(|c| c.d < self.gravity_reach()) {
            let Some(t) = self.solids.get(&c.slot) else {
                continue;
            };
            // it may be there or not: that depends on how fast trees grow
            if !self.needed_now(c.slot) {
                continue;
            }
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
            // each chain's capsules have to stay together
            let near = |(mid, r): (V4, f64)| {
                let most = (reach + r).cosh();
                from.iter().any(|q| -mdot(q, &mid) < most)
            };
            let pieces: Vec<bool> = t.pieces.iter().map(|x| near(x.around)).collect();
            let caps = t.caps.iter().zip(&t.piece_of);
            let caps = caps.filter(|x| pieces[*x.1 as usize] && near(x.0.bound()));
            gravity.extend(caps.map(|x| x.0.transformed(&m)));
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
            shine: self
                .solids
                .values()
                .map(|t| (t.slot, t.shine.clone()))
                .collect(),
        }))
    }

    fn make_draws(&mut self) -> Vec<Draw> {
        let (vox, tris) = self.terrain.draws();
        let mut draws = self.tubes.draws();
        let (tube_tris, tube_meshes) = self.tubes.count();
        let tris = tris + tube_tris;
        self.stats.tube_meshes = tube_meshes;
        for (id, cell) in vox {
            draws.push(Draw { id, cell });
        }
        self.stats.triangles = tris;
        draws
    }
}

/// A stand-in for the Godot front end: meshes become drawable only after an
/// upload, and only `budget` uploads happen per frame (like the 3 ms budget).
pub struct FakeFront {
    pub queue: Uploads,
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
    /// Apply the events of one frame, in which you are at `at`; returns the ids uploaded
    /// in it.
    pub fn frame(&mut self, events: Vec<MeshEvent>, at: Position) -> Vec<u64> {
        for e in events {
            match e {
                MeshEvent::Add {
                    id,
                    kind,
                    data,
                    order,
                } => self.queue.add(id, kind, data, order),
                MeshEvent::Remove { id } => {
                    self.uploaded.remove(&id);
                    self.queue.remove(id);
                }
            }
        }
        self.queue.sort(&at);
        let mut done = vec![];
        for _ in 0..self.budget {
            let Some(next) = self.queue.next_one() else {
                break;
            };
            self.uploaded.insert(next.id);
            done.push(next.id);
            if self.cost_ms > 0.0 {
                std::thread::sleep(Duration::from_secs_f64(self.cost_ms / 1000.0));
            }
        }
        done
    }
}

#[cfg(test)]
impl Streamer {
    /// How far the root of `slot`'s tree is.
    pub(crate) fn tubes_distance(&self, slot: Cell) -> f64 {
        let (root, _) = crate::tree::seed_of(&self.params, slot);
        Position::new(slot, root).dist(&Position::new(self.cell, self.p))
    }
    pub(crate) fn trees_wanted(&self) -> usize {
        self.cands.len()
    }
    pub(crate) fn chosen_for(&self, others: &[Position]) -> bool {
        self.cands_others.as_slice() == others
    }
    pub(crate) fn known_meshes(&self) -> HashSet<u64> {
        let t = &self.terrain;
        let terrain = t.built.values().chain(t.incoming.values()).map(|b| b.id);
        self.tubes.ids().chain(terrain).collect()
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
    use crate::params::GEN_VERSION;
    use crate::places::{Place, Places};
    use crate::tree::anchor;

    /// The low preset leaves threads for the game: no more than it says mesh at once,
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
            acks = front.frame(s.step().events, s.here());
            for _ in 0..20 {
                busy = busy.max(s.terrain.busy_workers());
                std::thread::sleep(Duration::from_micros(100));
            }
            if f > 5 && s.settled() {
                assert_eq!(busy, 1, "threads meshing at once");
                return;
            }
        }
        panic!("the terrain was never finished");
    }

    /// Chunks are chosen a few times a second only. Until they are, what is on screen is
    /// that of the last place, however complete.
    /// A whole tree takes up to a second to grow. Nothing waits for that, and until it is
    /// there, the ground without it doesn't count as all there is.
    #[test]
    fn trees_that_grow_hold_nothing_up() {
        let (mut s, mut front, cell, p) = settled_on_a_limb(WorldParams {
            view: 1.0,
            ..WorldParams::default()
        });
        assert!(s.stats.covered > 0.0 && s.waits_for.is_empty());
        // the tree you stand on is gone, and grows again
        s.solids.remove(&spawn_slot());
        s.index = Streamer::new_index(&s.params, &s.edits);
        s.cand_dirty = true;
        s.handle(Cmd::Pos {
            cell,
            p,
            speed_m_s: 0.0,
            others: vec![],
        });
        let out = s.step();
        assert!(
            s.waits_for.contains(&spawn_slot()),
            "it waited for the tree"
        );
        assert!(out.snapshot.is_some_and(|x| !x.complete));
        assert!(s.stats.covered < 0.05, "{} R without it", s.stats.covered);
        front.frame(out.events, s.here());
        let t0 = Instant::now();
        while !(s.waits_for.is_empty() && s.snap_complete && s.stats.covered > 0.1) {
            assert!(t0.elapsed().as_secs() < 60, "it never came");
            let events = s.step().events;
            let acks = front.frame(events, s.here());
            s.handle(Cmd::Uploaded(acks));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Whoever stops after a fast flight soon gets all the detail; whoever swings to and fro
    /// keeps the same.
    #[test]
    fn a_fast_flight_is_soon_forgotten() {
        let mut s = Streamer::new(WorldParams::default());
        let mut at = |speed_m_s: f64, after: f64| {
            s.speed_at = Instant::now() - Duration::from_secs_f64(after);
            s.handle(Cmd::Pos {
                cell: Cell::default(),
                p: ORIGIN,
                speed_m_s,
                others: vec![],
            });
            s.speed_m_s
        };
        assert_eq!(at(2000.0, 0.1), 2000.0);
        for _ in 0..30 {
            at(0.0, 0.1);
        }
        assert!(at(0.0, 0.0) < 70.0);
        assert_eq!(at(100.0, 0.1), 100.0);
        assert!(at(0.0, 1.0) > 60.0);
    }

    #[test]
    fn a_new_place_is_not_settled_at_once() {
        let mut s = Streamer::new(WorldParams {
            view: 2.0,
            voxel_range: 0.05,
            voxel_m: 32.0,
            ..WorldParams::default()
        });
        let mut front = FakeFront::new(200);
        let start = crate::frame::Position::new(spawn_slot(), seed_of(&s.params, spawn_slot()).0);
        let away = exp_map(&start.p, &complete_basis(&start.p, &[])[0], 0.02);
        let mut away = crate::frame::Position::new(start.cell, away);
        away.rechart();
        let mut acks = vec![];
        // the second time it takes next to no time
        for at in [start, away, start, away, start] {
            let end = Instant::now() + Duration::from_secs(60);
            for f in 0.. {
                s.handle(Cmd::Pos {
                    cell: at.cell,
                    p: at.p,
                    speed_m_s: 0.0,
                    others: vec![],
                });
                s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
                acks = front.frame(s.step().events, s.here());
                let from = s.terrain.selected_from();
                if s.settled() {
                    assert!(
                        from.unwrap().dist(&at) < 0.01,
                        "done {f} steps after the move"
                    );
                    break;
                }
                assert!(Instant::now() < end, "never settled");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    /// Trees nobody stands near grow on a thread of their own. All that are wanted arrive,
    /// and none of a world that is gone by then.
    #[test]
    fn trees_that_grow_meanwhile_are_those_of_this_world() {
        let mut s = Streamer::new(WorldParams {
            view: 1.0,
            voxel_range: 0.05,
            voxel_m: 32.0,
            ..WorldParams::default()
        });
        let mut front = FakeFront::new(200);
        // you leave the first three as soon as something grows there
        for (seed, stay) in [(7, false), (8, false), (9, false), (7, true)] {
            // among trees of version 2, which reach into each other
            let old = Place {
                at: anchor(seed, spawn_slot()),
                version: 2,
            };
            let params = WorldParams {
                seed,
                older: Places::new(vec![old]).older(GEN_VERSION),
                ..s.params.clone()
            };
            let at = Position::new(spawn_slot(), seed_of(&params, spawn_slot()).0);
            s.handle(Cmd::SetParams(params));
            s.handle(Cmd::Regenerate);
            let mut acks = vec![];
            for f in 0.. {
                s.handle(Cmd::Pos {
                    cell: at.cell,
                    p: at.p,
                    speed_m_s: 0.0,
                    others: vec![],
                });
                s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
                acks = front.frame(s.step().events, s.here());
                if !stay && s.growing.busy() || stay && s.settled() && s.missing().is_empty() {
                    break;
                }
                assert!(
                    f < 10_000,
                    "seed {seed}: {} of {} trees never came; settled: {}",
                    s.missing().len(),
                    s.cands.len(),
                    s.settled()
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert!(s.missing().is_empty() && s.solids.len() > 1);
        for (slot, t) in &s.solids {
            let same = generate(&s.params, *slot);
            let points = |t: &Solid| -> Vec<V4> { t.caps.iter().map(|c| c.a).collect() };
            assert!(points(t) == points(&same), "a tree of another world");
        }
    }

    /// Chunks deep in the wood have no surface, and that is remembered. Once you dig into
    /// them they do.
    #[test]
    fn a_tunnel_into_solid_wood_is_shown() {
        let mut s = Streamer::new(WorldParams {
            view: 1.0,
            voxel_range: 0.15,
            voxel_m: 8.0,
            ..WorldParams::default()
        });
        let t = generate(&s.params, spawn_slot());
        let cap = *t.caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        let above = |up: f64| {
            let q = exp_map(&cap.a, &cap.n0, cap.r0 + up);
            let (cell, m) = locate(spawn_slot(), &q);
            (cell, m.apply(&q))
        };
        let mut front = FakeFront::new(1000);
        let mut settle = |s: &mut Streamer| {
            let mut acks = vec![];
            for f in 0.. {
                let (cell, p) = above(0.03);
                s.handle(Cmd::Pos {
                    cell,
                    p,
                    speed_m_s: 0.0,
                    others: vec![],
                });
                s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
                acks = front.frame(s.step().events, s.here());
                if f > 5 && s.settled() {
                    break;
                }
                assert!(f < 10_000, "the chunks never came");
                std::thread::sleep(Duration::from_millis(2));
            }
            s.terrain.targets.iter().cloned().collect::<HashSet<_>>()
        };
        let solid = settle(&mut s);
        for i in 0..6 {
            let (cell, p) = above(-0.02 * i as f64);
            let op = EditOp::ball(cell, p, 0.015, EditMode::Dig);
            s.handle(Cmd::Edit(0, op));
        }
        let dug = settle(&mut s);
        assert!(!dug.is_subset(&solid), "no chunk was solid before");
        // what somebody sees who comes here for the first time
        s.terrain.forget_surfaces();
        assert_eq!(dug, settle(&mut s));
    }

    /// A save full of digs somewhere else costs nothing until you go there.
    #[test]
    fn far_digs_are_looked_at_when_you_come_near() {
        let mut s = Streamer::new(WorldParams {
            view: 1.0,
            voxel_range: 0.05,
            voxel_m: 32.0,
            ..WorldParams::default()
        });
        let at = Position::new(spawn_slot(), seed_of(&s.params, spawn_slot()).0);
        let look = |s: &mut Streamer, digs: usize| {
            let digs = (0..digs as i64).map(|i| {
                let far = Cell::new(at.cell.i + 1_000_000 + 40 * i, at.cell.j, at.cell.k);
                EditOp::ball(far, to_h(0.5, 0.5, 1.4), 0.01, EditMode::Dig)
            });
            s.handle(Cmd::SetEdits(digs.collect()));
            s.handle(Cmd::Pos {
                cell: at.cell,
                p: at.p,
                speed_m_s: 0.0,
                others: vec![],
            });
            s.step();
            s.outlines.len()
        };
        let without = look(&mut s, 0);
        assert_eq!(look(&mut s, 300), without);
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
        // load everything, however long a busy computer takes, then fly along the chain
        // at 60 m/s for 8 s of 60 Hz frames
        let t0 = Instant::now();
        let mut moving = false;
        let mut left = 60 * 8;
        let mut bad_frames = 0;
        let mut worst = 0;
        while left > 0 {
            if moving {
                left -= 1;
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
            acks = front.frame(out.events, s.here());
            if moving {
                let h = holes(&s, &front);
                if h > 0 {
                    bad_frames += 1;
                    worst = worst.max(h);
                }
            }
            if !moving {
                let st = &s.stats;
                moving = st.candidates > 0
                    && st.solids >= st.candidates
                    && st.covered > 0.0
                    && st.jobs_in_flight == 0
                    && st.voxel_nodes == st.voxel_targets
                    && holes(&s, &front) == 0;
                let long = t0.elapsed() > Duration::from_secs(120);
                assert!(moving || !long, "it never loaded: {st:?}");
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
    /// flight and never get it back: the batch then sat on its timeout
    /// with the old mesh on screen. Slow the mesh workers, fly along a chain
    /// while digging, and no batch may be given up on, however busy the
    /// computer is.
    #[test]
    fn digging_while_moving_never_stalls_a_batch() {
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
            acks = front.frame(out.events, s.here());
            f += 1;
            if (s.settled() && f > 2) || f >= 60 * 150 {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        assert!(s.settled(), "the world should settle");
        // now the loaded machine: 20 Hz frames, slow mesh jobs; fly along the
        // chain at 60 m/s while digging, and watch the oldest batch's age
        s.terrain.slow_meshing(50);
        let mut dir = chart_map(spawn_slot(), cell).apply(&cap.t0);
        let stop_dig_at = 180;
        let mut scoops = 0;
        for frame in 0..stop_dig_at + 600 {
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
                    s.handle(Cmd::Edit(
                        0,
                        EditOp::ball(cell, p, 2.0 / r_m, EditMode::Dig),
                    ));
                    scoops += 1;
                }
            }
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let out = s.step();
            acks = front.frame(out.events, s.here());
            if frame >= stop_dig_at && s.terrain.batch_wait().0 == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(scoops >= 60, "only {scoops} scoops landed");
        assert_eq!(
            s.terrain.batch_wait().0,
            0,
            "batches should all finish after the digging stops"
        );
        assert_eq!(
            s.terrain.torn, 0,
            "dug chunks left the targets and nothing re-queued them"
        );
    }

    /// An edit rebuilds the chunks whose look it changes, all of them, and few others.
    #[test]
    fn an_edit_rebuilds_the_chunks_it_changes() {
        let params = WorldParams {
            voxel_range: 0.05,
            ..WorldParams::default()
        };
        let r_m = params.r_meters;
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let thick = |a: &&Capsule, b: &&Capsule| a.r0.total_cmp(&b.r0);
        let cap = *t.caps.iter().max_by(thick).unwrap();
        let p0 = exp_map(&cap.a, &cap.n0, cap.r0);
        let (cell, m) = locate(spawn_slot(), &p0);
        let p = m.apply(&p0);
        s.handle(Cmd::Pos {
            cell,
            p,
            speed_m_s: 0.0,
            others: vec![],
        });
        while !s.settled() || s.tick < 3 {
            let events = s.step().events;
            let acks = FakeFront::new(1000).frame(events, s.here());
            s.handle(Cmd::Uploaded(acks));
            std::thread::sleep(Duration::from_millis(2));
        }
        let mesh = |s: &mut Streamer, key: NodeKey| {
            let owners = crate::voxel::owner_cells(key.cell).into_iter();
            let fields = owners.map(|c| (c, s.index.cell_field(&s.solids, c)));
            let fields = Arc::new(fields.collect());
            let m = crate::voxel::mesh_node(&crate::voxel::NodeJob {
                key,
                fields,
                n: crate::voxel::CHUNK_N,
                skirt: 2.0,
                color: crate::mesh::BARK,
                cave: (2.0 / r_m, 14.0 / r_m),
                see_through: false,
            });
            (m.pos, m.idx)
        };
        let along = snorm(&tangent_at(
            &p,
            &chart_map(spawn_slot(), cell).apply(&cap.t0),
        ));
        // the first dig on a branch rebuilds everything around it: its tube gives way
        s.handle(Cmd::Edit(
            0,
            EditOp::ball(cell, p, 1.0 / r_m, EditMode::Dig),
        ));
        for (n, (radius, mode)) in [
            (3.0, EditMode::Dig),
            (0.6, EditMode::Dig),
            (3.0, EditMode::Fill),
            (12.0, EditMode::Dig),
        ]
        .into_iter()
        .enumerate()
        {
            let at = exp_map(&p, &along, (7.3 * n as f64 + 2.0) / r_m);
            // on the surface: deep in the wood a fill would change nothing
            let up = snorm(&tangent_at(
                &at,
                &chart_map(spawn_slot(), cell).apply(&cap.n0),
            ));
            let deep = -s.index.eval(&s.solids, cell, &at);
            let at = exp_map(&at, &up, deep);
            let near = |k: &NodeKey| {
                let ph = to_half(&chart_map(cell, k.cell).apply(&at));
                k.dist(ph) < (radius + 30.0) / r_m
            };
            let around: Vec<NodeKey> = s
                .terrain
                .targets
                .iter()
                .filter(|k| near(k))
                .copied()
                .collect();
            let before: Vec<_> = around
                .iter()
                .map(|k| (mesh(&mut s, *k), s.terrain.behind(k)))
                .collect();
            s.handle(Cmd::Edit(0, EditOp::ball(cell, at, radius / r_m, mode)));
            let (mut changed, mut rebuilt) = (0, 0);
            for (k, (old, was)) in around.iter().zip(before) {
                let again = s.terrain.behind(k) > was;
                let differs = mesh(&mut s, *k) != old;
                assert!(
                    again || !differs,
                    "{radius} m: {k:?} changed and stays as it was"
                );
                changed += differs as usize;
                rebuilt += again as usize;
            }
            assert!(changed > 0 || radius < 1.0, "{radius} m: nothing changed");
            // a small one next to a corner of the finest chunks reaches eight of them
            assert!(
                rebuilt <= 8 || radius > 3.0,
                "{radius} m: {rebuilt} chunks rebuilt for {changed} that changed"
            );
        }
    }

    /// Standing on the thickest limb there, with everything in view finished.
    fn settled_on_a_limb(params: WorldParams) -> (Streamer, FakeFront, Cell, V4) {
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let thick = |a: &&Capsule, b: &&Capsule| a.r0.total_cmp(&b.r0);
        let cap = *t.caps.iter().max_by(thick).unwrap();
        let p0 = exp_map(&cap.a, &cap.n0, cap.r0 + 2.0 / s.params.r_meters);
        let (cell, m) = locate(spawn_slot(), &p0);
        let p = m.apply(&p0);
        s.handle(Cmd::Pos {
            cell,
            p,
            speed_m_s: 0.0,
            others: vec![],
        });
        let mut front = FakeFront::new(100);
        settle(&mut s, &mut front);
        (s, front, cell, p)
    }
    fn settle(s: &mut Streamer, front: &mut FakeFront) {
        let t0 = Instant::now();
        let from = s.tick;
        let mut done = false;
        // the last meshes to arrive are shown one step later
        while !std::mem::replace(&mut done, s.settled() && s.tick >= from + 3) {
            let events = s.step().events;
            let acks = front.frame(events, s.here());
            s.handle(Cmd::Uploaded(acks));
            std::thread::sleep(Duration::from_millis(4));
            // long, for a machine busy with other tests
            assert!(t0.elapsed().as_secs() < 150, "the world should settle");
        }
    }

    /// Where resin is, and how deep the bark, is measured in metres: with another R
    /// every chunk is made again, and the old ones stay until then.
    #[test]
    fn another_scale_colors_everything_again() {
        let params = WorldParams {
            voxel_range: 0.05,
            view: 1.0,
            ..WorldParams::default()
        };
        let (mut s, mut front, ..) = settled_on_a_limb(params);
        let ids = |s: &Streamer| -> HashSet<u64> {
            let shown = s.terrain.shown.iter();
            shown.map(|k| s.terrain.built[k].id).collect()
        };
        let before = ids(&s);
        let mut other = s.params.clone();
        other.r_meters = 1500.0;
        s.handle(Cmd::SetParams(other));
        let events = s.step().events;
        let gone = |e: &MeshEvent| matches!(e, MeshEvent::Remove { id } if before.contains(id));
        assert!(
            !events.iter().any(gone),
            "nothing leaves the screen at once"
        );
        front.frame(events, s.here());
        settle(&mut s, &mut front);
        let after = ids(&s);
        assert!(after.len() > 30, "{} chunks", after.len());
        assert_eq!(after.intersection(&before).count(), 0, "chunks kept");
    }

    /// A mesh that a worker was still making when the world was replaced shows ground
    /// that is gone. It must not pass for one of the new world, however often its chunk
    /// had changed.
    #[test]
    fn a_late_mesh_of_the_old_world_is_dropped() {
        let params = WorldParams {
            voxel_range: 0.03,
            view: 0.5,
            ..WorldParams::default()
        };
        let r_m = params.r_meters;
        let (mut s, mut front, cell, p) = settled_on_a_limb(params);
        let mut caught = 0;
        for _ in 0..40 {
            if caught > 5 {
                break;
            }
            for _ in 0..12 {
                let op = EditOp::ball(cell, p, 3.0 / r_m, EditMode::Dig);
                s.handle(Cmd::Edit(0, op));
            }
            let mut events = s.step().events;
            std::thread::sleep(Duration::from_millis(1));
            caught += (s.terrain.busy_workers() > 0) as usize;
            s.handle(Cmd::SetEdits(vec![]));
            events.extend(s.step().events);
            let acks = front.frame(events, s.here());
            s.handle(Cmd::Uploaded(acks));
            settle(&mut s, &mut front);
            let old = s.terrain.shown.iter().filter(|k| s.terrain.ahead(k));
            assert_eq!(old.count(), 0, "chunks of the world before");
        }
        assert!(caught > 0, "no worker was ever busy at the right moment");
        // and a save with a hole at your feet, loaded while the first mesh there is made
        let hole = EditOp::ball(cell, p, 3.0 / r_m, EditMode::Dig);
        let look = |s: &Streamer| -> HashMap<NodeKey, usize> {
            let chunk = |k: &NodeKey| (*k, s.terrain.built[k].tris);
            s.terrain.shown.iter().map(chunk).collect()
        };
        s.handle(Cmd::SetEdits(vec![hole]));
        settle(&mut s, &mut front);
        let right = look(&s);
        for _ in 0..4 {
            s.handle(Cmd::SetEdits(vec![]));
            let mut events = s.step().events;
            std::thread::sleep(Duration::from_millis(1));
            s.handle(Cmd::SetEdits(vec![hole]));
            events.extend(s.step().events);
            let acks = front.frame(events, s.here());
            s.handle(Cmd::Uploaded(acks));
            settle(&mut s, &mut front);
            assert_eq!(look(&s), right, "the hole should show");
        }
    }

    /// Digging along a branch, on a computer slow at making meshes: every chunk on screen
    /// that a scoop reaches has it, or none has. Else the hole ends in a wall where one
    /// chunk meets the next.
    #[test]
    fn a_hole_is_never_shown_half_dug() {
        let params = WorldParams {
            voxel_range: 0.05,
            mesh_workers: 2,
            ..WorldParams::default()
        };
        let r_m = params.r_meters;
        let (mut s, _, mut cell, mut p) = settled_on_a_limb(params);
        s.terrain.slow_meshing(30);
        let t = generate(&s.params, spawn_slot());
        let thick = |a: &&Capsule, b: &&Capsule| a.r0.total_cmp(&b.r0);
        let cap = *t.caps.iter().max_by(thick).unwrap();
        let along = chart_map(spawn_slot(), cell).apply(&cap.t0);
        let mut dir = snorm(&tangent_at(&p, &along));
        let mut front = FakeFront::new(2);
        // what each scoop changed: the version of each chunk that has it
        let mut scoops: Vec<Vec<(NodeKey, u64)>> = vec![];
        let (mut halves, mut both) = (vec![], 0);
        for frame in 0..100 {
            // 8 m/s, at 20 frames a second, a scoop in every other one
            let step = 0.4 / r_m;
            let q = exp_map(&p, &dir, step);
            let d2 = tangent_at(&q, &lin(&p, step.sinh(), &dir, step.cosh()));
            let (c2, m2) = locate(cell, &q);
            p = m2.apply(&q);
            dir = snorm(&tangent_at(&p, &m2.apply(&d2)));
            cell = c2;
            s.handle(Cmd::Pos {
                cell,
                p,
                speed_m_s: 8.0,
                others: vec![],
            });
            if frame % 2 == 0 {
                let shown: Vec<NodeKey> = s.terrain.shown.iter().copied().collect();
                let before: Vec<u64> = shown.iter().map(|k| s.terrain.versions(k).0).collect();
                let op = EditOp::ball(cell, p, 3.0 / r_m, EditMode::Dig);
                s.handle(Cmd::Edit(0, op));
                let after = shown.iter().map(|k| (*k, s.terrain.versions(k).0));
                let changed = after.zip(before).filter(|((_, a), b)| a > b);
                scoops.push(changed.map(|(a, _)| a).collect());
            }
            let mut events = vec![];
            for _ in 0..10 {
                events.extend(s.step().events);
                std::thread::sleep(Duration::from_millis(5));
            }
            let acks = front.frame(events, s.here());
            s.handle(Cmd::Uploaded(acks));
            for (n, chunks) in scoops.iter().enumerate() {
                let has = |(k, v): &(NodeKey, u64)| s.terrain.versions(k).1.map(|x| x >= *v);
                let has: Vec<bool> = chunks.iter().filter_map(has).collect();
                both += (has.len() > 1) as usize;
                if has.contains(&true) && has.contains(&false) {
                    halves.push((frame, n));
                }
            }
        }
        assert!(both > 500, "no scoop crossed from chunk to chunk: {both}");
        assert_eq!(s.terrain.torn, 0);
        assert!(halves.is_empty(), "(frame, scoop): {halves:?}");
    }

    /// On a computer that draws ten frames a second and takes one mesh in each, holding
    /// the dig button makes meshes faster than they are taken. They must not push each
    /// other out for as long as you dig, with the ground looking as if nothing happened.
    #[test]
    fn a_slow_computer_sees_what_it_digs() {
        const FRAME_S: f64 = 0.1;
        let params = WorldParams {
            voxel_range: 0.1,
            ..WorldParams::default()
        };
        let r_m = params.r_meters;
        let (mut s, _, cell, p) = settled_on_a_limb(params);
        let dug = |s: &Streamer| {
            let here = |k: &&NodeKey| k.cell == cell && k.dist(to_half(&p)) < 1.0 / r_m;
            let near = s.terrain.shown.iter().filter(here);
            near.map(|k| s.terrain.behind(k)).max().unwrap_or(0)
        };
        assert_eq!(dug(&s), 0);
        let mut front = FakeFront::new(1);
        let (mut worst, mut torn) = (0, 0);
        let mut frame = 0;
        // a second after the last scoop all is there; a busy computer gets longer
        while frame < 70 || (dug(&s) > 0 && frame < 150) {
            frame += 1;
            if frame <= 60 {
                s.handle(Cmd::Edit(
                    0,
                    EditOp::ball(cell, p, 3.0 / r_m, EditMode::Dig),
                ));
            }
            let mut events = vec![];
            for _ in 0..20 {
                events.extend(s.step().events);
                std::thread::sleep(Duration::from_secs_f64(FRAME_S / 20.0));
            }
            let acks = front.frame(events, s.here());
            s.handle(Cmd::Uploaded(acks));
            worst = worst.max(dug(&s));
            torn = torn.max(s.terrain.torn);
        }
        assert!(
            worst < 25,
            "what is drawn was {worst} scoops behind, at ten a second"
        );
        assert_eq!(torn, 0, "holes that were shown before they were whole");
        assert_eq!(dug(&s), 0, "nine seconds after the last scoop");
    }

    /// Dig the ground from under mushrooms and they are gone, with their light, also from
    /// chunks the scoop doesn't reach. Filling the hole again brings none back.
    #[test]
    fn mushrooms_go_with_their_ground() {
        let params = WorldParams {
            voxel_range: 0.1,
            view: 1.0,
            ..WorldParams::default()
        };
        let r_m = params.r_meters;
        let mut s = Streamer::new(params);
        let t = generate(&s.params, spawn_slot());
        let g = *(t.shine.glow.iter())
            .max_by(|a, b| a.r.total_cmp(&b.r))
            .unwrap();
        let (cell, m) = locate(t.slot, &g.at);
        let (at, up) = (m.apply(&g.at), m.apply(&g.up));
        s.handle(Cmd::Pos {
            cell,
            p: exp_map(&at, &up, 2.0 * g.r),
            speed_m_s: 0.0,
            others: vec![],
        });
        let mut front = FakeFront::new(100);
        settle(&mut s, &mut front);
        let there = (cell, at, up);
        assert!(s.stands(&there));
        // the shown chunk it is in, and one its light reaches and the scoop doesn't
        let ph = to_half(&at);
        let lit = |k: &&NodeKey| {
            let d = k.dist(to_half(&chart_map(cell, k.cell).apply(&at)));
            d > 12.0 / r_m && d < 0.5 * GLOW_SIGHT
        };
        let far = *s.terrain.shown.iter().find(lit).expect("a chunk nearby");
        assert!(s
            .terrain
            .shown
            .iter()
            .any(|k| k.cell == cell && k.dist(ph) < 1e-9));
        let before = s.terrain.versions(&far).0;
        let op = |mode| EditOp::ball(cell, at, 3.0 / r_m, mode);
        s.handle(Cmd::Edit(0, op(EditMode::Dig)));
        assert!(!s.stands(&there));
        assert!(s.terrain.versions(&far).0 > before);
        settle(&mut s, &mut front);
        let (now, made) = s.terrain.versions(&far);
        assert_eq!(made, Some(now), "made again without it");
        s.handle(Cmd::Edit(0, op(EditMode::Fill)));
        assert!(!s.stands(&there));
        // nobody makes those chunks again for a mushroom that is long gone
        assert_eq!(s.terrain.versions(&far).0, now);
    }

    /// The game stands still for a while, with a scoop on its way. That is no reason to
    /// show the hole before it is whole: nobody had a chance to finish it.
    #[test]
    fn a_hitch_does_not_tear_a_hole() {
        let params = WorldParams {
            voxel_range: 0.1,
            ..WorldParams::default()
        };
        let r_m = params.r_meters;
        let (mut s, _, cell, p) = settled_on_a_limb(params);
        s.handle(Cmd::Edit(
            0,
            EditOp::ball(cell, p, 3.0 / r_m, EditMode::Dig),
        ));
        let mut front = FakeFront::new(8);
        let mut acks = front.frame(s.step().events, s.here());
        assert!(s.terrain.batch_wait().0 > 0, "nothing to wait for");
        s.terrain.stand_still(60.0);
        for _ in 0..600 {
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            acks = front.frame(s.step().events, s.here());
            if s.terrain.batch_wait().0 == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(s.terrain.batch_wait().0, 0);
        assert_eq!(s.terrain.torn, 0);
    }
}
/// Headless probes. Each returns named numbers for `h3-cli probe`; set
/// `H3_PROBE_VERBOSE=1` to also get the per-frame log the old ignored tests printed.
pub mod probes {
    use super::*;
    use crate::edits::EditMode;
    use crate::params::{Preset, LOW_MILLION_TRIS};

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
            acks = front.frame(out.events, s.here());
            let covered = s.stats.covered_at(cell, &p) * WorldParams::default().r_meters;
            if moving {
                move_min = move_min.min(covered);
                move_end = covered;
            } else {
                stand_min = stand_min.min(covered);
                stand_end = covered;
            }
            frames += 1;
            if full_s < 0.0 && frame > 5 && s.settled() {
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
        cull_run(WorldParams::default(), 0)
    }
    /// The low preset's triangles, against its budget, in an untouched world and with
    /// holes all over the first tree. Machines differ, triangles don't: this is what can
    /// be judged anywhere.
    pub fn budget() -> Vec<(String, f64)> {
        let mut params = WorldParams::default();
        params.use_preset(Preset::Low);
        const WORST: &str = "million_tris_drawn_worst";
        let worst = |out: &[(String, f64)]| {
            let found = out.iter().find(|(k, _)| k == WORST);
            found.map_or(f64::INFINITY, |x| x.1)
        };
        let mut out = cull_run(params.clone(), 0);
        let dug = worst(&cull_run(params, 20));
        let most = worst(&out).max(dug);
        out.push((format!("{WORST}_with_holes"), dug));
        out.push(("budget_million_tris".into(), LOW_MILLION_TRIS));
        out.push((
            "over_budget".into(),
            (most > LOW_MILLION_TRIS) as i32 as f64,
        ));
        out
    }

    /// Holes as large as a small home in the limbs around `at`, 0.35 R apart.
    fn dig_around(s: &mut Streamer, t: &Solid, at: &V4, holes: usize) {
        let mut thick: Vec<&Capsule> = t.caps.iter().filter(|c| c.r0 > 0.03).collect();
        thick.sort_by(|a, b| hdist(&a.a, at).total_cmp(&hdist(&b.a, at)));
        let mut dug: Vec<V4> = vec![];
        for c in thick {
            if dug.len() == holes {
                return;
            }
            if dug.iter().any(|d| hdist(d, &c.a) < 0.35) {
                continue;
            }
            dug.push(c.a);
            let (cell, m) = locate(t.slot, &exp_map(&c.a, &c.n0, c.r0));
            let p = m.apply(&exp_map(&c.a, &c.n0, c.r0));
            let radius = 8.0 / s.params.r_meters;
            s.handle(Cmd::Edit(0, EditOp::ball(cell, p, radius, EditMode::Dig)));
        }
    }

    fn cull_run(params: WorldParams, holes: usize) -> Vec<(String, f64)> {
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
        let mut meshes: HashMap<u64, (Vec<Ball>, usize)> = HashMap::new();
        let (mut kept, mut all, mut worst, mut views) = (0.0, 0.0, 0.0f64, 0);
        let (mut most, mut calls, mut us) = (0, 0, 0.0);
        let mut to_dig = holes;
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
                            let mut parts = data.parts.clone();
                            if parts.is_empty() {
                                parts.extend(Ball::around(&data.pos));
                            }
                            meshes.insert(*id, (parts, data.tris()));
                        }
                        MeshEvent::Remove { id } => {
                            meshes.remove(id);
                        }
                    }
                }
                draws = out.draws.unwrap_or(draws);
                acks = front.frame(out.events, s.here());
                if s.settled() && f > 5 {
                    if std::mem::take(&mut to_dig) == 0 {
                        break;
                    }
                    dig_around(&mut s, &t, &mid, holes);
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
                    let (mut k, mut n, mut shown) = (0, 0, 0);
                    for d in &draws {
                        let Some((parts, tris)) = meshes.get(&d.id) else {
                            continue;
                        };
                        let f = near
                            .entry(d.cell)
                            .or_insert_with(|| f.in_chart(&chart_map(d.cell, cell)));
                        n += tris;
                        let seen = parts.iter().any(|b| f.visible(b));
                        k += tris * seen as usize;
                        shown += seen as usize;
                    }
                    us += t0.elapsed().as_secs_f64() * 1e6;
                    kept += k as f64;
                    calls = calls.max(shown);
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
            ("meshes_drawn_worst".into(), calls as f64),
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
         -> (usize, usize, f64, (usize, f64)) {
            let t0 = Instant::now();
            let mut adds = 0;
            let mut shown = None;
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
                *acks = front.frame(out.events, s.here());
                frame += 1;
                let secs = t0.elapsed().as_secs_f64();
                if !s.terrain.editing() {
                    shown.get_or_insert((f, secs));
                }
                if s.settled() && f > 2 {
                    return (f, adds, secs, shown.unwrap_or((f, secs)));
                }
                std::thread::sleep(Duration::from_millis(16));
            }
            let secs = t0.elapsed().as_secs_f64();
            (max, adds, secs, shown.unwrap_or((max, secs)))
        };
        let mut out = vec![];
        let (f, a, secs, _) = settle(&mut s, &mut front, &mut acks, 60 * 60);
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
                s.handle(Cmd::Edit(
                    0,
                    EditOp::ball(ec, em.apply(&surf), 3.0 / r_m, EditMode::Dig),
                ));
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
            acks = front.frame(out.events, s.here());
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
            s.handle(Cmd::Edit(
                0,
                EditOp::ball(ec, em.apply(&surf), 2.0 / r_m, EditMode::Dig),
            ));
            let handle = t0.elapsed().as_secs_f64();
            // the hole first; then the bark around it is left out of the tube, and the few
            // chunks there are made as ground
            let (_, a, all, (f, secs)) = settle(&mut s, &mut front, &mut acks, 60 * 30);
            say(format_args!(
                "dig {n}: handle {:.0} ms, shown after {f} frames ({secs:.2}s), {a} meshes \
                 in {all:.2}s",
                handle * 1000.0
            ));
            out.push((format!("dig{n}.handle_ms"), handle * 1000.0));
            out.push((format!("dig{n}.shown_frames"), f as f64));
            out.push((format!("dig{n}.shown_seconds"), secs));
            out.push((format!("dig{n}.meshes"), a as f64));
            out.push((format!("dig{n}.settled_seconds"), all));
        }
        // the widest brush, held: a scoop every 83 ms has to be baked in time
        let mut ops = vec![];
        let mut worst: f64 = 0.0;
        for n in 0..24 {
            let at = exp_map(&mid, &cap.n0, cap.r0 + (23.65 - 0.35 * n as f64) / r_m);
            let (ec, em) = locate(spawn_slot(), &at);
            let op = EditOp::ball(ec, em.apply(&at), 24.0 / r_m, EditMode::Dig);
            let t0 = Instant::now();
            s.handle(Cmd::Edit(0, op));
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if n == 0 {
                out.push(("wide.first_ms".into(), ms));
            } else {
                worst = worst.max(ms);
            }
            ops.push(op);
        }
        out.push(("wide.worst_ms".into(), worst));
        // what loading them again costs, once somebody looks
        let mut index = FieldIndex::new();
        index.set_world(&s.params);
        s.solids.values().for_each(|t| drop(index.add_solid(t)));
        let mut cells = HashSet::new();
        for op in &ops {
            cells.extend(crate::field::cells_near(op.cell, &op.center, op.radius));
            index.push_edit_later(*op);
        }
        let t0 = Instant::now();
        for c in cells {
            index.cell_field(&s.solids, c);
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        out.push(("wide.reload_ms_per_edit".into(), ms / ops.len() as f64));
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
            acks = front.frame(o.events, s.here());
            f += 1;
            if (s.settled() && f > 2) || f >= 60 * 30 {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        s.terrain.slow_meshing(20);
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
                s.handle(Cmd::Edit(
                    0,
                    EditOp::ball(cell, p, 3.0 / r_m, EditMode::Dig),
                ));
                scoops += 1;
            }
            s.handle(Cmd::Uploaded(std::mem::take(&mut acks)));
            let tw = Instant::now();
            let o = s.step();
            worst_step = worst_step.max(tw.elapsed().as_secs_f64());
            acks = front.frame(o.events, s.here());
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
