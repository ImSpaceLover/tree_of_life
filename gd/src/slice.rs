//! The living tree on screen: all that grows, in one mesh with many instances for each
//! model, the stations, strands and currents, you with your wand, and what the interface
//! shows of it.

use crate::{HyperWorld, KLEIN_SCALE};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{
    Mesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node, Node3D, PackedScene, ShaderMaterial,
};
use godot::prelude::*;
use h3core::local::LocalFrame;
use h3core::world::items::{PLACES, SATCHEL};
use h3core::world::survival::growths::{Growth, Patch, Spot, KNOWN_M, MODELS, MOSS_FAR, NEAR_M};
use h3core::world::survival::{
    goods, wand,
    web::{self, Arrow, Knot, Why},
    StationKind, Way,
};
use h3core::world::World;
use std::collections::HashMap;

/// Floats for each instance: where it is, its color, and its own light.
const EACH: usize = 20;
/// What grows is laid out around an anchor that is never farther from you than this (m).
const ANCHOR_M: f64 = 30.0;
/// It is laid out again when you have gone so far (m), or at most every so many frames.
const STEP_M: f64 = 2.0;
const EVERY: u32 = 12;

/// All instances of one model.
struct Many {
    id: i64,
    mesh: Gd<MultiMesh>,
    material: Gd<ShaderMaterial>,
    struck: Vec<Vector4>,
    shares: Vec<f32>,
    /// How many triangles one of them has.
    faces: usize,
}

/// One patch, as it goes into the buffers: the model, whether it is small, and the floats.
type Laid = Vec<(u8, u8, bool, [f32; EACH])>;

#[derive(Default)]
pub(crate) struct Slice {
    many: Vec<Option<Many>>,
    chips: Vec<Option<Many>>,
    pub(crate) pieces: usize,
    anchor: Option<LocalFrame>,
    laid: HashMap<Spot, Laid>,
    seen: u64,
    at: Option<LocalFrame>,
    waited: u32,
    /// Instances and triangles as of the last layout, for the readout.
    pub(crate) shown: (usize, usize),
    /// The model of you.
    pub(crate) wick: Option<i64>,
    stations: Vec<i64>,
}

impl Slice {
    fn batches(&mut self, chips: bool) -> &mut Vec<Option<Many>> {
        if chips {
            &mut self.chips
        } else {
            &mut self.many
        }
    }
}

fn instance(anchor: &LocalFrame, p: &Patch, g: &Growth) -> [f32; EACH] {
    placed(
        anchor,
        p,
        LocalFrame::new(g.frame, anchor.r_meters),
        0.,
        g.size,
    )
}

fn placed(anchor: &LocalFrame, p: &Patch, mut f: LocalFrame, spin: f64, size: f32) -> [f32; EACH] {
    if spin != 0. {
        f.turn(spin);
    }
    let pos = f.anchor.pos();
    let at = anchor.to_m(&pos);
    let axis = |v: [f64; 3]| {
        let to = anchor.dir_to_m(&pos, &f.dir_to_h(v));
        to.map(|x| x as f32 * size)
    };
    let (x, y, z) = (
        axis([1.0, 0.0, 0.0]),
        axis([0.0, 1.0, 0.0]),
        axis([0.0, 0.0, 1.0]),
    );
    let from = anchor.dir_to_m(&p.at, &p.light.0);
    let mut out = [0.0; EACH];
    for i in 0..3 {
        out[4 * i] = x[i];
        out[4 * i + 1] = y[i];
        out[4 * i + 2] = z[i];
        out[4 * i + 3] = at[i] as f32;
        out[8 + 4 + i] = 1.0;
        out[16 + i] = from[i] as f32;
    }
    out[15] = 0.5 + 0.5 * p.open as f32;
    out[19] = p.light.1 as f32;
    out
}

/// The only mesh of a scene file.
fn mesh_in(node: &Gd<Node>) -> Option<Gd<Mesh>> {
    if let Ok(mi) = node.clone().try_cast::<MeshInstance3D>() {
        return mi.get_mesh();
    }
    node.get_children().iter_shared().find_map(|c| mesh_in(&c))
}

/// A scene from `res://models`.
pub(crate) fn scene(path: &str) -> Option<Gd<Node3D>> {
    let scene = try_load::<PackedScene>(&format!("res://models/{path}.glb")).ok()?;
    scene.instantiate()?.try_cast::<Node3D>().ok()
}

impl HyperWorld {
    fn make_many(&mut self, model: usize) -> Option<Many> {
        let mut scene = scene(&format!("growths/{}", MODELS[model]))?;
        let mesh = mesh_in(&scene.clone().upcast());
        scene.queue_free();
        let mesh = mesh?;
        let own = mesh.surface_get_material(0);
        let mut mm = MultiMesh::new_gd();
        mm.set_transform_format(TransformFormat::TRANSFORM_3D);
        mm.set_use_colors(true);
        mm.set_use_custom_data(true);
        mm.set_mesh(&mesh);
        let mut mi = MultiMeshInstance3D::new_alloc();
        mi.set_multimesh(&mm);
        let material = self.models.material(own);
        let mut ours = material.duplicate_resource();
        ours.set_shader_parameter("many", &true.to_variant());
        mi.set_material_override(&ours);
        // Godot's own culling knows nothing of H³
        let big = 1.0e7;
        mi.set_custom_aabb(Aabb::new(Vector3::splat(-big), Vector3::splat(2.0 * big)));
        mi.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        let mut root = Node3D::new_alloc();
        root.add_child(&mi);
        let frame = self.slice.anchor?;
        let id = self.add_root(root, frame);
        let m = self.models.all.get_mut(&id)?;
        m.meshes = vec![mi.upcast()];
        // around you: never out of sight
        m.reach = 1.0e4;
        Some(Many {
            id,
            mesh: mm,
            material: ours,
            struck: Vec::new(),
            shares: Vec::new(),
            faces: mesh.get_faces().len() / 3,
        })
    }

    /// Keep a separate batch for flying pieces so a hit never rearranges the patch.
    fn many(&mut self, model: usize, chips: bool, floats: Vec<f32>) -> usize {
        let n = floats.len() / EACH;
        let anchor = self.slice.anchor;
        let list = self.slice.batches(chips);
        list.resize_with(MODELS.len(), || None);
        if list[model].is_none() {
            if n == 0 {
                return 0;
            }
            let m = self.make_many(model);
            self.slice.batches(chips)[model] = m;
        }
        let Some(m) = self.slice.batches(chips)[model].as_mut() else {
            return 0;
        };
        if m.mesh.get_instance_count() != n as i32 {
            m.mesh.set_instance_count(n as i32);
        }
        if n > 0 {
            m.mesh.set_buffer(&PackedFloat32Array::from(floats));
        }
        if let (Some(model), Some(anchor)) = (self.models.all.get_mut(&m.id), anchor) {
            model.frame = anchor;
        }
        m.faces
    }

    /// Lay out what grows near you, if it has changed or you have gone on.
    pub(crate) fn update_growths(&mut self) {
        let Some(s) = &self.world.survival else {
            self.slice.pieces = 0;
            let chips = std::mem::take(&mut self.slice.chips);
            for m in std::mem::take(&mut self.slice.many)
                .into_iter()
                .chain(chips)
                .flatten()
            {
                self.remove_model(m.id);
            }
            self.slice.laid.clear();
            self.slice.anchor = None;
            self.slice.at = None;
            return;
        };
        let you = self.world.body_frame();
        let r_m = you.r_meters;
        let off = |a: &Option<LocalFrame>| {
            let far = |a: &LocalFrame| a.anchor.pos().dist(&you.anchor.pos()) * r_m;
            a.as_ref().map_or(f64::MAX, far)
        };
        self.slice.waited += 1;
        let broke = s.growths.hits.last().is_some_and(|hit| hit.broke);
        let changed = s.growths.version != self.slice.seen && (broke || self.slice.waited >= EVERY);
        if !changed && off(&self.slice.at) < STEP_M {
            return;
        }
        if off(&self.slice.anchor) > ANCHOR_M {
            self.slice.anchor = Some(you);
            self.slice.laid.clear();
        }
        let Some(anchor) = self.slice.anchor else {
            return;
        };
        (self.slice.seen, self.slice.waited) = (s.growths.version, 0);
        self.slice.at = Some(you);
        let laid = &mut self.slice.laid;
        laid.retain(|spot, _| s.growths.get(spot).is_some());
        let mut buffers = vec![vec![]; MODELS.len()];
        for (spot, p) in s.growths.patches() {
            let far = p.at.dist(&you.anchor.pos()) * r_m;
            if far > KNOWN_M {
                continue;
            }
            let all = laid.entry(*spot).or_insert_with(|| {
                let one =
                    |g: &Growth| (g.index, g.model, g.prefab().small, instance(&anchor, p, g));
                p.growths.iter().map(one).collect()
            });
            for (index, model, small, floats) in all.iter() {
                if s.growths.is_cut(spot, *index) || (*small && far > NEAR_M) {
                    continue;
                }
                let bank = far > NEAR_M && MODELS[*model as usize].starts_with("moss_bed");
                let model = if bank { MOSS_FAR } else { *model } as usize;
                buffers[model].extend_from_slice(floats);
            }
        }
        let mut shown = (0, 0);
        for (model, floats) in buffers.into_iter().enumerate() {
            let n = floats.len() / EACH;
            let faces = self.many(model, false, floats);
            if faces > 0 {
                shown.0 += n;
                shown.1 += n * faces;
            }
        }
        self.slice.shown = shown;
    }

    pub(crate) fn update_pieces(&mut self) {
        let (Some(s), Some(anchor)) = (&self.world.survival, self.slice.anchor) else {
            return;
        };
        let pieces = self.world.pieces();
        if pieces.is_empty() && self.slice.pieces == 0 {
            return;
        }
        let mut buffers = vec![vec![]; MODELS.len()];
        for piece in pieces {
            if let Some(p) = s.growths.get(&piece.spot) {
                buffers[piece.model as usize]
                    .extend_from_slice(&placed(&anchor, p, piece.at, piece.spin, piece.size));
            }
        }
        self.slice.pieces = 0;
        for (model, floats) in buffers.into_iter().enumerate() {
            let n = floats.len() / EACH;
            if self.many(model, true, floats) > 0 {
                self.slice.pieces += n;
            }
        }
    }

    /// Reuse the exact translation in the instance buffer, even after changing anchors.
    pub(crate) fn update_wounds(&mut self) {
        let Some(s) = &self.world.survival else {
            return;
        };
        let slice = &mut self.slice;
        for m in slice.many.iter_mut().flatten() {
            m.shares.clear();
        }
        for wound in s.growths.wounds(self.world.now()) {
            let Some(Some(m)) = slice.many.get_mut(wound.model as usize) else {
                continue;
            };
            let n = m.shares.len();
            if n == 16 {
                continue;
            }
            let Some((_, _, _, at)) = slice
                .laid
                .get(&wound.spot)
                .and_then(|patch| patch.iter().find(|g| g.0 == wound.index))
            else {
                continue;
            };
            let pos = Vector4::new(at[3], at[7], at[11], wound.since);
            if n < m.struck.len() {
                m.struck[n] = pos;
            } else {
                m.struck.push(pos);
            }
            m.shares.push(wound.share);
        }
        for m in slice.many.iter_mut().flatten() {
            if m.struck.is_empty() {
                continue;
            }
            let n = m.shares.len();
            m.struck.truncate(n);
            m.material
                .set_shader_parameter("struck_n", &(n as i32).to_variant());
            if n > 0 {
                m.material.set_shader_parameter(
                    "struck",
                    &PackedVector4Array::from(m.struck.as_slice()).to_variant(),
                );
                m.material.set_shader_parameter(
                    "struck_share",
                    &PackedFloat32Array::from(m.shares.as_slice()).to_variant(),
                );
            }
        }
    }

    pub(crate) fn sent_wounds(&self) -> PackedVector4Array {
        self.slice
            .many
            .iter()
            .flatten()
            .flat_map(|m| m.struck.iter().copied())
            .collect()
    }

    /// The model of you stands where your body is, and turns with it.
    pub(crate) fn update_wick(&mut self) {
        let seen = self.world.avatar().is_some();
        let frame = self.world.traveller_frame();
        let id = self.slice.wick;
        let Some(m) = id.and_then(|id| self.models.all.get_mut(&id)) else {
            return;
        };
        m.frame = frame;
        m.root.set_visible(seen);
    }

    /// Stations where they have been built.
    pub(crate) fn update_stations(&mut self) {
        let r_m = self.world.params.r_meters;
        let all = self.world.survival.as_ref();
        let all: Vec<_> = all.map_or(vec![], |s| s.stations.clone());
        let there = |id: &i64| self.models.all.contains_key(id);
        if all.len() == self.slice.stations.len() && self.slice.stations.iter().all(there) {
            for (s, id) in all.iter().zip(&self.slice.stations) {
                if let Some(m) = self.models.all.get_mut(id) {
                    m.frame = LocalFrame::new(s.frame, r_m);
                }
            }
            return;
        }
        for id in std::mem::take(&mut self.slice.stations) {
            self.remove_model(id);
        }
        for s in all {
            let path = format!("stations/{}", s.kind.name());
            if let Some(root) = scene(&path) {
                let id = self.add_root(root, LocalFrame::new(s.frame, r_m));
                self.slice.stations.push(id);
            }
        }
    }
}

fn v2([x, y]: [f64; 2]) -> Vector2 {
    Vector2::new(x as f32, y as f32)
}

fn v3([x, y, z]: [f64; 3]) -> Vector3 {
    Vector3::new(x as f32, y as f32, z as f32)
}

fn strings<'a>(all: impl IntoIterator<Item = &'a str>) -> PackedStringArray {
    all.into_iter().map(GString::from).collect()
}

/// What the interface shows. Empty in a sandbox.
pub(crate) fn info(w: &World) -> VarDictionary {
    let mut d = VarDictionary::new();
    let Some(s) = &w.survival else {
        return d;
    };
    let now = w.now();
    d.set("health", w.body_health().unwrap_or(0.0));
    let used = w.wand_in_use();
    let wand = used.and_then(|(_, own)| s.wands.get(&own));
    d.set("mana", wand.map_or(0.0, |a| a.mana));
    let kind = used.and_then(|(cell, _)| w.wand_kind(cell));
    d.set("most_mana", kind.map_or(0.0, |k| s.most_mana(k)));
    let kind = used
        .and_then(|(cell, _)| w.pocket(cell as usize))
        .map_or("", |p| p.0);
    d.set("wand", &GString::from(kind));
    d.set("bare", web::kind(kind).is_some_and(|k| k.bare));
    let mut names = ["closed"; 29];
    let mut sides = [-1i32; 29];
    // where each arrow leads, the second of a cell only for a Branch, and which are cut
    let mut aims = [-1i32; 58];
    let mut cuts = [0u8; 58];
    if let (Some(a), Some(k)) = (wand, web::kind(kind)) {
        d.set("recharge", k.recharge as f64 / 60.);
        d.set("refill", k.mana_s * (1. + 0.25 * s.boons.mana));
        for &cell in k.open {
            let i = cell as usize;
            names[i] = "";
            if let Some(p) = a.web.cells[i] {
                names[i] = p.knot.id();
                sides[i] = i32::from(p.side);
            }
        }
        for (i, arrow) in a.web.arrows(k).into_iter().enumerate() {
            match arrow {
                Arrow::None => {}
                Arrow::Whole(cell) => aims[i] = i32::from(cell),
                Arrow::Cut => cuts[i] = 1,
            }
        }
    }
    d.set("web", &strings(names));
    d.set("sides", &PackedInt32Array::from(sides.as_slice()));
    d.set("aims", &PackedInt32Array::from(aims.as_slice()));
    d.set("cuts", &PackedByteArray::from(cuts.as_slice()));
    let bar = std::array::from_fn::<_, PLACES, _>(|i| {
        w.pocket(goods::POCKETS as usize + i).unwrap_or(("", 0))
    });
    d.set("bar", &strings(bar.map(|p| p.0)));
    d.set(
        "bar_n",
        &PackedInt32Array::from(bar.map(|p| p.1 as i32).as_slice()),
    );
    d.set("place", s.selected.map_or(-1, i64::from));
    let held = s.selected.map_or("", |i| bar[i as usize].0);
    d.set("held", &GString::from(held));
    d.set("notice", &GString::from(s.notice_at(now)));
    let near = w.station_near().map_or("", |k| k.name());
    d.set("station", &GString::from(near));
    d.set(
        "pick",
        &GString::from(if near.is_empty() {
            w.pickup_label()
        } else {
            ""
        }),
    );
    d.set("loom", s.station(StationKind::Loom).next().is_some());
    d.set(
        "grafting",
        s.station(StationKind::Grafting).next().is_some(),
    );
    let (mut bag, mut many) = (PackedStringArray::new(), PackedInt32Array::new());
    let (mut works, mut fed) = (PackedByteArray::new(), PackedInt32Array::new());
    if let Some(c) = w.containers().get(SATCHEL) {
        for (i, slot) in c.slots().iter().enumerate() {
            let id = slot.map_or("", |s| w.item_kinds().get(s.kind).id.as_str());
            bag.push(&GString::from(id));
            many.push(slot.map_or(0, |s| s.n as i32));
            let charm = w.charm(i);
            works.push(charm.is_some() as u8);
            for f in charm.map_or(vec![], |c| c.1) {
                fed.push(i as i32);
                fed.push(f as i32);
            }
        }
    }
    d.set("bag", &bag);
    d.set("bag_n", &many);
    d.set("works", &works);
    d.set("fed", &fed);
    d.set("sight", v2(w.wand_sight()));
    let target = s.target(w);
    d.set("target", target.is_some());
    let what = match target {
        Some(wand::Target::Growth(spot, i)) => {
            let p = s.growths.get(&spot);
            let g = p.and_then(|p| p.growths.iter().find(|g| g.index == i));
            g.map_or("", |g| g.prefab().label)
        }
        _ => "",
    };
    d.set("target_name", &GString::from(what));
    d.set("pace", w.player.speed_m_s(w.params.r_meters));
    d.set("grounded", w.player.grounded);
    d.set("swung", now.saturating_sub(s.swung) as i64);
    d.set("bound", w.bound());
    let ride = s.ride.map_or("", |r| match r.way {
        Way::Strand => "strand",
        Way::Fall => "fall",
        Way::Current => "current",
    });
    d.set("ride", &GString::from(ride));
    d.set("perceives", s.perceives(w));
    let (down, _) = w.gravity_camera();
    d.set("down", Vector2::new(down[0] as f32, -down[1] as f32));
    // home, from where you stand: right, up and back (m)
    let home = h3core::frame::Position::new(w.player.home.0, w.player.home.1);
    d.set("home", v3(w.body_frame().to_m(&home)));
    d.set("tick", now as i64);
    d
}

/// What is only light, where the camera draws it: strands from hand to anchor, currents,
/// bursts, and who is near when you perceive it. `unit` is the length of a metre.
pub(crate) fn threads(w: &World) -> VarDictionary {
    let mut d = VarDictionary::new();
    let Some(s) = &w.survival else {
        return d;
    };
    let eye = w.eye_frame();
    let unit = KLEIN_SCALE / eye.r_meters as f32;
    let at = |p: &h3core::frame::Position| v3(eye.to_m(p)) * unit;
    d.set("unit", unit);
    let mut strands = PackedVector3Array::new();
    for c in &s.magic.cords {
        strands.push(at(&c.a.at));
        strands.push(at(&c.b.at));
    }
    d.set("strands", &strands);
    let now = w.now();
    let mut plans = PackedVector3Array::new();
    for plan in &s.magic.plans {
        plans.push(at(&plan.from));
        plans.push(at(&plan.to));
    }
    d.set("plans", &plans);
    let areas: Array<VarDictionary> = s
        .magic
        .fields
        .iter()
        .chain(&s.magic.pulses)
        .filter(|a| a.spell != wand::Spell::Construct)
        .map(|a| {
            let mut v = VarDictionary::new();
            v.set("id", a.spell.about().graft);
            v.set("at", at(&a.at));
            v.set("radius", a.radius as f32 * unit);
            v.set(
                "phase",
                if a.id == 0 {
                    now.saturating_sub(a.start) as f32 / 20.
                } else {
                    -1.
                },
            );
            v
        })
        .collect();
    d.set("areas", &areas);
    let mut blades = PackedVector3Array::new();
    for b in &s.magic.blades {
        let edge = b.arc * (0.5 - (now.saturating_sub(b.start) + 1) as f64 / b.duration as f64);
        for i in 0..=12 {
            let t = i as f64 / 12.;
            let angle = edge + t * b.arc * 0.35;
            for r in [b.radius * (0.82 + 0.18 * t), b.radius] {
                blades.push(at(&b.frame.to_h([r * angle.sin(), 0., -r * angle.cos()])));
            }
        }
    }
    d.set("blades", &blades);
    let mut marks = PackedVector4Array::new();
    for (p, eye, sail) in s.marks(w) {
        let v = at(&p);
        marks.push(Vector4::new(
            v.x,
            v.y,
            v.z,
            (eye as i32 + 2 * sail as i32) as f32,
        ));
    }
    d.set("marks", &marks);
    // each current in the camera's own hyperboloid: a place, its way, two directions aside,
    // and how far along that place is, its length, how far it is seen and how bright
    let mut currents = PackedVector4Array::new();
    if s.perceives(w) {
        let view = w.view();
        let v4 = |v: &h3core::lorentz::V4| {
            let v = view.apply(v);
            Vector4::new(v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32)
        };
        for c in w.shown_currents() {
            currents.push(v4(&c.at));
            currents.push(v4(&c.way));
            currents.push(v4(&c.aside[0]));
            currents.push(v4(&c.aside[1]));
            let [mid, long, far, bright] = [c.mid, c.long, c.far, c.bright].map(|x| x as f32);
            currents.push(Vector4::new(mid, long, far, bright));
        }
    }
    d.set("currents", &currents);
    d.set("r_m", eye.r_meters);
    d.set("riding", s.ride.is_some_and(|r| r.way == Way::Current));
    d.set("sails", s.sails(now));
    let mut bursts = PackedVector4Array::new();
    for (p, t) in &s.bursts {
        let v = at(p);
        let since = now.saturating_sub(*t) as f32 / 60.0;
        bursts.push(Vector4::new(v.x, v.y, v.z, since));
    }
    d.set("bursts", &bursts);
    let mut life = PackedVector3Array::new();
    if s.perceives(w) {
        life.extend(
            w.perceived(s.effect_range(wand::Spell::Perception, now))
                .iter()
                .map(|p| at(&p.0)),
        );
    }
    d.set("life", &life);
    d.set("perceives", s.perceives(w));
    d.set("tick", now as i64);
    d
}

/// The pockets of the pouch on the Poincaré disk: corners, middles, and for each side
/// (from corner k to k + 1) the pocket behind it or -1.
pub(crate) fn pockets() -> VarDictionary {
    let flat = |[x, y, t]: [f64; 3]| Vector2::new((x / (t + 1.0)) as f32, (y / (t + 1.0)) as f32);
    let (mut corners, mut middles) = (PackedVector2Array::new(), PackedVector2Array::new());
    let mut next = PackedInt32Array::new();
    for s in &goods::pockets().slots {
        middles.push(flat(s.middle()));
        corners.extend(s.corners().map(flat));
        for k in 0..7 {
            next.push(s.next[(k + 1) % 7].map_or(-1, i32::from));
        }
    }
    let mut d = VarDictionary::new();
    d.set("corners", &corners);
    d.set("middles", &middles);
    d.set("next", &next);
    d
}

/// Everything there is to carry: id → what the interface says and shows.
pub(crate) fn all_goods() -> VarDictionary {
    let mut d = VarDictionary::new();
    for g in goods::all_goods() {
        let mut one = VarDictionary::new();
        one.set("label", g.label);
        one.set("model", g.model);
        one.set("most", g.most as i64);
        one.set("about", g.about);
        one.set("health", g.feeds.0);
        one.set("mana", g.feeds.1);
        let spell = wand::Spell::of_graft(g.id);
        one.set("knot", Knot::of_graft(g.id).is_some());
        one.set("cost", spell.map_or(0.0, |s| s.about().mana));
        d.set(g.id, &one);
    }
    d
}

pub(crate) fn recipes() -> Array<VarDictionary> {
    let one = |r: &goods::Recipe| {
        let mut d = VarDictionary::new();
        d.set("makes", r.makes);
        d.set("label", r.label);
        d.set("hand", r.at == goods::At::Hand);
        d.set("needs", &strings(r.needs.iter().map(|n| n.0)));
        let n: Vec<i32> = r.needs.iter().map(|n| n.1 as i32).collect();
        d.set("n", &PackedInt32Array::from(n));
        d
    };
    goods::all_recipes().map(one).collect()
}

/// Keep the expensive walk off the per-frame HUD path.
pub(crate) fn steps(w: &World) -> Array<VarDictionary> {
    let Some((cell, own)) = w.wand_in_use() else {
        return Array::new();
    };
    let Some(kind) = w.pocket(cell as usize).and_then(|p| web::kind(p.0)) else {
        return Array::new();
    };
    let a = &w.survival.as_ref().unwrap().wands[&own];
    kind.casts
        .iter()
        .map(|&(button, times)| {
            let t = web::trace(&a.web, kind, button);
            let mut d = VarDictionary::new();
            d.set("button", Knot::Cast(button).id());
            d.set("mana", t.mana);
            let mut by = VarDictionary::new();
            for (name, x) in [
                ("Power", times.power),
                ("Lasts", times.duration),
                ("Range", times.range),
                ("Mana", times.mana),
                ("Recharge", times.recharge),
            ] {
                by.set(name, x);
            }
            d.set("times", &by);
            d.set("seconds", t.every as f64 / 60.);
            let cells: PackedInt32Array = a
                .web
                .line(kind, button)
                .into_iter()
                .map(i32::from)
                .collect();
            d.set("cells", &cells);
            let lines: Array<VarDictionary> = t
                .lines
                .into_iter()
                .map(|line| {
                    let mut l = VarDictionary::new();
                    l.set("depth", i64::from(line.depth));
                    l.set(
                        "branch",
                        &GString::from(line.branch.to_ascii_lowercase().to_string().trim()),
                    );
                    l.set("cell", i64::from(line.cell));
                    let passed: PackedInt32Array =
                        line.passed.iter().map(|&i| i32::from(i)).collect();
                    l.set("passed", &passed);
                    l.set("id", line.knot.id());
                    l.set(
                        "modifiers",
                        &strings(line.modifiers.iter().map(|&m| Knot::Modifier(m).id())),
                    );
                    l.set("mana", line.mana);
                    if let Knot::Spell(spell) = line.knot {
                        l.set("effect", spell.effect().about().graft);
                        let n = web::Numbers::for_spell(times, &line.modifiers, spell);
                        l.set("power", n.power);
                        l.set("duration", n.duration);
                        l.set("reach", n.reach);
                        l.set("active", n.active);
                        l.set("size", n.size);
                        l.set("speed", n.speed);
                        l.set("cast", n.cast);
                    }
                    let end = match line.end {
                        None => "",
                        Some(Why::Loop) => "loop",
                        Some(Why::Limit) => "long",
                        Some(_) => "stop",
                    };
                    l.set("end", end);
                    l
                })
                .collect();
            d.set("lines", &lines);
            d
        })
        .collect()
}
