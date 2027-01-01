//! The running world, as the game's main thread sees it: the player, physics, edits
//! and saves. Everything slower (solids, terrain meshes, level of detail) happens on
//! the streamer thread (`stream.rs`); this side only exchanges messages with it, so a
//! frame never waits on terrain work.

pub mod creatures;
mod field;
pub mod fights;
mod heat;
pub mod items;
pub mod kinds;
pub mod lights;
mod minds;
pub mod mods;
mod placing;
mod saving;
pub mod spells;
pub mod survival;

use crate::camera::{CamMode, Camera, CAM_PAD_M};
use crate::edits::{self, EditLayer, EditMode, EditOp, Lamp};
use crate::frame::{Frame, Position};
use crate::gravity::GravityModifier;
use crate::helpers::Helpers;
use crate::lorentz::*;
use crate::materials::{self, Tally};
use crate::mesh::MeshData;
use crate::params::*;
use crate::places::{Older, Places};
use crate::player::{FieldQuery, Input, Mode, Player};
use crate::solid::spawn_slot;
use crate::stream::{Cmd, Out, Snapshot, StreamStats, Streamer, Yield};
pub use crate::stream::{Draw, MeshEvent, MeshKind, Order};
use crate::testworld::TestWorld;
use crate::tiling::*;
use crate::tree::first_limb;
pub use creatures::Shown;
pub use field::OwnedField;
use field::{refresh_grid, GridCache, Ground, SnapField};
use h3_engine::commands::{Command, CommandQueue};
pub use h3_engine::entities::Entity;
use h3_engine::entities::Store;
use h3_engine::events::{Event, EventBus, RejectReason};
use h3_engine::interest::Interest;
use h3_engine::query::TerrainQuery;
use h3_engine::replay::Replay;
use h3_engine::spatial::SpatialHash;
use h3_engine::tick::{Clock, MAX_TICKS, TICK_S};
pub use h3_sim::walker::FootState;
use h3_space::local::LocalFrame;
pub use kinds::{
    kind_named, Kind, KINDS, KIND_BEETLE, KIND_CENTIPEDE, KIND_FEEDER, KIND_MAYFLY, KIND_SPIDER,
    KIND_THREADLING, KIND_WEAVER,
};
pub use lights::{Glow, Light, LAMP_COLOR, LAMP_RANGE_M};
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInput {
    pub player: Input,
    pub dig: bool,
    pub fill: bool,
    /// Multiplies the radius of the spell in your hand (from the mouse wheel), with
    /// free building.
    pub brush_scale: f64,
    pub set_home: bool,
    /// Go back to the spawn; while you are dead, home at once.
    pub respawn: bool,
    /// Cast bolts, as long as it is held.
    pub cast: bool,
    pub toggle_headlamp: bool,
    /// Place a lamp at the brush target, or remove the one already there.
    pub toggle_lamp: bool,
    /// Take the lamp you look at, or put down the one you hold.
    pub carry_lamp: bool,
    /// Put the sun where you look, or back in its place when you look at it.
    pub move_sun: bool,
    /// Scripts only (the key is read by the front end): toggle the collision view.
    pub toggle_collision_view: bool,
}

/// Mesh ids at and above this belong to the collision debug view.
const DEBUG_ID_BASE: u64 = 1 << 61;
/// Collision view: half the width of the cube meshed around you, its sample spacing,
/// and how far you move before it is meshed again (m).
const DEBUG_HALF_M: f64 = 14.0;
const DEBUG_STEP_M: f64 = 0.4;
const DEBUG_MOVE_M: f64 = 3.0;

/// Digging and filling work like Astroneer's terrain tool: while the button is
/// held it takes (or adds) a shallow round scoop at the reticle every so many ticks,
/// more of them where the ground is hard ([`materials::Material::ticks`])...
const FILL_TICKS: u64 = 5;
/// ...no more than this many ahead of the streamer: about a second of digging, so a hole
/// is never far behind the hand, and saving, which waits for it, never waits long.
const MOST_UNPAID: usize = 12;
/// ...each one cutting this deep (m) at the center unless the spell says otherwise, so
/// the surface gives way gradually and smoothly where you aim (~4 m/s).
const SCULPT_BITE_M: f64 = 0.35;
/// The scoop is the cap of a ball this many times the brush radius.
const SCULPT_BALL: f64 = 1.0;
/// How far away (m) you can put a lamp.
const REACH_M: f64 = 40.0;
/// Below this distance (m) the third-person camera is too close to you and your
/// own body is hidden (the camera rules live in [`crate::camera`]).
const AVATAR_HIDE_M: f64 = 1.2;

/// How long (s) the comfort vignette takes to fade.
const COMFORT_FADE_S: f64 = 0.7;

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

/// The collision debug view's state: its mesh on screen and the one being made.
#[derive(Default)]
struct DebugView {
    making: Option<Receiver<(Cell, MeshData)>>,
    helpers: Helpers,
    shown: Option<(u64, Cell)>,
    from: Option<(Cell, V4)>,
    key: (usize, usize),
    next_id: u64,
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
/// The most ticks the body waits for the ground after a jump.
const HOLD_TICKS: u32 = 600;
/// Physics steps of the body in one tick.
const BODY_STEPS: usize = 2;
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

/// A body's frame `height` (R) from `p` in the direction `up`, looking along `ahead`.
fn standing(p: &V4, up: &V4, ahead: &V4, height: f64) -> M4 {
    let at = exp_map(p, up, height);
    let up = lin(p, height.sinh(), up, height.cosh());
    let back = scale(ahead, -1.0);
    let right = complete_basis(&at, &[up, back])[2];
    let mut f = M4::from_cols([right, up, back, at]);
    if f.det() < 0.0 {
        f.set_col(0, &scale(&right, -1.0));
    }
    reorth(&mut f);
    f
}

/// What came back from a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loaded {
    Whole,
    /// Whole, but from before the newest trees and from before saves knew where you had
    /// been: some places you only passed through may have other trees now.
    NewTrees,
    /// Who was where is damaged; the terrain, edits and lamps are not.
    TerrainOnly,
}

/// The parameters a `SetParam` command may change, with the values that make a
/// world: outside them it hangs, falls apart or fills with NaN.
pub const PARAM_RANGES: [(&str, f64, f64); 10] = [
    ("r_meters", 20.0, 10_000.0),
    ("surface_g", 0.0, 100.0),
    ("grav_scale", -10.0, 10.0),
    ("girth", 0.02, 0.6),
    ("view", 0.5, 6.0),
    ("detail", 0.0003, 0.02),
    ("voxel_range", 0.1, 2.0),
    ("voxel_m", 0.25, 32.0),
    ("see_through", 0.0, 1.0),
    ("time_scale", 0.0, MAX_TIME_SCALE),
];
/// The fastest the world runs.
pub const MAX_TIME_SCALE: f64 = 8.0;

/// The kernel's state: a fixed-tick clock, the entity store and its spatial
/// index, interest tickets, and the command queue and event bus between the
/// front end and the tick. The world flushes the queue at tick boundaries;
/// with an empty queue nothing here changes any behaviour.
#[derive(Default)]
struct Engine {
    clock: Clock,
    /// The tick being worked on: the clock counts all of a frame's ticks at once.
    now: u64,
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
    /// None in a sandbox.
    pub survival: Option<survival::Survival>,
    /// Whether this is a living tree: `survival` is on loan while it is being worked on.
    in_tree: bool,
    /// What you built with Construct, and what it pulls with in the chart of `snap.center`.
    bridges: Vec<survival::wand::Bridge>,
    bridge_caps: Vec<crate::solid::Capsule>,
    /// What moves the body besides its feet.
    moved: survival::Moved,
    /// What stands in your way near you: its foot, how wide it is and how high (m).
    walls: Vec<(Position, f64, f64)>,
    pub params: WorldParams,
    pub player: Player,
    /// How many times as fast as usual you move (see `Player::pace`).
    pub pace: f64,
    /// Global scale on terrain gravity; spells and the console set it.
    pub grav_mod: GravityModifier,
    /// Scales `dt` at the top of `update` (the console's `time` command);
    /// 1.0 is normal speed, small values slow or freeze the world.
    pub time_scale: f64,
    /// A menu covers the world: it stands still, whatever its time scale.
    pub held: bool,
    /// Whether spiders come by themselves, among the trees.
    pub wild: bool,
    fights: fights::Fights,
    beacon: Option<fights::Beacon>,
    /// Ticks the body still waits, at most, for the ground around it to load.
    hold: u32,
    /// Stand it upright when it has.
    righting: bool,
    engine: Engine,
    creatures: creatures::Creatures,
    minds: minds::Minds,
    edits: EditLayer,
    /// Where you have been in this world.
    been: Places,
    /// The same for those you made with other settings since you loaded or started: with
    /// the old settings back, the old trees are back too.
    been_elsewhere: Vec<((u32, Rules), Places)>,
    snap: Arc<Snapshot>,
    tx: Sender<Cmd>,
    rx: Receiver<Out>,
    /// How many times the streamer was told to start over (`Out::epoch`).
    epoch: u64,
    /// How many times it got a new list of edits (`Out::edit_gen`).
    edit_gen: u64,
    thread: Option<std::thread::JoinHandle<()>>,
    sent_params: WorldParams,
    /// What your hand does until the next tick (dig or fill, and the brush in metres),
    /// and the tick of the last scoop.
    digging: Option<(bool, f64)>,
    /// When the last scoop was taken, and how many ticks it takes.
    last_scoop: Option<(u64, u64)>,
    /// Digging and filling as if you knew every spell, in any size.
    pub free_building: bool,
    /// The digging spells you know.
    spells: spells::Spells,
    /// What lies on the ground and what you carry.
    items: items::Items,
    pub headlamp: bool,
    lights: lights::Lights,
    stream_draws: Vec<Draw>,
    stream_stats: StreamStats,
    grid: RefCell<GridCache>,
    /// The currents around you, looked up once in a while.
    listed: RefCell<survival::currents::Listed>,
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
    /// Where the body was a tick ago, and where it is on screen: between the two.
    last: Frame,
    shown: Frame,
    /// Keys that act once, pressed since the last tick.
    pressed: Input,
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

/// A frame for everything `respawn` is about to place.
fn spawn_frame() -> Frame {
    Frame {
        cell: spawn_slot(),
        m: M4::IDENTITY,
    }
}

impl World {
    /// The engine's fixed-tick count: the scenario runner fingerprints against it.
    pub fn engine_tick(&self) -> u64 {
        self.engine.clock.tick()
    }
    /// Deterministic fingerprint of the entity store at the current tick: two
    /// runs of the same scenario agree iff the worlds agreed all along. The camera is
    /// left out: it moves by the frame, not by the tick.
    pub fn fingerprint(&self) -> u64 {
        Replay::fingerprint_of(self.engine.clock.tick(), &self.engine.store, |e| {
            e != self.engine.camera
        })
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
            survival: None,
            in_tree: false,
            bridges: vec![],
            bridge_caps: vec![],
            moved: Default::default(),
            walls: vec![],
            sent_params: params.clone(),
            params,
            player: Player::new(spawn_slot(), M4::IDENTITY),
            pace: 1.0,
            grav_mod: GravityModifier::default(),
            time_scale: 1.0,
            held: false,
            wild: false,
            fights: fights::Fights::at(0),
            beacon: None,
            hold: 0,
            righting: false,
            engine: Engine::default(),
            creatures: creatures::Creatures::default(),
            minds: minds::Minds::default(),
            edits: EditLayer::default(),
            been: Places::default(),
            been_elsewhere: vec![],
            snap: Arc::new(Snapshot::default()),
            tx,
            rx,
            epoch: 0,
            edit_gen: 0,
            thread: Some(thread),
            digging: None,
            last_scoop: None,
            free_building: false,
            spells: spells::Spells::default(),
            items: items::Items::default(),
            // it is night, and the start can be far from any fruit
            headlamp: true,
            lights: lights::Lights::default(),
            stream_draws: vec![],
            stream_stats: StreamStats::default(),
            grid: RefCell::new(GridCache::default()),
            listed: Default::default(),
            debug_collision: false,
            debug: DebugView::default(),
            events: vec![],
            draws: vec![],
            stats: Stats::default(),
            third_person: false,
            camera: Camera {
                shoulder: false,
                frame: spawn_frame(),
                lag: M4::IDENTITY,
                boom: 0.0,
                drift_s: 0.0,
                mode: CamMode::Follow,
            },
            life: Life::Alive,
            last: spawn_frame(),
            shown: spawn_frame(),
            pressed: Input::default(),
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
        w.start_over();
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
                    // in open sky nothing pulls: gravity is not a sign of ground
                    if snap.complete && snap.fields.contains_key(&self.body_pos().cell) {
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
        // edits outlive a change of the rules, and so does what came of them
        let same_edits = out.edit_gen == self.edit_gen;
        if same_edits && !out.auto_edits.is_empty() {
            // pieces a dig cut loose fall away: they join the edit list (and saves)
            for (_, op) in &out.auto_edits {
                self.edits.push(*op);
                self.items.owe(self.engine.now, items::ALL_OF_IT);
                self.wake_items(op);
            }
            let _ = self.tx.send(Cmd::AutoEdits(out.auto_edits));
        }
        if same_edits {
            for y in out.yields {
                self.items.answer(y);
            }
        }
        if let Some(d) = out.draws {
            self.stream_draws = d;
        }
        if let Some(s) = out.snapshot.filter(|_| current) {
            let elsewhere = s.center != self.snap.center;
            self.snap = s;
            if elsewhere {
                self.place_bridges();
            }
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
            if e != self.engine.body && e != self.engine.camera && self.items.moves(e) {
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
    /// Where your body is.
    pub fn body_pos(&self) -> Position {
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

    /// Where you start: 25 m above the ground, looking along it.
    fn start(&self) -> (Cell, M4) {
        let slot = spawn_slot();
        let params = self.built();
        if self.in_tree && params.test == TestWorld::Default {
            if let Some(there) = self.wake_place(&params) {
                return there;
            }
        }
        let height = 25.0 / self.params.r_meters;
        if params.test.is_whole() {
            // a sphere or a plane passes through the start, level there
            let up = toward(&ORIGIN, &LIGHT);
            let ahead = snorm(&tangent_at(&ORIGIN, &[0.0, 1.0, 0.0, 0.0]));
            return (Cell::default(), standing(&ORIGIN, &up, &ahead, height));
        }
        let ch = first_limb(&params, slot).expect("a tree at the start");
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
        (slot, standing(&p0, &u, &tdir, r + height))
    }

    /// Put the player on the sunlit side of the spawn solid's main chain — and
    /// bring the body back (F3): the old body entity, dead from a fall or
    /// replaced by this call, is freed and a fresh handle takes its place, the
    /// camera snaps to the body, and the streamer follows. Called by the
    /// respawn key and the console's `respawn`. Home stays where it is.
    pub fn respawn(&mut self) {
        let (slot, f) = self.start();
        self.embody(slot, f);
    }

    /// Respawn in a world where you have no home yet: it is here.
    fn start_over(&mut self) {
        self.respawn();
        self.player.set_home();
    }

    /// Come back from the dead, at home.
    fn come_back(&mut self) {
        // upright as far as anyone knows, until the ground there is loaded
        let mut f = self.body_at();
        f.move_to(&Position::new(self.player.home.0, self.player.home.1));
        self.embody(f.cell, f.m);
        self.player.pitch = 0.0;
        self.righting = true;
    }

    /// Put a new body at the place `f` in `slot`'s chart.
    fn embody(&mut self, slot: Cell, f: M4) {
        let mode = self.player.mode;
        let fly = self.player.fly_speed;
        let home = self.player.home;
        self.player = Player::new(slot, f);
        self.player.home = home;
        self.player.mode = mode;
        self.player.fly_speed = fly;
        self.player.pitch = -0.1;
        self.player.rechart();
        // Spectator survives respawn (F4): only the player leaves it, so the
        // camera keeps flying from where it is; anyone else gets the snap.
        if !matches!(self.camera.mode, CamMode::Spectator { .. }) {
            self.camera
                .snap(&self.player, self.params.r_meters, self.third_person);
        }
        self.body_jumped();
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
        // not the clock's tick: that is already at the end of the frame
        self.fights.arrived(self.engine.now);
        self.send_pos();
    }

    /// Put the player at `at` (the console's `teleport`): the body's position,
    /// velocities, grapple, camera and its entity all follow, the way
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
        // Spectator survives teleport (F4): only the player leaves it.
        if !matches!(self.camera.mode, CamMode::Spectator { .. }) {
            self.camera
                .snap(&self.player, self.params.r_meters, self.third_person);
        }
        self.body_jumped();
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
            let pitch = if self.camera.frame.pos().dist(&self.shown.pos()) < DORMANT_RADIUS {
                let up = chart_map(self.shown.cell, self.camera.frame.cell);
                self.camera.pitch_from(&up.apply(&self.shown.m.col(1)))
            } else {
                0.0 // far from where you died: "up" there says nothing here
            };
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
        let speed = crate::player::tuning::FLY_SPEED * self.pace;
        self.camera.spectator(r_m, real_dt, &input.player, speed);
        // clamp to DORMANT_RADIUS from the body: pull back along the geodesic
        let cam = Position::new(self.camera.frame.cell, self.camera.frame.m.col(3));
        let body = Position::new(self.player.cell, self.player.pos());
        let d = cam.dist(&body);
        if d > 2.0 * DORMANT_RADIUS {
            // the body jumped (respawn, teleport): go to it
            self.camera.frame = self.body_at();
            if let CamMode::Spectator { pitch, .. } = &mut self.camera.mode {
                *pitch = 0.0;
            }
        } else if d > DORMANT_RADIUS {
            let cp = self.camera.frame.m.col(3);
            let bp = body.in_chart(self.camera.frame.cell);
            let dir = toward(&cp, &bp);
            let np = exp_map(&cp, &dir, d - DORMANT_RADIUS);
            self.camera
                .frame
                .move_to(&Position::new(self.camera.frame.cell, np));
        }
    }

    /// Rebuild everything generated (after a rules or seed change). Edits stay. Where
    /// other trees grow, home is at their start: the old place may be in empty space.
    pub fn regenerate(&mut self) {
        let other = self.built() != self.params;
        if other {
            // where nobody has been, everything is of the newest version
            let world = |p: &WorldParams| (p.seed, p.rules);
            let known = &mut self.been_elsewhere;
            known.push((world(&self.sent_params), std::mem::take(&mut self.been)));
            if let Some(i) = known.iter().position(|k| k.0 == world(&self.params)) {
                self.been = known.swap_remove(i).1;
            }
            self.params.older = self.been.older(GEN_VERSION);
        }
        let _ = self.tx.send(Cmd::SetParams(self.params.clone()));
        self.sent_params = self.params.clone();
        if other {
            let (slot, f) = self.start();
            let mut there = Player::new(slot, f);
            there.rechart();
            there.set_home();
            self.player.home = there.home;
            // you will come back there, and your digging and lamps are still where they were
            if self.params.test == TestWorld::Default {
                let home = Position::new(there.home.0, there.home.1);
                self.been.visit(home, GEN_VERSION);
                let lamps = self.lamps_to_save();
                saving::visit_works(&mut self.been, GEN_VERSION, &self.edits, &lamps);
            }
            // what walked on them has nothing under its feet
            self.drop_creatures();
            self.fights.wild.clear();
            if self.in_tree {
                // another living tree: you wake up in it with nothing
                self.clear_edits();
                self.survival = Some(survival::Survival::default());
                self.live_here();
                self.embody(there.cell, there.frame);
            }
        }
        let _ = self.tx.send(Cmd::Regenerate);
        self.forget_ground();
    }

    /// Replace the world with a test world (or the default one), drop the edits and
    /// start over at its spawn. `radius_m` is the test cylinder's radius in metres.
    pub fn enter_world(&mut self, test: TestWorld, radius_m: Option<f64>) {
        // a test world is a sandbox
        self.survival = None;
        self.in_tree = false;
        self.camera.shoulder = false;
        self.moved = Default::default();
        self.params.test = test;
        self.params.test_radius = test.radius(radius_m, self.params.r_meters);
        self.clear_edits();
        self.spells = spells::Spells::default();
        self.free_building &= test != TestWorld::Default;
        self.clear_lamps();
        self.sun_back();
        self.drop_creatures();
        self.fights = fights::Fights::at(self.engine.clock.tick());
        self.been = Places::default();
        self.params.older = Older::default();
        self.regenerate();
        self.been_elsewhere.clear();
        self.start_over();
        self.wait_for_ground(Duration::from_secs(30));
    }

    pub fn edits(&self) -> &EditLayer {
        &self.edits
    }
    pub fn save(&mut self) -> Vec<u8> {
        // a save holds every edit, so it must hold what came of them too; a piece that
        // fell off meanwhile is one more edit
        for _ in 0..8 {
            if self.items.unpaid() == 0 {
                break;
            }
            self.sync_streamer();
        }
        self.drop_all_dug();
        self.remember_place();
        let lamps = self.lamps_to_save();
        edits::save(
            &self.built(),
            &self.edits,
            &lamps,
            &self.been,
            &self.save_living(),
        )
    }
    /// Where you are keeps its trees in every later version of the game.
    fn remember_place(&mut self) {
        // test worlds have no trees
        if self.sent_params.test == TestWorld::Default && !self.is_dead() {
            self.been.visit(self.body_pos(), GEN_VERSION);
        }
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
                        order: Order::Now(-2.0),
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
            Some((c, q)) => {
                Position::new(c, q).dist(&Position::new(cell, pos)) > DEBUG_MOVE_M / r_m
            }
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
        self.debug.helpers.run(move || {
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

    /// Load a save: its seed, scale and rules replace the current ones, and you, the
    /// creatures and everything else alive are where they were. Trees near where you had
    /// been grow by the rules of that time, so nothing you know has changed. A save that
    /// can't be read changes nothing.
    ///
    /// If only the part about who was where is damaged, the terrain with all your
    /// digging loads, with all you carried and left on the ground, and you are at the
    /// spawn.
    pub fn load(&mut self, data: &[u8]) -> Result<Loaded, edits::LoadError> {
        let l = edits::load(data)?;
        let (living, kept, damaged) = match saving::read_living(&l.tail) {
            Ok((living, kept)) => (living, kept, false),
            Err(saving::Unread::Newer(v)) => return Err(edits::LoadError::UnsupportedFormat(v)),
            Err(saving::Unread::Damaged(kept)) => (None, kept, true),
        };
        self.been = match &l.places {
            Some(places) => places.clone(),
            None => saving::places_of(&l, living.as_ref()),
        };
        self.been_elsewhere.clear();
        self.params.seed = l.seed;
        self.params.set_scale(l.r_meters);
        self.params.rules = l.rules;
        self.params.older = self.been.older(GEN_VERSION);
        self.edits = l.edits;
        self.clear_items();
        self.clear_lamps();
        self.sun_back();
        for lamp in l.lamps {
            self.add_lamp(lamp);
        }
        let _ = self.tx.send(Cmd::SetParams(self.params.clone()));
        self.sent_params = self.params.clone();
        self.send_edits();
        self.drop_creatures();
        match living {
            Some(living) => self.take_living(living),
            None => {
                self.fights = fights::Fights::at(self.engine.clock.tick());
                self.start_over();
            }
        }
        self.take_items(kept.containers, kept.lying);
        self.take_spells(kept.spells);
        self.wait_for_ground(Duration::from_secs(30));
        Ok(if damaged {
            Loaded::TerrainOnly
        } else if self.been.guessed && l.gen_version < GEN_VERSION {
            Loaded::NewTrees
        } else {
            Loaded::Whole
        })
    }
    /// Undo all digging and filling. The wood is back, so there is none of it anywhere
    /// else.
    pub fn clear_edits(&mut self) {
        self.edits.clear();
        self.bridges.clear();
        self.place_bridges();
        self.clear_items();
        self.send_edits();
    }
    /// The list of edits is another one, not only longer.
    fn send_edits(&mut self) {
        let _ = self.tx.send(Cmd::SetEdits(self.edits.ops.clone()));
        self.edit_gen += 1;
        self.items.forget_owed();
        self.forget_ground();
    }
    /// The streamer was told to start over: the snapshot is out of date, and so is
    /// any it had already sent.
    fn forget_ground(&mut self) {
        self.epoch += 1;
        self.snap = Arc::new(Snapshot::default());
        if let Some(s) = &mut self.survival {
            s.growths.forget();
        }
        self.items.wake_all();
    }

    pub(crate) fn field(&self) -> SnapField<'_> {
        let seen = self.snap.ops_seen.min(self.edits.ops.len());
        SnapField {
            snap: &self.snap,
            bridges: &self.bridge_caps,
            bent: None,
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
            bridges: self.bridge_caps.clone(),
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
        self.engine.store.each_active(|e, p| {
            if self.items.moves(e) {
                holders.push((e, p));
            }
        });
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
                if self.engine.store.kind(e) == Some(items::KIND_ITEM) {
                    continue;
                }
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
            // past the edge there is no world to be in
            Command::Spawn { at, .. } if !at.in_world() => {}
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
                } else {
                    self.hurt(e, amount);
                }
            }
            Command::SetParam { name, value } => self.set_param(&name, value),
            Command::MoveItem { from, to, n } => self.move_item(from, to, n),
            Command::Throw { from, n } => self.throw_item(from, n),
            Command::Cast { caster, program } => {
                if program != fights::BOLT || self.sandbox_bolt(caster) {
                    self.engine.bus.push(Event::CastFired { caster });
                }
            }
        }
    }

    /// The body just died (F3): freeze the death timer at the current tick and
    /// start the camera spectating the death point — unless a spectator is
    /// already flying (F4: only the player leaves that mode). The caller has
    /// already reported [`Event::Died`]; this unbuckets the body too, so
    /// nothing finds it again.
    fn body_died(&mut self) {
        self.drop_lamp();
        let at = Position::new(self.player.cell, self.player.pos());
        self.life = Life::Dead {
            tick: self.engine.now,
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
        self.push_scoop(at, radius, dig, SCULPT_BITE_M, items::ALL_OF_IT);
    }

    /// One that goes `bite` (m) deep and leaves so many thousandths of what it breaks.
    fn push_scoop(&mut self, at: &Position, radius: f64, dig: bool, bite: f64, leaves: u16) {
        let q = at.in_chart(self.player.cell);
        let op = self.sculpt(&q, radius, dig, bite);
        self.edits.push(op);
        self.items.owe(self.engine.now, leaves);
        self.wake_items(&op);
        let _ = self.tx.send(Cmd::Edit(self.engine.body.0, op));
        self.engine.bus.push(Event::TerrainChanged { at: *at });
        let cue = if dig {
            match self.material_at(at) {
                Some(materials::BARK) => "dig/bark",
                Some(materials::RESIN) => "dig/resin",
                Some(materials::PACKED) => "dig/packed",
                _ => "dig/wood",
            }
        } else {
            "fill"
        };
        self.fights.sounds.emit(cue, *at);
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
            "detail" => self.params.detail = value,
            "voxel_range" => self.params.voxel_range = value,
            "voxel_m" => self.params.voxel_m = value,
            "see_through" => self.params.see_through = value > 0.5,
            "r_meters" => self.params.r_meters = value,
            "time_scale" => self.time_scale = value,
            _ => {}
        }
    }

    pub fn update(&mut self, dt: f64, input: &FrameInput) {
        let filtered;
        let input = if self.in_tree {
            filtered = survival::wand_input(input, self.is_dead());
            &filtered
        } else {
            input
        };
        let t0 = Instant::now();
        // Time scale (the console's `time` command), scaled here ahead of
        // everything below so streaming sees the scaled motion too; 0 freezes
        // the world. The camera runs on the REAL dt whatever the scale (F4),
        // so keep it before the scaling.
        let real_dt = dt;
        let dt = if self.held { 0.0 } else { dt * self.time_scale };
        while let Ok(out) = self.rx.try_recv() {
            self.absorb(out);
        }
        self.refresh_scripts();
        // generation settings wait for `regenerate`: sent on their own they would
        // mix new trees with old ones
        let live = self.built();
        if live != self.sent_params {
            let _ = self.tx.send(Cmd::SetParams(live.clone()));
            self.sent_params = live;
        }
        let speed = self.time_scale.max(1.0);
        let due = self
            .engine
            .clock
            .advance_up_to(dt, (MAX_TICKS as f64 * speed).ceil() as u64);
        let r_m = self.params.r_meters;
        if input.respawn && self.is_dead() {
            self.come_back();
        } else if input.respawn {
            self.respawn();
        }
        // Spectator (F4): the camera flies on its own, and the body gets no
        // movement input — it stands, or falls if time runs.
        let spectating = self.is_spectating();
        let frozen = dt <= 0.0;
        let mut pin = if spectating {
            Input::default()
        } else {
            input.player
        };
        if !self.is_dead() {
            self.look(&pin);
        }
        (pin.yaw, pin.pitch) = (0.0, 0.0);
        // a press in a frame without a tick waits for the next one; in a world
        // that stands still it is lost
        if frozen || spectating || self.is_dead() {
            self.pressed = Input::default();
            self.fights.casting = false;
            self.digging = None;
        } else {
            self.fights.casting |= input.cast;
            if input.dig || input.fill {
                self.digging = Some((input.dig, self.dig_radius_m(input.brush_scale)));
            }
            self.pressed.jump |= pin.jump;
            self.pressed.hook |= pin.hook;
            self.pressed.toggle_fly |= pin.toggle_fly;
        }
        let first = self.engine.clock.tick() - due + 1;
        for tick in first..first + due {
            self.tick(tick, &mut pin);
        }
        if due > 0 {
            self.fights.casting = false;
            self.digging = None;
        }
        // While dead the body is frozen: no step, no sculpt, no grapple. The
        // camera spectates the death point instead (below), and the streamer
        // follows it (send_pos).
        let dead = self.is_dead();
        // The buttons reach the world only through a living body, in a world that
        // runs, seen through its own eyes.
        let acts = !dead && !spectating && !frozen;
        let gravity_turn = if dead || frozen {
            0.0
        } else {
            self.show_body()
        };
        if input.set_home && !dead && !spectating {
            self.player.set_home();
        }
        if input.toggle_headlamp {
            self.headlamp = !self.headlamp;
        }
        if input.toggle_lamp && acts {
            self.toggle_lamp();
        }
        if input.carry_lamp && acts {
            self.carry_lamp();
        }
        if input.move_sun {
            self.move_sun();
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
        self.remember_place();
        self.draws.clear();
        self.draws.extend_from_slice(&self.stream_draws);
        self.draws.extend(self.lights.draws());
        if !self.in_tree {
            self.tend_beacon();
        }
        self.draws.extend(self.beacon_draw());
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

    /// Turn the view: at once, not on the tick. The body's last place and the one on
    /// screen turn along, so what is between them doesn't swing.
    fn look(&mut self, input: &Input) {
        self.player.look(input);
        if input.yaw != 0.0 {
            let turn = rot([0.0, 1.0, 0.0], input.yaw);
            self.last.m = self.last.m.mul(&turn);
            self.shown.m = self.shown.m.mul(&turn);
        }
    }

    /// One tick of the world: what was asked for, the creatures, then the body.
    fn tick(&mut self, tick: u64, input: &mut Input) {
        // queued intents apply at the tick boundary, in fixed order, so a replay of
        // N ticks applies them whatever the frame rate
        self.engine.now = tick;
        if let Some(mut s) = self.survival.take() {
            s.tick(self);
            self.survival = Some(s);
        } else if self.fights.casting {
            // too soon after the last one it does nothing
            self.engine.queue.push(Command::Cast {
                caster: self.engine.body,
                program: fights::BOLT,
            });
        }
        self.apply_commands();
        if !self.in_tree {
            self.dig_by_hand();
        }
        self.tick_creatures();
        self.tick_fights();
        self.tick_heat();
        self.tick_items();
        // the death timer (F3): after RESPAWN_DELAY_S of engine ticks the body
        // comes back on its own, at home
        if let Life::Dead { tick: died, .. } = self.life {
            if tick >= died + (RESPAWN_DELAY_S / TICK_S).ceil() as u64 {
                self.come_back();
            }
        }
        self.last = self.body_at();
        if self.is_dead() || self.waits_for_ground() {
            return;
        }
        let pressed = std::mem::take(&mut self.pressed);
        (input.jump, input.hook, input.toggle_fly) =
            (pressed.jump, pressed.hook, pressed.toggle_fly);
        for _ in 0..BODY_STEPS {
            self.step_body(TICK_S / BODY_STEPS as f64, input);
            (input.jump, input.hook, input.toggle_fly) = (false, false, false);
        }
        // the body entity follows the body this same tick: the body's own
        // move and dig stay same-tick, the plan's one exception
        let at = self.body_pos();
        self.engine.store.set_pos(self.engine.body, at);
        self.engine.spatial.move_to(self.engine.body, at);
    }

    /// One scoop where you look, if a button is held and the last one is long enough ago.
    /// It applies to physics at once and streams to the terrain.
    fn dig_by_hand(&mut self) {
        let now = self.engine.now;
        // a load can take the clock back
        let ready = self
            .last_scoop
            .is_none_or(|(t, takes)| now.abs_diff(t) >= takes);
        // a computer that can't keep up digs more slowly
        let ready = ready && self.items.unpaid() < MOST_UNPAID;
        let Some((dig, brush)) = self.digging.filter(|_| ready && !self.is_dead()) else {
            return;
        };
        let s = self.spell();
        let (pace, bite, reach, leaves) = (s.pace, s.bite_m, s.reach_m, s.leaves);
        if let Some(q) = self.aimed_at(&self.player, reach) {
            let at = Position::new(self.player.cell, q);
            let hard = |m: materials::Id| materials::ALL[m].ticks;
            let takes = self
                .material_at(&at)
                .filter(|_| dig)
                .map_or(FILL_TICKS, hard);
            let takes = (takes as f64 / pace).round().max(1.0) as u64;
            self.last_scoop = Some((now, takes));
            self.push_scoop(&at, brush / self.params.r_meters, dig, bite, leaves);
        }
    }

    /// Whether the body, having jumped, still waits for the ground around it: it would
    /// fall through what isn't there yet.
    fn waits_for_ground(&mut self) -> bool {
        if self.hold == 0 {
            return false;
        }
        if !self.ground_known(&self.body_pos()) {
            self.hold -= 1;
            return true;
        }
        self.hold = 0;
        if std::mem::take(&mut self.righting) {
            self.stand_up();
        }
        false
    }

    /// Turn the body upright at once.
    fn stand_up(&mut self) {
        let g = Ground(self.field()).gravity(&self.body_pos());
        if mdot(&g, &g) < 1e-24 {
            return;
        }
        let f = self.player.frame;
        let (up, ahead) = (scale(&g, -1.0), scale(&f.col(2), -1.0));
        let r_m = self.params.r_meters;
        let f = LocalFrame::upright(self.body_pos(), &up, &ahead, r_m).anchor;
        (self.player.cell, self.player.frame) = (f.cell, f.m);
        self.last = f;
        self.shown = f;
        if !self.is_spectating() {
            self.camera.snap(&self.player, r_m, self.third_person);
        }
    }

    /// Move the body by `dt`, against the snapshot of the field.
    fn step_body(&mut self, dt: f64, input: &Input) {
        let snap = self.snap.clone();
        let seen = snap.ops_seen.min(self.edits.ops.len());
        let h = self.grid_step();
        refresh_grid(
            &self.grid,
            (Arc::as_ptr(&snap) as usize, self.edits.len(), h.to_bits()),
        );
        let mut f = SnapField {
            snap: &snap,
            bridges: &self.bridge_caps,
            bent: self.moved.bent,
            overlay: &self.edits.ops[seen..],
            grav: GravityModifier {
                scale: self.grav_mod.scale * self.moved.weight,
            },
            girth: self.pull().0,
            g_main: self.pull().1,
            grid: Some((h, &self.grid)),
            safe: self.safe_step(),
        };
        let r_m = self.params.r_meters;
        self.player.pace = self.pace * self.moved.pace;
        if self.in_tree {
            self.player.fuel = 0.0;
        }
        let mut input = *input;
        if self.moved.adhere {
            input.jump = false;
            let (d, n) = self.player.surface_normal(&mut f, 0.3 / r_m);
            if d * r_m <= crate::player::tuning::BODY_RADIUS + 0.08 {
                let separate = self
                    .player
                    .vel
                    .iter()
                    .zip(n)
                    .map(|(v, n)| v * n)
                    .sum::<f64>()
                    .max(0.);
                for (v, a) in self.player.vel.iter_mut().zip(n) {
                    *v -= a * separate;
                }
                let at = self.body_frame().to_h(n.map(|a| -a));
                f.bent = Some(field::Bent::Toward(at, 12. / r_m));
            }
        }
        if self.moved.bound {
            // silk around your feet
            self.player.pace *= 0.12;
            input.jump = false;
        }
        if let Some((to, speed)) = self.moved.drag {
            let way = toward(&self.player.pos(), &to.in_chart(self.player.cell));
            let to = self.player.to_local(&way).map(|x| x * speed / r_m);
            let ease = 1.0 - (-6.0 * dt).exp();
            for (v, to) in self.player.vel.iter_mut().zip(to) {
                *v += (to - *v) * ease;
            }
        }
        if let Some(most) = self.moved.floats {
            let g = FieldQuery::gravity(&mut f, self.player.cell, &self.player.pos());
            let down = self.player.to_local(&g);
            let long = down.iter().map(|x| x * x).sum::<f64>().sqrt();
            if long > 0.0 {
                let down = down.map(|x| x / long);
                let v = &mut self.player.vel;
                let falls = v[0] * down[0] + v[1] * down[1] + v[2] * down[2];
                let over = (falls - most / r_m).max(0.0) * (1.0 - (-5.0 * dt).exp());
                for (v, d) in v.iter_mut().zip(down) {
                    *v -= over * d;
                }
            }
        }
        self.player
            .step_with_grip(dt, &input, &mut f, r_m, self.in_tree);
        for (at, wide, high) in &self.walls {
            self.player.keep_out(at, *wide, *high, r_m);
        }
        self.player.rechart();
        self.player.hold_in_world();
    }

    /// Move the body on screen to where it is by now, between its last tick and this
    /// one. Returns how far (radians) gravity turned it on the way.
    fn show_body(&mut self) -> f64 {
        let to = self
            .last
            .between(&self.body_at(), self.engine.clock.phase());
        let g = self.shown.turn_to(&to);
        self.shown = to;
        // the camera does not take gravity's turn of "up" yet (third person)
        if self.third_person {
            let p = rot([1.0, 0.0, 0.0], self.player.pitch);
            self.camera.lag = p.linv().mul(&g.linv()).mul(&p).mul(&self.camera.lag);
        }
        rot_axis_angle(&g).1
    }

    /// The body's frame as of the last tick.
    fn body_at(&self) -> Frame {
        Frame {
            cell: self.player.cell,
            m: self.player.frame,
        }
    }

    /// The body jumped (respawn, teleport): it is shown where it is, not on its way.
    fn body_jumped(&mut self) {
        self.last = self.body_at();
        self.shown = self.last;
        self.motion = None;
        self.hold = HOLD_TICKS;
        self.righting = false;
    }

    /// The body as it is on screen.
    fn seen(&self) -> Player {
        let mut p = self.player.clone();
        p.cell = self.shown.cell;
        p.frame = self.shown.m;
        p
    }

    /// The point of the terrain you look at (in the body's chart).
    fn aim(&self) -> Option<V4> {
        self.aim_within(REACH_M)
    }
    /// The same, if it is no farther than `reach` (m).
    fn aim_within(&self, reach: f64) -> Option<V4> {
        let q = self.aimed_at(&self.seen(), reach)?;
        Some(chart_map(self.shown.cell, self.player.cell).apply(&q))
    }

    /// The point of the terrain that `body` looks at, in its own chart.
    fn aimed_at(&self, body: &Player, reach: f64) -> Option<V4> {
        let r_m = self.params.r_meters;
        let mut f = self.field();
        let hit = body.trace(&mut f, reach / r_m, 0.05 / r_m, 0.1 / r_m)?;
        Some(hit.0)
    }

    /// What the terrain you look at is made of, while your spell reaches it.
    pub fn aimed_material(&self) -> Option<materials::Id> {
        if self.camera_leads() {
            return None;
        }
        let q = self.aim_within(self.spell().reach_m)?;
        self.material_at(&Position::new(self.player.cell, q))
    }
    /// What the terrain is made of at `at`, or would be if there were any. None where
    /// it isn't loaded.
    fn material_at(&self, at: &Position) -> Option<materials::Id> {
        let (cell, m) = locate(at.cell, &at.p);
        Some(self.snap.fields.get(&cell)?.material(&m.apply(&at.p)))
    }

    /// Ticks since the world began.
    pub fn now(&self) -> u64 {
        self.engine.now
    }

    /// Metres right of, above and behind the eye you look through.
    pub fn eye_frame(&self) -> crate::local::LocalFrame {
        crate::local::LocalFrame::new(self.camera.frame, self.params.r_meters)
    }

    /// Where the camera is.
    pub fn eye(&self) -> Position {
        self.camera.frame.pos()
    }

    /// Camera → render cell chart: the view matrix of the camera's own frame.
    /// While alive the render cell is the player's, so this is the same view as
    /// before; while the camera spectates a death, the world is drawn in the
    /// death point's chart and the view follows it.
    pub fn view(&self) -> M4 {
        self.camera.frame.m.linv()
    }

    /// Where the camera is.
    pub fn camera_pos(&self) -> Position {
        Position::new(self.camera.frame.cell, self.camera.frame.m.col(3))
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
            bridges: &self.bridge_caps,
            bent: None,
            overlay: &self.edits.ops[seen..],
            grav: self.grav_mod,
            girth: self.pull().0,
            g_main: self.pull().1,
            grid: Some((h, &self.grid)),
            safe: self.safe_step(),
        };
        let body = self.seen();
        let cell = body.cell;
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
        let unfelt_turn =
            self.camera
                .follow(&body, r_m, real_dt, gravity_turn, third_person, clear);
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
        let (cell, p) = (self.shown.cell, self.shown.m.col(3));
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
            chart_map(self.shown.cell, self.render_cell())
                .mul(&self.shown.m)
                .to_f32()
        })
    }

    /// One scoop: a ball of the brush radius `b` set on the surface normal at the
    /// aimed-at point `q`, so that it reaches `bite` (m) into the surface there
    /// when digging, or bulges that far out of it when filling. Its cap is a smooth,
    /// shallow dish centered on the reticle whatever the viewing angle; holding the
    /// button keeps shaving (or building up) where you aim, like Astroneer's tool.
    fn sculpt(&self, q: &V4, b: f64, dig: bool, bite: f64) -> EditOp {
        let (center, rad) = self.scoop(q, b, dig, bite);
        EditOp::ball(
            self.player.cell,
            center,
            rad,
            if dig { EditMode::Dig } else { EditMode::Fill },
        )
    }

    /// The ball of one scoop at `q` (center in the player's chart, radius).
    fn scoop(&self, q: &V4, b: f64, dig: bool, bite: f64) -> (V4, f64) {
        let r_m = self.params.r_meters;
        let rad = SCULPT_BALL * b;
        let bite = (bite / r_m).min(0.5 * b);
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
        let q = self.aim_within(self.spell().reach_m)?;
        let b = self.dig_radius_m(brush_scale) / r_m;
        let (c, rad) = self.scoop(&q, b, true, self.spell().bite_m);
        Some((self.in_camera(&c), rad))
    }

    /// Tell the streamer which meshes the front end has uploaded. A voxel mesh is
    /// only drawn (and the mesh it replaces only removed) once it is uploaded, so
    /// terrain never blinks out while uploads lag behind meshing.
    pub fn mark_uploaded(&self, ids: Vec<u64>) {
        let ids: Vec<u64> = ids.into_iter().filter(|&id| !lights::is_lamp(id)).collect();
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
    /// A point of the body's chart in camera coordinates.
    fn in_camera(&self, q: &V4) -> V4 {
        let to = chart_map(self.player.cell, self.render_cell());
        self.view().apply(&to.apply(q))
    }
    /// Brush target in camera coordinates, if the cursor is on a surface in reach
    /// (and the brush works: see [`World::brush_camera`]).
    pub fn brush_target(&mut self) -> Option<V4> {
        if self.camera_leads() {
            return None;
        }
        let q = self.aim_within(self.spell().reach_m)?;
        Some(self.in_camera(&q))
    }
    /// Surface distance (R) and outward normal in body coordinates, for debugging.
    pub fn surface_normal_local(&mut self) -> (f64, [f64; 3]) {
        let h = 0.3 / self.params.r_meters;
        let mut f = self.field();
        self.player.surface_normal(&mut f, h)
    }
    /// Home beacon in camera coordinates (Klein direction and distance in R).
    pub fn home_in_camera(&self) -> (V4, f64) {
        let home = Position::new(self.player.home.0, self.player.home.1);
        let q = self.view().apply(&home.far_in_chart(self.render_cell()));
        (q, self.body_pos().dist(&home))
    }
    /// Grapple anchor in camera coordinates, if attached.
    pub fn grapple_in_camera(&self) -> Option<V4> {
        self.player.grapple.map(|g| self.in_camera(&g.anchor))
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
mod tests;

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
                    w.player.home_distance() * w.params.r_meters,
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
            (
                "home_m".into(),
                w.player.home_distance() * w.params.r_meters,
            ),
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
