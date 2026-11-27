//! The streamer: everything about the world that does not need to happen in the
//! frame — tree generation, the field index, tube meshes, voxel level-of-detail and
//! meshing jobs — running on its own thread, so the game's frame never waits for it.
//!
//! The main thread sends the player's position, edits and settings; the streamer
//! sends back mesh events, the draw list, stats, and a `Snapshot` of the terrain field
//! and gravity sources around the player, which physics reads without waiting.

use crate::edits::{EditLayer, EditOp};
use crate::field::{CellField, FieldIndex, BLEND};
use crate::gravity::CUTOFF;
use crate::lorentz::*;
use crate::mesh::{mesh_piece, MeshData};
use crate::params::*;
use crate::tiling::*;
use crate::tree::{generate, spawn_slot, Capsule, Tree};
use crate::visibility::{candidate_slots, SlotCand, VISIBLE_REACH};
use crate::voxel::{self, NodeJob, NodeKey};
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
/// Built voxel meshes kept around for reuse.
const NODE_CACHE: usize = 4000;
/// Tubes are drawn slightly thinner than the terrain, so voxels cover them where
/// both exist and tubes only show where voxels are missing.
const TUBE_SCALE: f64 = 0.97;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshKind {
    Tube,
    Voxel,
}

pub enum MeshEvent {
    Add { id: u64, kind: MeshKind, data: MeshData },
    Remove { id: u64 },
}

/// One mesh to draw, and the cell whose chart its vertices are in.
#[derive(Clone, Copy, Debug)]
pub struct Draw {
    pub id: u64,
    pub cell: Cell,
}

#[derive(Clone, Debug, Default)]
pub struct StreamStats {
    pub trees: usize,
    pub candidates: usize,
    pub tube_meshes: usize,
    pub voxel_nodes: usize,
    pub voxel_targets: usize,
    pub jobs_in_flight: usize,
    pub triangles: usize,
    pub loop_ms: f64,
    pub lmax: u8,
    /// Every voxel node closer than this (R) is built, so tubes can hide inside it.
    pub covered: f64,
}

/// The terrain and gravity around the player, for physics on the main thread.
#[derive(Default)]
pub struct Snapshot {
    /// The chart `gravity` is expressed in.
    pub center: Cell,
    pub fields: HashMap<Cell, Arc<CellField>>,
    /// Gravity sources: capsules of nearby branches, each branch contiguous.
    pub gravity: Vec<Capsule>,
    /// How many edits (from the start of the edit list) the fields include.
    pub ops_seen: usize,
}

pub enum Cmd {
    Pos { cell: Cell, p: V4, speed_m_s: f64 },
    Edit(EditOp),
    SetParams(WorldParams),
    SetEdits(Vec<EditOp>),
    Regenerate,
    Shutdown,
}

#[derive(Default)]
pub struct Out {
    pub events: Vec<MeshEvent>,
    pub draws: Option<Vec<Draw>>,
    pub snapshot: Option<Arc<Snapshot>>,
    pub stats: StreamStats,
}

struct Built {
    id: u64,
    version: u64,
    tris: usize,
    last_used: u64,
}

pub struct Streamer {
    params: WorldParams,
    cell: Cell,
    p: V4,
    speed_m_s: f64,
    have_pos: bool,
    trees: HashMap<Cell, Arc<Tree>>,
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
    tube_dirty: bool,
    versions: HashMap<Cell, u64>,
    built: HashMap<NodeKey, Built>,
    pending: HashMap<NodeKey, u64>,
    shown: HashSet<NodeKey>,
    targets: Vec<NodeKey>,
    target_d: Vec<f64>,
    vox_from: Option<(Cell, V4)>,
    vox_at: Instant,
    vox_dirty: bool,
    shown_dirty: bool,
    tick: u64,
    jtx: Sender<(NodeKey, u64, MeshData)>,
    jrx: Receiver<(NodeKey, u64, MeshData)>,
    next_id: u64,
    snap_from: Option<(Cell, V4)>,
    snap_dirty: bool,
    events: Vec<MeshEvent>,
    draws_dirty: bool,
    stats: StreamStats,
}

impl Streamer {
    pub fn new(params: WorldParams) -> Streamer {
        let (jtx, jrx) = channel();
        Streamer {
            params,
            cell: spawn_slot(),
            p: ORIGIN,
            speed_m_s: 0.0,
            have_pos: false,
            trees: HashMap::new(),
            cands: vec![],
            cand_from: None,
            cand_dirty: true,
            index: FieldIndex::new(FIELD_MARGIN),
            edits: EditLayer::default(),
            tubes: HashMap::new(),
            tube_draw: vec![],
            edited: HashMap::new(),
            tube_from: None,
            tube_dirty: true,
            versions: HashMap::new(),
            built: HashMap::new(),
            pending: HashMap::new(),
            shown: HashSet::new(),
            targets: vec![],
            target_d: vec![],
            vox_from: None,
            vox_at: Instant::now(),
            vox_dirty: true,
            shown_dirty: true,
            tick: 0,
            jtx,
            jrx,
            next_id: 1,
            snap_from: None,
            snap_dirty: true,
            events: vec![],
            draws_dirty: true,
            stats: StreamStats::default(),
        }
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
                    for c in cmds {
                        if matches!(c, Cmd::Shutdown) {
                            return;
                        }
                        s.handle(c);
                    }
                    if !s.have_pos {
                        continue;
                    }
                    let out = s.step();
                    if otx.send(out).is_err() {
                        return;
                    }
                }
            })
            .expect("spawn streamer thread");
        (ctx, orx, h)
    }

    pub fn handle(&mut self, c: Cmd) {
        match c {
            Cmd::Pos { cell, p, speed_m_s } => {
                self.cell = cell;
                self.p = p;
                self.speed_m_s = speed_m_s;
                self.have_pos = true;
            }
            Cmd::Edit(op) => {
                let cells = self.edits.push(op);
                self.index.invalidate(&cells);
                self.bump(&cells);
                self.snap_dirty = true;
                let slots: Vec<Cell> = self.trees.keys().cloned().collect();
                for s in slots {
                    self.mark_edited(s, std::slice::from_ref(&op));
                }
            }
            Cmd::SetParams(p) => {
                self.params = p;
                self.cand_dirty = true;
                self.tube_dirty = true;
                self.vox_dirty = true;
                self.snap_dirty = true;
            }
            Cmd::SetEdits(ops) => {
                self.edits.clear();
                for op in ops {
                    self.edits.push(op);
                }
                self.regenerate();
            }
            Cmd::Regenerate => self.regenerate(),
            Cmd::Shutdown => {}
        }
    }

    /// Mark the pieces of tree `slot` that any of `ops` touches as edited.
    fn mark_edited(&mut self, slot: Cell, ops: &[EditOp]) {
        let Some(t) = self.trees.get(&slot).cloned() else { return };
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
            let c = chart_map(op.cell, slot).apply(&op.center);
            if hdist(&c, &t.root) > TREE_REACH + 0.6 + op.radius {
                continue;
            }
            for (pi, pc) in t.pieces.iter().enumerate() {
                if self.edited.contains_key(&(slot, pi)) {
                    continue;
                }
                let hit = pc.runs.iter().any(|&(ci, i0, i1)| (i0..i1).any(|k| t.caps[first[ci] + k].sdf(&c) < op.radius));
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
            let cells = self.index.add_tree(&t);
            self.bump(&cells);
            self.tube_dirty = true;
            self.vox_dirty = true;
        }
    }

    fn regenerate(&mut self) {
        for b in self.tubes.values().chain(self.built.values()) {
            self.events.push(MeshEvent::Remove { id: b.id });
        }
        self.tubes.clear();
        self.built.clear();
        self.pending.clear();
        self.shown.clear();
        self.targets.clear();
        self.trees.clear();
        self.cands.clear();
        self.tube_draw.clear();
        self.edited.clear();
        self.target_d.clear();
        self.stats.covered = 0.0;
        self.index = FieldIndex::new(FIELD_MARGIN);
        self.versions.clear();
        while self.jrx.try_recv().is_ok() {}
        self.cand_dirty = true;
        self.tube_dirty = true;
        self.vox_dirty = true;
        self.snap_dirty = true;
        self.draws_dirty = true;
    }

    /// One round of work. Returns what changed.
    pub fn step(&mut self) -> Out {
        let t0 = Instant::now();
        self.tick += 1;
        self.stream_trees();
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
        Out { events: std::mem::take(&mut self.events), draws, snapshot, stats: self.stats.clone() }
    }

    fn moved(from: &Option<(Cell, V4)>, cell: Cell, p: &V4, by: f64) -> bool {
        match from {
            Some((c, q)) => hdist(&chart_map(*c, cell).apply(q), p) > by,
            None => true,
        }
    }

    /// Cells whose meshes read `c`'s field (it owns their upper-face samples).
    fn bump(&mut self, cells: &[Cell]) {
        let mut all: HashSet<Cell> = HashSet::new();
        for &c in cells {
            for (a, b) in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
                let n = c.offset(a, b);
                all.insert(n);
                for x in 0..2 {
                    for y in 0..2 {
                        all.insert(Cell::new(2 * n.i + x, 2 * n.j + y, n.k - 1));
                    }
                }
            }
        }
        for c in all {
            *self.versions.entry(c).or_default() += 1;
        }
        self.vox_dirty = true;
    }

    /// Finest octree level, reduced at speed: when flying fast, detail you cannot
    /// see is not worth building.
    fn lmax(&self) -> u8 {
        let cell_m = 0.85 * self.params.r_meters;
        let full = ((cell_m / (voxel::N as f64 * self.params.voxel_m)).log2().ceil().max(0.0) as i32).min(9);
        let drop = (self.speed_m_s / 30.0).max(1.0).log2().floor() as i32;
        (full - drop).max(0) as u8
    }
    fn voxel_range(&self) -> f64 {
        self.params.voxel_range * (1.0 - self.speed_m_s / 2000.0).clamp(0.5, 1.0)
    }

    fn stream_trees(&mut self) {
        let (cell, p) = (self.cell, self.p);
        if self.cand_dirty || Self::moved(&self.cand_from, cell, &p, 0.2) {
            self.cand_dirty = false;
            self.cand_from = Some((cell, p));
            let lim = (self.params.view + VISIBLE_REACH).max(self.params.voxel_range + TREE_REACH + FIELD_MARGIN + 0.3);
            self.cands = candidate_slots(&self.params, cell, &p, lim, 200_000);
            self.tube_dirty = true;
            self.snap_dirty = true;
            // forget trees that are no longer candidates (with some slack)
            if self.trees.len() > self.cands.len() + 150 {
                let keep: HashSet<Cell> = self.cands.iter().map(|c| c.slot).collect();
                let drop: Vec<Cell> = self.trees.keys().filter(|s| !keep.contains(s) && **s != spawn_slot()).cloned().collect();
                for s in drop {
                    self.trees.remove(&s);
                    self.index.remove_tree(s);
                    self.edited.retain(|(sl, _), _| *sl != s);
                    let ids: Vec<(Cell, usize)> = self.tubes.keys().filter(|(sl, _)| *sl == s).cloned().collect();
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
            let missing: Vec<Cell> = self.cands.iter().filter(|c| !self.trees.contains_key(&c.slot)).take(16).map(|c| c.slot).collect();
            if missing.is_empty() {
                break;
            }
            let params = &self.params;
            let made: Vec<Tree> = missing.par_iter().map(|s| generate(params, *s)).collect();
            let new_slots: Vec<Cell> = made.iter().map(|t| t.slot).collect();
            for t in made {
                self.trees.insert(t.slot, Arc::new(t));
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
        let lim = self.params.voxel_range + TREE_REACH + FIELD_MARGIN + 0.5;
        let todo: Vec<Cell> = self.cands.iter().filter(|c| c.d < lim && !self.index.is_indexed(c.slot)).map(|c| c.slot).collect();
        let t1 = Instant::now();
        for s in todo {
            if let Some(t) = self.trees.get(&s).cloned() {
                let cells = self.index.add_tree(&t);
                if !cells.is_empty() {
                    self.bump(&cells);
                    self.snap_dirty = true;
                }
            }
            if t1.elapsed().as_secs_f64() > 0.02 {
                break; // the rest next round
            }
        }
        self.stats.trees = self.trees.len();
        self.stats.candidates = self.cands.len();
    }

    fn field_complete(&self) -> bool {
        let lim = self.params.voxel_range + TREE_REACH + FIELD_MARGIN + 0.5;
        self.cands.iter().filter(|c| c.d < lim).all(|c| self.index.is_indexed(c.slot))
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
        for c in self.cands.iter().filter(|c| c.d < self.params.view + VISIBLE_REACH) {
            let Some(t) = self.trees.get(&c.slot) else { continue };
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
        let missing: Vec<(Cell, usize)> = want.iter().filter(|w| !self.tubes.contains_key(&(w.0, w.1))).map(|w| (w.0, w.1)).collect();
        for batch in missing.chunks(32) {
            let trees = &self.trees;
            let edited = &self.edited;
            let meshes: Vec<((Cell, usize), MeshData)> = batch
                .par_iter()
                .map(|&(s, pi)| {
                    let t = &trees[&s];
                    let bark = !edited.contains_key(&(s, pi));
                    ((s, pi), mesh_piece(t, &t.pieces[pi], bark, true, TUBE_SCALE))
                })
                .collect();
            for (k, m) in meshes {
                let id = self.next_id;
                self.next_id += 1;
                let tris = m.tris();
                if !m.is_empty() {
                    self.events.push(MeshEvent::Add { id, kind: MeshKind::Tube, data: m });
                }
                self.tubes.insert(k, Built { id, version: 0, tris, last_used: self.tick });
            }
            if t0.elapsed().as_secs_f64() > 0.02 {
                self.tube_dirty = true;
                break;
            }
        }
        let keep: HashSet<(Cell, usize)> = want.iter().map(|w| (w.0, w.1)).collect();
        let stale: Vec<(Cell, usize)> = self.tubes.keys().filter(|k| !keep.contains(k)).cloned().collect();
        for k in stale {
            if let Some(b) = self.tubes.remove(&k) {
                self.events.push(MeshEvent::Remove { id: b.id });
            }
        }
        self.tube_draw = want
            .iter()
            .filter_map(|w| self.tubes.get(&(w.0, w.1)).filter(|b| b.tris > 0).map(|b| (b.id, self.trees[&w.0].pieces[w.1].chunk)))
            .collect();
        self.stats.tube_meshes = self.tube_draw.len();
        self.draws_dirty = true;
    }

    fn update_voxels(&mut self) {
        while let Ok((key, version, m)) = self.jrx.try_recv() {
            self.pending.remove(&key);
            if let Some(old) = self.built.remove(&key) {
                self.events.push(MeshEvent::Remove { id: old.id });
            }
            let id = self.next_id;
            self.next_id += 1;
            let tris = m.tris();
            if !m.is_empty() {
                self.events.push(MeshEvent::Add { id, kind: MeshKind::Voxel, data: m });
            }
            self.built.insert(key, Built { id, version, tris, last_used: self.tick });
            self.shown_dirty = true;
        }
        if !self.field_complete() {
            self.stats.covered = 0.0;
            return;
        }
        let (cell, p) = (self.cell, self.p);
        // re-select at most ~6 times a second, and only after moving 10 m
        let due = self.vox_at.elapsed().as_secs_f64() > 0.16;
        if self.vox_dirty || (due && Self::moved(&self.vox_from, cell, &p, 0.01)) {
            self.vox_dirty = false;
            self.vox_from = Some((cell, p));
            self.vox_at = Instant::now();
            self.select_targets();
            self.shown_dirty = true;
        }
        let max_jobs = rayon::current_num_threads() * 8;
        let mut to_send = vec![];
        for key in &self.targets {
            if self.pending.len() + to_send.len() >= max_jobs {
                break;
            }
            let v = *self.versions.get(&key.cell).unwrap_or(&0);
            let fresh = self.built.get(key).map(|b| b.version == v).unwrap_or(false);
            if !fresh && self.pending.get(key).map(|&pv| pv != v).unwrap_or(true) {
                to_send.push((*key, v));
            }
        }
        for (key, v) in to_send {
            let mut map = HashMap::new();
            for c in voxel::owner_cells(key.cell) {
                map.insert(c, self.index.cell_field(&self.trees, &self.edits, c));
            }
            let r = self.params.r_meters;
            let job = NodeJob { key, fields: Arc::new(map), skirt: 2.0, color: crate::mesh::BARK, cave: (2.0 / r, 14.0 / r) };
            let tx = self.jtx.clone();
            self.pending.insert(key, v);
            rayon::spawn(move || {
                let m = voxel::mesh_node(&job);
                let _ = tx.send((key, v, m));
            });
        }
        self.stats.jobs_in_flight = self.pending.len();
        if !self.shown_dirty {
            return;
        }
        self.shown_dirty = false;
        self.draws_dirty = true;
        // what to show: each target if built; otherwise keep whatever covered it before
        let prev = std::mem::take(&mut self.shown);
        let mut prev_by_cell: HashMap<Cell, Vec<NodeKey>> = HashMap::new();
        for k in &prev {
            prev_by_cell.entry(k.cell).or_default().push(*k);
        }
        let mut shown: HashSet<NodeKey> = HashSet::new();
        for t in &self.targets {
            if self.built.contains_key(t) {
                shown.insert(*t);
                continue;
            }
            let mut a = t.parent();
            let mut found = false;
            while let Some(x) = a {
                if prev.contains(&x) && self.built.contains_key(&x) {
                    shown.insert(x);
                    found = true;
                    break;
                }
                a = x.parent();
            }
            if !found {
                if let Some(list) = prev_by_cell.get(&t.cell) {
                    for d in list.iter().filter(|d| t.contains(d) && self.built.contains_key(d)) {
                        shown.insert(*d);
                    }
                }
            }
        }
        let tick = self.tick;
        let target_set: HashSet<NodeKey> = self.targets.iter().cloned().collect();
        for (k, b) in self.built.iter_mut() {
            if shown.contains(k) || target_set.contains(k) {
                b.last_used = tick;
            }
        }
        // keep a cache of built meshes; free the least recently used beyond it
        if self.built.len() > NODE_CACHE {
            let mut old: Vec<(u64, NodeKey)> = self.built.iter().filter(|(k, _)| !shown.contains(k) && !target_set.contains(k)).map(|(k, b)| (b.last_used, *k)).collect();
            old.sort();
            for (_, k) in old.into_iter().take(self.built.len() - NODE_CACHE) {
                if let Some(b) = self.built.remove(&k) {
                    self.events.push(MeshEvent::Remove { id: b.id });
                }
            }
        }
        self.shown = shown;
        // how far out the terrain is complete: up to the nearest target not built yet
        let first_missing = self.targets.iter().position(|t| !self.built.contains_key(t));
        self.stats.covered = match first_missing {
            Some(i) => self.target_d[i],
            None => self.voxel_range(),
        };
        self.stats.voxel_nodes = self.shown.len();
        self.stats.voxel_targets = self.targets.len();
        self.stats.lmax = self.lmax();
    }

    /// Choose the octree leaves to show: split nodes near the player, with hysteresis.
    fn select_targets(&mut self) {
        let (cell, p) = (self.cell, self.p);
        let lmax = self.lmax();
        let range = self.voxel_range();
        let k_split = 1.8;
        // cells near the player, plus edited branches' cells out to the view distance
        let ph0 = to_half(&p);
        let mut cells: Vec<(Cell, f64)> = crate::field::cells_near(cell, &p, range).into_iter().map(|c| (c, range)).collect();
        let mut seen: HashSet<Cell> = cells.iter().map(|c| c.0).collect();
        let view = self.params.view;
        for list in self.edited.values() {
            for &c in list {
                if !seen.contains(&c) && cell_dist(ph0, cell, c) < view {
                    seen.insert(c);
                    cells.push((c, view));
                }
            }
        }
        let mut out = vec![];
        let was_split: HashSet<NodeKey> = self.shown.iter().filter_map(|k| k.parent()).collect();
        for (c, range) in cells {
            let f = self.index.cell_field(&self.trees, &self.edits, c);
            if f.caps.is_empty() && f.ops.is_empty() {
                continue;
            }
            let mut fields = HashMap::new();
            fields.insert(c, f);
            let ph = to_half(&chart_map(cell, c).apply(&p));
            let mut stack = vec![NodeKey::root(c)];
            while let Some(n) = stack.pop() {
                if !voxel::node_may_have_surface(&fields, &n) {
                    continue;
                }
                let d = n.dist(ph);
                let size = 2.0 * n.radius();
                let k = if was_split.contains(&n) { k_split * 1.25 } else { k_split };
                if n.level < lmax && d < k * size {
                    stack.extend(n.children());
                } else if d < range {
                    out.push((n, d));
                }
            }
        }
        out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        self.target_d = out.iter().map(|x| x.1).collect();
        self.targets = out.into_iter().map(|x| x.0).collect();
    }

    /// Terrain fields near the player, and gravity sources around it.
    fn make_snapshot(&mut self) -> Option<Arc<Snapshot>> {
        let (cell, p) = (self.cell, self.p);
        if !(self.snap_dirty || Self::moved(&self.snap_from, cell, &p, 0.08)) {
            return None;
        }
        self.snap_dirty = false;
        self.snap_from = Some((cell, p));
        let mut fields = HashMap::new();
        for c in crate::field::cells_near(cell, &p, SNAP_FIELD_RADIUS) {
            fields.insert(c, self.index.cell_field(&self.trees, &self.edits, c));
        }
        // gravity sources: every branch whose surface is within reach of gravity
        let reach = CUTOFF.min(1.5);
        let mut gravity = vec![];
        for c in self.cands.iter().filter(|c| c.d < TREE_REACH + reach + self.params.rules.girth + 0.3) {
            let Some(t) = self.trees.get(&c.slot) else { continue };
            let m = chart_map(t.slot, cell);
            let pl = chart_map(cell, t.slot).apply(&p);
            for cap in &t.caps {
                let (mid, rb) = cap.bound();
                if hdist(&pl, &mid) - rb < reach {
                    gravity.push(cap.transformed(&m));
                }
            }
        }
        Some(Arc::new(Snapshot { center: cell, fields, gravity, ops_seen: self.edits.len() }))
    }

    fn make_draws(&mut self) -> Vec<Draw> {
        let mut draws = Vec::with_capacity(self.tube_draw.len() + self.shown.len());
        let mut tris = 0;
        for &(id, chunk) in &self.tube_draw {
            draws.push(Draw { id, cell: chunk });
        }
        for t in self.tubes.values() {
            tris += t.tris;
        }
        for k in &self.shown {
            if let Some(b) = self.built.get(k) {
                if b.tris > 0 {
                    draws.push(Draw { id: b.id, cell: k.cell });
                    tris += b.tris;
                }
            }
        }
        self.stats.triangles = tris;
        draws
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::EditMode;

    #[test]
    fn edited_branches_keep_voxels_far_away_and_lose_their_tube_bark() {
        let mut params = WorldParams::default();
        params.view = 3.0;
        params.voxel_range = 0.4;
        params.voxel_m = 32.0;
        let mut s = Streamer::new(params);
        // stand next to the spawn tree's main limb
        let t = generate(&s.params, spawn_slot());
        let cap = *t.caps.iter().max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap()).unwrap();
        let mid = hnorm(&add(&cap.a, &cap.b));
        let p = exp_map(&mid, &cap.n0, cap.r0 + 0.05);
        let (cell, m) = locate(spawn_slot(), &p);
        s.handle(Cmd::Pos { cell, p: m.apply(&p), speed_m_s: 0.0 });
        for _ in 0..200 {
            s.step();
            if s.field_complete() && s.trees.contains_key(&spawn_slot()) {
                break;
            }
        }
        // dig into the limb
        let surf = exp_map(&mid, &cap.n0, cap.r0);
        let (ec, em) = locate(spawn_slot(), &surf);
        s.handle(Cmd::Edit(EditOp { cell: ec, center: em.apply(&surf), radius: 0.01, mode: EditMode::Dig }));
        assert!(!s.edited.is_empty(), "the dug piece should be marked edited");
        // move 2R away: beyond the voxel range, within the view distance
        let far = exp_map(&p, &cap.n0, 2.0);
        let (fc, fm) = locate(cell, &m.apply(&far));
        s.handle(Cmd::Pos { cell: fc, p: fm.apply(&m.apply(&far)), speed_m_s: 0.0 });
        for _ in 0..60 {
            s.step();
        }
        let forced: HashSet<Cell> = s.edited.values().flatten().cloned().collect();
        let far_targets = s.targets.iter().filter(|k| forced.contains(&k.cell)).count();
        assert!(far_targets > 0, "edited cells should still get voxel nodes from 2R away");
        // the edited piece's tube mesh has no bark: only leaves (or nothing)
        let (slot, pi) = *s.edited.keys().next().unwrap();
        let mesh = mesh_piece(&s.trees[&slot], &s.trees[&slot].pieces[pi], false, true, TUBE_SCALE);
        assert!(mesh.ex.iter().all(|e| e[2] > 0.25), "edited pieces must not draw bark");
    }
}
