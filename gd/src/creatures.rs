//! Creatures on screen: a model for every one that stands somewhere, placed by the
//! walker's frame. `res://creatures/creatures.gd` poses them.

use crate::HyperWorld;
use godot::prelude::*;
use h3core::local::LocalFrame;
use h3core::world::{Entity, FootState, Kind};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Creatures {
    /// The model of each creature. With its kind: a save that is loaded can bring back
    /// another kind under a handle that is in use.
    models: HashMap<(Entity, u32), i64>,
    /// What the scripts see; one entry per creature, all in the same order.
    ids: PackedInt64Array,
    speeds: PackedFloat32Array,
    feet: PackedVector4Array,
    /// The parts of bodies behind the first, in the model's space.
    parts: Array<Transform3D>,
    /// 1 for those in the air.
    flies: PackedByteArray,
    pub(crate) wing_sources: Array<VarDictionary>,
    /// Draw foot targets and body axes.
    marks: bool,
}

fn scene_of(kind: u32) -> Option<String> {
    Kind::of(kind).map(|k| format!("res://models/creatures/{}.glb", k.template()))
}

/// `part` as seen from `body`: both are in metres, a few metres apart.
fn seen_from(body: &LocalFrame, part: &LocalFrame) -> Transform3D {
    let v = |a: [f64; 3]| Vector3::new(a[0] as f32, a[1] as f32, a[2] as f32);
    let at = part.anchor.pos();
    let axis = |i: usize| v(body.dir_to_m(&at, &part.anchor.m.col(i)));
    let basis = Basis::from_cols(axis(0), axis(1), axis(2));
    Transform3D::new(basis.orthonormalized(), v(body.to_m(&at)))
}

impl HyperWorld {
    /// Models follow the creatures: new ones get one, those that are gone or out of
    /// view range lose theirs.
    pub(crate) fn update_creatures(&mut self) {
        let eye = self.world.eye();
        let view = self.world.params.view;
        let shown: Vec<_> = self
            .world
            .creatures()
            .filter(|c| c.frame.anchor.pos().dist(&eye) < view)
            .collect();
        let mut had = std::mem::take(&mut self.creatures.models);
        let (mut ids, mut speeds, mut feet, mut flies) = (vec![], vec![], vec![], vec![]);
        self.creatures.parts = Array::new();
        let listener = self.world.eye_frame();
        self.creatures.wing_sources = Array::new();
        for c in shown {
            // `model clear` may have taken it
            let old = had.remove(&(c.entity, c.kind));
            let old = old.filter(|id| self.models.all.contains_key(id));
            let made = old.or_else(|| self.add_model(&scene_of(c.kind)?, c.frame).ok());
            let Some(id) = made else { continue };
            if let Some(m) = self.models.all.get_mut(&id) {
                m.frame = c.frame;
            }
            self.creatures.models.insert((c.entity, c.kind), id);
            ids.push(id);
            speeds.push(c.speed as f32);
            flies.push(c.flies as u8);
            if c.flies {
                if let Some(kind) =
                    Kind::of(c.kind).filter(|k| matches!(k.template(), "mayfly" | "beetle"))
                {
                    let [x, y, z] = listener.to_m(&c.frame.anchor.pos());
                    let mut source = VarDictionary::new();
                    source.set("id", -id - 1);
                    source.set("cue", kind.template());
                    source.set("at", Vector3::new(x as f32, y as f32, z as f32));
                    self.creatures.wing_sources.push(&source);
                }
            }
            for part in &c.tail {
                self.creatures.parts.push(seen_from(&c.frame, part));
            }
            for (p, state) in c.feet {
                let w = match state {
                    FootState::Hanging => 0.0,
                    FootState::Planted => 1.0,
                    FootState::Stepping => 2.0,
                };
                feet.push(Vector4::new(p[0] as f32, p[1] as f32, p[2] as f32, w));
            }
        }
        for id in had.into_values() {
            self.remove_model(id);
        }
        self.creatures.ids = PackedInt64Array::from(ids);
        self.creatures.speeds = PackedFloat32Array::from(speeds);
        self.creatures.feet = PackedVector4Array::from(feet);
        self.creatures.flies = PackedByteArray::from(flies);
    }

    pub(crate) fn creatures_info(&self) -> VarDictionary {
        let c = &self.creatures;
        let mut d = VarDictionary::new();
        d.set("time_scale", self.world.time_scale);
        d.set("models", &c.ids);
        d.set("speeds", &c.speeds);
        d.set("feet", &c.feet);
        d.set("parts", &c.parts);
        d.set("flies", &c.flies);
        d
    }

    /// Points to draw over the picture (`gait on`), as [from, to, color] in scene space;
    /// a dot where both ends are the same.
    pub(crate) fn creature_marks(&self) -> VarArray {
        let mut out = VarArray::new();
        if !self.creatures.marks {
            return out;
        }
        let groups = [
            Color::from_rgb(1.0, 0.75, 0.2),
            Color::from_rgb(0.3, 0.8, 1.0),
            Color::from_rgb(0.8, 0.5, 1.0),
        ];
        let (view, cell) = (self.world.view(), self.world.render_cell());
        for c in self.world.creatures() {
            let at = |p: [f64; 3]| {
                let q = c.frame.to_h(p).in_chart(cell);
                HyperWorld::to_scene(&view.apply(&q))
            };
            let mut add = |a: [f64; 3], b: [f64; 3], color: Color| {
                out.push(&varray![at(a), at(b), color].to_variant());
            };
            for (axis, color) in [
                ([0.8, 0.0, 0.0], Color::from_rgb(1.0, 0.2, 0.2)),
                ([0.0, 0.8, 0.0], Color::from_rgb(0.2, 1.0, 0.2)),
                ([0.0, 0.0, -0.8], Color::from_rgb(0.3, 0.4, 1.0)),
            ] {
                add([0.0; 3], axis, color);
            }
            for part in &c.tail {
                let at = c.frame.to_m(&part.anchor.pos());
                add(at, at, Color::from_rgb(1.0, 1.0, 1.0));
            }
            let legs = self.world.gait(c.kind).map_or(&[][..], |g| &g.legs);
            for ((p, state), leg) in c.feet.iter().zip(legs) {
                let color = match state {
                    FootState::Hanging => Color::from_rgb(1.0, 0.0, 0.0),
                    FootState::Stepping => groups[leg.group % 3].with_alpha(0.4),
                    FootState::Planted => groups[leg.group % 3],
                };
                add(*p, *p, color);
            }
        }
        out
    }

    /// The console's `gait` command.
    pub(crate) fn gait_command(&mut self, args: &[&str]) -> String {
        match args {
            ["on"] => self.creatures.marks = true,
            ["off"] => self.creatures.marks = false,
            _ => return "error: usage: gait <on | off>".to_string(),
        }
        format!(
            "gait view {}: {} creatures",
            args[0],
            self.creatures.ids.len()
        )
    }
}
