//! Things that glow and move, such as the lamp in your hand: a glowing model each,
//! placed anew every frame.

use crate::HyperWorld;
use godot::classes::base_material_3d::Feature;
use godot::classes::{MeshInstance3D, SphereMesh, StandardMaterial3D};
use godot::prelude::*;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Glows {
    /// The model of each.
    models: HashMap<u64, i64>,
    /// One material per color, for everything of that color.
    materials: HashMap<[u32; 3], Gd<StandardMaterial3D>>,
}

impl Glows {
    fn ball(&mut self, radius: f64, color: [f32; 3]) -> Gd<Node3D> {
        let mat = self.materials.entry(color.map(f32::to_bits));
        let mat = mat.or_insert_with(|| {
            let mut m = StandardMaterial3D::new_gd();
            m.set_feature(Feature::EMISSION, true);
            m.set_emission(Color::from_rgb(color[0], color[1], color[2]));
            m
        });
        let mut ball = SphereMesh::new_gd();
        ball.set_radius(radius as f32);
        ball.set_height(2.0 * radius as f32);
        ball.set_radial_segments(16);
        ball.set_rings(8);
        ball.set_material(&*mat);
        let mut mi = MeshInstance3D::new_alloc();
        mi.set_mesh(&ball);
        let mut root = Node3D::new_alloc();
        root.add_child(&mi);
        root
    }
}

impl HyperWorld {
    pub(crate) fn update_glows(&mut self) {
        let mut had = std::mem::take(&mut self.glows.models);
        for g in self.world.glows() {
            // `model clear` may have taken it
            let old = had.remove(&g.id);
            let old = old.filter(|id| self.models.all.contains_key(id));
            let id = old.unwrap_or_else(|| {
                let root = self
                    .world
                    .spell_model(g.id)
                    .and_then(crate::slice::scene)
                    .unwrap_or_else(|| self.glows.ball(g.radius, g.color));
                self.add_root(root, g.frame)
            });
            if let Some(m) = self.models.all.get_mut(&id) {
                m.frame = g.frame;
            }
            self.glows.models.insert(g.id, id);
        }
        for id in had.into_values() {
            self.remove_model(id);
        }
    }
}
