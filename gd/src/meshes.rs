//! Drawing: mesh uploads and instances, per-cell chart materials, per-frame shader
//! uniforms and the third-person body.

use crate::{HyperWorld, KLEIN_SCALE};
use godot::classes::rendering_server::{ArrayFormat, PrimitiveType, ShadowCastingSetting};
use godot::classes::{RenderingServer, Shader, ShaderMaterial};
use godot::obj::EngineBitfield;
use godot::prelude::*;
use h3core::cull::Ball;
use h3core::lorentz::V4;
use h3core::mesh::MeshData;
use h3core::tiling::Cell;
use h3core::uploads::Upload;
use h3core::world::{MeshEvent, MeshKind};
use std::collections::HashSet;

pub(crate) struct Inst {
    pub(crate) mesh: Rid,
    pub(crate) instance: Rid,
    pub(crate) cell: Cell,
    /// The streamer wants it drawn, if it is in view.
    pub(crate) wanted: bool,
    /// It is shown: wanted, and not culled.
    pub(crate) visible: bool,
    /// Balls around its parts, in `cell`'s chart: it may be on screen if one is.
    pub(crate) parts: Vec<Ball>,
    pub(crate) tris: usize,
    /// For each surface of the mesh, whether you see through it.
    pub(crate) clear: Vec<bool>,
}

/// Nearer than this (m) voxels are always small enough to see through resin (see
/// `CellField::shows_resin`): the first that aren't come at about 120 m.
const CLEAR_M: f64 = 90.0;

/// The part of a frame that uploading meshes may take, if that is more than
/// `HyperWorld::upload_budget_ms`.
const UPLOAD_SHARE: f64 = 0.1;

pub(crate) fn v4(m: &[f32; 16], c: usize) -> Vector4 {
    Vector4::new(m[c * 4], m[c * 4 + 1], m[c * 4 + 2], m[c * 4 + 3])
}

/// The light of the fruits on something that moves: direction times strength in camera
/// space, and the sum of the strengths.
pub(crate) fn shine_v4(light: &[f32; 4]) -> Vector4 {
    Vector4::new(light[0], light[1], light[2], light[3])
}

/// Put a chart → player-chart matrix (column-major) into a material's c0..c3.
pub(crate) fn set_matrix(mat: &mut Gd<ShaderMaterial>, m: &[f32; 16]) {
    for (c, name) in ["c0", "c1", "c2", "c3"].iter().enumerate() {
        mat.set_shader_parameter(*name, &v4(m, c).to_variant());
    }
}

impl HyperWorld {
    /// Upload a mesh; with `lines`, its triangles' edges are drawn instead (debug). What is
    /// clear is a surface of its own, after the other if there is one.
    pub(crate) fn make_mesh(&self, data: &MeshData, lines: bool) -> Rid {
        let mesh = RenderingServer::singleton().mesh_create();
        if !data.idx.is_empty() {
            Self::add_surface(mesh, data, lines);
        }
        if !data.clear.is_empty() {
            Self::add_surface(mesh, &data.clear_part(), lines);
        }
        mesh
    }

    fn add_surface(mesh: Rid, data: &MeshData, lines: bool) {
        let n = data.pos.len();
        let s = KLEIN_SCALE;
        let mut verts = PackedVector3Array::new();
        let mut cols = PackedColorArray::new();
        let mut c0 = PackedFloat32Array::new();
        let mut c1 = PackedFloat32Array::new();
        let mut c2 = PackedFloat32Array::new();
        let mut c3 = PackedFloat32Array::new();
        verts.resize(n);
        cols.resize(n);
        c0.resize(n * 4);
        c1.resize(n * 4);
        c2.resize(n * 4);
        c3.resize(n * 4);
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
                // a normal's last number follows from the others, so there is room for one more
                let (nor, ex) = (&data.nor[i], &data.ex[i]);
                b[i * 4..i * 4 + 4].copy_from_slice(&[nor[0], nor[1], nor[2], ex[4]]);
                c[i * 4..i * 4 + 4].copy_from_slice(&ex[..4]);
            }
        }
        for (to, from) in c3.as_mut_slice().chunks_mut(4).zip(&data.lit) {
            to.copy_from_slice(from);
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
        if !data.inner.is_empty() {
            let uv = data.inner.iter().map(|i| Vector2::new(i[0], i[1]));
            arrays.set(4, &uv.collect::<PackedVector2Array>().to_variant());
        }
        arrays.set(6, &c0.to_variant());
        arrays.set(7, &c1.to_variant());
        arrays.set(8, &c2.to_variant());
        arrays.set(9, &c3.to_variant());
        arrays.set(12, &idx.to_variant());
        const RGBA_FLOAT: u64 = 7;
        let custom = [13, 16, 19, 22].map(|shift| RGBA_FLOAT << shift);
        let fmt = ArrayFormat::from_ord(custom.iter().sum());
        let mut rs = RenderingServer::singleton();
        let prim = if lines {
            PrimitiveType::LINES
        } else {
            PrimitiveType::TRIANGLES
        };
        rs.mesh_add_surface_from_arrays_ex(mesh, prim, &arrays.upcast_any_array())
            .compress_format(fmt)
            .done();
    }

    /// Third person: draw your body at your position (its chart matrix is your frame).
    /// The plain body gives way to the model of you.
    pub(crate) fn hide_avatar(&mut self) {
        let mut rs = RenderingServer::singleton();
        for (mesh, inst, _) in [self.avatar.take(), self.sphere.take()]
            .into_iter()
            .flatten()
        {
            rs.free_rid(inst);
            rs.free_rid(mesh);
        }
    }

    pub(crate) fn update_avatar(&mut self) {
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
        let shine = self.world.shine_on(&self.world.body_pos());
        if let (Some(m), Some(mat)) = (frame, &mut self.avatar_mat) {
            set_matrix(mat, &m);
            mat.set_shader_parameter("moving_light", &shine_v4(&shine).to_variant());
        }
    }

    pub(crate) fn new_material(&self) -> Option<Gd<ShaderMaterial>> {
        Self::material_of(self.shader.as_ref()?)
    }

    fn material_of(shader: &Gd<Shader>) -> Option<Gd<ShaderMaterial>> {
        let mut mat = ShaderMaterial::new_gd();
        mat.set_shader(shader);
        mat.set_shader_parameter("klein_scale", &KLEIN_SCALE.to_variant());
        Some(mat)
    }

    /// The material of `cell`'s meshes, or of what is `clear` in them, made on first use.
    fn cell_material(&mut self, cell: Cell, clear: bool) -> Option<Rid> {
        if !self.cell_mats.contains_key(&(cell, clear)) {
            let shader = if clear {
                &self.clear_shader
            } else {
                &self.shader
            };
            let mut mat = Self::material_of(shader.as_ref()?)?;
            set_matrix(&mut mat, &self.world.chart_to_player(cell));
            self.cell_mats.insert((cell, clear), mat);
        }
        self.cell_mats.get(&(cell, clear)).map(|m| m.get_rid())
    }

    /// Removals apply at once; new meshes are uploaded nearest first within a
    /// per-frame time budget, so bursts never stall a frame. Where frames are slow
    /// (`delta` seconds) it is a share of them, or little would ever arrive.
    pub(crate) fn apply_events(&mut self, delta: f64) {
        let budget_ms = self.upload_budget_ms.max(UPLOAD_SHARE * delta * 1000.0);
        for e in std::mem::take(&mut self.world.events) {
            match e {
                MeshEvent::Add {
                    id,
                    kind,
                    data,
                    order,
                } => self.uploads.add(id, kind, data, order),
                MeshEvent::Remove { id } => {
                    if let Some(i) = self.insts.remove(&id) {
                        let mut rs = RenderingServer::singleton();
                        rs.free_rid(i.instance);
                        rs.free_rid(i.mesh);
                    } else {
                        self.uploads.remove(id);
                    }
                }
            }
        }
        if self.uploads.is_empty() {
            return;
        }
        self.uploads.sort(&self.world.camera_pos());
        let scenario = match self.base().get_world_3d() {
            Some(w) => w.get_scenario(),
            None => return,
        };
        let t0 = std::time::Instant::now();
        let mut done = vec![];
        while let Some(Upload { id, kind, data, .. }) = self.uploads.next_one() {
            done.push(id);
            let mesh = self.make_mesh(&data, matches!(kind, MeshKind::Debug));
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
                    wanted: false,
                    visible: false,
                    tris: data.tris(),
                    clear: [(&data.idx, false), (&data.clear, true)]
                        .into_iter()
                        .filter(|(idx, _)| !idx.is_empty())
                        .map(|(_, clear)| clear)
                        .collect(),
                    parts: data.parts,
                },
            );
            if t0.elapsed().as_secs_f64() * 1000.0 > budget_ms {
                break;
            }
        }
        // the streamer shows a new voxel mesh (and drops the one it replaces) only now
        self.world.mark_uploaded(done);
    }

    pub(crate) fn apply_draws(&mut self) {
        let render_cell = self.world.render_cell();
        let rechart = self.charts_of != Some(render_cell);
        self.charts_of = Some(render_cell);
        let draws = self.world.draws.clone();
        let want: HashSet<u64> = draws.iter().map(|d| d.id).collect();
        let mut rs = RenderingServer::singleton();
        // what is wanted; `cull` shows and hides
        for (id, i) in self.insts.iter_mut() {
            i.wanted = want.contains(id);
        }
        if rechart {
            // cells no longer drawn lose their material; the rest follow the new chart
            let used: HashSet<Cell> = draws.iter().map(|d| d.cell).collect();
            let gone: Vec<(Cell, bool)> = self
                .cell_mats
                .keys()
                .filter(|(c, _)| !used.contains(c))
                .cloned()
                .collect();
            if !gone.is_empty() {
                let gone_set: HashSet<Cell> = gone.iter().map(|g| g.0).collect();
                for i in self.insts.values_mut() {
                    if gone_set.contains(&i.cell) {
                        for s in 0..i.clear.len() {
                            rs.instance_set_surface_override_material(
                                i.instance,
                                s as i32,
                                Rid::Invalid,
                            );
                        }
                        i.cell = Cell::new(i64::MIN, 0, 0);
                    }
                }
                for c in gone {
                    self.cell_mats.remove(&c);
                }
            }
            for ((c, _), mat) in self.cell_mats.iter_mut() {
                set_matrix(mat, &self.world.chart_to_player(*c));
            }
        }
        for d in draws {
            let (instance, surfaces) = match self.insts.get_mut(&d.id) {
                Some(i) if i.cell != d.cell => {
                    i.cell = d.cell;
                    (i.instance, i.clear.clone())
                }
                _ => continue,
            };
            for (s, clear) in surfaces.into_iter().enumerate() {
                if let Some(mat) = self.cell_material(d.cell, clear) {
                    rs.instance_set_surface_override_material(instance, s as i32, mat);
                }
            }
        }
    }

    pub(crate) fn update_uniforms(&mut self) {
        let v = self.world.view_f32();
        let proj = Projection::from_cols(v4(&v, 0), v4(&v, 1), v4(&v, 2), v4(&v, 3));
        let sky = self.world.sky_dir();
        let sky_v = Vector3::new(sky[0] as f32, sky[1] as f32, sky[2] as f32);
        let view = self.world.params.sight() as f32;
        let hide = self.world.tube_hide_distance() as f32;
        let mut rs = RenderingServer::singleton();
        rs.global_shader_parameter_set("hyp_view_m", &proj.to_variant());
        rs.global_shader_parameter_set("hyp_sky_dir", &sky_v.to_variant());
        rs.global_shader_parameter_set("hyp_view_dist", &view.to_variant());
        rs.global_shader_parameter_set("hyp_tube_hide", &hide.to_variant());
        let p = &self.world.params;
        let clear = if p.see_through {
            CLEAR_M / p.r_meters
        } else {
            0.0
        };
        rs.global_shader_parameter_set("hyp_clear_dist", &(clear as f32).to_variant());
        // where you stand (m, from the eye), for what gets in between
        let you = self.world.eye_frame().to_m(&self.world.body_pos());
        let [x, y, z] = you.map(|x| x as f32);
        let seen = (self.world.survival.is_some() && self.world.third_person) as i32 as f32;
        rs.global_shader_parameter_set("hyp_body", &Vector4::new(x, y, z, seen).to_variant());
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
        // the current near you: the bark is greener where it goes through
        let four = |p: V4| Vector4::new(p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32);
        let (at, way) = self.world.stream_camera().unwrap_or_default();
        rs.global_shader_parameter_set("hyp_flow", &four(at).to_variant());
        rs.global_shader_parameter_set("hyp_flow_way", &four(way).to_variant());
        // brush outline: what the next scoop takes
        let (bp, br) = match self.world.brush_camera(self.brush_scale) {
            Some((c, r)) => (
                Vector4::new(c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32),
                r as f32,
            ),
            None => (Vector4::new(0.0, 0.0, 0.0, 1.0), 0.0),
        };
        let br = if self.dig_cursor && self.world.survival.is_none() {
            br
        } else {
            0.0
        };
        let filling = self.key_down("fill");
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
    pub(crate) fn to_scene(q: &V4) -> Vector3 {
        let w = q[3].max(1e-9);
        Vector3::new(
            (q[0] / w) as f32 * KLEIN_SCALE,
            (q[1] / w) as f32 * KLEIN_SCALE,
            (q[2] / w) as f32 * KLEIN_SCALE,
        )
    }
}
