//! The running world: player physics on the field, edits, tree streaming, tube
//! meshes for distance, voxel meshes with level of detail up close, and background
//! meshing jobs. Engine-neutral: a front end feeds `FrameInput`, then applies the
//! returned mesh events and draws (one Lorentz matrix per mesh).

use crate::edits::{self, EditLayer, EditMode, EditOp};
use crate::field::FieldIndex;
use crate::lorentz::*;
use crate::mesh::{mesh_piece, MeshData};
use crate::params::*;
use crate::player::{FieldQuery, Input, Mode, Player};
use crate::tiling::*;
use crate::tree::{generate, spawn_slot, Tree};
use crate::visibility::{candidate_slots, SlotCand, VISIBLE_REACH};
use crate::voxel::{self, NodeJob, NodeKey};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeshKind {
    Tube,
    Voxel,
}

pub enum MeshEvent {
    Add { id: u64, kind: MeshKind, data: MeshData },
    Remove { id: u64 },
}

/// One mesh to draw this frame, and the cell whose chart its vertices are in. The
/// full transform is `view() · chart_to_player(cell)`: front ends keep the second
/// factor per mesh (it changes only when the player changes cell) and the first as
/// one per-frame shader uniform.
#[derive(Clone, Copy, Debug)]
pub struct Draw {
    pub id: u64,
    pub cell: Cell,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInput {
    pub player: Input,
    pub dig: bool,
    pub fill: bool,
    /// Multiplies the brush radius (e.g. from the mouse wheel).
    pub brush_scale: f64,
    pub set_home: bool,
    pub respawn: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub trees: usize,
    pub candidates: usize,
    pub tube_meshes: usize,
    pub voxel_nodes: usize,
    pub voxel_targets: usize,
    pub jobs_in_flight: usize,
    pub triangles: usize,
    pub edits: usize,
    pub frame_ms: f64,
    /// Time per phase: physics, trees, tubes, voxels (ms).
    pub phase_ms: [f64; 4],
}

struct FieldRef<'a> {
    index: &'a mut FieldIndex,
    trees: &'a HashMap<Cell, Arc<Tree>>,
    edits: &'a EditLayer,
}
impl FieldQuery for FieldRef<'_> {
    fn at(&mut self, cell: Cell, p: &V4) -> f64 {
        self.index.eval(self.trees, self.edits, cell, p)
    }
}

struct Built {
    id: u64,
    version: u64,
    tris: usize,
}

pub struct World {
    pub params: WorldParams,
    pub player: Player,
    /// Brush radius in meters.
    pub brush_m: f64,
    trees: HashMap<Cell, Arc<Tree>>,
    cands: Vec<SlotCand>,
    cand_from: Option<(Cell, V4)>,
    cand_dirty: bool,
    index: FieldIndex,
    edits: EditLayer,
    // tubes: (slot, piece index) -> mesh id
    tubes: HashMap<(Cell, usize), Built>,
    tube_draw: Vec<(u64, Cell)>,
    tube_want: Vec<(Cell, usize, f64)>,
    tube_from: Option<(Cell, V4)>,
    tube_dirty: bool,
    // voxels
    versions: HashMap<Cell, u64>,
    built: HashMap<NodeKey, Built>,
    pending: HashMap<NodeKey, u64>,
    shown: HashSet<NodeKey>,
    targets: Vec<NodeKey>,
    vox_from: Option<(Cell, V4)>,
    vox_dirty: bool,
    shown_dirty: bool,
    tx: Sender<(NodeKey, u64, MeshData)>,
    rx: Receiver<(NodeKey, u64, MeshData)>,
    next_id: u64,
    edit_cooldown: f64,
    pub events: Vec<MeshEvent>,
    pub draws: Vec<Draw>,
    pub stats: Stats,
    /// Whether the voxel meshes around the player are complete, so near tubes can hide.
    pub voxels_ready: bool,
}

fn field_margin(p: &WorldParams) -> f64 {
    (p.magnet_m / p.r_meters).clamp(0.05, 0.5) + 0.05
}

impl World {
    pub fn new(params: WorldParams) -> World {
        let (tx, rx) = channel();
        let index = FieldIndex::new(field_margin(&params));
        let player = Player::new(spawn_slot(), M4::IDENTITY);
        let mut w = World {
            params,
            player,
            brush_m: 3.0,
            trees: HashMap::new(),
            cands: vec![],
            cand_from: None,
            cand_dirty: true,
            index,
            edits: EditLayer::default(),
            tubes: HashMap::new(),
            tube_draw: vec![],
            tube_want: vec![],
            tube_from: None,
            tube_dirty: true,
            versions: HashMap::new(),
            built: HashMap::new(),
            pending: HashMap::new(),
            shown: HashSet::new(),
            targets: vec![],
            vox_from: None,
            vox_dirty: true,
            shown_dirty: true,
            tx,
            rx,
            next_id: 1,
            edit_cooldown: 0.0,
            events: vec![],
            draws: vec![],
            stats: Stats::default(),
            voxels_ready: false,
        };
        w.respawn();
        w
    }

    fn tree(&mut self, slot: Cell) -> Arc<Tree> {
        if let Some(t) = self.trees.get(&slot) {
            return t.clone();
        }
        let t = Arc::new(generate(&self.params, slot));
        self.trees.insert(slot, t.clone());
        t
    }

    /// Put the player on the sunlit side of the spawn tree's main limb.
    pub fn respawn(&mut self) {
        let slot = spawn_slot();
        let t = self.tree(slot);
        let ch = t.chains.iter().max_by(|a, b| a.rs[0].partial_cmp(&b.rs[0]).unwrap()).unwrap();
        let k = ch.pts.len() / 2;
        let p0 = ch.pts[k];
        let r = ch.rs[k];
        let tdir = snorm(&tangent_at(&p0, &lin(&toward(&p0, &ch.pts[(k + 1).min(ch.pts.len() - 1)]), 1.0, &toward(&p0, &ch.pts[k.saturating_sub(1)]), -1.0)));
        let u = snorm(&orth_to(&tangent_at(&p0, &LIGHT), &tdir));
        let d = r + 25.0 / self.params.r_meters;
        let p = lin(&p0, d.cosh(), &u, d.sinh());
        let up = lin(&p0, d.sinh(), &u, d.cosh());
        let back = scale(&tdir, -1.0);
        let right = complete_basis(&p, &[up, back])[2];
        let mut f = M4::from_cols([right, up, back, p]);
        if f.det() < 0.0 {
            f.set_col(0, &scale(&right, -1.0));
        }
        reorth(&mut f);
        let mode = self.player.mode;
        let fly = self.player.fly_speed;
        self.player = Player::new(slot, f);
        self.player.mode = mode;
        self.player.fly_speed = fly;
        self.player.pitch = -0.1;
        self.player.rechart();
        self.player.set_home();
        self.cand_dirty = true;
        self.vox_dirty = true;
    }

    /// Throw away everything generated (after a rules or seed change). Edits stay.
    pub fn regenerate(&mut self) {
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
        self.tube_want.clear();
        self.tube_draw.clear();
        self.tube_dirty = true;
        self.index = FieldIndex::new(field_margin(&self.params));
        self.versions.clear();
        while self.rx.try_recv().is_ok() {}
        self.cand_dirty = true;
        self.vox_dirty = true;
        self.voxels_ready = false;
    }

    pub fn edits(&self) -> &EditLayer {
        &self.edits
    }
    pub fn save(&self) -> Vec<u8> {
        edits::save(&self.params, &self.edits)
    }
    /// Load a save: its seed, scale and rules replace the current ones. Returns
    /// whether the save was made with the current generation rules.
    pub fn load(&mut self, data: &[u8]) -> Result<bool, edits::LoadError> {
        let l = edits::load(data)?;
        self.params.seed = l.seed;
        self.params.r_meters = l.r_meters;
        let mut rules = self.params.rules.clone();
        rules.girth = l.rules.girth;
        rules.branching = l.rules.branching;
        rules.foliage = l.rules.foliage;
        rules.density = l.rules.density;
        self.params.rules = rules;
        self.edits = l.edits;
        self.regenerate();
        Ok(l.gen_version == GEN_VERSION)
    }
    pub fn clear_edits(&mut self) {
        self.edits.clear();
        self.regenerate();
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

    fn lmax(&self) -> u8 {
        let cell_m = 0.85 * self.params.r_meters;
        ((cell_m / (voxel::N as f64 * self.params.voxel_m)).log2().ceil().max(0.0) as u8).min(9)
    }

    pub fn update(&mut self, dt: f64, input: &FrameInput) {
        let t0 = Instant::now();
        let r_m = self.params.r_meters;
        if input.respawn {
            self.respawn();
        }
        // --- physics, on the field (generated terrain + edits)
        let sub = 2;
        let mut pin = input.player;
        for s in 0..sub {
            if s > 0 {
                pin.yaw = 0.0;
                pin.pitch = 0.0;
                pin.jump = false;
                pin.hook = false;
                pin.toggle_fly = false;
            }
            let mut f = FieldRef { index: &mut self.index, trees: &self.trees, edits: &self.edits };
            self.player.step(dt / sub as f64, &pin, &mut f, r_m, self.params.magnet_m);
            if self.player.rechart().is_some() {
                self.cand_dirty = true;
                self.vox_dirty = true;
            }
        }
        if input.set_home {
            self.player.set_home();
        }
        // --- edits
        self.edit_cooldown -= dt;
        if (input.dig || input.fill) && self.edit_cooldown <= 0.0 && self.player.mode == Mode::Walk {
            self.edit_cooldown = 0.12;
            let brush = self.brush_m * input.brush_scale.max(0.1);
            let mut f = FieldRef { index: &mut self.index, trees: &self.trees, edits: &self.edits };
            if let Some((q, _)) = self.player.trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m) {
                let op = EditOp { cell: self.player.cell, center: q, radius: brush / r_m, mode: if input.dig { EditMode::Dig } else { EditMode::Fill } };
                let cells = self.edits.push(op);
                self.index.invalidate(&cells);
                self.bump(&cells);
            }
        }
        let t1 = Instant::now();
        self.stream_trees();
        let t2 = Instant::now();
        self.update_tubes();
        let t3 = Instant::now();
        self.update_voxels();
        let t4 = Instant::now();
        self.make_draws();
        let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
        self.stats.phase_ms = [ms(t0, t1), ms(t1, t2), ms(t2, t3), ms(t3, t4)];
        self.stats.frame_ms = t0.elapsed().as_secs_f64() * 1000.0;
    }

    fn stream_trees(&mut self) {
        let p = self.player.pos();
        let cell = self.player.cell;
        let moved = match self.cand_from {
            Some((c, q)) => hdist(&chart_map(c, cell).apply(&q), &p) > 0.2,
            None => true,
        };
        if self.cand_dirty || moved {
            self.cand_dirty = false;
            self.cand_from = Some((cell, p));
            // trees visible from here, and every tree that can touch the voxel range
            let lim = (self.params.view + VISIBLE_REACH).max(self.params.voxel_range + TREE_REACH + self.index.margin + 0.3);
            self.cands = candidate_slots(&self.params, cell, &p, lim, 200_000);
            self.tube_dirty = true;
            // forget far trees
            if self.trees.len() > 600 {
                let keep: HashSet<Cell> = self.cands.iter().map(|c| c.slot).collect();
                let drop: Vec<Cell> = self.trees.keys().filter(|s| !keep.contains(s) && **s != spawn_slot()).cloned().collect();
                for s in drop {
                    self.trees.remove(&s);
                    self.index.remove_tree(s);
                    let ids: Vec<(Cell, usize)> = self.tubes.keys().filter(|(sl, _)| *sl == s).cloned().collect();
                    for k in ids {
                        if let Some(b) = self.tubes.remove(&k) {
                            self.events.push(MeshEvent::Remove { id: b.id });
                        }
                    }
                }
            }
        }
        // generate missing trees, nearest first, in parallel batches, within a budget
        let t0 = Instant::now();
        loop {
            let missing: Vec<Cell> = self.cands.iter().filter(|c| !self.trees.contains_key(&c.slot)).take(16).map(|c| c.slot).collect();
            if missing.is_empty() {
                break;
            }
            let params = &self.params;
            let made: Vec<Tree> = missing.par_iter().map(|s| generate(params, *s)).collect();
            for t in made {
                self.trees.insert(t.slot, Arc::new(t));
            }
            self.tube_dirty = true;
            if t0.elapsed().as_secs_f64() > 0.008 {
                break;
            }
        }
        // index trees that can reach the voxel range, so the field there is complete
        let lim = self.params.voxel_range + TREE_REACH + self.index.margin + 0.5;
        let todo: Vec<Cell> = self.cands.iter().filter(|c| c.d < lim && !self.index.is_indexed(c.slot)).map(|c| c.slot).collect();
        for s in todo {
            if let Some(t) = self.trees.get(&s).cloned() {
                let cells = self.index.add_tree(&t);
                if !cells.is_empty() {
                    self.bump(&cells);
                }
            }
        }
        self.stats.trees = self.trees.len();
        self.stats.candidates = self.cands.len();
    }

    fn field_complete(&self) -> bool {
        let lim = self.params.voxel_range + TREE_REACH + self.index.margin + 0.5;
        self.cands.iter().filter(|c| c.d < lim).all(|c| self.index.is_indexed(c.slot))
    }

    fn update_tubes(&mut self) {
        let p = self.player.pos();
        let cell = self.player.cell;
        let moved = match self.tube_from {
            Some((c, q)) => hdist(&chart_map(c, cell).apply(&q), &p) > 0.03,
            None => true,
        };
        if !(self.tube_dirty || moved) {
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
        // build missing meshes in parallel batches within a budget
        let t0 = Instant::now();
        let missing: Vec<(Cell, usize)> = want.iter().filter(|w| !self.tubes.contains_key(&(w.0, w.1))).map(|w| (w.0, w.1)).collect();
        for batch in missing.chunks(24) {
            let trees = &self.trees;
            let meshes: Vec<((Cell, usize), MeshData)> = batch
                .par_iter()
                .map(|&(s, pi)| {
                    let t = &trees[&s];
                    ((s, pi), mesh_piece(t, &t.pieces[pi], true, true, 0.985))
                })
                .collect();
            for (k, m) in meshes {
                let id = self.next_id;
                self.next_id += 1;
                let tris = m.tris();
                if !m.is_empty() {
                    self.events.push(MeshEvent::Add { id, kind: MeshKind::Tube, data: m });
                }
                self.tubes.insert(k, Built { id, version: 0, tris });
            }
            if t0.elapsed().as_secs_f64() > 0.008 {
                self.tube_dirty = true; // more to build next frame
                break;
            }
        }
        // drop meshes no longer wanted
        let keep: HashSet<(Cell, usize)> = want.iter().map(|w| (w.0, w.1)).collect();
        let stale: Vec<(Cell, usize)> = self.tubes.keys().filter(|k| !keep.contains(k)).cloned().collect();
        for k in stale {
            if let Some(b) = self.tubes.remove(&k) {
                self.events.push(MeshEvent::Remove { id: b.id });
            }
        }
        self.tube_want = want;
        self.tube_draw = self
            .tube_want
            .iter()
            .filter_map(|w| self.tubes.get(&(w.0, w.1)).filter(|b| b.tris > 0).map(|b| (b.id, self.trees[&w.0].pieces[w.1].chunk)))
            .collect();
        self.stats.tube_meshes = self.tube_draw.len();
    }

    fn update_voxels(&mut self) {
        // collect finished jobs
        while let Ok((key, version, m)) = self.rx.try_recv() {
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
            self.built.insert(key, Built { id, version, tris });
            self.shown_dirty = true;
        }
        if !self.field_complete() {
            return;
        }
        let p = self.player.pos();
        let cell = self.player.cell;
        let moved = match self.vox_from {
            Some((c, q)) => hdist(&chart_map(c, cell).apply(&q), &p) > 0.01,
            None => true,
        };
        if self.vox_dirty || moved {
            self.vox_dirty = false;
            self.vox_from = Some((cell, p));
            self.select_targets();
            self.shown_dirty = true;
        }
        // dispatch jobs for targets that are missing or out of date, nearest first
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
            let job = NodeJob { key, fields: Arc::new(map), skirt: 1.5, color: crate::mesh::BARK };
            let tx = self.tx.clone();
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
        // what to show: each target if built; otherwise keep whatever covered it before
        let prev = std::mem::take(&mut self.shown);
        let mut prev_by_cell: HashMap<Cell, Vec<NodeKey>> = HashMap::new();
        for k in &prev {
            prev_by_cell.entry(k.cell).or_default().push(*k);
        }
        let mut shown: HashSet<NodeKey> = HashSet::new();
        let mut complete = true;
        for t in &self.targets {
            if self.built.contains_key(t) {
                shown.insert(*t);
                continue;
            }
            complete = false;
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
        // free meshes nobody shows or wants
        let target_set: HashSet<NodeKey> = self.targets.iter().cloned().collect();
        let free: Vec<NodeKey> = self.built.keys().filter(|k| !shown.contains(k) && !target_set.contains(k)).cloned().collect();
        for k in free {
            if let Some(b) = self.built.remove(&k) {
                self.events.push(MeshEvent::Remove { id: b.id });
            }
        }
        self.shown = shown;
        self.voxels_ready = complete || self.voxels_ready && self.pending.len() < max_jobs;
        self.stats.voxel_nodes = self.shown.len();
        self.stats.voxel_targets = self.targets.len();
        self.stats.jobs_in_flight = self.pending.len();
    }

    /// Choose the octree leaves to show: split nodes near the player, with hysteresis.
    fn select_targets(&mut self) {
        let p = self.player.pos();
        let cell = self.player.cell;
        let lmax = self.lmax();
        let k_split = 1.8;
        let cells = crate::field::cells_near(cell, &p, self.params.voxel_range);
        let mut out = vec![];
        let was_split: HashSet<NodeKey> = self.shown.iter().filter_map(|k| k.parent()).collect();
        for c in cells {
            let f = self.index.cell_field(&self.trees, &self.edits, c);
            if f.caps.is_empty() && f.ops.is_empty() {
                continue;
            }
            let fields = {
                let mut m = HashMap::new();
                m.insert(c, f);
                m
            };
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
                } else if d < self.params.voxel_range {
                    out.push((n, d));
                }
            }
        }
        out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        self.targets = out.into_iter().map(|x| x.0).collect();
    }

    fn make_draws(&mut self) {
        self.draws.clear();
        let mut tris = 0;
        for &(id, chunk) in &self.tube_draw {
            self.draws.push(Draw { id, cell: chunk });
        }
        for t in self.tubes.values() {
            tris += t.tris;
        }
        for k in &self.shown {
            if let Some(b) = self.built.get(k) {
                if b.tris > 0 {
                    self.draws.push(Draw { id: b.id, cell: k.cell });
                    tris += b.tris;
                }
            }
        }
        self.stats.triangles = tris;
        self.stats.edits = self.edits.len();
    }

    /// Player chart → camera, column-major.
    pub fn view_f32(&self) -> [f32; 16] {
        self.player.view().to_f32()
    }
    /// Chart of `cell` → the player's chart, column-major.
    pub fn chart_to_player(&self, cell: Cell) -> [f32; 16] {
        chart_map(cell, self.player.cell).to_f32()
    }
    /// Distance (R) inside which tube bark is hidden because voxels cover it.
    pub fn tube_hide_distance(&self) -> f64 {
        if self.voxels_ready {
            (self.params.voxel_range - 0.25).max(0.0)
        } else {
            0.0
        }
    }
    /// Brush target in camera coordinates, if the cursor is on a surface in reach.
    pub fn brush_target(&mut self) -> Option<V4> {
        let r_m = self.params.r_meters;
        let mut f = FieldRef { index: &mut self.index, trees: &self.trees, edits: &self.edits };
        let (q, _) = self.player.trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)?;
        Some(self.player.view().apply(&q))
    }
    /// Surface distance (R) and outward normal in body coordinates, for debugging.
    pub fn surface_normal_local(&mut self) -> (f64, [f64; 3]) {
        let h = 0.3 / self.params.r_meters;
        let mut f = FieldRef { index: &mut self.index, trees: &self.trees, edits: &self.edits };
        self.player.surface_normal(&mut f, h)
    }
    /// Direction of the sky's light point in camera coordinates (unit 3-vector).
    pub fn sky_dir(&self) -> [f64; 3] {
        let s = self.player.view().apply(&LIGHT);
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
        [s[0] / l, s[1] / l, s[2] / l]
    }
    /// Home beacon in camera coordinates (Klein direction and distance in R).
    pub fn home_in_camera(&self) -> (V4, f64) {
        let h = chart_map(self.player.home.0, self.player.cell).apply(&self.player.home.1);
        let q = self.player.view().apply(&h);
        (q, hdist(&self.player.pos(), &h))
    }
    /// Grapple anchor in camera coordinates, if attached.
    pub fn grapple_in_camera(&self) -> Option<V4> {
        self.player.grapple.map(|g| self.player.view().apply(&g.anchor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(w: &mut World, frames: usize, input: FrameInput) {
        for _ in 0..frames {
            w.update(1.0 / 30.0, &input);
            w.events.clear();
        }
    }

    #[test]
    fn world_streams_lands_and_meshes_voxels() {
        let mut params = WorldParams::default();
        params.view = 2.5;
        params.voxel_range = 0.6;
        params.voxel_m = 8.0; // coarse, to keep the test quick
        let mut w = World::new(params);
        let start = std::time::Instant::now();
        let mut f = FrameInput::default();
        f.brush_scale = 1.0;
        run(&mut w, 120, f);
        // wait for voxel jobs
        while w.stats.jobs_in_flight > 0 && start.elapsed().as_secs() < 120 {
            run(&mut w, 1, f);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        run(&mut w, 5, f);
        assert!(w.stats.trees > 0 && w.stats.tube_meshes > 0, "{:?}", w.stats);
        assert!(w.stats.voxel_nodes > 0, "{:?}", w.stats);
        assert!(w.player.grounded, "player not grounded: {:?}", w.player.surface.map(|s| s * 1000.0));
        // dig straight down and check the edit lands and the field changes there
        w.player.pitch = -1.5;
        let mut d = f;
        d.dig = true;
        let before = w.stats.edits;
        run(&mut w, 5, d);
        assert!(w.stats.edits > before);
        let bytes = w.save();
        let n = w.edits().len();
        let mut w2 = World::new(WorldParams::default());
        assert!(w2.load(&bytes).unwrap());
        assert_eq!(w2.edits().len(), n);
    }
}

#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    #[ignore]
    fn probe_default_settings() {
        let mut w = World::new(WorldParams::default());
        let f = FrameInput { brush_scale: 1.0, ..Default::default() };
        let t = std::time::Instant::now();
        let mut worst = 0.0f64;
        for i in 0..4000 {
            w.update(1.0 / 60.0, &f);
            w.events.clear();
            worst = worst.max(w.stats.frame_ms);
            if i % 200 == 0 {
                eprintln!("{:>6.1}s {:?}", t.elapsed().as_secs_f64(), w.stats);
            }
            if i > 100 && w.voxels_ready && w.stats.jobs_in_flight == 0 {
                break;
            }
        }
        eprintln!("done in {:.1}s, worst frame {:.1} ms, lmax {}, {:?}", t.elapsed().as_secs_f64(), worst, w.lmax(), w.stats);
    }
}

#[cfg(test)]
mod orientation {
    use super::*;
    #[test]
    fn standing_player_up_matches_surface_normal_while_looking_down() {
        let mut params = WorldParams::default();
        params.voxel_range = 0.4;
        params.voxel_m = 16.0;
        let mut w = World::new(params);
        let f = FrameInput { brush_scale: 1.0, ..Default::default() };
        for _ in 0..240 {
            w.update(1.0 / 30.0, &f);
            w.events.clear();
        }
        assert!(w.player.grounded);
        let mut look = f;
        look.player.pitch = -0.02;
        for _ in 0..60 {
            w.update(1.0 / 30.0, &look);
            w.events.clear();
        }
        let (_, n) = w.surface_normal_local();
        eprintln!("pitch {:.3} normal_body {:?}", w.player.pitch, n);
        assert!(n[1] > 0.99, "body up is off the surface normal: {n:?}");
        // the camera looks into the surface: tracing forward hits it close by
        let mut fr = FieldRef { index: &mut w.index, trees: &w.trees, edits: &w.edits };
        let hit = w.player.trace(&mut fr, 50.0 / 1000.0, 0.05 / 1000.0, 0.1 / 1000.0);
        assert!(hit.map(|h| h.1 * 1000.0 < 5.0).unwrap_or(false), "looking down should hit the ground within a few meters: {:?}", hit.map(|h| h.1 * 1000.0));
    }
}
