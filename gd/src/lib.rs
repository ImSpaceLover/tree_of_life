//! Godot front end for `h3core`.
//!
//! `HyperWorld` owns the world, feeds it input every frame, turns its mesh events
//! into RenderingServer meshes and instances, and exposes HUD data and settings to
//! GDScript. Rendering uses one shader (`res://shaders/hyper.gdshader`):
//! every cell drawn gets a material holding its chart → player-chart matrix (shared
//! by all meshes in that cell, re-sent only when the player changes cell), and what
//! changes every frame (the player-chart → camera matrix, lights) is in global
//! shader uniforms. Per-instance uniforms would overflow Godot's fixed-size buffer
//! for them with thousands of meshes, and meshes past the limit draw wrongly. Godot's own transforms and culling are not
//! used: positions are hyperboloid vectors and every instance gets a huge AABB.

use godot::classes::file_access::ModeFlags;
use godot::classes::input::MouseMode;
use godot::classes::rendering_server::{ArrayFormat, PrimitiveType, ShadowCastingSetting};
use godot::classes::{
    Camera3D, FileAccess, INode3D, Input, InputEvent, InputEventKey, InputEventMouseButton,
    InputEventMouseMotion, Node3D, RenderingServer, Shader, ShaderMaterial,
};
use godot::global::{Key, MouseButton};
use godot::obj::EngineBitfield;
use godot::prelude::*;
use h3core::lorentz::V4;
use h3core::mesh::MeshData;
use h3core::params::WorldParams;
use h3core::player::{Input as PlayerInput, Mode};
use h3core::tiling::Cell;
use h3core::world::MeshKind;
use h3core::world::{FrameInput, MeshEvent, World};
use std::collections::{HashMap, HashSet};

struct TreeOfLife;

#[gdextension]
unsafe impl ExtensionLibrary for TreeOfLife {}

/// Klein coordinates are scaled by this before projection, so the camera's near
/// plane can stay at a comfortable value (Klein space is the unit ball).
const KLEIN_SCALE: f32 = 1000.0;

struct Inst {
    mesh: Rid,
    instance: Rid,
    cell: Cell,
    visible: bool,
}

#[derive(GodotClass)]
#[class(base = Node3D)]
pub struct HyperWorld {
    base: Base<Node3D>,
    world: World,
    shader: Option<Gd<Shader>>,
    /// One material per cell drawn, with that cell's chart matrix.
    cell_mats: HashMap<Cell, Gd<ShaderMaterial>>,
    sky: Option<Gd<ShaderMaterial>>,
    camera: Option<Gd<Camera3D>>,
    insts: HashMap<u64, Inst>,
    charts_of: Option<Cell>,
    mouse: Vector2,
    wheel: f64,
    prev_keys: HashSet<Key>,
    edges: HashSet<Key>,
    /// Mouse look sensitivity (radians per pixel).
    #[export]
    sensitivity: f64,
    brush_scale: f64,
    /// New meshes waiting for upload, and the per-frame upload budget.
    /// Meshes waiting for upload, farthest first: the nearest is popped next.
    uploads: Vec<(f32, u64, MeshData, bool)>,
    #[export]
    upload_budget_ms: f64,
    /// Inputs injected by scripts (tests, demos), one per frame.
    injected: std::collections::VecDeque<FrameInput>,
    /// Your body, drawn in third person: (mesh, instance, made for this R).
    avatar: Option<(Rid, Rid, f64)>,
    avatar_mat: Option<Gd<ShaderMaterial>>,
    /// Collision view in third person: your collision sphere as a wireframe.
    sphere: Option<(Rid, Rid, f64)>,
}

#[godot_api]
impl INode3D for HyperWorld {
    fn init(base: Base<Node3D>) -> Self {
        HyperWorld {
            base,
            world: World::new(WorldParams::default()),
            shader: None,
            cell_mats: HashMap::new(),
            sky: None,
            camera: None,
            insts: HashMap::new(),
            charts_of: None,
            mouse: Vector2::ZERO,
            wheel: 0.0,
            prev_keys: HashSet::new(),
            edges: HashSet::new(),
            sensitivity: 0.0024,
            brush_scale: 1.0,
            uploads: Default::default(),
            upload_budget_ms: 3.0,
            injected: Default::default(),
            avatar: None,
            avatar_mat: None,
            sphere: None,
        }
    }

    fn ready(&mut self) {
        // its global uniforms (hyp_*) are declared in project.godot [shader_globals]
        self.shader = Some(load::<Shader>("res://shaders/hyper.gdshader"));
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
        if inj.toggle_collision_view {
            self.world.debug_collision = !self.world.debug_collision;
        }
        frame.fill |= inj.fill;
        frame.player.hook |= inj.player.hook;
        frame.player.toggle_fly |= inj.player.toggle_fly;
        frame.player.forward += inj.player.forward;
        frame.player.up += inj.player.up;
        frame.player.pitch += inj.player.pitch;
        frame.player.yaw += inj.player.yaw;
        self.world.update(delta.min(0.05), &frame);
        self.apply_events();
        self.apply_draws();
        self.update_avatar();
        self.update_uniforms();
    }

    fn exit_tree(&mut self) {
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

fn v4(m: &[f32; 16], c: usize) -> Vector4 {
    Vector4::new(m[c * 4], m[c * 4 + 1], m[c * 4 + 2], m[c * 4 + 3])
}

impl HyperWorld {
    fn key_down(&self, k: Key) -> bool {
        self.prev_keys.contains(&k)
    }
    fn key_edge(&self, k: Key) -> bool {
        self.edges.contains(&k)
    }

    fn read_input(&mut self) -> FrameInput {
        let input = Input::singleton();
        let captured = input.get_mouse_mode() == MouseMode::CAPTURED;
        let watched = [
            Key::W,
            Key::A,
            Key::S,
            Key::D,
            Key::SPACE,
            Key::SHIFT,
            Key::CTRL,
            Key::X,
            Key::Q,
            Key::E,
            Key::F,
            Key::H,
            Key::R,
            Key::C,
            Key::T,
            Key::L,
            Key::V,
            Key::F3,
        ];
        let now: HashSet<Key> = if captured {
            watched
                .iter()
                .cloned()
                .filter(|k| input.is_physical_key_pressed(*k))
                .collect()
        } else {
            HashSet::new()
        };
        self.edges = now.difference(&self.prev_keys).cloned().collect();
        self.prev_keys = now;
        let axis = |a: bool, b: bool| (a as i32 - b as i32) as f64;
        let mut f = FrameInput::default();
        let p = &mut f.player;
        p.right = axis(self.key_down(Key::D), self.key_down(Key::A));
        p.forward = axis(self.key_down(Key::W), self.key_down(Key::S));
        p.up = axis(
            self.key_down(Key::SPACE),
            self.key_down(Key::SHIFT) || self.key_down(Key::C),
        );
        p.yaw = -(self.mouse.x as f64) * self.sensitivity;
        p.pitch = -(self.mouse.y as f64) * self.sensitivity;
        p.jump = self.key_edge(Key::SPACE);
        p.sprint = self.key_down(Key::SHIFT);
        p.brake = self.key_down(Key::X);
        p.hook = self.key_edge(Key::E);
        p.reel_fast = self.key_down(Key::Q);
        p.toggle_fly = self.key_edge(Key::F);
        f.set_home = self.key_edge(Key::H);
        f.respawn = self.key_edge(Key::R);
        f.toggle_headlamp = self.key_edge(Key::T);
        f.toggle_lamp = self.key_edge(Key::L);
        if self.key_edge(Key::F3) {
            self.world.debug_collision = !self.world.debug_collision;
        }
        if self.key_edge(Key::V) {
            self.world.third_person = !self.world.third_person;
        }
        if captured {
            f.dig = input.is_mouse_button_pressed(MouseButton::LEFT);
            f.fill = input.is_mouse_button_pressed(MouseButton::RIGHT);
        }
        if self.wheel != 0.0 {
            // Ctrl + wheel: brush size in any mode; wheel alone: flight speed when flying
            let ctrl = input.is_key_pressed(Key::CTRL);
            if self.world.player.mode == Mode::Fly && !ctrl {
                self.world.player.fly_speed =
                    (self.world.player.fly_speed * (1.15f64).powf(self.wheel)).clamp(3.0, 20000.0);
            } else {
                self.brush_scale = (self.brush_scale * (1.15f64).powf(self.wheel)).clamp(0.2, 8.0);
            }
        }
        f.brush_scale = self.brush_scale;
        self.mouse = Vector2::ZERO;
        self.wheel = 0.0;
        f
    }

    /// Upload a mesh; with `lines`, its triangles' edges are drawn instead (debug).
    fn make_mesh(&self, data: &MeshData, lines: bool) -> Rid {
        let n = data.pos.len();
        let s = KLEIN_SCALE;
        let mut verts = PackedVector3Array::new();
        let mut cols = PackedColorArray::new();
        let mut c0 = PackedFloat32Array::new();
        let mut c1 = PackedFloat32Array::new();
        let mut c2 = PackedFloat32Array::new();
        verts.resize(n);
        cols.resize(n);
        c0.resize(n * 4);
        c1.resize(n * 4);
        c2.resize(n * 4);
        {
            let vs = verts.as_mut_slice();
            let cs = cols.as_mut_slice();
            let (a, b, c) = (c0.as_mut_slice(), c1.as_mut_slice(), c2.as_mut_slice());
            for i in 0..n {
                let p = data.pos[i];
                let w = p[3].max(1e-6);
                vs[i] = Vector3::new(p[0] / w * s, p[1] / w * s, p[2] / w * s);
                let col = data.col[i];
                cs[i] = Color::from_rgba(col[0], col[1], col[2], col[3]);
                a[i * 4..i * 4 + 4].copy_from_slice(&p);
                b[i * 4..i * 4 + 4].copy_from_slice(&data.nor[i]);
                c[i * 4..i * 4 + 4].copy_from_slice(&data.ex[i]);
            }
        }
        let idx = if lines {
            let mut seen: HashSet<(i32, i32)> = HashSet::new();
            let mut l = vec![];
            for t in data.idx.chunks(3) {
                for e in 0..3 {
                    let (a, b) = (t[e], t[(e + 1) % 3]);
                    if seen.insert((a.min(b), a.max(b))) {
                        l.extend_from_slice(&[a, b]);
                    }
                }
            }
            PackedInt32Array::from(l.as_slice())
        } else {
            PackedInt32Array::from(data.idx.as_slice())
        };
        let mut arrays = VarArray::new();
        arrays.resize(13, &Variant::nil());
        arrays.set(0, &verts.to_variant());
        arrays.set(3, &cols.to_variant());
        arrays.set(6, &c0.to_variant());
        arrays.set(7, &c1.to_variant());
        arrays.set(8, &c2.to_variant());
        arrays.set(12, &idx.to_variant());
        const RGBA_FLOAT: u64 = 7;
        let fmt =
            ArrayFormat::from_ord((RGBA_FLOAT << 13) | (RGBA_FLOAT << 16) | (RGBA_FLOAT << 19));
        let mut rs = RenderingServer::singleton();
        let mesh = rs.mesh_create();
        let prim = if lines {
            PrimitiveType::LINES
        } else {
            PrimitiveType::TRIANGLES
        };
        rs.mesh_add_surface_from_arrays_ex(mesh, prim, &arrays.upcast_any_array())
            .compress_format(fmt)
            .done();
        mesh
    }

    /// Third person: draw your body at your position (its chart matrix is your frame).
    fn update_avatar(&mut self) {
        let frame = self.world.avatar();
        let r = self.world.params.r_meters;
        if frame.is_some() && self.avatar.map(|a| a.2 != r).unwrap_or(true) {
            let Some(scenario) = self.base().get_world_3d().map(|w| w.get_scenario()) else {
                return;
            };
            let mut rs = RenderingServer::singleton();
            if let Some((mesh, inst, _)) = self.avatar.take() {
                rs.free_rid(inst);
                rs.free_rid(mesh);
            }
            let mesh = self.make_mesh(&h3core::mesh::avatar_mesh(r), false);
            let inst = rs.instance_create2(mesh, scenario);
            let big = 1.0e7;
            rs.instance_set_custom_aabb(
                inst,
                Aabb::new(Vector3::splat(-big), Vector3::splat(2.0 * big)),
            );
            rs.instance_geometry_set_cast_shadows_setting(inst, ShadowCastingSetting::OFF);
            if self.avatar_mat.is_none() {
                self.avatar_mat = self.new_material();
            }
            if let Some(mat) = &self.avatar_mat {
                rs.instance_geometry_set_material_override(inst, mat.get_rid());
            }
            self.avatar = Some((mesh, inst, r));
        }
        // the collision sphere, as a wireframe around the body
        let want_sphere = frame.is_some() && self.world.debug_collision;
        if want_sphere && self.sphere.map(|a| a.2 != r).unwrap_or(true) {
            if let Some(scenario) = self.base().get_world_3d().map(|w| w.get_scenario()) {
                let mut rs = RenderingServer::singleton();
                if let Some((mesh, inst, _)) = self.sphere.take() {
                    rs.free_rid(inst);
                    rs.free_rid(mesh);
                }
                let mut m = MeshData::default();
                m.ball_n(
                    &h3core::lorentz::ORIGIN,
                    h3core::player::tuning::BODY_RADIUS / r,
                    h3core::debugview::COLOR,
                    h3core::mesh::MAT_GLOW,
                    false,
                    0.0,
                    16,
                );
                let mesh = self.make_mesh(&m, true);
                let inst = rs.instance_create2(mesh, scenario);
                let big = 1.0e7;
                rs.instance_set_custom_aabb(
                    inst,
                    Aabb::new(Vector3::splat(-big), Vector3::splat(2.0 * big)),
                );
                rs.instance_geometry_set_cast_shadows_setting(inst, ShadowCastingSetting::OFF);
                if let Some(mat) = &self.avatar_mat {
                    rs.instance_geometry_set_material_override(inst, mat.get_rid());
                }
                self.sphere = Some((mesh, inst, r));
            }
        }
        if let Some((_, inst, _)) = self.sphere {
            RenderingServer::singleton().instance_set_visible(inst, want_sphere);
        }
        let Some((_, inst, _)) = self.avatar else {
            return;
        };
        let mut rs = RenderingServer::singleton();
        rs.instance_set_visible(inst, frame.is_some());
        if let (Some(m), Some(mat)) = (frame, &mut self.avatar_mat) {
            set_matrix(mat, &m);
        }
    }

    fn new_material(&self) -> Option<Gd<ShaderMaterial>> {
        let shader = self.shader.as_ref()?;
        let mut mat = ShaderMaterial::new_gd();
        mat.set_shader(shader);
        mat.set_shader_parameter("klein_scale", &KLEIN_SCALE.to_variant());
        Some(mat)
    }

    /// The material of `cell`'s meshes, made on first use.
    fn cell_material(&mut self, cell: Cell) -> Option<Rid> {
        if !self.cell_mats.contains_key(&cell) {
            let mut mat = self.new_material()?;
            set_matrix(&mut mat, &self.world.chart_to_player(cell));
            self.cell_mats.insert(cell, mat);
        }
        self.cell_mats.get(&cell).map(|m| m.get_rid())
    }

    /// Removals apply at once; new meshes are uploaded nearest first within a
    /// per-frame time budget, so bursts never stall a frame.
    fn apply_events(&mut self) {
        let mut added = false;
        for e in std::mem::take(&mut self.world.events) {
            match e {
                MeshEvent::Add {
                    id,
                    data,
                    priority,
                    kind,
                } => {
                    self.uploads
                        .push((priority, id, data, matches!(kind, MeshKind::Debug)));
                    added = true;
                }
                MeshEvent::Remove { id } => {
                    if let Some(i) = self.insts.remove(&id) {
                        let mut rs = RenderingServer::singleton();
                        rs.free_rid(i.instance);
                        rs.free_rid(i.mesh);
                    } else {
                        self.uploads.retain(|(_, u, _, _)| *u != id);
                    }
                }
            }
        }
        if self.uploads.is_empty() {
            return;
        }
        if added {
            self.uploads.sort_by(|a, b| b.0.total_cmp(&a.0));
        }
        let scenario = match self.base().get_world_3d() {
            Some(w) => w.get_scenario(),
            None => return,
        };
        let t0 = std::time::Instant::now();
        let mut done = vec![];
        while let Some((_, id, data, lines)) = self.uploads.pop() {
            done.push(id);
            let mesh = self.make_mesh(&data, lines);
            let mut rs = RenderingServer::singleton();
            let instance = rs.instance_create2(mesh, scenario);
            let big = 1.0e7;
            rs.instance_set_custom_aabb(
                instance,
                Aabb::new(Vector3::splat(-big), Vector3::splat(2.0 * big)),
            );
            rs.instance_geometry_set_cast_shadows_setting(instance, ShadowCastingSetting::OFF);
            rs.instance_set_visible(instance, false);
            // its chart matrix is set when it is first drawn
            self.insts.insert(
                id,
                Inst {
                    mesh,
                    instance,
                    cell: Cell::new(i64::MIN, 0, 0),
                    visible: false,
                },
            );
            if t0.elapsed().as_secs_f64() * 1000.0 > self.upload_budget_ms {
                break;
            }
        }
        // the streamer shows a new voxel mesh (and drops the one it replaces) only now
        self.world.mark_uploaded(done);
    }

    fn apply_draws(&mut self) {
        let player_cell = self.world.player.cell;
        let rechart = self.charts_of != Some(player_cell);
        self.charts_of = Some(player_cell);
        let draws = self.world.draws.clone();
        let want: HashSet<u64> = draws.iter().map(|d| d.id).collect();
        let mut rs = RenderingServer::singleton();
        // hide what is no longer drawn
        for (id, i) in self.insts.iter_mut() {
            if i.visible && !want.contains(id) {
                rs.instance_set_visible(i.instance, false);
                i.visible = false;
            }
        }
        if rechart {
            // cells no longer drawn lose their material; the rest follow the new chart
            let used: HashSet<Cell> = draws.iter().map(|d| d.cell).collect();
            let gone: Vec<Cell> = self
                .cell_mats
                .keys()
                .filter(|c| !used.contains(c))
                .cloned()
                .collect();
            if !gone.is_empty() {
                let gone_set: HashSet<Cell> = gone.iter().cloned().collect();
                for i in self.insts.values_mut() {
                    if gone_set.contains(&i.cell) {
                        rs.instance_geometry_set_material_override(i.instance, Rid::Invalid);
                        i.cell = Cell::new(i64::MIN, 0, 0);
                    }
                }
                for c in gone {
                    self.cell_mats.remove(&c);
                }
            }
            for (c, mat) in self.cell_mats.iter_mut() {
                set_matrix(mat, &self.world.chart_to_player(*c));
            }
        }
        for d in draws {
            let (instance, needs_mat) = match self.insts.get_mut(&d.id) {
                Some(i) => {
                    let needs = i.cell != d.cell;
                    i.cell = d.cell;
                    if !i.visible {
                        rs.instance_set_visible(i.instance, true);
                        i.visible = true;
                    }
                    (i.instance, needs)
                }
                None => continue,
            };
            if needs_mat {
                if let Some(mat) = self.cell_material(d.cell) {
                    rs.instance_geometry_set_material_override(instance, mat);
                }
            }
        }
    }

    fn update_uniforms(&mut self) {
        let v = self.world.view_f32();
        let proj = Projection::from_cols(v4(&v, 0), v4(&v, 1), v4(&v, 2), v4(&v, 3));
        let sky = self.world.sky_dir();
        let sky_v = Vector3::new(sky[0] as f32, sky[1] as f32, sky[2] as f32);
        let view = self.world.params.view as f32;
        let hide = self.world.tube_hide_distance() as f32;
        let mut rs = RenderingServer::singleton();
        rs.global_shader_parameter_set("hyp_view_m", &proj.to_variant());
        rs.global_shader_parameter_set("hyp_sky_dir", &sky_v.to_variant());
        rs.global_shader_parameter_set("hyp_view_dist", &view.to_variant());
        rs.global_shader_parameter_set("hyp_tube_hide", &hide.to_variant());
        rs.global_shader_parameter_set(
            "hyp_r_meters",
            &(self.world.params.r_meters as f32).to_variant(),
        );
        rs.global_shader_parameter_set(
            "hyp_headlamp",
            &(if self.world.headlamp { 1.0f32 } else { 0.0 }).to_variant(),
        );
        let lights = self.world.lights_camera(15);
        for i in 0..15 {
            let (p, c) = match lights.get(i) {
                Some(l) => (
                    Vector4::new(
                        l.pos[0] as f32,
                        l.pos[1] as f32,
                        l.pos[2] as f32,
                        l.pos[3] as f32,
                    ),
                    Vector4::new(l.color[0], l.color[1], l.color[2], l.range as f32),
                ),
                None => (Vector4::ZERO, Vector4::ZERO),
            };
            rs.global_shader_parameter_set(&format!("hyp_lp{i}"), &p.to_variant());
            rs.global_shader_parameter_set(&format!("hyp_lc{i}"), &c.to_variant());
        }
        rs.global_shader_parameter_set("hyp_light_count", &(lights.len() as i32).to_variant());
        // brush outline: what the next scoop takes
        let (bp, br) = match self.world.brush_camera(self.brush_scale) {
            Some((c, r)) => (
                Vector4::new(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32),
                r as f32,
            ),
            None => (Vector4::new(0.0, 0.0, 0.0, 1.0), 0.0),
        };
        let input = Input::singleton();
        let filling = input.get_mouse_mode() == MouseMode::CAPTURED
            && input.is_mouse_button_pressed(MouseButton::RIGHT);
        rs.global_shader_parameter_set("hyp_brush", &bp.to_variant());
        rs.global_shader_parameter_set("hyp_brush_r", &br.to_variant());
        rs.global_shader_parameter_set(
            "hyp_brush_fill",
            &(if filling { 1.0f32 } else { 0.0 }).to_variant(),
        );
        if let Some(s) = &mut self.sky {
            s.set_shader_parameter("sky_dir", &sky_v.to_variant());
        }
        if let Some(c) = &mut self.camera {
            let r = self.world.params.r_meters;
            c.set_near((KLEIN_SCALE as f64 * (0.2 / r).tanh()).max(0.0005) as f32);
            c.set_far(KLEIN_SCALE * 1.01);
        }
    }

    /// Camera-space hyperboloid point → Godot world position (camera at origin).
    fn to_scene(q: &V4) -> Vector3 {
        let w = q[3].max(1e-9);
        Vector3::new(
            (q[0] / w) as f32 * KLEIN_SCALE,
            (q[1] / w) as f32 * KLEIN_SCALE,
            (q[2] / w) as f32 * KLEIN_SCALE,
        )
    }
}

#[godot_api]
impl HyperWorld {
    /// Give the world its camera and the sky material whose `sky_dir` it should drive.
    #[func]
    fn attach(&mut self, camera: Gd<Camera3D>, sky: Gd<ShaderMaterial>) {
        self.camera = Some(camera);
        self.sky = Some(sky);
    }

    /// Everything the HUD shows.
    #[func]
    fn hud(&mut self) -> VarDictionary {
        let r = self.world.params.r_meters;
        let pl = &self.world.player;
        let st = self.world.stats.clone();
        let mut d = VarDictionary::new();
        let mode = match (pl.mode, pl.grounded, pl.surface) {
            (Mode::Fly, _, _) => "free flight",
            (_, true, _) => "walking",
            _ if pl.gravity_ms2 > h3core::player::tuning::FELT_G => "falling to surface",
            _ => "drifting",
        };
        let speed = pl.speed_m_s(r);
        d.set("fly_speed", pl.fly_speed);
        d.set("mode", mode);
        d.set("speed_m_s", speed);
        d.set("surface_m", pl.surface.map(|s| s * r).unwrap_or(-1.0));
        d.set("home_m", pl.home_distance() * r);
        d.set("fuel", pl.fuel);
        d.set("gravity", pl.gravity_ms2);
        d.set("headlamp", self.world.headlamp);
        d.set("collision_view", self.world.debug_collision);
        d.set("lamps", self.world.lamps().count() as i64);
        d.set("uploads_pending", self.uploads.len() as i64);
        d.set("cell", format!("{},{},{}", pl.cell.i, pl.cell.j, pl.cell.k));
        d.set("grappled", pl.grapple.is_some());
        d.set("brush_m", self.world.brush_m * self.brush_scale);
        d.set("trees", st.trees as i64);
        d.set("triangles", st.triangles as i64);
        d.set("voxel_nodes", st.voxel_nodes as i64);
        d.set("voxel_targets", st.voxel_targets as i64);
        d.set("jobs", st.jobs_in_flight as i64);
        d.set("edits", st.edits as i64);
        d.set("core_ms", st.frame_ms);
        d.set("phases", &PackedFloat64Array::from(st.phase_ms.as_slice()));
        let (h, hd) = self.world.home_in_camera();
        d.set("home_pos", Self::to_scene(&h));
        d.set("home_in_front", h[2] < 0.0);
        d.set("home_dist_m", hd * r);
        if let Some(a) = self.world.grapple_in_camera() {
            d.set("anchor_pos", Self::to_scene(&a));
        }
        // comfort: how much unfelt motion there is (for the vignette), and which way
        // gravity pulls on screen (for the horizon ring)
        d.set("comfort", self.world.comfort_motion());
        let (g, gm) = self.world.gravity_camera();
        d.set(
            "gravity_dir",
            Vector3::new(g[0] as f32, g[1] as f32, g[2] as f32),
        );
        d.set("gravity_felt", gm);
        d.set("third_person", self.world.third_person);
        d
    }

    /// Where the brush would act (scene position), or null.
    #[func]
    fn brush_target(&mut self) -> Variant {
        match self.world.brush_target() {
            Some(q) => Self::to_scene(&q).to_variant(),
            None => Variant::nil(),
        }
    }

    #[func]
    fn get_setting(&self, name: GString) -> f64 {
        let p = &self.world.params;
        match name.to_string().as_str() {
            "r_meters" => p.r_meters,
            "girth" => p.rules.girth,
            "branching" => p.rules.branching,
            "foliage" => p.rules.foliage,
            "density" => p.rules.density,
            "view" => p.view,
            "surface_g" => p.surface_g,
            "voxel_range" => p.voxel_range,
            "voxel_m" => p.voxel_m,
            "seed" => p.seed as f64,
            "third_person" => self.world.third_person as i32 as f64,
            _ => 0.0,
        }
    }

    /// Change a setting. Returns true if the world must be regenerated to show it.
    #[func]
    fn set_setting(&mut self, name: GString, value: f64) -> bool {
        let p = &mut self.world.params;
        match name.to_string().as_str() {
            "r_meters" => {
                p.r_meters = value;
                true
            }
            "girth" => {
                p.rules.girth = value;
                true
            }
            "branching" => {
                p.rules.branching = value;
                true
            }
            "foliage" => {
                p.rules.foliage = value;
                true
            }
            "density" => {
                p.rules.density = value;
                true
            }
            "view" => {
                p.view = value;
                false
            }
            "surface_g" => {
                p.surface_g = value;
                false
            }
            "voxel_range" => {
                p.voxel_range = value;
                true
            }
            "voxel_m" => {
                p.voxel_m = value;
                true
            }
            "seed" => {
                p.seed = value as u32;
                true
            }
            "third_person" => {
                self.world.third_person = value > 0.5;
                false
            }
            _ => false,
        }
    }

    /// Queue input for one future frame (one call per frame), for scripted tests and
    /// demos. Keys: dig, fill, hook, toggle_fly (bool); forward, up, pitch, yaw,
    /// brush (float).
    #[func]
    fn inject_input(&mut self, input: VarDictionary) {
        let b = |k: &str| {
            input
                .get(k)
                .map(|v| v.try_to::<bool>().unwrap_or(false))
                .unwrap_or(false)
        };
        let f = |k: &str| {
            input
                .get(k)
                .map(|v| v.try_to::<f64>().unwrap_or(0.0))
                .unwrap_or(0.0)
        };
        let i = FrameInput {
            dig: b("dig"),
            fill: b("fill"),
            brush_scale: f("brush"),
            toggle_headlamp: b("headlamp"),
            toggle_lamp: b("lamp"),
            toggle_collision_view: b("collision_view"),
            player: PlayerInput {
                hook: b("hook"),
                toggle_fly: b("toggle_fly"),
                forward: f("forward"),
                up: f("up"),
                pitch: f("pitch"),
                yaw: f("yaw"),
                ..Default::default()
            },
            ..Default::default()
        };
        self.injected.push_back(i);
    }
    /// How many injected inputs are still waiting.
    #[func]
    fn injected_pending(&self) -> i64 {
        self.injected.len() as i64
    }
    /// Orientation diagnostics: camera pitch and the surface normal in body axes.
    #[func]
    fn debug_orientation(&mut self) -> VarDictionary {
        let (d, n) = self.world.surface_normal_local();
        let mut out = VarDictionary::new();
        out.set("pitch", self.world.player.pitch);
        out.set("surface_m", d * self.world.params.r_meters);
        out.set(
            "normal_body",
            Vector3::new(n[0] as f32, n[1] as f32, n[2] as f32),
        );
        out
    }
    /// Set the main limbs' surface gravity (m/s²) (for tests and settings).
    #[func]
    fn set_gravity_now(&mut self, g: f64) {
        self.world.params.surface_g = g;
    }

    #[func]
    fn regenerate(&mut self) {
        self.world.regenerate();
    }
    #[func]
    fn respawn(&mut self) {
        self.world.respawn();
    }
    #[func]
    fn clear_edits(&mut self) {
        self.world.clear_edits();
    }

    /// Save parameters and edits to `path` (e.g. "user://world.tol").
    #[func]
    fn save_world(&self, path: GString) -> bool {
        let bytes = self.world.save();
        match FileAccess::open(&path, ModeFlags::WRITE) {
            Some(mut f) => f.store_buffer(&PackedByteArray::from(bytes.as_slice())),
            None => false,
        }
    }

    /// Load a save. Returns "" on success or a message describing the problem.
    #[func]
    fn load_world(&mut self, path: GString) -> GString {
        let Some(mut f) = FileAccess::open(&path, ModeFlags::READ) else {
            return "No save file found.".into();
        };
        let len = f.get_length() as i64;
        let bytes = f.get_buffer(len);
        match self.world.load(bytes.as_slice()) {
            Ok(true) => {
                self.world.respawn();
                "".into()
            }
            Ok(false) => {
                self.world.respawn();
                "Loaded, but the save was made with older generation rules, so the terrain under your edits may differ.".into()
            }
            Err(e) => GString::from(format!("Could not read the save: {e:?}").as_str()),
        }
    }
}

/// Put a chart → player-chart matrix (column-major) into a material's c0..c3.
fn set_matrix(mat: &mut Gd<ShaderMaterial>, m: &[f32; 16]) {
    for (c, name) in ["c0", "c1", "c2", "c3"].iter().enumerate() {
        mat.set_shader_parameter(*name, &v4(m, c).to_variant());
    }
}
