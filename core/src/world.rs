//! The running world, as the game's main thread sees it: the player, physics, edits
//! and saves. Everything slower (trees, terrain meshes, level of detail) happens on
//! the streamer thread (`stream.rs`); this side only exchanges messages with it, so a
//! frame never waits on terrain work.

use crate::edits::{self, EditLayer, EditMode, EditOp, Lamp};
use crate::mesh::MeshData;
use crate::field::FAR;
use crate::gravity::axis_gravity;
use crate::lorentz::*;
use crate::params::*;
use crate::player::{FieldQuery, Input, Player};
use crate::stream::{Cmd, Out, Snapshot, StreamStats, Streamer, FIELD_MARGIN};
pub use crate::stream::{Draw, MeshEvent, MeshKind};
use crate::tiling::*;
use crate::tree::{generate, spawn_slot};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInput {
    pub player: Input,
    pub dig: bool,
    pub fill: bool,
    /// Multiplies the brush radius (e.g. from the mouse wheel).
    pub brush_scale: f64,
    pub set_home: bool,
    pub respawn: bool,
    pub toggle_headlamp: bool,
    /// Place a lamp at the brush target, or remove the one already there.
    pub toggle_lamp: bool,
}

/// Lamps glow warm and reach this far (meters).
pub const LAMP_RANGE_M: f64 = 45.0;
pub const LAMP_COLOR: [f32; 3] = [1.0, 0.72, 0.42];
/// Mesh ids at and above this belong to lamps (made on the main thread).
const LAMP_ID_BASE: u64 = 1 << 62;

/// A light for the shader, in camera coordinates.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub pos: V4,
    pub color: [f32; 3],
    /// Range in R.
    pub range: f64,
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
    /// Main-thread time of the last update (ms).
    pub frame_ms: f64,
    /// [main-thread physics ms, streamer loop ms, finest LOD level, 0]
    pub phase_ms: [f64; 4],
    /// Every voxel node closer than this (R) to the player is built (see `tube_hide_distance`).
    pub covered: f64,
}

/// Physics' view of the world: the streamer's snapshot plus edits it has not seen yet.
struct SnapField<'a> {
    snap: &'a Snapshot,
    overlay: &'a [EditOp],
    girth: f64,
    /// Main-limb surface gravity in R/s².
    g_main: f64,
}

impl FieldQuery for SnapField<'_> {
    fn at(&mut self, cell: Cell, p: &V4) -> f64 {
        let (c, m) = locate(cell, p);
        let q = if c == cell { *p } else { m.apply(p) };
        let mut f = self.snap.fields.get(&c).map(|f| f.eval(&q)).unwrap_or(FAR);
        for op in self.overlay {
            let center = if op.cell == c { op.center } else { hnorm(&chart_map(op.cell, c).apply(&op.center)) };
            let d = hdist(&q, &center);
            f = match op.mode {
                EditMode::Dig => f.max(op.radius - d),
                EditMode::Fill => f.min(d - op.radius),
            };
        }
        f
    }
    fn gravity(&mut self, cell: Cell, p: &V4) -> V4 {
        if self.snap.gravity.is_empty() {
            return [0.0; 4];
        }
        let to = chart_map(cell, self.snap.center);
        let g = axis_gravity(&self.snap.gravity, &to.apply(p), self.girth, self.g_main);
        to.linv().apply(&g)
    }
    fn max_step(&self) -> f64 {
        FIELD_MARGIN
    }
}

pub struct World {
    pub params: WorldParams,
    pub player: Player,
    /// Brush radius in meters.
    pub brush_m: f64,
    edits: EditLayer,
    snap: Arc<Snapshot>,
    tx: Sender<Cmd>,
    rx: Receiver<Out>,
    thread: Option<std::thread::JoinHandle<()>>,
    sent_params: WorldParams,
    edit_cooldown: f64,
    pub headlamp: bool,
    lamps: Vec<(Lamp, u64)>,
    next_lamp_id: u64,
    stream_draws: Vec<Draw>,
    stream_stats: StreamStats,
    /// Mesh events received from the streamer and not yet taken by the front end.
    pub events: Vec<MeshEvent>,
    pub draws: Vec<Draw>,
    pub stats: Stats,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Shutdown);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl World {
    pub fn new(params: WorldParams) -> World {
        let (tx, rx, thread) = Streamer::spawn(params.clone());
        let mut w = World {
            sent_params: params.clone(),
            params,
            player: Player::new(spawn_slot(), M4::IDENTITY),
            brush_m: 3.0,
            edits: EditLayer::default(),
            snap: Arc::new(Snapshot::default()),
            tx,
            rx,
            thread: Some(thread),
            edit_cooldown: 0.0,
            headlamp: false,
            lamps: vec![],
            next_lamp_id: LAMP_ID_BASE,
            stream_draws: vec![],
            stream_stats: StreamStats::default(),
            events: vec![],
            draws: vec![],
            stats: Stats::default(),
        };
        w.respawn();
        w.wait_for_ground(Duration::from_secs(30));
        w
    }

    /// Block until the streamer has sent a field around the player (startup, loads).
    pub fn wait_for_ground(&mut self, timeout: Duration) {
        let t0 = Instant::now();
        self.send_pos();
        while t0.elapsed() < timeout {
            match self.rx.recv_timeout(Duration::from_millis(50)) {
                Ok(out) => {
                    self.absorb(out);
                    if !self.snap.fields.is_empty() && !self.snap.gravity.is_empty() {
                        return;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    }

    fn absorb(&mut self, out: Out) {
        self.events.extend(out.events);
        if let Some(d) = out.draws {
            self.stream_draws = d;
        }
        if let Some(s) = out.snapshot {
            self.snap = s;
        }
        let s = out.stats;
        self.stats.trees = s.trees;
        self.stats.candidates = s.candidates;
        self.stats.tube_meshes = s.tube_meshes;
        self.stats.voxel_nodes = s.voxel_nodes;
        self.stats.voxel_targets = s.voxel_targets;
        self.stats.jobs_in_flight = s.jobs_in_flight;
        self.stats.triangles = s.triangles;
        self.stats.phase_ms[1] = s.loop_ms;
        self.stats.phase_ms[2] = s.lmax as f64;
        self.stream_stats = s;
    }

    fn send_pos(&self) {
        let speed = (self.player.vel[0].powi(2) + self.player.vel[1].powi(2) + self.player.vel[2].powi(2)).sqrt() * self.params.r_meters;
        let speed = if self.player.mode == crate::player::Mode::Fly { self.player.fly_speed.max(speed) } else { speed };
        let _ = self.tx.send(Cmd::Pos { cell: self.player.cell, p: self.player.pos(), speed_m_s: speed });
    }

    /// Put the player on the sunlit side of the spawn tree's main limb.
    pub fn respawn(&mut self) {
        let slot = spawn_slot();
        let t = generate(&self.params, slot);
        let ch = t.chains.iter().max_by(|a, b| a.rs[0].partial_cmp(&b.rs[0]).unwrap()).unwrap();
        // the thickest point of the main limb (near the root), away from its ends
        let n = ch.pts.len();
        let k = (n / 8..n - n / 8).max_by(|&a, &b| ch.rs[a].partial_cmp(&ch.rs[b]).unwrap()).unwrap_or(n / 2);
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
        self.send_pos();
    }

    /// Rebuild everything generated (after a rules or seed change). Edits stay.
    pub fn regenerate(&mut self) {
        let _ = self.tx.send(Cmd::SetParams(self.params.clone()));
        self.sent_params = self.params.clone();
        let _ = self.tx.send(Cmd::Regenerate);
        self.snap = Arc::new(Snapshot::default());
    }

    pub fn edits(&self) -> &EditLayer {
        &self.edits
    }
    pub fn save(&self) -> Vec<u8> {
        let lamps: Vec<Lamp> = self.lamps.iter().map(|l| l.0).collect();
        edits::save(&self.params, &self.edits, &lamps)
    }
    pub fn lamps(&self) -> impl Iterator<Item = &Lamp> {
        self.lamps.iter().map(|l| &l.0)
    }
    fn add_lamp(&mut self, lamp: Lamp) {
        let id = self.next_lamp_id;
        self.next_lamp_id += 1;
        let mut m = MeshData::default();
        m.ball(&lamp.pos, 0.3 / self.params.r_meters, LAMP_COLOR, crate::mesh::MAT_GLOW, false, 0.0, 12);
        self.events.push(MeshEvent::Add { id, kind: MeshKind::Tube, data: m });
        self.lamps.push((lamp, id));
    }
    fn clear_lamps(&mut self) {
        for (_, id) in self.lamps.drain(..) {
            self.events.push(MeshEvent::Remove { id });
        }
    }
    /// Place a lamp just off the surface under the cursor, or remove one near it.
    fn toggle_lamp(&mut self) {
        let r_m = self.params.r_meters;
        let hit = {
            let mut f = self.field();
            self.player.trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)
        };
        let Some((q, _)) = hit else { return };
        let cell = self.player.cell;
        let near = self.lamps.iter().position(|(l, _)| hdist(&chart_map(l.cell, cell).apply(&l.pos), &q) < 3.0 / r_m);
        if let Some(i) = near {
            let (_, id) = self.lamps.remove(i);
            self.events.push(MeshEvent::Remove { id });
        } else {
            let pos = exp_map(&q, &toward(&q, &self.player.pos()), 0.6 / r_m);
            self.add_lamp(Lamp { cell, pos });
        }
    }
    /// The nearest lamps (up to `max`) as lights in camera coordinates.
    pub fn lights_camera(&self, max: usize) -> Vec<Light> {
        let view = self.player.view();
        let p = self.player.pos();
        let range = LAMP_RANGE_M / self.params.r_meters;
        let mut ls: Vec<(f64, V4)> = self
            .lamps
            .iter()
            .map(|(l, _)| {
                let q = chart_map(l.cell, self.player.cell).apply(&l.pos);
                (hdist(&p, &q), q)
            })
            .filter(|(d, _)| *d < range + 0.1)
            .collect();
        ls.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        ls.into_iter().take(max).map(|(_, q)| Light { pos: view.apply(&q), color: LAMP_COLOR, range }).collect()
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
        self.clear_lamps();
        for lamp in l.lamps {
            self.add_lamp(lamp);
        }
        let _ = self.tx.send(Cmd::SetParams(self.params.clone()));
        self.sent_params = self.params.clone();
        let _ = self.tx.send(Cmd::SetEdits(self.edits.ops.clone()));
        self.snap = Arc::new(Snapshot::default());
        self.respawn();
        self.wait_for_ground(Duration::from_secs(30));
        Ok(l.gen_version == GEN_VERSION)
    }
    pub fn clear_edits(&mut self) {
        self.edits.clear();
        let _ = self.tx.send(Cmd::SetEdits(vec![]));
        self.snap = Arc::new(Snapshot::default());
    }

    fn field(&self) -> SnapField<'_> {
        let seen = self.snap.ops_seen.min(self.edits.ops.len());
        SnapField {
            snap: &self.snap,
            overlay: &self.edits.ops[seen..],
            girth: self.params.rules.girth,
            g_main: self.params.surface_g / self.params.r_meters,
        }
    }

    pub fn update(&mut self, dt: f64, input: &FrameInput) {
        let t0 = Instant::now();
        while let Ok(out) = self.rx.try_recv() {
            self.absorb(out);
        }
        if self.params != self.sent_params {
            let _ = self.tx.send(Cmd::SetParams(self.params.clone()));
            self.sent_params = self.params.clone();
        }
        let r_m = self.params.r_meters;
        if input.respawn {
            self.respawn();
        }
        // physics on the snapshot of the field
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
            let snap = self.snap.clone();
            let seen = snap.ops_seen.min(self.edits.ops.len());
            let mut f = SnapField { snap: &snap, overlay: &self.edits.ops[seen..], girth: self.params.rules.girth, g_main: self.params.surface_g / r_m };
            self.player.step(dt / sub as f64, &pin, &mut f, r_m);
            self.player.rechart();
        }
        if input.set_home {
            self.player.set_home();
        }
        if input.toggle_headlamp {
            self.headlamp = !self.headlamp;
        }
        if input.toggle_lamp {
            self.toggle_lamp();
        }
        // edits, in either mode; they apply to physics at once and stream to the terrain
        self.edit_cooldown -= dt;
        if (input.dig || input.fill) && self.edit_cooldown <= 0.0 {
            self.edit_cooldown = 0.12;
            let brush = self.brush_m * input.brush_scale.max(0.1);
            let hit = {
                let mut f = self.field();
                self.player.trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)
            };
            if let Some((q, _)) = hit {
                let op = EditOp { cell: self.player.cell, center: q, radius: brush / r_m, mode: if input.dig { EditMode::Dig } else { EditMode::Fill } };
                self.edits.push(op);
                let _ = self.tx.send(Cmd::Edit(op));
            }
        }
        self.send_pos();
        self.draws.clear();
        self.draws.extend_from_slice(&self.stream_draws);
        for (l, id) in &self.lamps {
            self.draws.push(Draw { id: *id, cell: l.cell });
        }
        self.stats.edits = self.edits.len();
        self.stats.covered = self.stream_stats.covered_at(self.player.cell, &self.player.pos());
        self.stats.phase_ms[0] = t0.elapsed().as_secs_f64() * 1000.0;
        self.stats.frame_ms = self.stats.phase_ms[0];
    }

    /// Tell the streamer which meshes the front end has uploaded. A voxel mesh is
    /// only drawn (and the mesh it replaces only removed) once it is uploaded, so
    /// terrain never blinks out while uploads lag behind meshing.
    pub fn mark_uploaded(&self, ids: Vec<u64>) {
        let ids: Vec<u64> = ids.into_iter().filter(|&id| id < LAMP_ID_BASE).collect();
        if !ids.is_empty() {
            let _ = self.tx.send(Cmd::Uploaded(ids));
        }
    }

    /// Player chart → camera, column-major.
    pub fn view_f32(&self) -> [f32; 16] {
        self.player.view().to_f32()
    }
    /// Chart of `cell` → the player's chart, column-major.
    pub fn chart_to_player(&self, cell: Cell) -> [f32; 16] {
        chart_map(cell, self.player.cell).to_f32()
    }
    /// Tube bark closer than this (R) is hidden: the voxel terrain there is complete,
    /// so tubes would only show through dug tunnels. Beyond it, and while terrain is
    /// loading, tubes stay visible as a fallback so nothing is ever missing.
    pub fn tube_hide_distance(&self) -> f64 {
        (self.stream_stats.covered_at(self.player.cell, &self.player.pos()) - 0.005).max(0.0)
    }
    /// Brush target in camera coordinates, if the cursor is on a surface in reach.
    pub fn brush_target(&mut self) -> Option<V4> {
        let r_m = self.params.r_meters;
        let mut f = self.field();
        let (q, _) = self.player.trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)?;
        Some(self.player.view().apply(&q))
    }
    /// Surface distance (R) and outward normal in body coordinates, for debugging.
    pub fn surface_normal_local(&mut self) -> (f64, [f64; 3]) {
        let h = 0.3 / self.params.r_meters;
        let mut f = self.field();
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

    /// Stand in for the front end: take the mesh events and report every new mesh uploaded.
    pub(crate) fn upload_all(w: &mut World) {
        let ids = w.events.drain(..).filter_map(|e| if let MeshEvent::Add { id, .. } = e { Some(id) } else { None }).collect();
        w.mark_uploaded(ids);
    }

    fn run(w: &mut World, frames: usize, input: FrameInput) {
        for _ in 0..frames {
            w.update(1.0 / 30.0, &input);
            upload_all(w);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    fn run_until(w: &mut World, input: FrameInput, secs: u64, done: impl Fn(&World) -> bool) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs() < secs && !done(w) {
            run(w, 1, input);
        }
    }
    fn params() -> WorldParams {
        let mut p = WorldParams::default();
        p.view = 2.5;
        p.voxel_range = 0.5;
        p.voxel_m = 8.0; // coarse, to keep tests quick
        p
    }

    #[test]
    fn world_streams_lands_meshes_digs_and_saves() {
        let mut w = World::new(params());
        let f = FrameInput { brush_scale: 1.0, ..Default::default() };
        run_until(&mut w, f, 60, |w| w.player.grounded && w.stats.voxel_nodes > 0 && w.stats.jobs_in_flight == 0);
        assert!(w.stats.trees > 0 && w.stats.tube_meshes > 0, "{:?}", w.stats);
        assert!(w.stats.voxel_nodes > 0, "{:?}", w.stats);
        assert!(w.player.grounded, "player not grounded: {:?}", w.player.surface.map(|s| s * 1000.0));
        assert!((w.player.gravity_ms2 - 9.8).abs() < 3.0, "gravity on a main limb: {}", w.player.gravity_ms2);
        // dig straight down, in fly mode too
        w.player.pitch = -1.5;
        let mut d = f;
        d.dig = true;
        let before = w.stats.edits;
        run(&mut w, 5, d);
        assert!(w.stats.edits > before, "digging while walking");
        let mut fly = f;
        fly.player.toggle_fly = true;
        run(&mut w, 1, fly);
        assert_eq!(w.player.mode, crate::player::Mode::Fly);
        let mid = w.stats.edits;
        run(&mut w, 5, d);
        assert!(w.stats.edits > mid, "digging while flying");
        let bytes = w.save();
        let n = w.edits().len();
        let mut w2 = World::new(params());
        assert!(w2.load(&bytes).unwrap());
        assert_eq!(w2.edits().len(), n);
    }

    #[test]
    fn standing_player_up_follows_gravity_while_looking_down() {
        let mut w = World::new(params());
        let f = FrameInput { brush_scale: 1.0, ..Default::default() };
        run_until(&mut w, f, 60, |w| w.player.grounded);
        assert!(w.player.grounded);
        let mut look = f;
        look.player.pitch = -0.02;
        run(&mut w, 60, look);
        let (cell, p) = (w.player.cell, w.player.pos());
        let g = w.field().gravity(cell, &p);
        let gl = w.player.to_local(&g);
        let gn = (gl[0] * gl[0] + gl[1] * gl[1] + gl[2] * gl[2]).sqrt();
        assert!(-gl[1] / gn > 0.99, "body up is not against gravity: {gl:?}");
        let (_, n) = w.surface_normal_local();
        assert!(n[1] > 0.5, "standing on a wall: {n:?}");
        let r_m = w.params.r_meters;
        let mut fr = w.field();
        let hit = w.player.trace(&mut fr, 50.0 / r_m, 0.05 / r_m, 0.1 / r_m);
        assert!(hit.map(|h| h.1 * r_m < 5.0).unwrap_or(false), "looking down should hit the ground within a few meters: {:?}", hit.map(|h| h.1 * r_m));
    }
}

#[cfg(test)]
mod probe {
    use super::*;
    /// Fly fast through the world and report the main thread's frame time.
    #[test]
    #[ignore]
    fn probe_fast_flight_main_thread() {
        let mut w = World::new(WorldParams::default());
        let mut f = FrameInput { brush_scale: 1.0, ..Default::default() };
        f.player.toggle_fly = true;
        w.update(1.0 / 60.0, &f);
        f.player.toggle_fly = false;
        f.player.forward = 1.0;
        let t = Instant::now();
        let mut worst = 0.0f64;
        let mut total = 0.0;
        let mut n = 0;
        while t.elapsed().as_secs() < 20 {
            let a = Instant::now();
            w.update(1.0 / 60.0, &f);
            super::tests::upload_all(&mut w);
            let ms = a.elapsed().as_secs_f64() * 1000.0;
            worst = worst.max(ms);
            total += ms;
            n += 1;
            if n % 300 == 0 {
                eprintln!("{:>5.1}s home {:.0} m {:?}", t.elapsed().as_secs_f64(), w.player.home_distance() * 1000.0, w.stats);
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        eprintln!("main thread: mean {:.2} ms, worst {:.2} ms over {n} frames", total / n as f64, worst);
    }
}
