//! Models: ordinary Godot scenes and meshes, in metres, placed in H³ by a frame.
//!
//! A model's root stays at Godot's origin, so Godot's world space is the model's own
//! flat space. Every mesh in it gets `hyper_model.gdshader`, and every frame the
//! model's place in camera space goes to the shader as four instance uniforms.

use crate::HyperWorld;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{
    BaseMaterial3D, BoxMesh, GeometryInstance3D, Material, Mesh, MeshInstance3D, Node, Node3D,
    PackedScene, ResourceLoader, Shader, ShaderMaterial,
};
use godot::prelude::*;
use h3core::local::LocalFrame;
use std::collections::HashMap;

pub(crate) struct Model {
    pub(crate) root: Gd<Node3D>,
    pub(crate) meshes: Vec<Gd<GeometryInstance3D>>,
    pub(crate) frame: LocalFrame,
    /// How far (metres) it reaches from its origin, for culling.
    pub(crate) reach: f64,
    /// Not culled.
    pub(crate) shown: bool,
}

/// All models in the scene, by id, and what they share.
#[derive(Default)]
pub(crate) struct Models {
    pub(crate) all: HashMap<i64, Model>,
    next: i64,
    shader: Option<Gd<Shader>>,
    /// Our version of each material met so far, by the original's id.
    materials: HashMap<InstanceId, Gd<ShaderMaterial>>,
}

impl Models {
    /// Our material for a surface: the color, texture and glow of its own.
    pub(crate) fn material(&mut self, from: Option<Gd<Material>>) -> Gd<ShaderMaterial> {
        let shader = self
            .shader
            .get_or_insert_with(|| load::<Shader>("res://shaders/hyper_model.gdshader"))
            .clone();
        let make = |from: Option<Gd<BaseMaterial3D>>| {
            let mut m = ShaderMaterial::new_gd();
            m.set_shader(&shader);
            m.set_shader_parameter("klein_scale", &crate::KLEIN_SCALE.to_variant());
            if let Some(b) = from {
                use godot::classes::base_material_3d::{Feature, TextureParam};
                let glow = b.get_feature(Feature::EMISSION);
                let color = if glow {
                    b.get_emission()
                } else {
                    b.get_albedo()
                };
                m.set_shader_parameter("albedo", &color.to_variant());
                m.set_shader_parameter("glow", &glow.to_variant());
                // what tools/slice made says so in the name of its material
                let painted = b.get_name().to_string() == "painted";
                m.set_shader_parameter("painted", &painted.to_variant());
                for name in ["made_of", "pith"] {
                    if b.has_meta(name) {
                        m.set_shader_parameter(name, &b.get_meta(name));
                    }
                }
                if let Some(t) = b.get_texture(TextureParam::ALBEDO) {
                    m.set_shader_parameter("albedo_tex", &t.to_variant());
                }
            }
            m
        };
        let base = from.and_then(|m| m.try_cast::<BaseMaterial3D>().ok());
        match base {
            Some(b) => self
                .materials
                .entry(b.instance_id())
                .or_insert_with(|| make(Some(b)))
                .clone(),
            None => make(None),
        }
    }

    /// Give every mesh under `node` our shader, and collect them. `at` is the
    /// node's parent in the model's space; returns how far the meshes reach.
    fn adopt(
        &mut self,
        node: &Gd<Node>,
        at: Transform3D,
        out: &mut Vec<Gd<GeometryInstance3D>>,
    ) -> f64 {
        let mut reach: f64 = 0.0;
        let at = match node.clone().try_cast::<Node3D>() {
            Ok(n) => at * n.get_transform(),
            Err(_) => at,
        };
        if let Ok(mut mi) = node.clone().try_cast::<MeshInstance3D>() {
            let n = mi.get_mesh().map_or(0, |m| m.get_surface_count());
            for s in 0..n {
                let own = mi.get_active_material(s);
                let ours = self.material(own);
                mi.set_surface_override_material(s, &ours);
            }
            let bounds = mi.get_aabb();
            for i in 0..8 {
                let c = at * bounds.get_corner(i);
                reach = reach.max(c.length() as f64);
            }
            // Godot's own culling knows nothing of H³
            let big = 1.0e7;
            mi.set_custom_aabb(Aabb::new(Vector3::splat(-big), Vector3::splat(2.0 * big)));
            mi.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            out.push(mi.upcast());
        }
        for c in node.get_children().iter_shared() {
            reach = reach.max(self.adopt(&c, at, out));
        }
        reach
    }

    /// The world's scale can change while it runs.
    pub(crate) fn follow_scale(&mut self, r_meters: f64) {
        for m in self.all.values_mut() {
            m.frame.r_meters = r_meters;
        }
    }

    pub(crate) fn add(&mut self, root: Gd<Node3D>, frame: LocalFrame) -> i64 {
        let mut meshes = vec![];
        let node = root.clone().upcast();
        let reach = self.adopt(&node, Transform3D::IDENTITY, &mut meshes);
        self.next += 1;
        self.all.insert(
            self.next,
            Model {
                root,
                meshes,
                frame,
                // animation and inverse kinematics reach past the resting pose
                reach: reach * 1.5 + 0.5,
                shown: true,
            },
        );
        self.next
    }
}

pub(crate) fn metres(v: Vector3) -> [f64; 3] {
    [v.x as f64, v.y as f64, v.z as f64]
}

/// A scene file, or the 1 m test cube for "cube".
fn load_root(path: &str) -> Option<Gd<Node3D>> {
    if path == "cube" {
        let mut root = Node3D::new_alloc();
        let mut mi = MeshInstance3D::new_alloc();
        let mut mat = godot::classes::StandardMaterial3D::new_gd();
        mat.set_albedo(Color::from_rgb(0.85, 0.35, 0.2));
        let mut cube = BoxMesh::new_gd();
        cube.set_material(&mat);
        mi.set_mesh(&cube.upcast::<Mesh>());
        mi.set_position(Vector3::new(0.0, 0.5, 0.0));
        root.add_child(&mi);
        return Some(root);
    }
    if !ResourceLoader::singleton().exists(path) {
        return None;
    }
    let scene = try_load::<PackedScene>(path).ok()?;
    let node = scene.instantiate()?;
    match node.try_cast::<Node3D>() {
        Ok(n) => Some(n),
        Err(mut other) => {
            other.queue_free();
            None
        }
    }
}

impl HyperWorld {
    /// Place a model standing on the ground near the body. Returns its id, or what
    /// went wrong.
    pub(crate) fn place_model(
        &mut self,
        path: &str,
        ahead: f64,
        side: f64,
    ) -> Result<i64, &'static str> {
        let frame = self
            .world
            .stand_ahead(ahead, side)
            .ok_or("no ground there")?;
        self.add_model(path, frame)
    }

    /// Add a scene as a model standing at `frame`.
    pub(crate) fn add_model(&mut self, path: &str, frame: LocalFrame) -> Result<i64, &'static str> {
        let root = load_root(path).ok_or("no such model")?;
        Ok(self.add_root(root, frame))
    }

    /// Show a scene made in code at `frame`.
    pub(crate) fn add_root(&mut self, root: Gd<Node3D>, frame: LocalFrame) -> i64 {
        self.base_mut().add_child(&root);
        self.models.add(root, frame)
    }

    pub(crate) fn remove_model(&mut self, id: i64) -> bool {
        let Some(mut m) = self.models.all.remove(&id) else {
            return false;
        };
        m.root.queue_free();
        true
    }

    /// Walk a model over the ground: `ahead` metres along its −z, turning left by
    /// `turn` radians. False if there is no ground where it would go; it stays put.
    pub(crate) fn step_model_on_ground(&mut self, id: i64, ahead: f64, turn: f64) -> bool {
        let Some(m) = self.models.all.get_mut(&id) else {
            return false;
        };
        let mut f = m.frame;
        f.step([0.0, 0.0, -ahead]);
        f.turn(turn);
        match self.world.stand(&f) {
            Some(g) => {
                m.frame = g;
                true
            }
            None => false,
        }
    }

    /// Where a model's feet touch the ground under their rest points: xyz in the
    /// model's metres, and w = 1, or w = 0 with the rest point if nothing is there.
    pub(crate) fn feet_of(&self, id: i64, rest: &PackedVector3Array) -> PackedVector4Array {
        let Some(m) = self.models.all.get(&id) else {
            return PackedVector4Array::new();
        };
        let points: Vec<[f64; 3]> = rest.as_slice().iter().map(|v| metres(*v)).collect();
        let feet = self.world.feet(&m.frame, &points, 0.9, 1.2);
        rest.as_slice()
            .iter()
            .zip(feet)
            .map(|(r, f)| match f {
                Some(p) => Vector4::new(p[0] as f32, p[1] as f32, p[2] as f32, 1.0),
                None => Vector4::new(r.x, r.y, r.z, 0.0),
            })
            .collect()
    }

    /// Tell the shader where every model is, seen from this frame's camera.
    pub(crate) fn update_models(&mut self) {
        let view = self.world.view();
        let cell = self.world.render_cell();
        for m in self.models.all.values_mut() {
            if !m.shown {
                continue;
            }
            let to_cam = view.mul(&m.frame.matrix_in(cell)).to_f32();
            let open = self.world.openness(&m.frame.anchor.pos()) as f32;
            let shine = self.world.shine_on(&m.frame.anchor.pos());
            let shine = crate::meshes::shine_v4(&shine);
            for g in &mut m.meshes {
                for (c, name) in ["m0", "m1", "m2", "m3"].iter().enumerate() {
                    let v = crate::meshes::v4(&to_cam, c);
                    g.set_instance_shader_parameter(*name, &v.to_variant());
                }
                g.set_instance_shader_parameter("open_sky", &open.to_variant());
                g.set_instance_shader_parameter("fruit_light", &shine.to_variant());
            }
        }
    }

    /// The console's `model` command; it lives here because only Godot can load models.
    pub(crate) fn model_command(&mut self, args: &[&str]) -> String {
        match args {
            ["clear"] => {
                let ids: Vec<i64> = self.models.all.keys().copied().collect();
                for id in &ids {
                    self.remove_model(*id);
                }
                format!("removed {} models", ids.len())
            }
            [path] => match self.place_model(path, 3.0, 0.0) {
                Ok(id) => format!("model {id}: {path}"),
                Err(e) => format!("error: {e}"),
            },
            _ => "error: usage: model <res://path.glb | cube | clear>".to_string(),
        }
    }
}
