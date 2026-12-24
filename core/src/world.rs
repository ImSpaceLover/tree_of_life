//! The running world, as the game's main thread sees it: the player, physics, edits
//! and saves. Everything slower (solids, terrain meshes, level of detail) happens on
//! the streamer thread (`stream.rs`); this side only exchanges messages with it, so a
//! frame never waits on terrain work.

mod placing;

use crate::camera::{CamMode, Camera, CAM_PAD_M};
use crate::edits::{self, EditLayer, EditMode, EditOp, Lamp};
use crate::field::FAR;
use crate::frame::{Frame, Position};
use crate::gravity::{apply_mod, axis_gravity, GravityModifier};
use crate::lorentz::*;
use crate::mesh::MeshData;
use crate::params::*;
use crate::player::{FieldQuery, Input, Player};
use crate::solid::spawn_slot;
use crate::stream::{Cmd, Out, Snapshot, StreamStats, Streamer, FIELD_MARGIN};
pub use crate::stream::{Draw, MeshEvent, MeshKind};
use crate::testworld::{TestWorld, CYL_R};
use crate::tiling::*;
use crate::tree::generate;
use h3_engine::commands::{Command, CommandQueue};
use h3_engine::entities::{Entity, Store};
use h3_engine::events::{Event, EventBus, RejectReason};
use h3_engine::interest::Interest;
use h3_engine::query::TerrainQuery;
use h3_engine::replay::Replay;
use h3_engine::spatial::SpatialHash;
use h3_engine::tick::{Clock, MAX_TICKS, TICK_S};
use std::cell::RefCell;
use std::collections::HashMap;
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
    /// Scripts only (the key is read by the front end): toggle the collision view.
    pub toggle_collision_view: bool,
}

/// Lamps glow warm and reach this far (meters).
pub const LAMP_RANGE_M: f64 = 45.0;
pub const LAMP_COLOR: [f32; 3] = [1.0, 0.72, 0.42];
/// Mesh ids at and above this belong to lamps (made on the main thread).
const LAMP_ID_BASE: u64 = 1 << 62;

/// Mesh ids at and above this belong to the collision debug view.
const DEBUG_ID_BASE: u64 = 1 << 61;
/// Collision view: half the width of the cube meshed around you, its sample spacing,
/// and how far you move before it is meshed again (m).
const DEBUG_HALF_M: f64 = 14.0;
const DEBUG_STEP_M: f64 = 0.4;
const DEBUG_MOVE_M: f64 = 3.0;

/// Digging and filling work like Astroneer's terrain tool: while the button is
/// held it takes (or adds) a shallow round scoop at the reticle this often (s)...
const SCULPT_TICK_S: f64 = 0.08;
/// ...each one cutting this deep (m) at the center of the brush, so the surface
/// gives way gradually and smoothly where you aim (~4 m/s).
const SCULPT_BITE_M: f64 = 0.35;
/// The scoop is the cap of a ball this many times the brush radius.
const SCULPT_BALL: f64 = 1.0;
/// Below this distance (m) the third-person camera is too close to you and your
/// own body is hidden (the camera rules live in [`crate::camera`]).
const AVATAR_HIDE_M: f64 = 1.2;

/// How long (s) the comfort vignette takes to fade.
const COMFORT_FADE_S: f64 = 0.7;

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
    pub solids: usize,
    pub candidates: usize,
    pub tube_meshes: usize,
    pub voxel_nodes: usize,
    pub voxel_targets: usize,
    /// Of the chunks on screen, those that hold no triangle.
    pub nodes_empty: usize,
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

/// Field samples at the corners of the finest terrain grid, shared by all physics
/// queries until the field changes (new snapshot or edit).
#[derive(Default)]
pub struct GridCache {
    key: (usize, usize, u64),
    values: HashMap<(Cell, u32, u32, u32), f64>,
}

/// Physics' view of the world: the streamer's snapshot plus edits it has not seen yet.
///
/// Like games that collide against the mesh they draw, physics feels the terrain as
/// it is drawn: the field is sampled at the corners of the finest chunk grid and
/// blended between them (trilinear), which is what marching cubes builds the visible
/// surface from. The exact field would have sharp dug edges the mesh rounds off, and
/// you would stand in visible wood (or float over a visible hole).
pub(crate) struct SnapField<'a> {
    snap: &'a Snapshot,
    overlay: &'a [EditOp],
    /// Global scale on terrain gravity (spells, console).
    grav: GravityModifier,
    /// Main limb's girth (R) and surface gravity (R/s²), read live: surface
    /// gravity grows with chain width (`gravity::surface_scale`).
    girth: f64,
    g_main: f64,
    /// Grid spacing in chart coordinates (u, v and τ = log2 z), and the sample cache.
    grid: Option<(f64, &'a RefCell<GridCache>)>,
    /// Largest step (R) sphere traces may trust inside edited cells (see
    /// `bake::BAKE_SAFE_STEP_M`).
    safe: f64,
}

impl SnapField<'_> {
    /// The field at `q` in the chart of `c`, with the edits physics has not seen yet.
    fn exact(&self, c: Cell, q: &V4) -> f64 {
        let f = self.snap.fields.get(&c).map(|f| f.eval(q)).unwrap_or(FAR);
        self.with_overlay(c, q, f)
    }
    fn with_overlay(&self, c: Cell, q: &V4, mut f: f64) -> f64 {
        for op in self.overlay {
            f = edits::apply_edit(f, op.sdf_in(c, q), op.mode);
        }
        f
    }
    /// The field at grid point (i, j, k) of cell `c` (`n` intervals per axis): its
    /// baked value, or else the generated field from the point's owner cell.
    fn corner(&self, cache: &mut GridCache, c: Cell, n: u32, i: u32, j: u32, k: u32) -> f64 {
        let key = (c, i, j, k);
        if let Some(x) = cache.values.get(&key) {
            return *x;
        }
        let nf = n as f64;
        let (u, v, t) = (i as f64 / nf, j as f64 / nf, k as f64 / nf);
        let own = self.snap.fields.get(&c);
        let baked = own
            .and_then(|f| f.edits.as_ref())
            .map(|e| (e.n, e.get(i, j, k)));
        let x = match baked {
            Some((en, Some(x))) if en == n => x,
            // edits on another grid (settings just changed): blend them
            Some((en, _)) if en != n => own
                .map(|f| f.eval(&to_h(u, v, 2f64.powf(t))))
                .unwrap_or(FAR),
            _ => {
                let (o, u, v, t) = crate::voxel::canonical(c, u, v, t);
                self.snap
                    .fields
                    .get(&o)
                    .map(|f| f.eval_base(&to_h(u, v, 2f64.powf(t))))
                    .unwrap_or(FAR)
            }
        };
        let x = self.with_overlay(c, &to_h(u, v, 2f64.powf(t)), x);
        cache.values.insert(key, x);
        x
    }
    /// Baked values ignore edits farther than their band, so positive values in
    /// and near edited cells can overstate the distance to a filled solid: cap
    /// them by the safe step, or by the distance to the nearest edited cell.
    fn capped(&self, c: Cell, q: &V4, f: f64) -> f64 {
        if f <= self.safe || self.snap.edited.is_empty() {
            return f;
        }
        let ph = to_half(q);
        let near = self
            .snap
            .edited
            .iter()
            .map(|e| cell_dist(ph, c, *e))
            .fold(f64::INFINITY, f64::min);
        f.min(near.max(self.safe))
    }
}

/// The physics field with everything owned, for the debug mesher's thread and
/// for [`TerrainQuery`] probes.
pub struct OwnedField {
    snap: Arc<Snapshot>,
    overlay: Vec<EditOp>,
    /// Global scale on terrain gravity (spells, console).
    grav: GravityModifier,
    /// Main limb's girth (R) and surface gravity (R/s²), read live: surface
    /// gravity grows with chain width (`gravity::surface_scale`).
    girth: f64,
    g_main: f64,
    h: f64,
    safe: f64,
    cache: RefCell<GridCache>,
}

impl OwnedField {
    /// The snapshot field with the settings and grid it was made with.
    fn snap_field(&self) -> SnapField<'_> {
        SnapField {
            snap: &self.snap,
            overlay: &self.overlay,
            grav: self.grav,
            girth: self.girth,
            g_main: self.g_main,
            grid: Some((self.h, &self.cache)),
            safe: self.safe,
        }
    }
}

impl FieldQuery for OwnedField {
    fn at(&mut self, cell: Cell, p: &V4) -> f64 {
        let mut f = self.snap_field();
        f.at(cell, p)
    }
}

impl TerrainQuery for OwnedField {
    fn sample(&self, at: &Position) -> Option<f64> {
        // The cell that really contains the point (a Position can be stale).
        let (c, m) = locate(at.cell, &at.p);
        let q = if c == at.cell { at.p } else { m.apply(&at.p) };
        // Unknown is never empty: a cell the streamer has not sent is the
        // "no terrain" case `SnapField` answers with FAR — here `None`, so
        // probes answer NotLoaded instead of guessing.
        if !self.snap.fields.contains_key(&c) {
            return None;
        }
        let f = self.snap_field().at(c, &q);
        // far from everything known, while some solids are still on their way
        if !self.snap.complete && f >= FIELD_MARGIN {
            return None;
        }
        Some(f)
    }
    fn gravity(&self, at: &Position) -> V4 {
        if self.snap.gravity.is_empty() {
            return [0.0; 4];
        }
        let to = chart_map(at.cell, self.snap.center);
        let g = axis_gravity(
            &self.snap.gravity,
            &to.apply(&at.p),
            self.girth,
            self.g_main,
        );
        apply_mod(&to.linv().apply(&g), self.grav)
    }
    fn max_step(&self) -> f64 {
        FIELD_MARGIN
    }
}

/// The collision debug view's state: its mesh on screen and the one being made.
#[derive(Default)]
struct DebugView {
    making: Option<Receiver<(Cell, MeshData)>>,
    shown: Option<(u64, Cell)>,
    from: Option<(Cell, V4)>,
    key: (usize, usize),
    next_id: u64,
}

fn refresh_grid(grid: &RefCell<GridCache>, key: (usize, usize, u64)) {
    let mut c = grid.borrow_mut();
    if c.key != key {
        c.key = key;
        c.values.clear();
    }
}

impl FieldQuery for SnapField<'_> {
    fn at(&mut self, cell: Cell, p: &V4) -> f64 {
        let (c, m) = locate(cell, p);
        let q = if c == cell { *p } else { m.apply(p) };
        let Some((h, cache)) = self.grid else {
            return self.capped(c, &q, self.exact(c, &q));
        };
        let n = (1.0 / h).round() as u32;
        let ph = to_half(&q);
        let nf = n as f64;
        let g = [ph[0] * nf, ph[1] * nf, ph[2].log2() * nf];
        let i = g.map(|x| (x.floor().max(0.0) as u32).min(n - 1));
        let w = [0, 1, 2].map(|a| (g[a] - i[a] as f64).clamp(0.0, 1.0));
        let mut cache = cache.borrow_mut();
        if cache.values.len() > 400_000 {
            cache.values.clear();
        }
        let mut f = 0.0;
        for c8 in 0..8u32 {
            let (a, b, d) = (c8 & 1, (c8 >> 1) & 1, (c8 >> 2) & 1);
            let wt = (if a > 0 { w[0] } else { 1.0 - w[0] })
                * (if b > 0 { w[1] } else { 1.0 - w[1] })
                * (if d > 0 { w[2] } else { 1.0 - w[2] });
            if wt > 0.0 {
                f += wt * self.corner(&mut cache, c, n, i[0] + a, i[1] + b, i[2] + d);
            }
        }
        drop(cache);
        self.capped(c, &q, f)
    }
    fn gravity(&mut self, cell: Cell, p: &V4) -> V4 {
        if self.snap.gravity.is_empty() {
            return [0.0; 4];
        }
        let to = chart_map(cell, self.snap.center);
        let g = axis_gravity(&self.snap.gravity, &to.apply(p), self.girth, self.g_main);
        apply_mod(&to.linv().apply(&g), self.grav)
    }
    fn max_step(&self) -> f64 {
        FIELD_MARGIN
    }
}

/// The entity kind of the body (the player). Front ends filter `nearby` answers by kind.
const KIND_BODY: u32 = 0;
/// The entity kind of the camera: invulnerable, and it keeps rendering while the
/// body is dead.
const KIND_CAMERA: u32 = 1;
/// Whether the body is alive. While dead, the camera spectates the death point
/// and the body comes back after [`RESPAWN_DELAY_S`] (or on the respawn key).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Life {
    Alive,
    /// Died at `tick`; `at` is where the body was. Respawns when the timer runs
    /// out or the player presses the respawn key.
    Dead {
        tick: u64,
        at: Position,
    },
}
/// How long (s) the body stays dead before it respawns on its own.
pub const RESPAWN_DELAY_S: f64 = 3.0;
/// The radius (R) of the area each entity keeps loaded: the streamer's
/// snapshot covers about this much around the player, so interest tickets
/// here match what can actually be streamed.
const AREA_RADIUS: f64 = 0.3;
/// Entities within this distance (R) of the player, in loaded cells, are
/// simulated.
pub const ACTIVE_RADIUS: f64 = 2.0;
/// Hysteresis: an active entity goes dormant only past this distance, so
/// bodies oscillating around the boundary do not flap.
pub const DORMANT_RADIUS: f64 = 2.2;

/// The parameters a `SetParam` command may change, with the values that make a
/// world: outside them it hangs, falls apart or fills with NaN.
pub const PARAM_RANGES: [(&str, f64, f64); 8] = [
    ("r_meters", 20.0, 10_000.0),
    ("surface_g", 0.0, 100.0),
    ("grav_scale", -10.0, 10.0),
    ("girth", 0.02, 0.6),
    ("view", 0.5, 5.5),
    ("voxel_range", 0.1, 2.0),
    ("voxel_m", 0.25, 32.0),
    ("time_scale", 0.0, MAX_TIME_SCALE),
];
/// The test cylinder's radius may be this small and this big (metres).
pub const MIN_CYLINDER_M: f64 = 1.0;
pub const MAX_CYLINDER_M: f64 = 400.0;
/// The fastest the world runs.
pub const MAX_TIME_SCALE: f64 = 8.0;

/// The kernel's state: a fixed-tick clock, the entity store and its spatial
/// index, interest tickets, and the command queue and event bus between the
/// front end and the tick. The world flushes the queue at tick boundaries;
/// with an empty queue nothing here changes any behaviour.
#[derive(Default)]
struct Engine {
    clock: Clock,
    store: Store,
    spatial: SpatialHash,
    interest: Interest,
    queue: CommandQueue,
    bus: EventBus,
    /// The body, entity 1. It is a valid entity like any other; the world keeps
    /// its position in sync with the player every frame.
    body: Entity,
    /// The camera, entity 0. Invulnerable; it follows the body by the camera
    /// rules and keeps rendering while the body is dead.
    camera: Entity,
}

pub struct World {
    pub params: WorldParams,
    pub player: Player,
    /// Brush radius in meters.
    pub brush_m: f64,
    /// Global scale on terrain gravity; spells and the console set it.
    pub grav_mod: GravityModifier,
    /// Scales `dt` at the top of `update` (the console's `time` command);
    /// 1.0 is normal speed, small values slow or freeze the world.
    pub time_scale: f64,
    engine: Engine,
    edits: EditLayer,
    snap: Arc<Snapshot>,
    tx: Sender<Cmd>,
    rx: Receiver<Out>,
    /// How many times the streamer was told to start over (`Out::epoch`).
    epoch: u64,
    thread: Option<std::thread::JoinHandle<()>>,
    sent_params: WorldParams,
    edit_cooldown: f64,
    pub headlamp: bool,
    lamps: Vec<(Lamp, u64)>,
    next_lamp_id: u64,
    stream_draws: Vec<Draw>,
    stream_stats: StreamStats,
    grid: RefCell<GridCache>,
    /// Draw the surface physics collides with as a wireframe (debug).
    pub debug_collision: bool,
    debug: DebugView,
    /// Mesh events received from the streamer and not yet taken by the front end.
    pub events: Vec<MeshEvent>,
    pub draws: Vec<Draw>,
    pub stats: Stats,
    /// Third-person camera (instead of first person).
    pub third_person: bool,
    /// The camera: its own entity's view, following the body by the camera
    /// rules. While alive it is the player's view; while dead it spectates.
    camera: Camera,
    /// Whether the body is alive.
    pub life: Life,
    /// For the comfort vignette: the last position and smoothed velocity (tangent).
    motion: Option<(Cell, V4, V4)>,
    /// How much the view is moving in ways your body doesn't feel (0..1).
    comfort: f64,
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
    /// The engine's fixed-tick count: the scenario runner fingerprints against it.
    pub fn engine_tick(&self) -> u64 {
        self.engine.clock.tick()
    }
    /// Deterministic fingerprint of the entity store at the current tick: two
    /// runs of the same scenario agree iff the worlds agreed all along.
    pub fn fingerprint(&self) -> u64 {
        Replay::fingerprint(self.engine.clock.tick(), &self.engine.store)
    }
    /// The body's entity handle; commands that target "the player" use it.
    pub fn player_entity(&self) -> Entity {
        self.engine.body
    }
    /// The camera's entity handle.
    pub fn camera_entity(&self) -> Entity {
        self.engine.camera
    }
    /// Whether the body is dead: the camera spectates its death point and the
    /// HUD shows the death overlay (F3).
    pub fn is_dead(&self) -> bool {
        matches!(self.life, Life::Dead { .. })
    }
    /// The body's current health; `None` while it is dead. The console's
    /// `kill` damages exactly this much, and a lethal `damage` announces the
    /// respawn delay with it.
    pub fn body_health(&self) -> Option<f64> {
        self.engine.store.health(self.engine.body)
    }
    /// Seconds of engine time until the body respawns on its own; 0.0 while
    /// alive. The HUD counts down with it.
    pub fn respawn_in(&self) -> f64 {
        match self.life {
            Life::Dead { tick, .. } => {
                let due = tick + (RESPAWN_DELAY_S / TICK_S).ceil() as u64;
                due.saturating_sub(self.engine.clock.tick()) as f64 * TICK_S
            }
            Life::Alive => 0.0,
        }
    }

    pub fn new(params: WorldParams) -> World {
        let (tx, rx, thread) = Streamer::spawn(params.clone());
        let mut w = World {
            sent_params: params.clone(),
            params,
            player: Player::new(spawn_slot(), M4::IDENTITY),
            brush_m: 3.0,
            grav_mod: GravityModifier::default(),
            time_scale: 1.0,
            engine: Engine::default(),
            edits: EditLayer::default(),
            snap: Arc::new(Snapshot::default()),
            tx,
            rx,
            epoch: 0,
            thread: Some(thread),
            edit_cooldown: 0.0,
            headlamp: false,
            lamps: vec![],
            next_lamp_id: LAMP_ID_BASE,
            stream_draws: vec![],
            stream_stats: StreamStats::default(),
            grid: RefCell::new(GridCache::default()),
            debug_collision: false,
            debug: DebugView::default(),
            events: vec![],
            draws: vec![],
            stats: Stats::default(),
            third_person: false,
            camera: Camera {
                frame: Frame {
                    cell: spawn_slot(),
                    m: M4::IDENTITY,
                },
                lag: M4::IDENTITY,
                boom: 0.0,
                drift_s: 0.0,
                mode: CamMode::Follow,
            },
            life: Life::Alive,
            motion: None,
            comfort: 0.0,
        };
        // The camera is the first entity. The body entity belongs to `respawn`,
        // which spawns a fresh handle every time it places the player (F3: a
        // stale handle stays dead and can never touch the new body).
        let at = Position::new(w.player.cell, w.player.pos());
        w.engine.camera = w.engine.store.spawn_with(KIND_CAMERA, at, None);
        w.engine.spatial.insert(w.engine.camera, at);
        w.engine.store.set_active(w.engine.camera, true);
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
                    let snap = &self.snap;
                    if snap.complete
                        && snap.fields.contains_key(&self.body_pos().cell)
                        && !snap.gravity.is_empty()
                    {
                        return;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    }

    /// The scenario runner's per-tick barrier: the streamer processes everything
    /// sent so far, runs one full step, and only then does this return. After
    /// it, `self.snap` was built from the player's position as of the last
    /// `update`, so two runs of the same script agree on the fingerprint.
    pub fn sync_streamer(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        if self.tx.send(Cmd::Sync(tx)).is_err() {
            return;
        }
        // the streamer acks after sending its `Out`; a cap turns a dead or
        // stuck streamer into a slow failure instead of a hang
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(()) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if Instant::now() >= deadline {
                        break;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        while let Ok(out) = self.rx.try_recv() {
            self.absorb(out);
        }
    }

    fn absorb(&mut self, out: Out) {
        self.events.extend(out.events);
        let current = out.epoch == self.epoch;
        if current && !out.auto_edits.is_empty() {
            // pieces a dig cut loose fall away: they join the edit list (and saves)
            for op in &out.auto_edits {
                self.edits.push(*op);
            }
            let _ = self.tx.send(Cmd::AutoEdits(out.auto_edits));
        }
        if let Some(d) = out.draws {
            self.stream_draws = d;
        }
        if let Some(s) = out.snapshot.filter(|_| current) {
            self.snap = s;
        }
        let s = out.stats;
        self.stats.solids = s.solids;
        self.stats.candidates = s.candidates;
        self.stats.tube_meshes = s.tube_meshes;
        self.stats.voxel_nodes = s.voxel_nodes;
        self.stats.voxel_targets = s.voxel_targets;
        self.stats.nodes_empty = s.nodes_empty;
        self.stats.jobs_in_flight = s.jobs_in_flight;
        self.stats.triangles = s.triangles;
        self.stats.phase_ms[1] = s.loop_ms;
        self.stats.phase_ms[2] = s.lmax as f64;
        self.stream_stats = s;
    }

    fn send_pos(&self) {
        // While dead or spectating the camera is the anchor (F3/F4): the
        // streamer keeps what the camera sees loaded — the death point while
        // it drifts, the flight path while the spectator flies.
        let mut others = vec![];
        let (cell, p, speed) = if self.camera_leads() {
            if !self.is_dead() {
                // the body still stands (or falls) somewhere: keep its ground
                others.push(self.body_pos());
            }
            (self.camera.frame.cell, self.camera.frame.m.col(3), 0.0)
        } else {
            (
                self.player.cell,
                self.player.pos(),
                self.player.speed_m_s(self.params.r_meters),
            )
        };
        self.engine.store.each_active(|e, at| {
            if e != self.engine.body && e != self.engine.camera {
                others.push(at);
            }
        });
        let _ = self.tx.send(Cmd::Pos {
            cell,
            p,
            speed_m_s: speed,
            others,
        });
    }

    /// Whether the player chose the free camera (F4).
    pub fn is_spectating(&self) -> bool {
        matches!(self.camera.mode, CamMode::Spectator { .. })
    }
    /// Whether the camera is on its own: the body is dead or a spectator flies.
    fn camera_leads(&self) -> bool {
        self.is_dead() || self.is_spectating()
    }
    fn body_pos(&self) -> Position {
        Position::new(self.player.cell, self.player.pos())
    }
    /// The settings the generated world was built from, with the live ones on top.
    fn built(&self) -> WorldParams {
        self.params.with_generation_of(&self.sent_params)
    }
    /// Main limb's girth (R) and surface gravity (R/s²), for gravity queries.
    fn pull(&self) -> (f64, f64) {
        (
            self.sent_params.rules.girth,
            self.params.surface_g / self.params.r_meters,
        )
    }

    /// Put the player on the sunlit side of the spawn solid's main chain — and
    /// bring the body back (F3): the old body entity, dead from a fall or
    /// replaced by this call, is freed and a fresh handle takes its place, the
    /// camera snaps to the body, and the streamer follows. Called by the
    /// respawn key, the console's `respawn`, the death timer, `World::new` and
    /// `World::load`.
    pub fn respawn(&mut self) {
        let slot = spawn_slot();
        let t = generate(&self.built(), slot);
        let ch = t
            .chains
            .iter()
            .max_by(|a, b| a.rs[0].partial_cmp(&b.rs[0]).unwrap())
            .unwrap();
        // the thickest point of the main chain (near the root), away from its ends
        let n = ch.pts.len();
        let k = (n / 8..n - n / 8)
            .max_by(|&a, &b| ch.rs[a].partial_cmp(&ch.rs[b]).unwrap())
            .unwrap_or(n / 2);
        let p0 = ch.pts[k];
        let r = ch.rs[k];
        let tdir = snorm(&tangent_at(
            &p0,
            &lin(
                &toward(&p0, &ch.pts[(k + 1).min(ch.pts.len() - 1)]),
                1.0,
                &toward(&p0, &ch.pts[k.saturating_sub(1)]),
                -1.0,
            ),
        ));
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
        // Spectator survives respawn (F4): only the player leaves it, so the
        // camera keeps flying from where it is; anyone else gets the snap.
        if !matches!(self.camera.mode, CamMode::Spectator { .. }) {
            self.camera
                .snap(&self.player, self.params.r_meters, self.third_person);
        }
        self.motion = None;
        // A fresh body entity: free the old handle — dead from a fall, or
        // replaced by this respawn — so a stale handle can never touch the new
        // body, then spawn the new one at the player's feet.
        let old = self.engine.body;
        if self.engine.store.despawn(old) {
            self.engine.spatial.remove(old);
            self.engine.bus.push(Event::Died { e: old });
        }
        let at = Position::new(self.player.cell, self.player.pos());
        let e = self.engine.store.spawn(KIND_BODY, at);
        self.engine.spatial.insert(e, at);
        // the body is the player: active from the moment it exists — the
        // activation pass would keep it so anyway, and a damage command
        // queued in the same tick must not find it dormant and reject
        self.engine.store.set_active(e, true);
        self.engine.body = e;
        self.engine.bus.push(Event::Spawned { e });
        self.life = Life::Alive;
        self.send_pos();
    }

    /// Put the player at `at` (the console's `teleport`): the body's position,
    /// velocities, grapple, home, camera and its entity all follow, the way
    /// `respawn` moves them. The body's axes are carried into `at`'s chart.
    pub fn teleport_to(&mut self, at: Position) {
        let mut f = Frame {
            cell: self.player.cell,
            m: self.player.frame,
        };
        f.move_to(&at);
        self.player.cell = f.cell;
        self.player.frame = f.m;
        self.player.vel = [0.0; 3];
        self.player.fly_vel = [0.0; 3];
        self.player.grapple = None;
        self.player.set_home();
        // Spectator survives teleport (F4): only the player leaves it.
        if !matches!(self.camera.mode, CamMode::Spectator { .. }) {
            self.camera
                .snap(&self.player, self.params.r_meters, self.third_person);
        }
        self.motion = None;
        let pos = Position::new(self.player.cell, self.player.pos());
        self.engine.store.set_pos(self.engine.body, pos);
        self.engine.spatial.move_to(self.engine.body, pos);
        self.send_pos();
    }

    /// While dead: move the spectating camera to `at` (the console's
    /// `teleport`). The body stays dead where it fell, and the death point the
    /// camera aims at does not move.
    pub fn teleport_camera_to(&mut self, at: Position) {
        self.camera.frame.move_to(&at);
        self.send_pos();
    }

    /// The spectator camera (F4): toggle free flight — key `V`, console
    /// `spectator` — at any time scale, alive or dead. Entering stores the
    /// current mode in `return_mode` and the camera stays put. Leaving snaps
    /// the camera to the body and restores a mode that matches `life`: if the
    /// body died or respawned meanwhile the stored mode is stale, so use
    /// `Spectate`/`Follow` to match. Returns whether spectator is now on.
    pub fn toggle_spectator(&mut self) -> bool {
        if !matches!(self.camera.mode, CamMode::Spectator { .. }) {
            let return_mode = Box::new(self.camera.mode.clone());
            // keep looking where you look: the pitch carries over
            let up = chart_map(self.player.cell, self.camera.frame.cell)
                .apply(&self.player.frame.col(1));
            let pitch = self.camera.pitch_from(&up);
            self.camera.mode = CamMode::Spectator { return_mode, pitch };
            return true;
        }
        let return_mode = match &self.camera.mode {
            CamMode::Spectator { return_mode, .. } => (**return_mode).clone(),
            _ => CamMode::Follow,
        };
        self.camera
            .snap(&self.player, self.params.r_meters, self.third_person);
        match self.life {
            Life::Dead { at, .. } => self.camera.start_spectate(at),
            Life::Alive => {
                self.camera.mode = match return_mode {
                    // the body died or respawned meanwhile: match life instead
                    CamMode::Spectate { .. } => CamMode::Follow,
                    m => m,
                }
            }
        }
        false
    }

    /// Pause (HUD `P`, F4): freeze the world (time scale 0) or let it run
    /// (scale 1). The camera keeps its mode either way. Returns whether the
    /// world is now frozen.
    pub fn toggle_pause(&mut self) -> bool {
        self.time_scale = if self.time_scale > 0.0 { 0.0 } else { 1.0 };
        self.time_scale == 0.0
    }

    /// Spectator flight (F4): the camera flies on the real dt — mouse look
    /// and move keys are the player's eyes, not the world's time. The body
    /// gets no input (the caller zeroes it); the camera is clamped to
    /// [`DORMANT_RADIUS`] from the body, so streaming stays sane.
    fn update_spectator(&mut self, real_dt: f64, input: &FrameInput) {
        let r_m = self.params.r_meters;
        self.camera.spectator(r_m, real_dt, &input.player);
        // clamp to DORMANT_RADIUS from the body: pull back along the geodesic
        let cam = Position::new(self.camera.frame.cell, self.camera.frame.m.col(3));
        let body = Position::new(self.player.cell, self.player.pos());
        let d = cam.dist(&body);
        if d > DORMANT_RADIUS {
            let cp = self.camera.frame.m.col(3);
            let bp = body.in_chart(self.camera.frame.cell);
            let dir = toward(&cp, &bp);
            let np = exp_map(&cp, &dir, d - DORMANT_RADIUS);
            self.camera
                .frame
                .move_to(&Position::new(self.camera.frame.cell, np));
        }
    }

    /// Rebuild everything generated (after a rules or seed change). Edits stay.
    pub fn regenerate(&mut self) {
        let _ = self.tx.send(Cmd::SetParams(self.params.clone()));
        self.sent_params = self.params.clone();
        let _ = self.tx.send(Cmd::Regenerate);
        self.forget_ground();
    }

    /// Replace the world with a test world (or the default one), drop the edits and
    /// start over at its spawn. `radius_m` is the test cylinder's radius in metres.
    pub fn enter_world(&mut self, test: TestWorld, radius_m: Option<f64>) {
        self.params.test = test;
        self.params.test_radius = radius_m.map_or(CYL_R, |m| {
            m.clamp(MIN_CYLINDER_M, MAX_CYLINDER_M) / self.params.r_meters
        });
        self.clear_edits();
        self.clear_lamps();
        self.regenerate();
        self.respawn();
        self.wait_for_ground(Duration::from_secs(30));
    }

    pub fn edits(&self) -> &EditLayer {
        &self.edits
    }
    pub fn save(&self) -> Vec<u8> {
        let lamps: Vec<Lamp> = self.lamps.iter().map(|l| l.0).collect();
        edits::save(&self.built(), &self.edits, &lamps)
    }
    pub fn lamps(&self) -> impl Iterator<Item = &Lamp> {
        self.lamps.iter().map(|l| &l.0)
    }
    /// Keep the collision wireframe around you up to date: re-meshed on a thread
    /// whenever you moved a few meters or the field changed.
    fn update_debug_view(&mut self) {
        if !self.debug_collision {
            if let Some((id, _)) = self.debug.shown.take() {
                self.events.push(MeshEvent::Remove { id });
            }
            self.debug.making = None;
            self.debug.from = None;
            return;
        }
        if let Some(rx) = &self.debug.making {
            match rx.try_recv() {
                Ok((cell, data)) => {
                    if let Some((id, _)) = self.debug.shown.take() {
                        self.events.push(MeshEvent::Remove { id });
                    }
                    let id = DEBUG_ID_BASE + self.debug.next_id;
                    self.debug.next_id += 1;
                    self.events.push(MeshEvent::Add {
                        id,
                        kind: MeshKind::Debug,
                        data,
                        priority: -2.0,
                    });
                    self.debug.shown = Some((id, cell));
                    self.debug.making = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => self.debug.making = None,
            }
        }
        let r_m = self.params.r_meters;
        let (cell, pos) = (self.player.cell, self.player.pos());
        let key = (Arc::as_ptr(&self.snap) as usize, self.edits.len());
        let moved = match self.debug.from {
            Some((c, q)) => hdist(&chart_map(c, cell).apply(&q), &pos) > DEBUG_MOVE_M / r_m,
            None => true,
        };
        if !moved && key == self.debug.key {
            return;
        }
        self.debug.from = Some((cell, pos));
        self.debug.key = key;
        let mut field = self.query();
        let axes = [
            self.player.frame.col(0),
            self.player.frame.col(1),
            self.player.frame.col(2),
        ];
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let m = crate::debugview::collision_mesh(
                &mut field,
                cell,
                &pos,
                axes,
                DEBUG_HALF_M,
                DEBUG_STEP_M,
                r_m,
            );
            let _ = tx.send((cell, m));
        });
        self.debug.making = Some(rx);
    }

    fn add_lamp(&mut self, lamp: Lamp) {
        let id = self.next_lamp_id;
        self.next_lamp_id += 1;
        let mut m = MeshData::default();
        m.ball(
            &lamp.pos,
            0.3 / self.params.r_meters,
            LAMP_COLOR,
            crate::mesh::MAT_GLOW,
            false,
            0.0,
            12,
        );
        self.events.push(MeshEvent::Add {
            id,
            kind: MeshKind::Tube,
            data: m,
            priority: 0.0,
        });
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
        let near = self
            .lamps
            .iter()
            .position(|(l, _)| hdist(&chart_map(l.cell, cell).apply(&l.pos), &q) < 3.0 / r_m);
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
        let view = self.view();
        let p = self.camera.frame.m.col(3);
        let range = LAMP_RANGE_M / self.params.r_meters;
        let mut ls: Vec<(f64, V4)> = self
            .lamps
            .iter()
            .map(|(l, _)| {
                let q = chart_map(l.cell, self.render_cell()).apply(&l.pos);
                (hdist(&p, &q), q)
            })
            .filter(|(d, _)| *d < range + 0.1)
            .collect();
        ls.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        ls.into_iter()
            .take(max)
            .map(|(_, q)| Light {
                pos: view.apply(&q),
                color: LAMP_COLOR,
                range,
            })
            .collect()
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
        self.forget_ground();
        self.respawn();
        self.wait_for_ground(Duration::from_secs(30));
        Ok(l.gen_version == GEN_VERSION)
    }
    pub fn clear_edits(&mut self) {
        self.edits.clear();
        let _ = self.tx.send(Cmd::SetEdits(vec![]));
        self.forget_ground();
    }
    /// The streamer was told to start over: the snapshot is out of date, and so is
    /// everything it had already sent.
    fn forget_ground(&mut self) {
        self.epoch += 1;
        self.snap = Arc::new(Snapshot::default());
    }

    pub(crate) fn field(&self) -> SnapField<'_> {
        let seen = self.snap.ops_seen.min(self.edits.ops.len());
        SnapField {
            snap: &self.snap,
            overlay: &self.edits.ops[seen..],
            grav: self.grav_mod,
            girth: self.pull().0,
            g_main: self.pull().1,
            grid: Some((self.grid_step(), self.grid_cache())),
            safe: self.safe_step(),
        }
    }
    /// The world's shape as an owned [`TerrainQuery`]: the current snapshot plus
    /// the edits physics has not seen yet, for probes and (later) spiders.
    pub fn query(&self) -> OwnedField {
        let seen = self.snap.ops_seen.min(self.edits.ops.len());
        OwnedField {
            snap: self.snap.clone(),
            overlay: self.edits.ops[seen..].to_vec(),
            grav: self.grav_mod,
            girth: self.pull().0,
            g_main: self.pull().1,
            h: self.grid_step(),
            safe: self.safe_step(),
            cache: RefCell::new(GridCache::default()),
        }
    }
    fn safe_step(&self) -> f64 {
        crate::bake::BAKE_SAFE_STEP_M / self.params.r_meters
    }
    /// The finest chunks' grid spacing in chart coordinates (at most ~1 m cubes, so
    /// coarse terrain settings still let you feel what you dig).
    fn grid_step(&self) -> f64 {
        let l = crate::terrain::Terrain::finest_level(
            self.params.r_meters,
            self.params.voxel_m.min(1.0),
            0.0,
        );
        1.0 / ((1u64 << l) as f64 * crate::voxel::CHUNK_N as f64)
    }
    /// The grid sample cache, emptied when the field changed.
    fn grid_cache(&self) -> &RefCell<GridCache> {
        refresh_grid(
            &self.grid,
            (
                Arc::as_ptr(&self.snap) as usize,
                self.edits.len(),
                self.grid_step().to_bits(),
            ),
        );
        &self.grid
    }

    /// Queue an intent for the next tick boundary.
    pub fn enqueue(&mut self, c: Command) {
        self.engine.queue.push(c);
    }

    /// Everything that happened since the last drain, in order.
    pub fn drain_events(&mut self) -> Vec<Event> {
        self.engine.bus.drain()
    }

    /// How many engine events are waiting to be drained (the console's
    /// `events` command).
    pub fn event_count(&self) -> usize {
        self.engine.bus.len()
    }

    /// Alive entities within `r` of `at`, sorted. The player is a valid
    /// answer; callers filter by kind.
    pub fn nearby(&self, at: &Position, r: f64) -> Vec<Entity> {
        self.engine.spatial.nearby(&self.engine.store, at, r)
    }

    /// Every alive entity with its kind and whether it is active — the
    /// console's `entities` listing.
    pub fn entity_info(&self) -> Vec<(Entity, u32, bool)> {
        let mut out = vec![];
        self.engine.store.each(&mut |e| {
            out.push((
                e,
                self.engine.store.kind(e).unwrap_or(0),
                self.engine.store.is_active(e),
            ));
        });
        out
    }

    /// `(active, total)` alive entity counts, for the HUD.
    pub fn entity_counts(&self) -> (usize, usize) {
        let total = self.engine.store.count();
        let mut active = 0;
        self.engine.store.each_active(|_, _| active += 1);
        (active, total)
    }

    /// Drain the queue, applying each command in fixed order, then decide
    /// which entities are active (near the player, in loaded cells) and
    /// re-derive the interest regions from the active ones, reporting the
    /// area changes.
    fn apply_commands(&mut self) {
        for cmd in self.engine.queue.drain() {
            self.apply_command(cmd);
        }
        self.update_active();
        let at = Position::new(self.player.cell, self.player.pos());
        let mut holders = vec![(self.engine.body, at)];
        self.engine.store.each_active(|e, p| holders.push((e, p)));
        let (loaded, unloaded) =
            self.engine
                .interest
                .update(&self.engine.store, &holders, AREA_RADIUS);
        for c in loaded {
            self.engine.bus.push(Event::AreaLoaded { cell: c });
        }
        for c in unloaded {
            self.engine.bus.push(Event::AreaUnloaded { cell: c });
        }
    }

    /// Activate entities in loaded cells within [`ACTIVE_RADIUS`] of the
    /// player; deactivate them past [`DORMANT_RADIUS`]. The gap between the
    /// two radii is hysteresis: nothing flaps at the boundary. The player
    /// entity is the body, and the body is always active while alive (while
    /// dead the anchor is the camera — F3).
    ///
    /// "Loaded" means the cell is in the interest set, not the snapshot
    /// fields: the fields lag the streamer and cover only the player's own
    /// neighbourhood, so under them an active entity would go dormant the
    /// moment its cell left the player's snapshot (~1 R away), and the
    /// hysteresis band would never bind. The interest set is the fresh,
    /// authoritative one — and an active entity holds its own cell there, so
    /// the cell stays loaded while the entity stays active. That self-hold is
    /// what makes the hysteresis real: walking away deactivates only past
    /// [`DORMANT_RADIUS`], while a fresh candidate must be inside the
    /// player's own interest region *and* within [`ACTIVE_RADIUS`].
    /// Candidates are the spatial hash's radius query plus the current active
    /// set (so entities that moved away are seen), in sorted order, which
    /// keeps the pass deterministic.
    fn update_active(&mut self) {
        // The anchor is the body while it lives, the camera while the body is
        // dead or a spectator flies (F3/F4): the death surroundings and the
        // flight path stay loaded, and the camera stays active to hold them.
        // A spectator adds an anchor, it does not replace one: looking away must
        // not put to sleep what stands around the body.
        let mut anchors = vec![];
        if !self.is_dead() {
            anchors.push(self.body_pos());
        }
        if self.camera_leads() {
            anchors.push(self.camera.frame.pos());
        }
        let mut candidates: Vec<Entity> = vec![];
        for a in &anchors {
            candidates.extend(
                self.engine
                    .spatial
                    .nearby(&self.engine.store, a, DORMANT_RADIUS),
            );
        }
        self.engine.store.each_active(|e, _| candidates.push(e));
        candidates.sort();
        candidates.dedup();
        for e in candidates {
            let Some(pos) = self.engine.store.pos(e) else {
                continue;
            };
            let active = self.engine.store.is_active(e);
            let on = if e == self.engine.body || e == self.engine.camera {
                // the body is always active while alive, the camera always
                true
            } else {
                // the cell the interest set keys this position under: the
                // entity's own cell may be stale relative to its chart
                let (cell, _) = locate(pos.cell, &pos.p);
                let loaded = self.engine.interest.contains(cell);
                let d = anchors
                    .iter()
                    .map(|a| pos.dist(a))
                    .fold(f64::INFINITY, f64::min);
                if active {
                    loaded && d <= DORMANT_RADIUS
                } else {
                    loaded && d <= ACTIVE_RADIUS
                }
            };
            if on != active {
                self.engine.store.set_active(e, on);
                self.engine.bus.push(if on {
                    Event::Activated { e }
                } else {
                    Event::Dormant { e }
                });
            }
        }
    }

    fn apply_command(&mut self, cmd: Command) {
        match cmd {
            Command::Dig { at, radius } => self.push_edit(&at, radius, true),
            Command::Fill { at, radius } => self.push_edit(&at, radius, false),
            Command::Spawn { kind, at } => {
                let e = self.engine.store.spawn(kind, at);
                self.engine.spatial.insert(e, at);
                self.engine.bus.push(Event::Spawned { e });
            }
            Command::Despawn { e } if e == self.engine.camera => {
                self.engine.bus.push(Event::CommandRejected {
                    e,
                    reason: RejectReason::Unkillable,
                });
            }
            Command::Despawn { e } => {
                if self.engine.store.despawn(e) {
                    self.engine.spatial.remove(e);
                    self.engine.bus.push(Event::Died { e });
                    if e == self.engine.body {
                        self.body_died();
                    }
                }
            }
            Command::Damage { e, amount } => {
                if self.engine.store.alive(e) && !self.engine.store.is_active(e) {
                    // dormant entities are not simulated: the damage is dropped,
                    // and whoever sent it hears about it
                    self.engine.bus.push(Event::CommandRejected {
                        e,
                        reason: RejectReason::Dormant,
                    });
                } else if self.engine.store.damage(e, amount) {
                    self.engine.spatial.remove(e);
                    self.engine.bus.push(Event::Died { e });
                    if e == self.engine.body {
                        self.body_died();
                    }
                }
            }
            Command::SetParam { name, value } => self.set_param(&name, value),
            // no inventory or programs in M1: the events are the whole effect
            Command::MoveItem { item, .. } => self.engine.bus.push(Event::ItemMoved { item }),
            Command::Cast { caster, .. } => self.engine.bus.push(Event::CastFired { caster }),
        }
    }

    /// The body just died (F3): freeze the death timer at the current tick and
    /// start the camera spectating the death point — unless a spectator is
    /// already flying (F4: only the player leaves that mode). The caller has
    /// already reported [`Event::Died`]; this unbuckets the body too, so
    /// nothing finds it again.
    fn body_died(&mut self) {
        let at = Position::new(self.player.cell, self.player.pos());
        self.life = Life::Dead {
            tick: self.engine.clock.tick(),
            at,
        };
        // Death does not choose the spectator's mode (F4): a spectator stays
        // one — leaving it then matches life. Everyone else starts spectating
        // the death point.
        if !matches!(self.camera.mode, CamMode::Spectator { .. }) {
            self.camera.start_spectate(at);
        }
        self.engine.spatial.remove(self.engine.body);
    }

    /// A queued dig/fill through the same path as the dig button: one scoop
    /// on the surface normal at `at`, into the edit list and the streamer.
    fn push_edit(&mut self, at: &Position, radius: f64, dig: bool) {
        let q = at.in_chart(self.player.cell);
        let op = self.sculpt(&q, radius, dig);
        self.edits.push(op);
        let _ = self.tx.send(Cmd::Edit(op));
        self.engine.bus.push(Event::TerrainChanged { at: *at });
    }

    /// One tunable world parameter, by name; what is not in [`PARAM_RANGES`] is
    /// refused. The check in `update` flows the change to the streamer; `girth`
    /// is a generation rule, so it rebuilds the world at once.
    fn set_param(&mut self, name: &str, value: f64) {
        let ok = PARAM_RANGES
            .iter()
            .any(|&(n, lo, hi)| n == name && (lo..=hi).contains(&value));
        if !ok {
            self.engine.bus.push(Event::ParamRejected {
                name: name.to_string(),
            });
            return;
        }
        match name {
            "surface_g" => self.params.surface_g = value,
            "grav_scale" => self.grav_mod.scale = value,
            "girth" => {
                self.params.rules.girth = value;
                self.regenerate();
            }
            "view" => self.params.view = value,
            "voxel_range" => self.params.voxel_range = value,
            "voxel_m" => self.params.voxel_m = value,
            "r_meters" => self.params.r_meters = value,
            "time_scale" => self.time_scale = value,
            _ => {}
        }
    }

    pub fn update(&mut self, dt: f64, input: &FrameInput) {
        let t0 = Instant::now();
        // Time scale (the console's `time` command), scaled here ahead of
        // everything below so streaming sees the scaled motion too; 0 freezes
        // the world. The camera runs on the REAL dt whatever the scale (F4),
        // so keep it before the scaling.
        let real_dt = dt;
        let dt = dt * self.time_scale;
        while let Ok(out) = self.rx.try_recv() {
            self.absorb(out);
        }
        // generation settings wait for `regenerate`: sent on their own they would
        // mix new trees with old ones
        let live = self.built();
        if live != self.sent_params {
            let _ = self.tx.send(Cmd::SetParams(live.clone()));
            self.sent_params = live;
        }
        // queued intents apply at the tick boundary, in fixed order, once per
        // due tick, so a replay of N ticks applies them whatever the frame
        // rate; with an empty queue this changes nothing.
        let speed = self.time_scale.max(1.0);
        let due = self
            .engine
            .clock
            .advance_up_to(dt, (MAX_TICKS as f64 * speed).ceil() as u64);
        for _ in 0..due {
            self.apply_commands();
        }
        let r_m = self.params.r_meters;
        if input.respawn {
            self.respawn();
        }
        // the death timer (F3): after RESPAWN_DELAY_S of engine ticks the body
        // comes back on its own
        if let Life::Dead { tick, .. } = self.life {
            if self.engine.clock.tick() >= tick + (RESPAWN_DELAY_S / TICK_S).ceil() as u64 {
                self.respawn();
            }
        }
        // While dead the body is frozen: no step, no sculpt, no grapple. The
        // camera spectates the death point instead (below), and the streamer
        // follows it (send_pos).
        let dead = self.is_dead();
        // Spectator (F4): the camera flies on its own, and the body gets no
        // movement input — it stands, or falls if time runs.
        let spectating = self.is_spectating();
        let frozen = dt <= 0.0;
        // The buttons reach the world only through a living body, in a world that
        // runs, seen through its own eyes.
        let acts = !dead && !spectating && !frozen;
        // physics on the snapshot of the field
        // fixed-length substeps (at most 1/120 s), so a slow frame can't tunnel —
        // and neither can a sped-up one
        let sub = (dt * 120.0).ceil().clamp(1.0, 8.0 * speed) as usize;
        let mut gravity_turn = 0.0;
        let mut pin = input.player;
        if spectating {
            pin = Input::default();
        }
        if frozen && !dead {
            // not even a zero-length step: it would still push out of the ground
            // and round the frame, and the body would creep
            self.player.look(&pin);
        }
        for s in 0..if dead || frozen { 0 } else { sub } {
            if s > 0 {
                pin.yaw = 0.0;
                pin.pitch = 0.0;
                pin.jump = false;
                pin.hook = false;
                pin.toggle_fly = false;
            }
            let snap = self.snap.clone();
            let seen = snap.ops_seen.min(self.edits.ops.len());
            let h = self.grid_step();
            refresh_grid(
                &self.grid,
                (Arc::as_ptr(&snap) as usize, self.edits.len(), h.to_bits()),
            );
            let grid = Some((h, &self.grid));
            let mut f = SnapField {
                snap: &snap,
                overlay: &self.edits.ops[seen..],
                grav: self.grav_mod,
                girth: self.pull().0,
                g_main: self.pull().1,
                grid,
                safe: self.safe_step(),
            };
            self.player.step(dt / sub as f64, &pin, &mut f, r_m);
            self.player.rechart();
            // the camera does not take gravity's turn of "up" yet (third person)
            let g = self.player.up_turn;
            gravity_turn += rot_axis_angle(&g).1;
            if self.third_person {
                let p = rot([1.0, 0.0, 0.0], self.player.pitch);
                self.camera.lag = p.linv().mul(&g.linv()).mul(&p).mul(&self.camera.lag);
            }
        }
        // the body entity follows the body this same tick: the body's own
        // move and dig stay same-tick, the plan's one exception
        if !dead {
            let at = Position::new(self.player.cell, self.player.pos());
            self.engine.store.set_pos(self.engine.body, at);
            self.engine.spatial.move_to(self.engine.body, at);
        }
        if input.set_home && !dead && !spectating {
            self.player.set_home();
        }
        if input.toggle_headlamp {
            self.headlamp = !self.headlamp;
        }
        if input.toggle_lamp && acts {
            self.toggle_lamp();
        }
        // edits, in either mode; they apply to physics at once and stream to the terrain
        self.edit_cooldown -= dt;
        if acts && (input.dig || input.fill) && self.edit_cooldown <= 0.0 {
            self.edit_cooldown = SCULPT_TICK_S;
            let brush = self.brush_m * input.brush_scale.max(0.1);
            let hit = {
                let mut f = self.field();
                self.player.trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)
            };
            if let Some((q, _)) = hit {
                let b = brush / r_m;
                let op = self.sculpt(&q, b, input.dig);
                self.edits.push(op);
                let _ = self.tx.send(Cmd::Edit(op));
                let at = Position::new(self.player.cell, q);
                self.engine.bus.push(Event::TerrainChanged { at });
            }
        }
        if spectating {
            // the spectator flies on the real dt, alive or dead (F4); the
            // comfort vignette keeps tracking the body's motion
            self.update_spectator(real_dt, input);
            self.update_comfort(real_dt, dt, 0.0);
        } else if let Life::Dead { at, .. } = self.life {
            // the camera spectates the death point while the body is dead;
            // the comfort vignette fades out with the death overlay
            self.camera.spectate(at, r_m, real_dt);
            self.update_comfort(real_dt, dt, 0.0);
        } else {
            self.update_camera(real_dt, dt, gravity_turn);
        }
        // the camera entity follows the camera this same tick
        let cat = Position::new(self.camera.frame.cell, self.camera.frame.m.col(3));
        self.engine.store.set_pos(self.engine.camera, cat);
        self.engine.spatial.move_to(self.engine.camera, cat);
        self.send_pos();
        self.draws.clear();
        self.draws.extend_from_slice(&self.stream_draws);
        for (l, id) in &self.lamps {
            self.draws.push(Draw {
                id: *id,
                cell: l.cell,
            });
        }
        self.update_debug_view();
        if let Some((id, cell)) = self.debug.shown {
            self.draws.push(Draw { id, cell });
        }
        self.stats.edits = self.edits.len();
        self.stats.covered = self
            .stream_stats
            .covered_at(self.camera.frame.cell, &self.camera.frame.m.col(3));
        self.stats.phase_ms[0] = t0.elapsed().as_secs_f64() * 1000.0;
        self.stats.frame_ms = self.stats.phase_ms[0];
    }

    /// Camera → render cell chart: the view matrix of the camera's own frame.
    /// While alive the render cell is the player's, so this is the same view as
    /// before; while the camera spectates a death, the world is drawn in the
    /// death point's chart and the view follows it.
    pub fn view(&self) -> M4 {
        self.camera.frame.m.linv()
    }

    /// The cell the world is drawn in: the camera's cell. While alive this is
    /// the player's cell; while the body is dead it is where the camera
    /// spectates from.
    pub fn render_cell(&self) -> Cell {
        self.camera.frame.cell
    }

    /// Place the camera: your eyes in first person; behind and above you in third
    /// person, kept out of the terrain, with "up" following gravity slowly. The
    /// camera runs on the REAL dt (F4): time tricks must not move your eyes.
    /// The comfort vignette keeps tracking the body in world time.
    fn update_camera(&mut self, real_dt: f64, dt: f64, gravity_turn: f64) {
        let r_m = self.params.r_meters;
        let third_person = self.third_person;
        // One field for the whole update, built with disjoint borrows (a local
        // snapshot, plus this module's edits and grid) so the camera can hold
        // the terrain-clearance check while it places itself.
        let snap = self.snap.clone();
        let seen = snap.ops_seen.min(self.edits.ops.len());
        let h = self.grid_step();
        refresh_grid(
            &self.grid,
            (Arc::as_ptr(&snap) as usize, self.edits.len(), h.to_bits()),
        );
        let mut f = SnapField {
            snap: &snap,
            overlay: &self.edits.ops[seen..],
            grav: self.grav_mod,
            girth: self.pull().0,
            g_main: self.pull().1,
            grid: Some((h, &self.grid)),
            safe: self.safe_step(),
        };
        let cell = self.player.cell;
        // How far (R) from `p` along `dir` the camera can go before it comes
        // within `CAM_PAD_M` of the terrain.
        let clear = move |p: V4, dir: V4, max: f64| -> f64 {
            let mut s = 0.0;
            for _ in 0..64 {
                if s >= max {
                    return max;
                }
                let g = f.at(cell, &exp_map(&p, &dir, s)) - CAM_PAD_M / r_m;
                if g < 0.02 / r_m {
                    return s;
                }
                s += g.min(f.max_step());
            }
            s.min(max)
        };
        let unfelt_turn = self.camera.follow(
            &self.player,
            r_m,
            real_dt,
            gravity_turn,
            third_person,
            clear,
        );
        self.update_comfort(real_dt, dt, unfelt_turn);
    }

    /// Track motion your body doesn't feel, for the comfort vignette: speed,
    /// acceleration, and turns of the view you did not make with the mouse.
    fn update_comfort(&mut self, real_dt: f64, dt: f64, unfelt_turn: f64) {
        if dt <= 0.0 {
            // nothing moves in a frozen world: fade out in real time
            self.comfort *= (-real_dt / COMFORT_FADE_S).exp();
            return;
        }
        let r_m = self.params.r_meters;
        let (cell, p) = (self.player.cell, self.player.pos());
        let mut accel = 0.0;
        let mut vel = [0.0; 4];
        if let Some((pc, pp, pv)) = self.motion {
            let m = chart_map(pc, cell);
            let q = m.apply(&pp);
            let d = hdist(&p, &q);
            if d / dt < 5000.0 / r_m {
                // not a teleport (respawn, load)
                let v = if d > 1e-12 {
                    scale(&toward(&p, &q), -d / dt)
                } else {
                    [0.0; 4]
                };
                let pv = tangent_at(&p, &m.apply(&pv));
                let k = 1.0 - (-dt / 0.1).exp();
                vel = lin(&pv, 1.0 - k, &v, k);
                let dv = lin(&vel, 1.0, &pv, -1.0);
                accel = mdot(&dv, &dv).max(0.0).sqrt() / dt * r_m;
            }
        }
        self.motion = Some((cell, p, vel));
        let smooth = |x: f64, a: f64, b: f64| {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        // while dead the frozen body's velocity is not motion: the vignette
        // fades out with the death overlay
        let speed = if matches!(self.life, Life::Alive) {
            0.55 * smooth(self.player.speed_m_s(r_m), 15.0, 150.0)
        } else {
            0.0
        };
        let acc = 0.8 * smooth(accel, 4.0, 30.0);
        let turn = 0.8 * smooth(unfelt_turn / dt, 0.25, 1.5);
        let target = 1.0 - (1.0 - speed) * (1.0 - acc) * (1.0 - turn);
        let tau = if target > self.comfort {
            0.15
        } else {
            COMFORT_FADE_S
        };
        self.comfort += (target - self.comfort) * (1.0 - (-dt / tau).exp());
    }

    /// How much the view is moving in ways your body doesn't feel (0..1), for the
    /// comfort vignette.
    pub fn comfort_motion(&self) -> f64 {
        self.comfort
    }
    /// The direction gravity pulls in camera coordinates (unit; zero when drifting),
    /// and its strength in m/s².
    pub fn gravity_camera(&self) -> ([f64; 3], f64) {
        let mut f = self.field();
        let g = f.gravity(self.player.cell, &self.player.pos());
        // the direction travels with the render cell's chart, like every
        // drawing-side quantity
        let v = self
            .view()
            .apply(&chart_map(self.player.cell, self.render_cell()).apply(&g));
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l < 1e-12 || self.player.gravity_ms2 < crate::player::tuning::FELT_G {
            return ([0.0; 3], 0.0);
        }
        ([v[0] / l, v[1] / l, v[2] / l], self.player.gravity_ms2)
    }
    /// Your body, when the camera is outside it: its frame (body coordinates →
    /// the render cell's chart). None in first person, when the camera is pressed
    /// up against you, and while you are dead (F3).
    pub fn avatar(&self) -> Option<[f32; 16]> {
        if self.is_dead() {
            return None;
        }
        let r_m = self.params.r_meters;
        let away = if self.is_spectating() {
            self.camera.frame.pos().dist(&self.body_pos())
        } else if self.third_person {
            self.camera.boom
        } else {
            0.0
        };
        (away * r_m > AVATAR_HIDE_M).then(|| {
            chart_map(self.player.cell, self.render_cell())
                .mul(&self.player.frame)
                .to_f32()
        })
    }

    /// One scoop: a ball of the brush radius `b` set on the surface normal at the
    /// aimed-at point `q`, so that it reaches `SCULPT_BITE_M` into the surface there
    /// when digging, or bulges that far out of it when filling. Its cap is a smooth,
    /// shallow dish centered on the reticle whatever the viewing angle; holding the
    /// button keeps shaving (or building up) where you aim, like Astroneer's tool.
    fn sculpt(&self, q: &V4, b: f64, dig: bool) -> EditOp {
        let (center, rad) = self.scoop(q, b, dig);
        EditOp::ball(
            self.player.cell,
            center,
            rad,
            if dig { EditMode::Dig } else { EditMode::Fill },
        )
    }

    /// The ball of one scoop at `q` (center in the player's chart, radius).
    fn scoop(&self, q: &V4, b: f64, dig: bool) -> (V4, f64) {
        let r_m = self.params.r_meters;
        let rad = SCULPT_BALL * b;
        let bite = (SCULPT_BITE_M / r_m).min(0.5 * b);
        let n = self
            .normal_at(q)
            .unwrap_or_else(|| snorm(&toward(q, &self.player.camera().col(3))));
        // digging: the ball sits outside the surface; filling: inside it
        let off = rad - bite;
        let center = if dig {
            exp_map(q, &n, off)
        } else {
            exp_map(q, &scale(&n, -1.0), off)
        };
        (center, rad)
    }

    /// Outward surface normal of the collision field at `q` (player chart).
    fn normal_at(&self, q: &V4) -> Option<V4> {
        let r_m = self.params.r_meters;
        let h = 0.15 / r_m;
        let cell = self.player.cell;
        let basis = complete_basis(q, &[]);
        let mut f = self.field();
        let mut w = [0.0; 4];
        for e in &basis {
            let g = (f.at(cell, &exp_map(q, e, h)) - f.at(cell, &exp_map(q, e, -h))) / (2.0 * h);
            w = add(&w, &scale(e, g));
        }
        let l = mdot(&w, &w);
        (l > 1e-12).then(|| scale(&w, 1.0 / l.sqrt()))
    }

    /// The brush outline: the ball the next dig scoop would take, in camera
    /// coordinates, and its radius (R). None when no surface is within reach, or
    /// while the camera is on its own and the brush would do nothing.
    pub fn brush_camera(&self, brush_scale: f64) -> Option<(V4, f64)> {
        if self.camera_leads() {
            return None;
        }
        let r_m = self.params.r_meters;
        let (q, _) = {
            let mut f = self.field();
            self.player
                .trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)?
        };
        let b = self.brush_m * brush_scale.max(0.1) / r_m;
        let (c, rad) = self.scoop(&q, b, true);
        Some((self.view().apply(&c), rad))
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
        self.view().to_f32()
    }
    /// Chart of `cell` → the render cell's chart, column-major.
    pub fn chart_to_player(&self, cell: Cell) -> [f32; 16] {
        chart_map(cell, self.render_cell()).to_f32()
    }
    /// Tube bark closer than this (R) is hidden: the voxel terrain there is complete,
    /// so tubes would only show through dug tunnels. Beyond it, and while terrain is
    /// loading, tubes stay visible as a fallback so nothing is ever missing.
    pub fn tube_hide_distance(&self) -> f64 {
        (self
            .stream_stats
            .covered_at(self.camera.frame.cell, &self.camera.frame.m.col(3))
            - 0.005)
            .max(0.0)
    }
    /// Brush target in camera coordinates, if the cursor is on a surface in reach
    /// (and the brush works: see [`World::brush_camera`]).
    pub fn brush_target(&mut self) -> Option<V4> {
        if self.camera_leads() {
            return None;
        }
        let r_m = self.params.r_meters;
        let mut f = self.field();
        let (q, _) = self
            .player
            .trace(&mut f, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)?;
        Some(self.view().apply(&q))
    }
    /// Surface distance (R) and outward normal in body coordinates, for debugging.
    pub fn surface_normal_local(&mut self) -> (f64, [f64; 3]) {
        let h = 0.3 / self.params.r_meters;
        let mut f = self.field();
        self.player.surface_normal(&mut f, h)
    }
    /// Direction of the sky's light point in camera coordinates (unit 3-vector).
    pub fn sky_dir(&self) -> [f64; 3] {
        let s = self.view().apply(&LIGHT);
        let l = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt();
        [s[0] / l, s[1] / l, s[2] / l]
    }
    /// Home beacon in camera coordinates (Klein direction and distance in R).
    pub fn home_in_camera(&self) -> (V4, f64) {
        let h = chart_map(self.player.home.0, self.render_cell()).apply(&self.player.home.1);
        let q = self.view().apply(&h);
        let home = Position::new(self.player.home.0, self.player.home.1);
        (q, self.body_pos().dist(&home))
    }
    /// Grapple anchor in camera coordinates, if attached.
    pub fn grapple_in_camera(&self) -> Option<V4> {
        self.player.grapple.map(|g| {
            let q = chart_map(self.player.cell, self.render_cell()).apply(&g.anchor);
            self.view().apply(&q)
        })
    }
}

/// Stand in for the front end: take the mesh events and report every new mesh uploaded.
pub(crate) fn upload_all(w: &mut World) {
    let ids = w
        .events
        .drain(..)
        .filter_map(|e| {
            if let MeshEvent::Add { id, .. } = e {
                Some(id)
            } else {
                None
            }
        })
        .collect();
    w.mark_uploaded(ids);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{CAM_DISTANCE_M, CAM_MIN_M, CAM_PIVOT_M};

    /// What physics feels lies on the surface that is drawn: at every vertex of a
    /// finest chunk (cut by a dug box, with its sharp edges) the collision field is ~0.
    #[test]
    fn collision_matches_the_drawn_surface_after_a_dig() {
        use crate::field::FieldIndex;
        use crate::voxel::{mesh_node, owner_cells, NodeJob, NodeKey, CHUNK_N};
        let params = WorldParams::default();
        let r_m = params.r_meters;
        let t = generate(&params, spawn_slot());
        let cap = *t
            .caps
            .iter()
            .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
            .unwrap();
        let mid = hnorm(&add(&cap.a, &cap.b));
        let surf = exp_map(&mid, &cap.n0, cap.r0);
        let (cell, m) = locate(spawn_slot(), &surf);
        let q = m.apply(&surf);
        let n = snorm(&tangent_at(
            &q,
            &chart_map(spawn_slot(), cell).apply(&cap.n0),
        ));
        let side = snorm(&tangent_at(
            &q,
            &chart_map(spawn_slot(), cell).apply(&cap.t0),
        ));
        let third = {
            let b = crate::lorentz::complete_basis(&q, &[n, side]);
            b[2]
        };
        let mut index = FieldIndex::new(FIELD_MARGIN);
        index.add_solid(&t);
        let solids: HashMap<Cell, Arc<crate::solid::Solid>> =
            [(t.slot, Arc::new(t.clone()))].into_iter().collect();
        index.push_edit(
            &solids,
            EditOp::cuboid(cell, q, [side, third, n], [2.0 / r_m; 3], EditMode::Dig),
        );
        let l = crate::terrain::Terrain::finest_level(r_m, 1.0, 0.0);
        let h = 1.0 / ((1u64 << l) as f64 * CHUNK_N as f64);
        let ph = to_half(&q);
        let s = (1u64 << l) as f64;
        let key = NodeKey {
            cell,
            level: l,
            x: (ph[0] * s) as u32,
            y: (ph[1] * s) as u32,
            z: (ph[2].log2() * s) as u32,
        };
        let mut fields = HashMap::new();
        let mut snap = Snapshot::default();
        for c in owner_cells(cell)
            .into_iter()
            .chain(crate::field::cells_near(cell, &q, 0.02))
        {
            let f = index.cell_field(&solids, c);
            fields.insert(c, f.clone());
            snap.fields.insert(c, f);
        }
        snap.ops_seen = 1;
        let mesh = mesh_node(&NodeJob {
            key,
            fields: Arc::new(fields),
            n: CHUNK_N,
            skirt: 0.0,
            color: [1.0; 3],
            cave: (0.0, 0.0),
        });
        assert!(mesh.tris() > 50, "the chunk should hold the dug surface");
        let cache = RefCell::new(GridCache::default());
        let mut grid = SnapField {
            snap: &snap,
            overlay: &[],
            grav: GravityModifier::default(),
            girth: params.rules.girth,
            g_main: params.surface_g / params.r_meters,
            grid: Some((h, &cache)),
            safe: 2.0 / r_m,
        };
        let mut worst: f64 = 0.0;
        for p in &mesh.pos {
            let v = hnorm(&[p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64]);
            worst = worst.max(grid.at(cell, &v).abs() * r_m);
        }
        assert!(
            worst < 0.05,
            "collision is {worst:.3} m off the drawn surface"
        );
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
        // coarse, to keep tests quick
        WorldParams {
            view: 2.5,
            voxel_range: 0.5,
            voxel_m: 8.0,
            ..WorldParams::default()
        }
    }

    #[test]
    fn world_streams_lands_meshes_digs_and_saves() {
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
        run_until(&mut w, f, 60, |w| {
            w.player.grounded && w.stats.voxel_nodes > 0 && w.stats.jobs_in_flight == 0
        });
        assert!(
            w.stats.solids > 0 && w.stats.tube_meshes > 0,
            "{:?}",
            w.stats
        );
        assert!(w.stats.voxel_nodes > 0, "{:?}", w.stats);
        assert!(
            w.player.grounded,
            "player not grounded: {:?}",
            w.player.surface.map(|s| s * 1000.0)
        );
        // Gravity near the ground: a main limb's declared surface pull, plus
        // whatever neighbouring chains add to it.
        let g = w.player.gravity_ms2;
        assert!(
            (g - 9.8).abs() < 3.0,
            "gravity on a main limb, declared {} m/s²: {}",
            w.params.surface_g,
            g
        );
        // dig straight down, in fly mode too
        w.player.pitch = -1.5;
        let mut d = f;
        d.dig = true;
        let before = w.stats.edits;
        let (aim, cell) = {
            let mut fq = w.field();
            (
                w.player
                    .trace(&mut fq, 0.04, 0.05 / 1000.0, 0.1 / 1000.0)
                    .expect("ground below")
                    .0,
                w.player.cell,
            )
        };
        run(&mut w, 5, d);
        assert!(w.stats.edits > before, "digging while walking");
        // each scoop is a ball whose cap takes the surface where you aim
        let op = *w.edits().ops.last().unwrap();
        assert!(
            matches!(op.shape, crate::edits::Shape::Ball) && op.mode == EditMode::Dig,
            "{op:?}"
        );
        assert!(
            w.field().at(cell, &aim) > 0.0,
            "the aimed-at surface should be dug away"
        );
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

    /// F1: `surface_g` is read live at query time — changing it doubles the felt
    /// pull on the next update, with no regeneration.
    #[test]
    fn surface_g_reads_live_without_regenerating() {
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
        run_until(&mut w, f, 60, |w| w.player.grounded);
        assert!(w.player.grounded, "{:?}", w.stats);
        let before = w.player.gravity_ms2;
        assert!((before - 9.8).abs() < 3.0, "gravity {before}");
        w.set_param("surface_g", 2.0 * 9.8);
        run(&mut w, 1, f);
        let after = w.player.gravity_ms2;
        assert!(
            (after - 2.0 * before).abs() < 0.05 * after,
            "surface_g did not apply live: {before} -> {after}"
        );
    }

    #[test]
    fn brush_outline_marks_the_next_scoop() {
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
        run_until(&mut w, f, 60, |w| {
            w.player.grounded && w.stats.voxel_nodes > 0
        });
        w.player.pitch = -1.5;
        let r_m = w.params.r_meters;
        let (c, rad) = w.brush_camera(1.0).expect("ground in reach");
        assert!((rad * r_m - w.brush_m).abs() < 1e-6);
        // the aimed-at surface point is the scoop's bite inside its ball
        let mut fq = w.field();
        let (q, _) = w
            .player
            .trace(&mut fq, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)
            .unwrap();
        let qc = w.view().apply(&q);
        let inside = (rad - hdist(&hnorm(&c), &hnorm(&qc))) * r_m;
        assert!((inside - SCULPT_BITE_M).abs() < 0.1, "bite {inside} m");
    }

    #[test]
    fn holding_dig_keeps_digging_deeper() {
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
        run_until(&mut w, f, 60, |w| {
            w.player.grounded && w.stats.voxel_nodes > 0
        });
        assert!(w.player.grounded);
        // hover where you stand, looking straight down, and hold dig
        let mut fly = f;
        fly.player.toggle_fly = true;
        run(&mut w, 1, fly);
        w.player.pitch = -1.5;
        let mut d = f;
        d.dig = true;
        // the surface below keeps giving way while the button is held
        let mut depths = vec![];
        for _ in 0..8 {
            run(&mut w, 5, d);
            let mut fq = w.field();
            depths.push(
                w.player
                    .trace(&mut fq, 0.05, 0.05 / 1000.0, 0.1 / 1000.0)
                    .map(|h| h.1 * 1000.0)
                    .unwrap_or(f64::INFINITY),
            );
        }
        for pair in depths.windows(2) {
            assert!(
                pair[1] > pair[0] + 0.1,
                "each moment of digging should reach deeper: {depths:?}"
            );
        }
    }

    #[test]
    fn third_person_camera_sits_behind_you_outside_the_terrain() {
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
        run_until(&mut w, f, 60, |w| w.player.grounded);
        run(&mut w, 120, f); // let the landing settle
                             // standing still: gravity is down on screen and nothing calls for the vignette
        let (g, gm) = w.gravity_camera();
        assert!(gm > 1.0 && g[1] < -0.8, "gravity in camera: {g:?} {gm}");
        assert!(
            w.comfort_motion() < 0.05,
            "vignette while standing: {}",
            w.comfort_motion()
        );
        w.third_person = true;
        run(&mut w, 120, f);
        let r_m = w.params.r_meters;
        let cam = w.view().linv().col(3);
        let d = hdist(&cam, &w.player.pos()) * r_m;
        assert!(
            d > CAM_MIN_M && d < CAM_DISTANCE_M + CAM_PIVOT_M + 0.1,
            "camera {d} m from you"
        );
        let back = w.player.to_local(&toward(&w.player.pos(), &cam));
        assert!(back[2] > 0.5, "camera should be behind you: {back:?}");
        let clearance = w.field().at(w.player.cell, &cam) * r_m;
        assert!(
            clearance > CAM_PAD_M * 0.5,
            "camera {clearance} m from terrain"
        );
        assert_eq!(w.avatar().is_some(), d > AVATAR_HIDE_M);
        // back to first person: the camera is at your eyes again
        w.third_person = false;
        run(&mut w, 1, f);
        assert!(hdist(&w.view().linv().col(3), &w.player.pos()) * w.params.r_meters < 1e-3);
    }

    #[test]
    fn standing_player_up_follows_gravity_while_looking_down() {
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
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
        assert!(
            hit.map(|h| h.1 * r_m < 5.0).unwrap_or(false),
            "looking down should hit the ground within a few meters: {:?}",
            hit.map(|h| h.1 * r_m)
        );
    }

    /// T3: a probe over the generated world agrees with `Player::trace`, and
    /// terrain the streamer has not sent answers `NotLoaded`, never `Miss`.
    #[test]
    fn probes_agree_with_player_trace_and_unknown_is_not_loaded() {
        use h3_engine::query::Probe;
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
        run_until(&mut w, f, 60, |w| w.player.grounded);
        assert!(w.player.grounded, "{:?}", w.stats);
        // look straight down, as the dig probe does
        w.player.pitch = -1.5;
        let r_m = w.params.r_meters;
        let range = 40.0 / r_m;
        let mut fq = w.field();
        let (tp, td) = w
            .player
            .trace(&mut fq, range, 0.05 / r_m, 0.1 / r_m)
            .expect("ground below");
        let q = w.query();
        let at = Position::new(w.player.cell, w.player.pos());
        let v = snorm(&w.player.to_world(w.player.cam_forward()));
        let b = complete_basis(&at.p, &[]);
        let dir = [mdot(&v, &b[0]), mdot(&v, &b[1]), mdot(&v, &b[2])];
        match q.probe(at, dir, range) {
            Probe::Hit {
                point,
                dist,
                material,
                ..
            } => {
                assert_eq!(material, 0);
                // the trace stops at its epsilon contour and steps no finer
                // than 0.1 m; the probe bisects the crossing. The two agree
                // to well under half a metre.
                assert!((dist - td).abs() < 0.5 / r_m, "probe {dist} vs trace {td}");
                assert!(
                    point.dist(&Position::new(w.player.cell, tp)) < 0.5 / r_m,
                    "hit points drifted apart: {point:?} vs {tp:?}"
                );
            }
            other => panic!("expected a hit below the player, got {other:?}"),
        }
        // Beyond every streamed field: unknown, not empty. Chart coordinates
        // are f64, so ~700 R is as far as they reach — the plan's 10 000 R is
        // past even that — and either way, outside the snapshot is NotLoaded.
        let far = Position::new(Cell::new(0, 0, 1000), to_h(0.5, 0.5, 1.5));
        assert_eq!(q.probe(far, [0.0, 0.0, -1.0], 1.0), Probe::NotLoaded);
    }

    /// T4: queued commands apply at the tick boundary in the fixed order,
    /// each with its observable effect on the world.
    #[test]
    fn queued_commands_apply_at_tick_boundaries_in_order() {
        use h3_engine::events::Event;
        let mut w = World::new(params());
        let f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
        run_until(&mut w, f, 60, |w| w.player.grounded);
        assert!(w.player.grounded, "{:?}", w.stats);
        // burn the first tick's interest burst so later assertions are clean
        w.drain_events();
        let before = w.edits().len();
        let at = Position::new(w.player.cell, w.player.pos());
        // pushed in the wrong order on purpose: the queue sorts them
        w.enqueue(Command::SetParam {
            name: "surface_g".into(),
            value: 12.0,
        });
        w.enqueue(Command::Dig { at, radius: 0.01 });
        w.enqueue(Command::Spawn { kind: 3, at });
        // one slow frame: two ticks due, the queue flushes on the first
        w.update(2.0 / 60.0, &f);
        // the dig went through the same edit path as the dig button
        assert_eq!(w.edits().len(), before + 1, "the queued dig did not apply");
        let ev = w.drain_events();
        assert!(
            ev.iter().any(|e| matches!(e, Event::TerrainChanged { .. })),
            "no TerrainChanged for the dig: {ev:?}"
        );
        // the spawn made an entity of its kind, and reported it
        let mut spawned = None;
        w.engine.store.each(&mut |e| {
            if w.engine.store.kind(e) == Some(3) {
                spawned = Some(e);
            }
        });
        let e = spawned.expect("no entity of kind 3");
        assert!(
            ev.contains(&Event::Spawned { e }),
            "spawn not reported: {ev:?}"
        );
        // damage drops health, and the killing blow is reported once
        w.enqueue(Command::Damage { e, amount: 60.0 });
        w.update(1.0 / 60.0, &f);
        assert_eq!(w.engine.store.health(e), Some(40.0));
        w.enqueue(Command::Damage { e, amount: 40.0 });
        w.update(1.0 / 60.0, &f);
        let ev = w.drain_events();
        assert!(
            ev.contains(&Event::Died { e }),
            "death not reported: {ev:?}"
        );
        assert!(w.engine.store.health(e).is_none());
        // SetParam reached the params; the sent_params check flows it on
        assert_eq!(w.params.surface_g, 12.0);
    }

    /// F3: the body is entity 1 and the camera entity 0, and `nearby` finds
    /// each of them at its own position.
    #[test]
    fn nearby_finds_body_and_camera() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        let at = Position::new(w.player.cell, w.player.pos());
        let near = w.nearby(&at, 1.0);
        assert!(
            near.contains(&w.engine.body),
            "the body is not in its own nearby: {near:?}"
        );
        assert_eq!(w.engine.store.kind(w.engine.body), Some(KIND_BODY));
        // the camera rides on the body, and its own position finds it too
        let cat = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
        let near = w.nearby(&cat, 1.0);
        assert!(
            near.contains(&w.engine.camera),
            "the camera is not in its own nearby: {near:?}"
        );
        assert_eq!(w.engine.store.kind(w.engine.camera), Some(KIND_CAMERA));
    }

    /// F3: the camera entity has no health, so no damage ever touches it —
    /// not even a killing blow — and it stays the render anchor.
    #[test]
    fn camera_is_unkillable() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.drain_events();
        let cam = w.engine.camera;
        w.enqueue(Command::Damage {
            e: cam,
            amount: 1000.0,
        });
        w.update(1.0 / 60.0, &f);
        assert_eq!(w.engine.store.health(cam), None, "the camera took damage");
        assert!(
            !w.drain_events()
                .iter()
                .any(|e| matches!(e, Event::Died { .. })),
            "the camera died"
        );
        // the view still comes from the camera's frame
        assert_eq!(w.render_cell(), w.camera.frame.cell);
    }

    /// F3: death keeps rendering. The camera spectates the death point — the
    /// view drifts every frame and stays finite, the render cell stays valid,
    /// the snapshot keeps its fields (the streamer follows the camera), and
    /// the avatar hides.
    #[test]
    fn death_keeps_rendering() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        // draw the avatar first, so hiding it means something
        w.third_person = true;
        w.camera.boom = CAM_DISTANCE_M / w.params.r_meters;
        assert!(
            w.avatar().is_some(),
            "the avatar should draw in third person"
        );
        let body = w.engine.body;
        let cell = w.render_cell();
        w.drain_events();
        w.enqueue(Command::Damage {
            e: body,
            amount: 1e9,
        });
        w.update(1.0 / 60.0, &f);
        assert!(
            matches!(w.life, Life::Dead { .. }),
            "the body did not die: {:?}",
            w.life
        );
        assert!(w.avatar().is_none(), "the dead body still draws its avatar");
        let mut prev = w.view();
        for _ in 0..30 {
            run(&mut w, 1, f);
            let v = w.view();
            assert!(
                v.0.iter().all(|x| x.is_finite()),
                "the spectate view went non-finite: {v:?}"
            );
            assert_ne!(v, prev, "the spectate view did not drift");
            prev = v;
            assert_eq!(w.render_cell(), w.camera.frame.cell);
        }
        // the streamer follows the camera: the death point's field is still
        // there, and the snapshot holds fields
        assert!(
            w.snap.fields.contains_key(&cell),
            "the snapshot lost the death point's field"
        );
        assert!(!w.snap.fields.is_empty(), "the snapshot holds no fields");
    }

    /// F3: the death timer brings the body back — a fresh handle, the old one
    /// dead — and the camera snaps to it in the same frame, no easing.
    #[test]
    fn respawn_snaps_camera() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.third_person = true;
        w.camera.boom = CAM_DISTANCE_M / w.params.r_meters;
        // die far from the spawn chain, so the snap is unmistakable
        let d = 200.0 / w.params.r_meters;
        let dir = snorm(&tangent_at(&w.player.pos(), &[0.0, 1.0, 0.0, 0.0]));
        let q = lin(&w.player.pos(), d.cosh(), &dir, d.sinh());
        let mut at = Position::new(w.player.cell, q);
        at.rechart();
        w.teleport_to(at);
        w.drain_events();
        let old = w.engine.body;
        w.enqueue(Command::Damage {
            e: old,
            amount: 1e9,
        });
        w.update(1.0 / 60.0, &f);
        assert!(matches!(w.life, Life::Dead { .. }));
        let death_at = match w.life {
            Life::Dead { at, .. } => at,
            Life::Alive => unreachable!(),
        };
        // past RESPAWN_DELAY_S of engine ticks the body respawns on its own
        let due = w.engine_tick() + (RESPAWN_DELAY_S / TICK_S).ceil() as u64;
        run_until(&mut w, f, 60, |w| w.engine_tick() > due);
        assert!(!w.is_dead(), "the body did not respawn");
        assert_ne!(w.engine.body, old, "the respawn reused the old handle");
        assert!(!w.engine.store.alive(old), "the old handle is still alive");
        // the snap is exact, not eased: in the same frame the camera sits at
        // the third-person boom pose around the new body
        let r_m = w.params.r_meters;
        let d = w
            .camera
            .frame
            .pos()
            .dist(&Position::new(w.player.cell, w.player.pos()))
            * r_m;
        assert!(
            d > CAM_MIN_M && d < CAM_DISTANCE_M + CAM_PIVOT_M + 0.1,
            "the camera did not snap to the body: {d:.2} m"
        );
        // and it left the death point behind, not drifted near it
        let dd = w.camera.frame.pos().dist(&death_at) * r_m;
        assert!(
            dd > 50.0,
            "the camera is still at the death point: {dd:.1} m"
        );
        // first person: the snap puts the camera on the body's eyes (0.1 m)
        // in the same frame — no easing
        w.third_person = false;
        w.enqueue(Command::Damage {
            e: w.engine.body,
            amount: 1e9,
        });
        w.update(1.0 / 60.0, &f);
        assert!(matches!(w.life, Life::Dead { .. }));
        w.update(
            1.0 / 60.0,
            &FrameInput {
                respawn: true,
                ..Default::default()
            },
        );
        assert!(!w.is_dead(), "the respawn key did not bring the body back");
        let d = w
            .camera
            .frame
            .pos()
            .dist(&Position::new(w.player.cell, w.player.pos()))
            * r_m;
        assert!(d < 0.1, "the first-person snap is {d:.2} m off the body");
    }

    /// F3: after a respawn the old body handle is stale — damage through it is
    /// inert — and the fresh handle takes the hits.
    #[test]
    fn stale_body_handle_is_inert() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        let old = w.engine.body;
        w.enqueue(Command::Damage {
            e: old,
            amount: 1e9,
        });
        w.update(1.0 / 60.0, &f);
        assert!(w.is_dead(), "the body did not die");
        // the respawn key brings a fresh body back
        w.update(
            1.0 / 60.0,
            &FrameInput {
                respawn: true,
                ..Default::default()
            },
        );
        assert!(!w.is_dead(), "the respawn key did not bring the body back");
        assert_ne!(w.engine.body, old, "the respawn reused the old handle");
        // damage through the stale handle: inert, the new body untouched —
        // and the fresh body activates on the same pass
        w.drain_events();
        w.enqueue(Command::Damage {
            e: old,
            amount: 1e9,
        });
        w.update(1.0 / 60.0, &f);
        assert!(!w.is_dead(), "the stale handle killed the new body");
        assert_eq!(
            w.engine.store.health(w.engine.body),
            Some(h3_engine::entities::SPAWN_HEALTH)
        );
        // the fresh handle kills
        w.enqueue(Command::Damage {
            e: w.engine.body,
            amount: 1e9,
        });
        w.update(1.0 / 60.0, &f);
        assert!(w.is_dead(), "the fresh handle did not kill");
    }

    /// F4: the same scripted scenario — a spawn, a damage and a dig, each
    /// keyed on engine ticks — fingerprints the same at frame dt 1/30 (two
    /// ticks per frame) and 1/120 (one tick every two frames): commands fire
    /// on engine ticks, physics advances in fixed 1/120 s substeps, and the
    /// streamer is synced after every frame, so the frame rate only changes
    /// how many ticks a frame carries, not what the ticks do.
    #[test]
    fn scenario_fingerprint_is_frame_rate_independent() {
        // Both runs must begin from one settled world, on a field that stops
        // changing. Two things couple the field to the wall clock: the drop to
        // the ground, during which each frame's physics collides against the
        // snapshot from the last sync, and the streamer's solid generation,
        // which is capped per step — so the indexed solids (and with them the
        // collision field and the gravity sources) at the moment of landing
        // depend on how loaded the machine is, enough to straddle the digest's
        // 1 mm quantisation step on a slope that never quite stops sliding.
        // So freeze the body at the spawn (time scale 0) and stream until every
        // candidate solid is generated and indexed: the fall below covers only
        // 0.025 R, well inside the distance that would re-cast the candidates,
        // so it lands on that one static field, at a deterministic tick. The
        // scenario is then the only frame-rate variable. Every frame ends with
        // the scenario runner's streamer sync, so the field is rebuilt from the
        // body's position, not the streamer's wall-clock: two runs of one script
        // agree. The scenario is inert to the one-tick lag a frame rate adds
        // between noticing a queued command and its due tick applying it — the
        // spawn is static, the damage a fixed amount, the dig a 1 cm scoop —
        // and the field is static while the body slides, so identical substeps
        // give an identical hash.
        fn scenario(dt: f64) -> (u64, u64) {
            let mut w = World::new(params());
            let f = FrameInput::default();
            // Freeze at the spawn and stream the field to a complete, static
            // state before the body moves.
            w.time_scale = 0.0;
            let mut frames = 0;
            while !(w.stats.candidates > 0 && w.stats.solids >= w.stats.candidates) && frames < 4000
            {
                w.update(1.0 / 60.0, &f);
                w.sync_streamer();
                upload_all(&mut w);
                std::thread::sleep(Duration::from_millis(1));
                frames += 1;
            }
            assert!(
                w.stats.candidates > 0 && w.stats.solids >= w.stats.candidates,
                "the field never finished streaming: {:?}",
                w.stats
            );
            // Release the fall onto the static field; it is tick-driven, so the
            // landing is deterministic.
            w.time_scale = 1.0;
            let mut frames = 0;
            while !w.player.grounded && frames < 7200 {
                w.update(1.0 / 60.0, &f);
                w.sync_streamer();
                frames += 1;
            }
            assert!(w.player.grounded, "the body never settled: {:?}", w.stats);
            let base = w.engine_tick();
            let mut spawned = false;
            let mut damaged = false;
            let mut dug = false;
            for _ in 0..20000 {
                let t = w.engine_tick();
                if t >= base + 30 && !spawned {
                    let at = Position::new(w.player.cell, w.player.pos());
                    w.enqueue(Command::Spawn { kind: 9, at });
                    spawned = true;
                }
                if t >= base + 60 && !damaged {
                    w.enqueue(Command::Damage {
                        e: w.player_entity(),
                        amount: 5.0,
                    });
                    damaged = true;
                }
                if t >= base + 90 && !dug {
                    let at = Position::new(w.player.cell, w.player.pos());
                    w.enqueue(Command::Dig { at, radius: 0.01 });
                    dug = true;
                }
                if t >= base + 400 {
                    break;
                }
                w.update(dt, &f);
                w.sync_streamer();
            }
            assert_eq!(
                w.engine_tick(),
                base + 400,
                "the run did not reach the end tick"
            );
            (w.fingerprint(), base)
        }
        let (slow, slow_base) = scenario(1.0 / 30.0);
        let (fast, fast_base) = scenario(1.0 / 120.0);
        assert_eq!(
            slow_base, fast_base,
            "the two runs settled on different ticks"
        );
        assert_eq!(slow, fast, "the same scenario diverged across frame rates");
    }

    /// F4: `time 0` freezes the world — no ticks, the body does not move —
    /// while the camera keeps its mode and still answers the mouse.
    #[test]
    fn time_zero_freezes_the_world_but_not_the_camera() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        assert_eq!(crate::console::run(&mut w, "time 0"), "time scale 0");
        let body = w.player.pos();
        let tick = w.engine_tick();
        let view_before = w.view();
        let mut look = f;
        look.player.yaw = 0.05;
        look.player.pitch = 0.02;
        run(&mut w, 60, look);
        assert_eq!(w.player.pos(), body, "the frozen body moved");
        assert_eq!(w.engine_tick(), tick, "the frozen world ticked");
        assert!(
            matches!(w.camera.mode, CamMode::Follow),
            "time 0 changed the camera mode: {:?}",
            w.camera.mode
        );
        assert_ne!(
            w.view(),
            view_before,
            "mouse look did not turn the frozen view"
        );
    }

    /// F4: at `time 0` the spectator still flies — the camera moves on the
    /// real dt while the frozen body does not — and leaving snaps it back to
    /// the body in the same frame, in Follow.
    #[test]
    fn time_zero_spectator_flies_and_lands() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        assert_eq!(crate::console::run(&mut w, "time 0"), "time scale 0");
        assert!(w.toggle_spectator(), "spectator should turn on");
        let body = w.player.pos();
        let tick = w.engine_tick();
        let before = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
        let mut fly = f;
        fly.player.forward = 1.0;
        run(&mut w, 60, fly);
        let after = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
        assert!(
            after.dist(&before) > 1.0 / w.params.r_meters,
            "the spectator camera did not fly: {}",
            after.dist(&before) * w.params.r_meters
        );
        assert_eq!(
            w.player.pos(),
            body,
            "the frozen body moved while spectating"
        );
        assert_eq!(
            w.engine_tick(),
            tick,
            "the frozen world ticked while spectating"
        );
        assert!(!w.toggle_spectator(), "spectator should turn off");
        // the camera is back at the body in the same frame, in Follow
        let cam = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
        assert!(
            cam.dist(&Position::new(w.player.cell, w.player.pos())) < 0.1 / w.params.r_meters,
            "leaving spectator did not land on the body"
        );
        assert!(
            matches!(w.camera.mode, CamMode::Follow),
            "leaving spectator gave {:?}",
            w.camera.mode
        );
    }

    /// F4: spectator survives death — leaving it then lands on the death
    /// point in Spectate, not Follow.
    #[test]
    fn spectator_leaves_into_spectate_after_death() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        assert!(w.toggle_spectator(), "spectator should turn on");
        w.enqueue(Command::Damage {
            e: w.engine.body,
            amount: 1e9,
        });
        w.update(1.0 / 60.0, &f);
        assert!(
            matches!(w.life, Life::Dead { .. }),
            "the body did not die: {:?}",
            w.life
        );
        assert!(
            matches!(w.camera.mode, CamMode::Spectator { .. }),
            "death should not leave the spectator mode: {:?}",
            w.camera.mode
        );
        assert!(!w.toggle_spectator(), "spectator should turn off");
        match w.camera.mode {
            CamMode::Spectate { at } => {
                let cam = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
                assert!(
                    cam.dist(&at) < 0.1 / w.params.r_meters,
                    "leaving spectator after death did not land on the death point"
                );
            }
            ref m => panic!("leaving spectator after death gave {m:?}"),
        }
    }

    /// F4: the camera's follow lag eases in real time — `time 0.25` slows the
    /// world, not the eyes: the lag converges in the same real time as at
    /// `time 1`.
    #[test]
    fn camera_lag_converges_in_real_time_not_world_time() {
        let lag_angle = |scale: f64| {
            let mut w = World::new(params());
            let f = FrameInput::default();
            run_until(&mut w, f, 60, |w| w.player.grounded);
            w.third_person = true;
            // let the body's "up" settle against gravity, so the only turn
            // left is the lag set below
            run(&mut w, 120, f);
            w.camera.lag = rot([0.0, 1.0, 0.0], 1.0);
            w.time_scale = scale;
            // two real seconds of easing, at either time scale
            run(&mut w, 60, f);
            rot_axis_angle(&w.camera.lag).1
        };
        let slow = lag_angle(0.25);
        let fast = lag_angle(1.0);
        // two real seconds of easing: the lag must reach exp(-CAM_FOLLOW·2)
        // at either time scale — the world slows, the eyes do not
        let predicted = (-crate::camera::CAM_FOLLOW * 2.0).exp();
        assert!(
            (slow - predicted).abs() < 1e-3,
            "the lag at time 0.25 did not converge in two real seconds: {slow} vs {predicted}"
        );
        assert!(
            (fast - predicted).abs() < 1e-3,
            "the lag at time 1 did not converge in two real seconds: {fast} vs {predicted}"
        );
    }

    /// T4: moving the player across a cell boundary yields area events. The
    /// camera rides on the body, so it moves with it — as a respawn snap does.
    #[test]
    fn crossing_a_cell_boundary_reports_area_changes() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        // burn the first tick's interest burst
        w.drain_events();
        // teleport one cell over, the way a respawn would move the entities
        let c = Cell::new(w.player.cell.i + 1, w.player.cell.j, w.player.cell.k);
        w.player.cell = c;
        w.player.frame.set_col(3, &to_h(0.5, 0.5, 1.5));
        let at = Position::new(w.player.cell, w.player.pos());
        w.engine.store.set_pos(w.engine.body, at);
        w.engine.spatial.move_to(w.engine.body, at);
        // the camera follows the body: move it too, as the respawn snap does
        w.camera.frame.cell = c;
        w.camera.frame.m.set_col(3, &to_h(0.5, 0.5, 1.5));
        let cat = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
        w.engine.store.set_pos(w.engine.camera, cat);
        w.engine.spatial.move_to(w.engine.camera, cat);
        w.update(1.0 / 60.0, &f);
        let ev = w.drain_events();
        assert!(
            ev.iter().any(|e| matches!(e, Event::AreaLoaded { .. })),
            "no AreaLoaded: {ev:?}"
        );
        assert!(
            ev.iter().any(|e| matches!(e, Event::AreaUnloaded { .. })),
            "no AreaUnloaded: {ev:?}"
        );
        // and the next update, with the player still, churns nothing
        let ev = w.drain_events();
        assert!(
            ev.iter()
                .all(|e| matches!(e, Event::AreaLoaded { .. } | Event::AreaUnloaded { .. })),
            "unexpected events: {ev:?}"
        );
    }
    // ------------------------------------------------------------- F2 tests

    /// Whether the cell containing the point `d` R from the player, along the
    /// tangent at angle `th`, is in the player's interest region.
    fn cell_at_is_loaded(w: &World, d: f64, th: f64) -> bool {
        let p0 = w.player.pos();
        let dir = snorm(&tangent_at(&p0, &[th.cos(), th.sin(), 0.0, 0.0]));
        let q = lin(&p0, d.cosh(), &dir, d.sinh());
        let mut at = Position::new(w.player.cell, q);
        at.rechart();
        w.engine.interest.contains(at.cell)
    }

    /// The first tangent angle (of 64 around the player's up) whose cell at
    /// `d` R is in the player's interest region. Cells are large on the
    /// hyperbolic plane, so only some directions qualify; the rest are the
    /// material for `entity_in_an_unloaded_cell_is_dormant`.
    fn loaded_direction_at(w: &World, d: f64) -> f64 {
        for i in 0..64 {
            let th = i as f64 * std::f64::consts::TAU / 64.0;
            if cell_at_is_loaded(w, d, th) {
                return th;
            }
        }
        panic!("no loaded direction at {d} R");
    }

    /// The first tangent angle whose cell at `d` R is *not* in the player's
    /// interest region.
    fn unloaded_direction_at(w: &World, d: f64) -> f64 {
        for i in 0..64 {
            let th = i as f64 * std::f64::consts::TAU / 64.0;
            if !cell_at_is_loaded(w, d, th) {
                return th;
            }
        }
        panic!("every direction at {d} R is loaded");
    }

    /// Spawn a `kind` entity `d` R from the player along the tangent at angle
    /// `th`, run one tick (so the spawn and the activation pass both run), and
    /// return its handle.
    fn spawn_at(w: &mut World, f: &FrameInput, kind: u32, d: f64, th: f64) -> Entity {
        let p0 = w.player.pos();
        let dir = snorm(&tangent_at(&p0, &[th.cos(), th.sin(), 0.0, 0.0]));
        let q = lin(&p0, d.cosh(), &dir, d.sinh());
        let mut at = Position::new(w.player.cell, q);
        at.rechart();
        w.enqueue(Command::Spawn { kind, at });
        w.update(1.0 / 60.0, f);
        let mut found = None;
        w.engine.store.each(&mut |x| {
            if w.engine.store.kind(x) == Some(kind) {
                found = Some(x);
            }
        });
        found.expect("no entity of that kind")
    }

    /// The distance (R) from entity `e` to the player, measured at the player's
    /// current position — the anchor `update_active` decides with.
    fn dist_to_player(w: &World, e: Entity) -> f64 {
        w.engine
            .store
            .pos(e)
            .unwrap()
            .dist(&Position::new(w.player.cell, w.player.pos()))
    }

    /// F2: an entity spawned 1 R away is active after one `update`, and its
    /// cell is in the interest set.
    #[test]
    fn entity_spawned_one_radius_away_is_active() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.drain_events();
        let th = loaded_direction_at(&w, 1.0);
        let e = spawn_at(&mut w, &f, 9, 1.0, th);
        assert!(
            w.engine.store.is_active(e),
            "an entity 1 R away should be active"
        );
        // its cell is in the interest set: an active entity holds its own
        let pos = w.engine.store.pos(e).unwrap();
        let (cell, _) = locate(pos.cell, &pos.p);
        assert!(w.engine.interest.contains(cell));
        // and the activation was reported
        let ev = w.drain_events();
        assert!(ev.contains(&Event::Activated { e }), "no Activated: {ev:?}");
    }

    /// F2: an entity spawned 3 R away is dormant: nothing around it loads, its
    /// position does not change over 60 ticks, and it never activates by itself.
    #[test]
    fn entity_spawned_three_radii_away_is_dormant() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.drain_events();
        let e = spawn_at(&mut w, &f, 9, 3.0, 0.7);
        assert!(
            !w.engine.store.is_active(e),
            "an entity 3 R away should be dormant"
        );
        let pos = w.engine.store.pos(e).unwrap();
        let (cell, _) = locate(pos.cell, &pos.p);
        // no `AreaLoaded` for its surroundings: not on the spawn tick ...
        for ev in w.drain_events() {
            if let Event::AreaLoaded { cell: c } = ev {
                assert_ne!(c, cell, "loaded around a dormant entity");
            }
        }
        // ... and not over 60 ticks: the position does not change (no system
        // moves a dormant entity), and it does not activate.
        for _ in 0..60 {
            w.update(1.0 / 60.0, &f);
            for ev in w.drain_events() {
                if let Event::AreaLoaded { cell: c } = ev {
                    assert_ne!(c, cell, "loaded around a dormant entity");
                }
            }
        }
        assert!(!w.engine.store.is_active(e), "activated by itself");
        let pos1 = w.engine.store.pos(e).unwrap();
        assert!(
            pos.dist(&pos1) < 1e-6,
            "a dormant entity moved: {pos:?} -> {pos1:?}"
        );
        assert!(!w.engine.interest.contains(cell), "its cell was loaded");
    }

    /// F2: walking the body toward a dormant entity activates it at ≤ 2 R (an
    /// `Activated` event).
    #[test]
    fn walking_toward_activates_a_dormant_entity() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.drain_events();
        let e = spawn_at(&mut w, &f, 9, 3.0, 0.7);
        assert!(!w.engine.store.is_active(e));
        w.drain_events();
        // Walk the body toward it along the geodesic, teleporting in 0.1 R
        // steps and syncing the streamer each step (the harness's teleport
        // pattern). The decision anchor is the player position before the
        // tick's physics, so measure the distance before each `update`.
        let target = w.engine.store.pos(e).unwrap();
        let back = snorm(&toward(&target.p, &w.player.pos()));
        let mut activated_at = None;
        for step in 1..=28 {
            let remain = 3.0 - 0.1 * step as f64; // 2.9 .. 0.2
            let q = lin(&target.p, remain.cosh(), &back, remain.sinh());
            let mut at = Position::new(target.cell, q);
            at.rechart();
            w.teleport_to(at);
            w.sync_streamer();
            let d_before = dist_to_player(&w, e);
            w.update(1.0 / 60.0, &f);
            let ev = w.drain_events();
            if ev.contains(&Event::Activated { e }) {
                activated_at = Some(d_before);
                break;
            }
        }
        let d = activated_at.expect("walking to 0.2 R never activated it");
        assert!(d <= ACTIVE_RADIUS, "activated at {d} R, past ACTIVE_RADIUS");
    }

    /// F2: walking away keeps an active entity active until > 2.2 R, then
    /// `Dormant` — and no flapping: oscillating ±0.05 R around 2.1 R emits no
    /// activation events at all.
    #[test]
    fn walking_away_keeps_active_until_dormant_radius() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.drain_events();
        // spawn 0.5 R away in a loaded direction: active at once
        let th = loaded_direction_at(&w, 0.5);
        let e = spawn_at(&mut w, &f, 9, 0.5, th);
        assert!(w.engine.store.is_active(e));
        w.drain_events();
        let target = w.engine.store.pos(e).unwrap();
        let back = snorm(&toward(&target.p, &w.player.pos()));
        let walk = |w: &mut World, remain: f64| {
            let q = lin(&target.p, remain.cosh(), &back, remain.sinh());
            let mut at = Position::new(target.cell, q);
            at.rechart();
            w.teleport_to(at);
            w.sync_streamer();
        };
        // walk out to 2.1 R: the entity stays active the whole way — its cell
        // stays loaded because it holds its own cell, even after the player's
        // own region leaves it behind
        for step in 1..=16 {
            let remain = 0.5 + 0.1 * step as f64; // 0.6 .. 2.1
            walk(&mut w, remain);
            w.update(1.0 / 60.0, &f);
            let ev = w.drain_events();
            assert!(
                !ev.contains(&Event::Dormant { e }),
                "went dormant at {remain} R, inside DORMANT_RADIUS: {ev:?}"
            );
            assert!(w.engine.store.is_active(e), "not active at {remain} R");
        }
        // oscillate ±0.05 R around 2.1 R: no activation events, still active
        for &off in &[-0.05f64, 0.05, -0.05, 0.05, -0.05] {
            let remain = 2.1 + off;
            walk(&mut w, remain);
            w.update(1.0 / 60.0, &f);
            let ev = w.drain_events();
            assert!(
                ev.iter()
                    .all(|ev| !matches!(ev, Event::Activated { .. } | Event::Dormant { .. })),
                "flapped at {remain} R: {ev:?}"
            );
            assert!(
                w.engine.store.is_active(e),
                "not active while oscillating at {remain} R"
            );
        }
        // now walk past 2.2 R: dormant, and only there
        let mut dormant_at = None;
        for step in 1..=8 {
            let remain = 2.15 + 0.1 * step as f64; // 2.25 .. 2.95
            walk(&mut w, remain);
            let d_before = dist_to_player(&w, e);
            w.update(1.0 / 60.0, &f);
            let ev = w.drain_events();
            if ev.contains(&Event::Dormant { e }) {
                dormant_at = Some(d_before);
                break;
            }
            assert!(w.engine.store.is_active(e), "not active at {remain} R");
        }
        let d = dormant_at.expect("walking away never went dormant");
        assert!(
            d > DORMANT_RADIUS,
            "went dormant at {d} R, inside DORMANT_RADIUS"
        );
    }

    /// F2: an entity at 1 R in a cell that is *not* loaded is dormant — the
    /// distance rule alone does not activate it. (The plan's "shrink
    /// `SNAP_FIELD_RADIUS`" made concrete: `loaded` reads the interest set, so
    /// a direction whose cell at 1 R is outside the player's region is enough.)
    #[test]
    fn entity_in_an_unloaded_cell_is_dormant() {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.drain_events();
        let th = unloaded_direction_at(&w, 1.0);
        let e = spawn_at(&mut w, &f, 9, 1.0, th);
        assert!(
            !w.engine.store.is_active(e),
            "an entity at 1 R in an unloaded cell went active"
        );
        // and it stays dormant: 60 ticks change nothing
        let p0 = w.engine.store.pos(e).unwrap();
        for _ in 0..60 {
            w.update(1.0 / 60.0, &f);
        }
        w.drain_events();
        assert!(!w.engine.store.is_active(e), "activated by itself");
        let p1 = w.engine.store.pos(e).unwrap();
        assert!(p0.dist(&p1) < 1e-6, "a dormant entity moved");
    }
}

#[cfg(test)]
mod m1_review_tests;

/// Headless probe: fly fast through the world and report the main thread's frame time.
pub mod probes {
    use super::*;

    pub fn fast_flight_main_thread() -> Vec<(String, f64)> {
        let mut w = World::new(WorldParams::default());
        let mut f = FrameInput {
            brush_scale: 1.0,
            ..Default::default()
        };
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
            upload_all(&mut w);
            let ms = a.elapsed().as_secs_f64() * 1000.0;
            worst = worst.max(ms);
            total += ms;
            n += 1;
            if n % 300 == 0 && std::env::var_os("H3_PROBE_VERBOSE").is_some() {
                eprintln!(
                    "{:>5.1}s home {:.0} m {:?}",
                    t.elapsed().as_secs_f64(),
                    w.player.home_distance() * 1000.0,
                    w.stats
                );
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        let mean = total / n as f64;
        eprintln!("main thread: mean {mean:.2} ms, worst {worst:.2} ms over {n} frames");
        vec![
            ("mean_ms".into(), mean),
            ("worst_ms".into(), worst),
            ("frames".into(), n as f64),
            ("seconds".into(), t.elapsed().as_secs_f64()),
            ("home_m".into(), w.player.home_distance() * 1000.0),
        ]
    }
}

#[cfg(test)]
mod ignored_probes {
    #[test]
    #[ignore]
    fn probe_fast_flight_main_thread() {
        super::probes::fast_flight_main_thread();
    }
}
