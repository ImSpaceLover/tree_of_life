//! Godot front end for `h3core`.
//!
//! `HyperWorld` owns the world, feeds it input every frame, turns its mesh events
//! into RenderingServer meshes and instances, and exposes HUD data and settings to
//! GDScript. Rendering uses one shader (`res://shaders/hyper.gdshader`):
//! every cell drawn gets a material holding its chart → player-chart matrix (shared
//! by all meshes in that cell, re-sent only when the player changes cell), and what
//! changes every frame (the player-chart → camera matrix, lights) is in global
//! shader uniforms. Per-instance uniforms would overflow Godot's fixed-size buffer
//! for them with thousands of meshes, and meshes past the limit draw wrongly. Godot's
//! own transforms and culling are not used: positions are hyperboloid vectors, every
//! instance gets a huge AABB, and `culling.rs` decides what is shown.

mod api;
mod creatures;
mod culling;
mod dabs;
mod glows;
mod hud_info;
mod items;
mod meshes;
mod models;
mod slice;

use crate::meshes::Inst;
use godot::classes::input::MouseMode;
use godot::classes::{
    Camera3D, INode3D, Input, InputEvent, InputEventKey, InputEventMouseButton,
    InputEventMouseMotion, Node3D, RenderingServer, Shader, ShaderMaterial,
};
use godot::global::{Key, MouseButton};
use godot::prelude::*;
use h3core::params::WorldParams;
use h3core::player::Mode;
use h3core::tiling::Cell;
use h3core::world::{FrameInput, World};
use std::collections::{HashMap, HashSet};

struct TreeOfLife;

#[gdextension]
unsafe impl ExtensionLibrary for TreeOfLife {}

/// Klein coordinates are scaled by this before projection, so the camera's near
/// plane can stay at a comfortable value (Klein space is the unit ball).
pub(crate) const KLEIN_SCALE: f32 = 1000.0;

/// The input actions `read_input` knows; `ui/controls.gd` makes and binds them.
const ACTIONS: [&str; 28] = [
    "forward",
    "back",
    "left",
    "right",
    "up",
    "down",
    "sprint",
    "brake",
    "fly",
    "grapple",
    "reel_fast",
    "dig",
    "fill",
    "brush_size",
    "hand_1",
    "hand_2",
    "hand_3",
    "hand_4",
    "cast",
    "headlamp",
    "lamp",
    "carry_lamp",
    "sun",
    "set_home",
    "respawn",
    "spectator",
    "pause",
    "collision_view",
];

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct HyperWorld {
    pub(crate) base: Base<Node3D>,
    pub(crate) world: World,
    pub(crate) shader: Option<Gd<Shader>>,
    /// What draws resin and all else you see through.
    pub(crate) clear_shader: Option<Gd<Shader>>,
    /// One material per cell drawn, with that cell's chart matrix, and one for what is
    /// clear in it.
    pub(crate) cell_mats: HashMap<(Cell, bool), Gd<ShaderMaterial>>,
    pub(crate) sky: Option<Gd<ShaderMaterial>>,
    pub(crate) camera: Option<Gd<Camera3D>>,
    pub(crate) insts: HashMap<u64, Inst>,
    pub(crate) charts_of: Option<Cell>,
    pub(crate) mouse: Vector2,
    pub(crate) wheel: f64,
    pub(crate) prev_keys: HashSet<&'static str>,
    pub(crate) edges: HashSet<&'static str>,
    /// The console is open: it owns the keyboard, so `read_input` sends the
    /// world nothing but the brush size.
    pub(crate) console_open: bool,
    /// Mouse look sensitivity (radians per pixel).
    #[export]
    pub(crate) sensitivity: f64,
    #[export]
    pub(crate) invert_y: bool,
    pub(crate) brush_scale: f64,
    /// Show on the terrain what the brush would take.
    pub(crate) dig_cursor: bool,
    pub(crate) slice: crate::slice::Slice,
    /// New meshes waiting for upload, and the per-frame upload budget.
    pub(crate) uploads: h3core::uploads::Uploads,
    #[export]
    pub(crate) upload_budget_ms: f64,
    /// Inputs injected by scripts (tests, demos), one per frame.
    pub(crate) injected: std::collections::VecDeque<FrameInput>,
    /// Your body, drawn in third person: (mesh, instance, made for this R).
    pub(crate) avatar: Option<(Rid, Rid, f64)>,
    pub(crate) avatar_mat: Option<Gd<ShaderMaterial>>,
    /// Collision view in third person: your collision sphere as a wireframe.
    pub(crate) sphere: Option<(Rid, Rid, f64)>,
    pub(crate) models: crate::models::Models,
    pub(crate) culling: crate::culling::Culling,
    pub(crate) creatures: crate::creatures::Creatures,
    pub(crate) glows: crate::glows::Glows,
    pub(crate) items: crate::items::Items,
}

#[godot_api]
impl INode3D for HyperWorld {
    fn init(base: Base<Node3D>) -> Self {
        let path = godot::classes::ProjectSettings::singleton().globalize_path("user://mods");
        if let Err(error) = h3core::world::mods::install(std::path::Path::new(&path.to_string())) {
            godot_warn!("Mods disabled: {error}");
        }
        HyperWorld {
            base,
            world: World::new(WorldParams::default()),
            shader: None,
            clear_shader: None,
            cell_mats: HashMap::new(),
            sky: None,
            camera: None,
            insts: HashMap::new(),
            charts_of: None,
            mouse: Vector2::ZERO,
            wheel: 0.0,
            prev_keys: HashSet::new(),
            edges: HashSet::new(),
            console_open: false,
            sensitivity: 0.0024,
            invert_y: false,
            brush_scale: 1.0,
            dig_cursor: true,
            slice: Default::default(),
            uploads: Default::default(),
            upload_budget_ms: 3.0,
            injected: Default::default(),
            avatar: None,
            avatar_mat: None,
            sphere: None,
            models: Default::default(),
            culling: Default::default(),
            creatures: Default::default(),
            glows: Default::default(),
            items: Default::default(),
        }
    }

    fn ready(&mut self) {
        // its global uniforms (hyp_*) are declared in project.godot [shader_globals]
        let mut shader = load::<Shader>("res://shaders/hyper.gdshader");
        if let Some(dabs) = dabs::texture() {
            shader.set_default_texture_parameter("dabs", &dabs);
        }
        self.shader = Some(shader);
        self.clear_shader = Some(load::<Shader>("res://shaders/hyper_clear.gdshader"));
    }

    fn unhandled_input(&mut self, event: Gd<InputEvent>) {
        let mut input = Input::singleton();
        let captured = input.get_mouse_mode() == MouseMode::CAPTURED;
        if let Ok(m) = event.clone().try_cast::<InputEventMouseMotion>() {
            if captured {
                self.mouse += m.get_relative();
            }
        } else if let Ok(b) = event.clone().try_cast::<InputEventMouseButton>() {
            if b.is_pressed() {
                if !captured && b.get_button_index() == MouseButton::LEFT {
                    input.set_mouse_mode(MouseMode::CAPTURED);
                } else if b.get_button_index() == MouseButton::WHEEL_UP {
                    self.wheel += 1.0;
                } else if b.get_button_index() == MouseButton::WHEEL_DOWN {
                    self.wheel -= 1.0;
                }
            }
        } else if let Ok(k) = event.try_cast::<InputEventKey>() {
            if k.is_pressed() && k.get_physical_keycode() == Key::ESCAPE {
                input.set_mouse_mode(MouseMode::VISIBLE);
            }
        }
    }

    fn process(&mut self, delta: f64) {
        let mut frame = self.read_input();
        let inj = self.injected.pop_front().unwrap_or_default();
        if inj.brush_scale > 0.0 {
            self.brush_scale = inj.brush_scale;
            frame.brush_scale = inj.brush_scale;
        }
        frame.dig |= inj.dig;
        frame.toggle_headlamp |= inj.toggle_headlamp;
        frame.toggle_lamp |= inj.toggle_lamp;
        frame.carry_lamp |= inj.carry_lamp;
        frame.move_sun |= inj.move_sun;
        if inj.toggle_collision_view {
            self.world.debug_collision = !self.world.debug_collision;
        }
        frame.fill |= inj.fill;
        frame.cast |= inj.cast;
        frame.set_home |= inj.set_home;
        frame.player.hook |= inj.player.hook;
        frame.player.jump |= inj.player.jump;
        frame.player.toggle_fly |= inj.player.toggle_fly;
        frame.player.forward += inj.player.forward;
        frame.player.up += inj.player.up;
        frame.player.pitch += inj.player.pitch;
        frame.player.yaw += inj.player.yaw;
        self.world.update(delta.min(0.05), &frame);
        self.apply_events(delta);
        // Engine events (spawns, deaths, terrain changes) go to the HUD as
        // one batched signal per frame; the mesh stream above is separate.
        let evs = self.world.drain_events();
        if !evs.is_empty() {
            let batch: PackedStringArray = evs
                .iter()
                .map(|e| GString::from(e.to_string().as_str()))
                .collect();
            self.signals().events().emit(&batch);
        }
        self.apply_draws();
        self.models.follow_scale(self.world.params.r_meters);
        self.update_creatures();
        self.update_glows();
        self.update_items();
        self.update_growths();
        self.update_wounds();
        self.update_pieces();
        self.update_stations();
        self.cull();
        if self.world.survival.is_some() && self.slice.wick.is_some() {
            self.hide_avatar();
            self.update_wick();
        } else {
            self.update_avatar();
        }
        self.update_uniforms();
        self.update_models();
    }

    fn exit_tree(&mut self) {
        self.free_balls();
        let mut rs = RenderingServer::singleton();
        for (_, i) in self.insts.drain() {
            rs.free_rid(i.instance);
            rs.free_rid(i.mesh);
        }
        for (mesh, inst, _) in [self.avatar.take(), self.sphere.take()]
            .into_iter()
            .flatten()
        {
            rs.free_rid(inst);
            rs.free_rid(mesh);
        }
    }
}

impl HyperWorld {
    fn key_down(&self, k: &str) -> bool {
        self.prev_keys.contains(k)
    }
    fn key_edge(&self, k: &str) -> bool {
        self.edges.contains(k)
    }

    fn read_input(&mut self) -> FrameInput {
        let input = Input::singleton();
        if self.console_open {
            // The console owns the keyboard: no movement keys, no mouse look,
            // no dig/fill. The brush size survives so wheel changes still apply.
            let f = FrameInput {
                brush_scale: self.brush_scale,
                ..Default::default()
            };
            self.prev_keys.clear();
            self.mouse = Vector2::ZERO;
            self.wheel = 0.0;
            return f;
        }
        let captured = input.get_mouse_mode() == MouseMode::CAPTURED;
        let now: HashSet<&'static str> = if captured {
            ACTIONS
                .into_iter()
                // on a slow computer a click can be over before the frame is
                .filter(|a| input.is_action_pressed(*a) || input.is_action_just_pressed(*a))
                .collect()
        } else {
            HashSet::new()
        };
        self.edges = now.difference(&self.prev_keys).cloned().collect();
        self.prev_keys = now;
        let axis = |a: bool, b: bool| (a as i32 - b as i32) as f64;
        let mut f = FrameInput::default();
        let p = &mut f.player;
        p.right = axis(self.key_down("right"), self.key_down("left"));
        p.forward = axis(self.key_down("forward"), self.key_down("back"));
        p.up = axis(self.key_down("up"), self.key_down("down"));
        p.yaw = -(self.mouse.x as f64) * self.sensitivity;
        let vertical = if self.invert_y { 1.0 } else { -1.0 };
        p.pitch = vertical * f64::from(self.mouse.y) * self.sensitivity;
        p.jump = self.key_edge("up");
        p.sprint = self.key_down("sprint");
        p.brake = self.key_down("brake");
        p.hook = self.key_edge("grapple");
        p.reel_fast = self.key_down("reel_fast");
        p.toggle_fly = self.key_edge("fly");
        f.set_home = self.key_edge("set_home");
        f.respawn = self.key_edge("respawn");
        f.toggle_headlamp = self.key_edge("headlamp");
        f.toggle_lamp = self.key_edge("lamp");
        f.carry_lamp = self.key_edge("carry_lamp");
        f.move_sun = self.key_edge("sun");
        if self.world.survival.is_some() {
            f.dig = self.key_down("dig");
            f.fill = self.key_down("fill");
            self.mouse = Vector2::ZERO;
            self.wheel = 0.0;
            return f;
        }
        if self.key_edge("collision_view") {
            self.world.debug_collision = !self.world.debug_collision;
        }
        for (i, key) in ["hand_1", "hand_2", "hand_3", "hand_4"].iter().enumerate() {
            if self.key_edge(key) {
                self.world.choose_spell(i);
            }
        }
        if self.key_edge("spectator") {
            self.world.toggle_spectator();
        }
        if self.key_edge("pause") {
            self.world.toggle_pause();
        }
        f.cast = self.key_down("cast");
        f.dig = self.key_down("dig");
        f.fill = self.key_down("fill");
        if self.wheel != 0.0 {
            // the wheel alone sets the flight speed when flying
            if self.world.player.mode == Mode::Fly && !self.key_down("brush_size") {
                self.world.player.fly_speed =
                    (self.world.player.fly_speed * (1.15f64).powf(self.wheel)).clamp(1.0, 20000.0);
            } else if !self.world.free_building {
                let steps = self.wheel as i32;
                let one = self.wheel.signum() as i32;
                self.world.turn_spell(if steps == 0 { one } else { steps });
            } else {
                self.brush_scale = (self.brush_scale * (1.15f64).powf(self.wheel)).clamp(0.3, 8.0);
            }
        }
        f.brush_scale = self.brush_scale;
        self.mouse = Vector2::ZERO;
        self.wheel = 0.0;
        f
    }
}

#[godot_api]
impl HyperWorld {
    /// Begin a living tree: you wake up in it with nothing but your first wand.
    #[func]
    fn start_survival(&mut self) {
        self.world.start_survival();
    }

    /// Leave this world for a living tree nobody has been in. Save this one first.
    #[func]
    fn new_living_tree(&mut self, seed: u32) {
        self.world.new_living_tree(seed);
    }

    /// Hold the world still while a menu covers it. Its own time scale stays.
    #[func]
    fn set_held(&mut self, held: bool) {
        self.world.held = held;
    }

    /// Whether this is a living tree and not a sandbox.
    #[func]
    fn is_living(&self) -> bool {
        self.world.survival.is_some()
    }

    /// Give the player this model. The caller animates it.
    #[func]
    fn set_traveller(&mut self, root: Gd<Node3D>) {
        self.slice.wick = Some(self.add_root(root, self.world.traveller_frame()));
    }

    #[func]
    fn living_info(&self) -> VarDictionary {
        slice::info(&self.world)
    }

    #[func]
    fn growth_wounds(&self) -> PackedVector4Array {
        self.sent_wounds()
    }

    #[func]
    fn growth_pieces(&self) -> i64 {
        self.slice.pieces as i64
    }

    /// What grows around you as drawn: instances and triangles.
    #[func]
    fn growths_shown(&self) -> Vector2i {
        let (n, faces) = self.slice.shown;
        Vector2i::new(n as i32, faces as i32)
    }

    #[func]
    fn plan_span(&mut self, undo: bool) -> bool {
        self.world.plan_span(undo)
    }
    /// One-shot cues in listener space, in metres (not scaled render units).
    #[func]
    fn take_sounds(&mut self) -> Array<VarDictionary> {
        let eye = self.world.eye_frame();
        self.world
            .drain_sounds()
            .map(|(cue, pos)| {
                let mut event = VarDictionary::new();
                let [x, y, z] = eye.to_m(&pos);
                event.set("cue", cue.as_str());
                event.set("at", Vector3::new(x as f32, y as f32, z as f32));
                event
            })
            .collect()
    }

    #[func]
    fn current_strength(&self) -> f64 {
        self.world.current_strength()
    }

    #[func]
    fn audio_speed(&self) -> f64 {
        if self.world.held {
            0.0
        } else {
            self.world.time_scale
        }
    }

    #[func]
    fn wing_sounds(&self) -> Array<VarDictionary> {
        self.creatures.wing_sources.clone()
    }

    /// Check only on foot contact, before converting to camera space.
    #[func]
    fn foot_sound(&self) -> VarDictionary {
        use h3core::world::survival::growths::{BED, PAD};
        let w = &self.world;
        let foot = w.body_frame().to_h([0., -0.9, 0.]);
        let r = w.params.r_meters;
        let moss = w.survival.as_ref().is_some_and(|s| {
            s.growths
                .patches()
                .filter(|(_, p)| p.at.dist(&foot) * r < 9.)
                .flat_map(|(_, p)| &p.growths)
                .any(|g| {
                    matches!(g.what, BED | PAD)
                        && g.frame.pos().dist(&foot) * r < g.prefab().wide * f64::from(g.size)
                })
        });
        let mut d = VarDictionary::new();
        let [x, y, z] = w.eye_frame().to_m(&foot);
        d.set("at", Vector3::new(x as f32, y as f32, z as f32));
        d.set("surface", if moss { "moss" } else { "bark" });
        d
    }

    #[func]
    fn flying_sounds(&self) -> Array<VarDictionary> {
        let eye = self.world.eye_frame();
        self.world
            .flying_spells()
            .map(|(id, silk, at)| {
                let mut item = VarDictionary::new();
                let [x, y, z] = eye.to_m(&at);
                item.set("id", id as i64);
                item.set("silk", silk);
                item.set("at", Vector3::new(x as f32, y as f32, z as f32));
                item
            })
            .collect()
    }

    #[func]
    fn threads(&self) -> VarDictionary {
        slice::threads(&self.world)
    }

    #[func]
    fn pockets(&self) -> VarDictionary {
        slice::pockets()
    }

    #[func]
    fn mod_info(&self) -> VarDictionary {
        let mut info = VarDictionary::new();
        let mut sounds = VarDictionary::new();
        if let Some(registry) = h3core::world::mods::active() {
            info.set("packs", registry.packs.join(",").as_str());
            let mut ids: Vec<_> = h3core::world::survival::goods::all_goods()
                .filter(|g| g.id.contains(':'))
                .map(|g| g.id)
                .collect();
            ids.sort_unstable();
            let mut signature = ids.join(",");
            if !registry.species_signature().is_empty() {
                signature.push_str(&format!("|{}", registry.species_signature()));
            }
            info.set("items", signature.as_str());
            for (cue, path) in &registry.sounds {
                sounds.set(cue.as_str(), path.to_string_lossy().as_ref());
            }
        }
        info.set("sounds", &sounds);
        info
    }

    #[func]
    fn goods(&self) -> VarDictionary {
        slice::all_goods()
    }

    #[func]
    fn recipes(&self) -> Array<VarDictionary> {
        slice::recipes()
    }

    #[func]
    fn craft(&mut self, makes: GString) -> bool {
        self.world.craft(&makes.to_string())
    }

    #[func]
    fn weave_put(&mut self, cell: u16, pocket: i64) -> bool {
        match pocket {
            -1 => self.world.weave_put(cell, None),
            i => u16::try_from(i).is_ok_and(|p| self.world.weave_put(cell, Some(p))),
        }
    }
    #[func]
    fn weave_move(&mut self, from: u16, to: u16) -> bool {
        self.world.weave_move(from, to)
    }
    #[func]
    fn weave_take(&mut self, cell: u16) -> bool {
        self.world.weave_take(cell)
    }
    #[func]
    fn weave_turn(&mut self, cell: u16, by: i64) -> bool {
        self.world.weave_turn(cell, (by % 7) as i8)
    }
    #[func]
    fn graft(&mut self, cell: u16, pocket: i64) -> bool {
        match pocket {
            -1 => self.world.graft(cell, None),
            i => u16::try_from(i).is_ok_and(|p| self.world.graft(cell, Some(p))),
        }
    }
    #[func]
    fn set_weaving(&mut self, on: bool) {
        self.world.set_weaving(on)
    }
    #[func]
    fn wand_steps(&self) -> Array<VarDictionary> {
        slice::steps(&self.world)
    }

    #[func]
    fn pick_up_ahead(&mut self) -> bool {
        self.world.pick_up_ahead()
    }

    #[func]
    fn select_place(&mut self, place: i64) {
        if let Ok(place) = u8::try_from(place) {
            self.world.select_place(place);
        }
    }

    /// Eat or drink one piece from this cell.
    #[func]
    fn eat_pocket(&mut self, cell: i64) -> bool {
        u16::try_from(cell).is_ok_and(|cell| self.world.eat_pocket(cell))
    }

    #[func]
    fn shift_pocket(&mut self, from: i64, to: i64, n: i64) {
        if let (Ok(from), Ok(to), Ok(n)) =
            (u16::try_from(from), u16::try_from(to), u64::try_from(n))
        {
            self.world.shift_pocket(from, to, n);
        }
    }

    #[func]
    fn drop_pocket(&mut self, from: i64, n: i64) -> i64 {
        let (Ok(from), Ok(n)) = (u16::try_from(from), u64::try_from(n)) else {
            return 0;
        };
        self.world.drop_pocket(from, n) as i64
    }

    /// Engine events of one frame, batched: one line per event (see
    /// `h3_engine::events::Event`'s Display). The HUD feeds them to its feed.
    #[signal]
    fn events(batch: PackedStringArray);

    /// Run one console line against the world; the answer is one line.
    #[func]
    fn console(&mut self, line: GString) -> GString {
        crate::api::console(self, line)
    }

    /// Place a scene (or "cube") on the ground `ahead` metres in front of the body and
    /// `side` metres to its right. Returns the model's id, or 0.
    #[func]
    fn spawn_model(&mut self, path: GString, ahead: f64, side: f64) -> i64 {
        match self.place_model(&path.to_string(), ahead, side) {
            Ok(id) => id,
            Err(e) => {
                godot_warn!("{path}: {e}");
                0
            }
        }
    }

    /// The creatures that have a model, for the script that poses them. `time_scale` is 0
    /// while the world is frozen. `models` (ids), `speeds` (m/s) and `flies` (1 in the air)
    /// have one entry for each. `feet`, one for each leg of its kind, and `parts`, those of
    /// a long body behind the first, are in the model's metres and follow each other in the
    /// order of `models`. A foot's w is 0 if it hangs, 1 if it stands and 2 if it steps.
    #[func]
    fn creatures(&self) -> VarDictionary {
        self.creatures_info()
    }

    /// What `gait on` draws over the picture: [from, to, color] in scene space.
    #[func]
    fn gait_marks(&self) -> VarArray {
        self.creature_marks()
    }

    /// The root node of a model, for its animations; null if there is none.
    #[func]
    fn model_node(&self, id: i64) -> Option<Gd<Node3D>> {
        self.models.all.get(&id).map(|m| m.root.clone())
    }

    #[func]
    fn free_model(&mut self, id: i64) -> bool {
        self.remove_model(id)
    }

    /// Walk a model over the ground: `ahead` metres, turning left by `turn` radians.
    /// False (and it stays) if there is no ground there.
    #[func]
    fn step_model(&mut self, id: i64, ahead: f64, turn: f64) -> bool {
        HyperWorld::step_model_on_ground(self, id, ahead, turn)
    }

    /// Where a model's feet touch the ground under their rest points (all in the
    /// model's metres): xyz, and w = 1, or w = 0 where there is no ground.
    #[func]
    fn model_feet(&self, id: i64, rest: PackedVector3Array) -> PackedVector4Array {
        self.feet_of(id, &rest)
    }

    /// How far above the ground (metres) a point of a model's space is; NAN if the
    /// terrain there is not loaded.
    #[func]
    fn model_height(&self, id: i64, at: Vector3) -> f64 {
        let p = crate::models::metres(at);
        self.models
            .all
            .get(&id)
            .and_then(|m| self.world.height_above_ground(&m.frame, p))
            .unwrap_or(f64::NAN)
    }

    /// The HUD sets this while the console is open, so typing does not also
    /// walk the player.
    #[func]
    fn set_console_open(&mut self, open: bool) {
        self.console_open = open;
    }

    /// Give the world its camera and the sky material whose `sky_dir` it should drive.
    #[func]
    fn attach(&mut self, camera: Gd<Camera3D>, sky: Gd<ShaderMaterial>) {
        crate::api::attach(self, camera, sky)
    }

    /// Everything the HUD shows.
    #[func]
    fn hud(&mut self) -> VarDictionary {
        crate::hud_info::hud(self)
    }

    /// Where the brush would act (scene position), or null.
    #[func]
    fn brush_target(&mut self) -> Variant {
        crate::api::brush_target(self)
    }

    #[func]
    fn get_setting(&self, name: GString) -> f64 {
        crate::api::get_setting(self, name)
    }

    /// Change a setting. Returns true if the world must be regenerated to show it.
    #[func]
    fn set_setting(&mut self, name: GString, value: f64) -> bool {
        crate::api::set_setting(self, name, value)
    }

    /// Queue input for one future frame (one call per frame), for scripted tests and
    /// demos. Keys: dig, fill, hook, toggle_fly (bool); forward, up, pitch, yaw,
    /// brush (float).
    #[func]
    fn inject_input(&mut self, input: VarDictionary) {
        crate::api::inject_input(self, input)
    }

    /// How many injected inputs are still waiting.
    #[func]
    fn injected_pending(&self) -> i64 {
        crate::api::injected_pending(self)
    }

    /// Orientation diagnostics: camera pitch and the surface normal in body axes.
    #[func]
    fn debug_orientation(&mut self) -> VarDictionary {
        crate::hud_info::debug_orientation(self)
    }

    /// Set the main chain's surface gravity (m/s²) (for tests and settings).
    #[func]
    fn set_gravity_now(&mut self, g: f64) {
        crate::api::set_gravity_now(self, g)
    }

    #[func]
    fn regenerate(&mut self) {
        crate::api::regenerate(self)
    }

    #[func]
    fn respawn(&mut self) {
        crate::api::respawn(self)
    }

    /// Whether the body is dead: the HUD shows the death overlay (F3).
    #[func]
    fn is_dead(&self) -> bool {
        crate::api::is_dead(self)
    }

    /// Seconds of engine time until the body respawns on its own; 0 while
    /// alive. The death overlay counts down with it.
    #[func]
    fn respawn_in(&self) -> f64 {
        crate::api::respawn_in(self)
    }

    #[func]
    fn clear_edits(&mut self) {
        crate::api::clear_edits(self)
    }

    /// Save parameters and edits to `path` (e.g. "user://world.tol").
    #[func]
    fn save_world(&mut self, path: GString) -> bool {
        crate::api::save_world(self, path)
    }

    /// Load a save. Returns "" on success or a message describing the problem.
    #[func]
    fn load_world(&mut self, path: GString) -> GString {
        crate::api::load_world(self, path)
    }
}
