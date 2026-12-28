//! What lies on the ground: a small model for each item, the same for all of a kind and
//! as large as there is much of it. The textures are those of the ground it came from
//! (`made_of` in `hyper_model.gdshader`).

use crate::HyperWorld;
use godot::builtin::Array;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, MeshInstance3D, StandardMaterial3D};
use godot::obj::EngineEnum;
use godot::prelude::*;
use h3core::materials;
use h3core::rng::Rng;
use h3core::world::survival::goods;
use h3core::world::Entity;
use std::collections::HashMap;

/// Farther away than this (m) an item is less than a few pixels wide.
const SHOWN_M: f64 = 150.0;

#[derive(Default)]
pub(crate) struct Items {
    /// The model of each, and what it was made for: its kind and width.
    models: HashMap<Entity, (i64, u16, f64)>,
    meshes: HashMap<u16, Gd<ArrayMesh>>,
}

/// A slice through a lump: where along x it is, and its outline.
type Slice = (f32, Vec<[f32; 2]>);

/// An outline of `n` corners round the middle, uneven by `rough`.
fn round(dice: &mut Rng, n: usize, high: f64, wide: f64, rough: f64) -> Vec<[f32; 2]> {
    let corner = |i: usize| {
        let a = std::f64::consts::TAU * (i as f64 + 0.5) / n as f64;
        let r = 0.5 * (1.0 + dice.range(-rough, rough));
        [(high * r * a.sin()) as f32, (wide * r * a.cos()) as f32]
    };
    (0..n).map(corner).collect()
}

/// The slices of a lump of a material, about 1 long: each has an outline of its own by
/// which you know it.
fn lump(id: &str) -> Vec<Slice> {
    let dice = &mut Rng::new(id.len() as u32);
    match id {
        // a piece split off a log: two flat sides and a round one
        "wood" => {
            let wedge = |s: f32| {
                let all = [
                    [-0.34, -0.30],
                    [-0.30, 0.34],
                    [-0.02, 0.33],
                    [0.24, 0.12],
                    [0.32, -0.22],
                ];
                all.map(|[y, z]: [f32; 2]| [y * s, z * s]).to_vec()
            };
            vec![(-0.5, wedge(0.96)), (0.1, wedge(1.04)), (0.5, wedge(0.92))]
        }
        // a bent plate, ragged at both ends
        "bark" => {
            let plate = |thick: f32, wide: f32| {
                let across = [-0.42, -0.16, 0.14, 0.40].map(|z: f32| z * wide);
                let bend = |z: f32| 0.16 - 1.3 * z * z;
                let top = across.iter().map(|&z| [bend(z) + thick, z]);
                let under = across.iter().rev().map(|&z| [bend(z) - thick, z]);
                top.chain(under).collect()
            };
            vec![
                (-0.52, plate(0.05, 0.72)),
                (-0.34, plate(0.10, 1.0)),
                (0.28, plate(0.09, 0.94)),
                (0.50, plate(0.04, 0.55)),
            ]
        }
        // a dark core, square with cut edges
        "heartwood" => {
            let core = |s: f32| {
                let all = [
                    [-0.27, -0.16],
                    [-0.16, -0.27],
                    [0.16, -0.27],
                    [0.27, -0.16],
                    [0.27, 0.16],
                    [0.16, 0.27],
                    [-0.16, 0.27],
                    [-0.27, 0.16],
                ];
                all.map(|[y, z]: [f32; 2]| [y * s, z * s]).to_vec()
            };
            vec![(-0.5, core(0.8)), (-0.42, core(1.0)), (0.5, core(0.9))]
        }
        // a drop that ran down and froze
        "resin" => vec![
            (-0.40, round(dice, 6, 0.36, 0.34, 0.08)),
            (-0.18, round(dice, 6, 0.70, 0.66, 0.08)),
            (0.10, round(dice, 6, 0.60, 0.56, 0.08)),
            (0.34, round(dice, 6, 0.24, 0.22, 0.08)),
            (0.54, round(dice, 6, 0.06, 0.06, 0.0)),
        ],
        // a knobbly ball
        "burl" => vec![
            (-0.44, round(dice, 7, 0.44, 0.46, 0.2)),
            (-0.20, round(dice, 7, 0.82, 0.84, 0.16)),
            (0.14, round(dice, 7, 0.80, 0.86, 0.18)),
            (0.42, round(dice, 7, 0.42, 0.40, 0.2)),
        ],
        // a pressed brick
        _ => {
            let brick = |s: f32| {
                let all = [[-0.24, -0.32], [0.24, -0.30], [0.22, 0.32], [-0.24, 0.30]];
                all.map(|[y, z]: [f32; 2]| [y * s, z * s]).to_vec()
            };
            vec![(-0.44, brick(0.97)), (0.44, brick(1.0))]
        }
    }
}

/// Where the middle of the tree was, across the length of the piece, for its rings.
fn pith(id: &str) -> Vector2 {
    match id {
        "wood" => Vector2::new(-0.38, -0.34),
        "bark" => Vector2::new(-2.0, 0.0),
        _ => Vector2::ZERO,
    }
}

/// The flat triangles between slices, corner by corner.
fn faces(slices: &[Slice]) -> Vec<[Vector3; 3]> {
    let at = |s: &Slice, i: usize| {
        let [y, z] = s.1[i % s.1.len()];
        Vector3::new(s.0, y, z)
    };
    let mut out = vec![];
    for pair in slices.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        for i in 0..a.1.len() {
            let (p, q, r, s) = (at(a, i), at(a, i + 1), at(b, i), at(b, i + 1));
            out.push([p, q, s]);
            out.push([p, s, r]);
        }
    }
    // the ends, from side to side: an outline may be bent
    for s in [slices.first(), slices.last()].into_iter().flatten() {
        let n = s.1.len();
        for i in 0..n / 2 {
            let (p, q) = (at(s, i), at(s, i + 1));
            let (r, t) = (at(s, n - 1 - i), at(s, (2 * n - 2 - i) % n));
            out.push([p, q, r]);
            out.push([q, t, r]);
        }
    }
    out.retain(|[a, b, c]| (*b - *a).cross(*c - *a).length() > 1e-6);
    out
}

fn mesh_of(id: &str) -> Gd<ArrayMesh> {
    let mut dice = Rng::new(9);
    let (mut pos, mut normal, mut color) = (vec![], vec![], vec![]);
    for [a, b, c] in faces(&lump(id)) {
        // Godot's front faces go clockwise
        let n = (c - a).cross(b - a).normalized();
        let middle = (a + b + c) / 3.0;
        // away from the middle of its slice, or from that of the whole at the ends
        let out = if n.x.abs() > 0.9 {
            Vector3::new(middle.x, 0.0, 0.0)
        } else {
            Vector3::new(
                0.0,
                middle.y - if id == "bark" { 0.1 } else { 0.0 },
                middle.z,
            )
        };
        let (b, c, n) = if n.dot(out) < 0.0 {
            (c, b, -n)
        } else {
            (b, c, n)
        };
        // sides that face up are a little lighter
        let tone = 0.86 + 0.14 * n.y + dice.range(-0.05, 0.05) as f32;
        for p in [a, b, c] {
            pos.push(p);
            normal.push(n);
            color.push(Color::from_rgb(tone, tone, tone));
        }
    }
    let mut arrays = Array::<Variant>::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    let mut put = |t: ArrayType, v: Variant| arrays.set(t.ord() as usize, &v);
    put(
        ArrayType::VERTEX,
        PackedVector3Array::from(pos).to_variant(),
    );
    put(
        ArrayType::NORMAL,
        PackedVector3Array::from(normal).to_variant(),
    );
    put(ArrayType::COLOR, PackedColorArray::from(color).to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

impl Items {
    /// How many are drawn.
    pub(crate) fn shown(&self) -> usize {
        self.models.len()
    }
}

impl HyperWorld {
    /// A model for an item of this kind, `width` (m) wide.
    fn item_root(&mut self, kind: u16, width: f64) -> Gd<Node3D> {
        let k = self.world.item_kinds().get(kind).clone();
        // what you carry in the living tree has models of its own
        let good = goods::good(&k.id);
        if let Some(mut own) = good.and_then(|g| crate::slice::scene(&format!("items/{}", g.model)))
        {
            own.set_scale(Vector3::splat(1.2 * width as f32));
            let mut root = Node3D::new_alloc();
            root.add_child(&own);
            return root;
        }
        let mesh = self.items.meshes.entry(kind).or_insert_with(|| {
            let mut mesh = mesh_of(&k.id);
            let mut mat = StandardMaterial3D::new_gd();
            mat.set_albedo(Color::from_rgb(k.color[0], k.color[1], k.color[2]));
            // our own shader reads these (see `Models::material`)
            if let Some(id) = materials::by_id(&k.id) {
                mat.set_meta("made_of", &(id as i64).to_variant());
                mat.set_meta("pith", &pith(&k.id).to_variant());
            }
            mesh.surface_set_material(0, &mat);
            mesh
        });
        let mut mi = MeshInstance3D::new_alloc();
        mi.set_mesh(&*mesh);
        mi.set_scale(Vector3::splat(width as f32));
        let mut root = Node3D::new_alloc();
        root.add_child(&mi);
        root
    }

    /// Models follow the items near you.
    pub(crate) fn update_items(&mut self) {
        let (eye, r_m) = (self.world.eye(), self.world.params.r_meters);
        let near =
            |i: &h3core::world::items::ShownItem| i.frame.anchor.pos().dist(&eye) * r_m < SHOWN_M;
        let shown: Vec<_> = self.world.items().filter(near).collect();
        let mut had = std::mem::take(&mut self.items.models);
        for i in shown {
            let old = had.remove(&i.entity).filter(|(id, kind, width)| {
                // it grew, or `model clear` has taken it
                let same = (*kind, *width) == (i.kind, i.width);
                let there = self.models.all.contains_key(id);
                if there && !same {
                    self.remove_model(*id);
                }
                there && same
            });
            let id = old.map_or_else(
                || {
                    let root = self.item_root(i.kind, i.width);
                    self.add_root(root, i.frame)
                },
                |o| o.0,
            );
            if let Some(m) = self.models.all.get_mut(&id) {
                m.frame = i.frame;
            }
            self.items.models.insert(i.entity, (id, i.kind, i.width));
        }
        for (id, _, _) in had.into_values() {
            self.remove_model(id);
        }
    }
}
