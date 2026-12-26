//! What the ground is made of.
//!
//! The material of generated ground is a function of the place and of the branch it is
//! in ([`crate::field::CellField::material`]): computed, never stored, and apart from
//! the shape. Only what was filled in is remembered (see `bake`).

use crate::field::FAR;
use crate::lorentz::*;
use crate::params::WorldParams;
use crate::rng::{hash_n, Rng};
use crate::tiling::Cell;

/// A material's place in [`ALL`].
pub type Id = usize;

pub const WOOD: Id = 0;
pub const BARK: Id = 1;
pub const HEARTWOOD: Id = 2;
pub const RESIN: Id = 3;
/// What was filled in. Digging it out gives nothing.
pub const PACKED: Id = 4;
pub const BURL: Id = 5;

pub struct Material {
    /// Its name in saves and for scripts: never change it.
    pub id: &'static str,
    /// Its name for people.
    pub label: &'static str,
    /// Its colour (sRGB). Deep shafts are dark and lamps are orange, so they differ in
    /// brightness, not only in hue. Bark takes the colour of its branch instead.
    pub color: [f32; 3],
    /// How many ticks a scoop of it takes.
    pub ticks: u64,
    /// You see what is behind it.
    pub clear: bool,
}

pub const ALL: [Material; 6] = [
    Material {
        id: "wood",
        label: "Wood",
        color: [0.72, 0.50, 0.30],
        ticks: 5,
        clear: false,
    },
    Material {
        id: "bark",
        label: "Bark",
        color: crate::mesh::BARK,
        ticks: 5,
        clear: false,
    },
    Material {
        id: "heartwood",
        label: "Heartwood",
        color: [0.60, 0.30, 0.26],
        ticks: 12,
        clear: false,
    },
    Material {
        id: "resin",
        label: "Resin",
        color: [1.0, 0.72, 0.15],
        ticks: 7,
        clear: true,
    },
    Material {
        id: "packed",
        label: "Packed wood",
        color: [0.60, 0.50, 0.42],
        ticks: 5,
        clear: false,
    },
    Material {
        id: "burl",
        label: "Burl wood",
        color: [0.50, 0.36, 0.17],
        ticks: 9,
        clear: false,
    },
];

/// The material with this name, if there is one.
pub fn by_id(id: &str) -> Option<Id> {
    ALL.iter().position(|m| m.id == id)
}

/// How much there is of each material (cm³).
pub type Tally = [u64; ALL.len()];

/// How deep the bark is: this share of the branch's radius, but so many metres.
const BARK_SHARE: f64 = 0.04;
const BARK_M: (f64, f64) = (4.0, 10.0);
/// It never takes more than this share, which counts in small worlds.
const BARK_MOST: f64 = 0.2;
/// Heartwood is within this share of the radius from the axis...
const HEART_SHARE: f64 = 0.45;
/// ...of branches with more than this radius (m).
const HEART_FROM_M: f64 = 40.0;
/// Resin lies no deeper than this (m).
const RESIN_DEPTH_M: f64 = 30.0;
/// The radius of its pockets (m).
const RESIN_M: (f64, f64) = (1.5, 4.0);
/// Space is divided into boxes 8 to 16 m wide, and one in so many holds a pocket.
const RESIN_ONE_IN: u32 = 18;
const RESIN_BOX_M: f64 = 15.625;
/// In smaller worlds a pocket would be smaller than a voxel.
const RESIN_FROM_R_M: f64 = 700.0;
/// Tells this hash from all others made with the world's seed.
const RESIN_TAG: i64 = 4711;

/// What the materials of a world depend on besides its shape.
#[derive(Clone, Copy, Debug)]
pub struct Makeup {
    pub seed: u32,
    pub r_meters: f64,
}

impl Makeup {
    pub fn of(params: &WorldParams) -> Makeup {
        Makeup {
            seed: params.seed,
            r_meters: params.r_meters,
        }
    }
    /// How deep the bark of a branch of radius `r` is (both R).
    pub fn bark_depth(&self, r: f64) -> f64 {
        let (least, most) = (BARK_M.0 / self.r_meters, BARK_M.1 / self.r_meters);
        (BARK_SHARE * r).clamp(least, most).min(BARK_MOST * r)
    }
    /// How far heartwood reaches from the axis of a branch of radius `r` (both R).
    pub fn heart(&self, r: f64) -> f64 {
        if r * self.r_meters > HEART_FROM_M {
            HEART_SHARE * r
        } else {
            0.0
        }
    }
    /// How much deeper than resin ever lies this is (both R). Below 0 there may be some.
    pub fn too_deep_for_resin(&self, depth: f64) -> f64 {
        if self.r_meters >= RESIN_FROM_R_M {
            depth - RESIN_DEPTH_M / self.r_meters
        } else {
            FAR
        }
    }
    /// How many boxes go into a cell each way. They keep their size in metres whatever the
    /// world's scale.
    fn boxes(&self) -> f64 {
        (self.r_meters / RESIN_BOX_M).round().max(1.0)
    }
    /// What decides whether there is a pocket in box `b` of `cell` and where, if there is
    /// one. `more` is how many more there are than usual.
    fn pocket_dice(&self, cell: Cell, b: [i64; 3], more: f64) -> Option<Rng> {
        let [i, j, k] = b;
        let h = hash_n(self.seed, &[RESIN_TAG, cell.i, cell.j, cell.k, i, j, k]);
        (((h % RESIN_ONE_IN) as f64) < more).then(|| Rng::new(h))
    }
    /// The pockets in all boxes that reach between `lo` and `hi` (from 0 to 1 across
    /// `cell`), as `pocket_in` gives them.
    pub fn pockets(
        &self,
        cell: Cell,
        lo: [f64; 3],
        hi: [f64; 3],
        more: f64,
    ) -> Vec<([f64; 3], f64)> {
        if self.r_meters < RESIN_FROM_R_M || more <= 0.0 {
            return vec![];
        }
        let n = self.boxes();
        let [x, y, z] = [0, 1, 2].map(|a| {
            let least = (lo[a] * n).floor().max(0.0) as i64;
            least..((hi[a] * n).ceil().min(n) as i64)
        });
        x.flat_map(|i| y.clone().map(move |j| (i, j)))
            .flat_map(|(i, j)| z.clone().map(move |k| [i, j, k]))
            .filter_map(|b| self.pocket_in(cell, b, more))
            .collect()
    }
    /// Whether a pocket lies across the faces of the part `lo` to `hi` of `cell`: it has a
    /// wall in there, even if everything in there is ground.
    pub fn pocket_across(&self, cell: Cell, lo: [f64; 3], hi: [f64; 3], more: f64) -> bool {
        if self.r_meters < RESIN_FROM_R_M || more <= 0.0 {
            return false;
        }
        let n = self.boxes();
        // a pocket doesn't leave its box, so only boxes that a face goes through count
        let through = |x: f64| (x * n).fract() != 0.0;
        let last = n as i64 - 1;
        let first = lo.map(|x| ((x * n).floor() as i64).clamp(0, last));
        let end = hi.map(|x| ((x * n).ceil() as i64 - 1).clamp(0, last));
        (0..3).any(|a| {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            [lo[a], hi[a]]
                .into_iter()
                .filter(|x| through(*x))
                .any(|face| {
                    (first[b]..=end[b]).any(|j| {
                        (first[c]..=end[c]).any(|k| {
                            let mut at = [0; 3];
                            (at[a], at[b], at[c]) = ((face * n).floor() as i64, j, k);
                            self.pocket_in(cell, at, more)
                                .is_some_and(|([u, v, w], r)| {
                                    // how far it reaches each way, and a little more
                                    let r = 1.05 * r;
                                    let wide = [r * w, r * w, r / std::f64::consts::LN_2];
                                    let mid = [u, v, w.log2()];
                                    let meets = |x: usize| {
                                        mid[x] + wide[x] > lo[x] && mid[x] - wide[x] < hi[x]
                                    };
                                    (mid[a] - face).abs() < wide[a] && meets(b) && meets(c)
                                })
                        })
                    })
                })
        })
    }
    /// The pocket in box `b` of `cell`, if there is one: its middle in the upper half-space
    /// and its radius (R). It never crosses the walls of its box.
    fn pocket_in(&self, cell: Cell, b: [i64; 3], more: f64) -> Option<([f64; 3], f64)> {
        let n = self.boxes();
        let mut dice = self.pocket_dice(cell, b, more)?;
        let b = b.map(|x| x as f64);
        // the largest ball that fits, seen from the box's middle: its height is
        // ln 2 / n, its width 1 / (n w)
        let mid = 2f64.powf((b[2] + 0.5) / n);
        let fits = 0.48 * (1.0 / (n * mid)).min(std::f64::consts::LN_2 / n);
        let size = RESIN_M.0 + (RESIN_M.1 - RESIN_M.0) * dice.next();
        let r = (size / self.r_meters).min(fits);
        // its middle is anywhere in the box that leaves room for it
        let mut place = |b: f64, unit: f64| {
            let room = r * unit * 1.02;
            b + room + (1.0 - 2.0 * room) * dice.next()
        };
        let c = [
            place(b[0], n * mid * 2f64.powf(0.5 / n)),
            place(b[1], n * mid * 2f64.powf(0.5 / n)),
            place(b[2], n / std::f64::consts::LN_2),
        ];
        Some(([c[0] / n, c[1] / n, 2f64.powf(c[2] / n)], r))
    }
    /// How far (R) `p`, a point of `cell` in its own chart, is from the pocket of resin in
    /// its box, should there be ground: below 0 in the pocket, and `FAR` without one. No
    /// neighbouring box has to be asked.
    pub fn pocket(&self, cell: Cell, p: &V4, more: f64) -> f64 {
        let n = self.boxes();
        let [u, v, w] = to_half(p);
        let at = [u * n, v * n, w.log2() * n];
        if !at.iter().all(|x| (0.0..n).contains(x)) {
            return FAR;
        }
        let b = at.map(|x| x.floor() as i64);
        let Some((c, r)) = self.pocket_in(cell, b, more) else {
            return FAR;
        };
        let d2 = (u - c[0]).powi(2) + (v - c[1]).powi(2) + (w - c[2]).powi(2);
        // distances this small are Euclidean, scaled by the height
        (d2 / (w * c[2])).sqrt() - r
    }
}

impl Default for Makeup {
    fn default() -> Makeup {
        Makeup::of(&WorldParams::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::{EditMode, EditOp};
    use crate::field::{cells_near, CellField, FieldIndex};
    use crate::solid::{spawn_slot, Solid};
    use std::collections::HashMap;
    use std::sync::Arc;

    /// The tree at the start, with how to ask its field.
    struct Wood {
        index: FieldIndex,
        solids: HashMap<Cell, Arc<Solid>>,
        r_m: f64,
    }

    impl Wood {
        fn new(r_meters: f64) -> Wood {
            let mut params = WorldParams::default();
            params.set_scale(r_meters);
            let mut index = FieldIndex::new();
            index.set_world(&params);
            let tree = Arc::new(crate::tree::generate(&params, spawn_slot()));
            index.add_solid(&tree);
            Wood {
                index,
                solids: HashMap::from([(tree.slot, tree)]),
                r_m: r_meters,
            }
        }
        fn field(&mut self, cell: Cell) -> Arc<CellField> {
            self.index.cell_field(&self.solids, cell)
        }
        /// The thickest limb's axis: a point on it, a direction square to it, its radius.
        fn limb(&self) -> (V4, V4, f64) {
            let caps = &self.solids[&spawn_slot()].caps;
            let c = caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
            (c.a, c.n0, c.r0)
        }
        /// The direction square to that limb, so far around it (radians).
        fn side(&self, around: f64) -> V4 {
            let caps = &self.solids[&spawn_slot()].caps;
            let c = caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
            lin(&c.n0, around.cos(), &c.m0, around.sin())
        }
        /// The outermost point of the ground from the axis along `n`, near radius `r`.
        fn surface(&mut self, axis: &V4, n: &V4, r: f64) -> V4 {
            let (mut lo, mut hi) = (0.8 * r, 1.4 * r);
            for _ in 0..50 {
                let mid = 0.5 * (lo + hi);
                let f = self
                    .index
                    .eval(&self.solids, spawn_slot(), &exp_map(axis, n, mid));
                if f < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            exp_map(axis, n, lo)
        }
        fn at(&mut self, p: &V4) -> Id {
            let (c, m) = crate::tiling::locate(spawn_slot(), p);
            self.field(c).material(&m.apply(p))
        }
        /// A scoop as the hand takes it, `brush` wide (m), at `p` with `up` out of the
        /// ground there.
        fn scoop(&mut self, p: &V4, up: &V4, brush: f64, mode: EditMode) -> (EditOp, Tally) {
            let off = (brush - 0.35) / self.r_m;
            let off = if mode == EditMode::Dig { off } else { -off };
            let op = EditOp::ball(spawn_slot(), exp_map(p, up, off), brush / self.r_m, mode);
            (op, self.index.push_edit(&self.solids, op))
        }
    }

    #[test]
    fn names_stay_what_saves_know() {
        let ids: Vec<&str> = ALL.iter().map(|m| m.id).collect();
        assert_eq!(
            ids,
            ["wood", "bark", "heartwood", "resin", "packed", "burl"]
        );
        assert_eq!(by_id("resin"), Some(RESIN));
        assert_eq!(by_id("cheese"), None);
    }

    /// By any lamp the layers of a shaft can be told apart: heartwood is half as bright
    /// as wood, resin twice as bright.
    #[test]
    fn materials_differ_in_brightness() {
        let bright = |m: Id| {
            let c = ALL[m].color.map(|x| x.powf(2.2));
            0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
        };
        assert!(bright(HEARTWOOD) < 0.5 * bright(WOOD));
        assert!(bright(RESIN) > 2.0 * bright(WOOD));
        assert!((bright(PACKED) / bright(BARK) - 1.0).abs() < 0.2);
    }

    /// From the bark of the thickest limb to its axis: bark, wood, heartwood, in this
    /// order, with nothing but resin in between.
    #[test]
    fn a_shaft_goes_through_every_layer() {
        for r_m in [2000.0, 1000.0, 100.0] {
            let mut w = Wood::new(r_m);
            let (axis, n, r) = w.limb();
            let top = w.surface(&axis, &n, r);
            let deep = hdist(&top, &axis);
            let steps = 4000;
            let mut layers: Vec<Id> = vec![];
            let mut at_depth = vec![];
            for i in 1..steps {
                let d = deep * i as f64 / steps as f64;
                let m = w.at(&exp_map(&axis, &n, deep - d));
                at_depth.push((d * r_m, m));
                if m != RESIN && layers.last() != Some(&m) {
                    layers.push(m);
                }
            }
            let bark = at_depth.iter().find(|(_, m)| *m == WOOD).unwrap().0;
            if r * r_m > HEART_FROM_M {
                assert_eq!(layers, [BARK, WOOD, HEARTWOOD], "R = {r_m} m");
                assert!((3.9..10.5).contains(&bark), "{bark} m of bark");
            } else {
                assert_eq!(layers, [BARK, WOOD], "R = {r_m} m");
                assert!(bark < 0.25 * r * r_m, "{bark} m of bark");
            }
        }
    }

    /// Points on the walls and floors between cells are in both, and are of the same
    /// material in both.
    #[test]
    fn neighbouring_cells_agree() {
        let mut w = Wood::new(2000.0);
        let (axis, n, r) = w.limb();
        let top = w.surface(&axis, &n, r);
        let mut found = [0; ALL.len()];
        let mut checked = 0;
        for c in cells_near(spawn_slot(), &top, 1.2) {
            let here = w.field(c);
            let mut dice = Rng::new(hash_n(1, &[c.i, c.j, c.k]));
            for _ in 0..1500 {
                let (a, b) = (dice.next(), dice.next());
                for (p, next) in [
                    (to_h(0.0, a, 1.0 + b), c.offset(-1, 0)),
                    (to_h(a, 0.0, 1.0 + b), c.offset(0, -1)),
                    (to_h(a, b, 2.0), c.parent()),
                ] {
                    let there = w.field(next);
                    let q = crate::tiling::chart_map(c, next).apply(&p);
                    if here.eval_base(&p) > -1e-6 {
                        continue;
                    }
                    let m = here.grown(&p);
                    assert_eq!(m, there.grown(&q), "{c:?} at {p:?}");
                    found[m] += 1;
                    checked += 1;
                }
            }
        }
        assert!(checked > 500, "{checked}");
        assert!(found[WOOD] > 0 && found[HEARTWOOD] > 0, "{found:?}");
    }

    /// One box in 18 holds a pocket; pockets are 3 to 8 m across and end inside their
    /// box. The hash keeps old worlds as they are.
    #[test]
    fn pockets_are_where_they_always_were() {
        let mk = Makeup::default();
        let cell = Cell::new(3, -2, 1);
        let n = 128;
        let (mut some, mut boxes, mut sum) = (0, 0, 0u64);
        let mut volume = 0.0;
        for b in 0..4000u64 {
            let h = |s: u64| (b * 2654435761 + s * 40503) % n;
            let (i, j, k) = (h(1), h(2) / 2 + b % 64, h(3));
            let fine = 12;
            let mut inside = 0;
            for x in 0..=fine {
                for y in 0..=fine {
                    for z in 0..=fine {
                        let at = |o: u64, s: u64| {
                            (o as f64 + (s as f64 / fine as f64).min(1.0 - 1e-9)) / n as f64
                        };
                        let p = to_h(at(i, x), at(j, y), 2f64.powf(at(k, z)));
                        if mk.pocket(cell, &p, 1.0) < 0.0 {
                            inside += 1;
                            sum = sum.rotate_left(5) ^ (b * 4096 + x * 256 + y * 16 + z);
                            let edge = [x, y, z].iter().any(|&s| s == 0 || s == fine);
                            assert!(!edge, "a pocket touches the wall of its box");
                        }
                    }
                }
            }
            boxes += 1;
            some += (inside > 0) as u32;
            let w = 2f64.powf((k as f64 + 0.5) / n as f64);
            let size = (2000.0 / n as f64).powi(3) * std::f64::consts::LN_2 / (w * w);
            volume += size * inside as f64 / (fine as f64).powi(3);
        }
        assert!((150..300).contains(&some), "{some} of {boxes} boxes");
        let each = volume / some as f64;
        assert!((40.0..200.0).contains(&each), "{each} m³ each");
        assert_eq!(sum, 0x8ab7d06605362eb5, "pockets moved: {sum:#x}");
        // too small to see: none
        let small = Makeup {
            r_meters: 300.0,
            ..mk
        };
        assert!(small.too_deep_for_resin(0.001) > 0.0);
    }

    /// What twenty scoops give is the volume of the hole they leave, whichever cells it
    /// lies in, and all of it is bark near the surface.
    #[test]
    fn a_hole_gives_what_was_in_it() {
        for r_m in [2000.0, 1000.0] {
            let mut w = Wood::new(r_m);
            let walls = walls_near(&mut w);
            assert_eq!(walls.len(), 3, "R = {r_m}");
            for (top, up) in walls {
                let mut got = 0u64;
                let mut ops = vec![];
                let mut depth = 0.0;
                for _ in 0..20 {
                    let p = exp_map(&top, &up, -depth / r_m);
                    let up = scale(&toward(&p, &exp_map(&top, &up, 1.0 / r_m)), 1.0);
                    let (op, t) = w.scoop(&p, &up, 3.0, EditMode::Dig);
                    got += t.iter().sum::<u64>();
                    assert_eq!(t[PACKED], 0);
                    ops.push(op);
                    depth += 0.33;
                }
                let hole = hole(&mut w, &ops);
                let off = got as f64 / 1e6 / hole - 1.0;
                assert!(off.abs() < 0.02, "R = {r_m}: {got} cm³ of {hole} m³: {off}");
            }
        }
    }

    /// Filling where nobody dug gives nothing, not even a crumb, and digging keeps no
    /// record of filling.
    #[test]
    fn fills_on_untouched_bark_give_nothing() {
        let mut w = Wood::new(2000.0);
        let caps = &w.solids[&spawn_slot()].caps;
        let c = *caps.iter().max_by(|a, b| a.r0.total_cmp(&b.r0)).unwrap();
        for n in 0..40 {
            let a = n as f64 / 40.0 * std::f64::consts::TAU;
            let out = add(&scale(&c.n0, a.cos()), &scale(&c.m0, a.sin()));
            let top = w.surface(&c.a, &out, c.r0);
            let up = scale(&toward(&top, &c.a), -1.0);
            let (_, t) = w.scoop(&top, &up, 3.0, EditMode::Fill);
            assert_eq!(t, Tally::default(), "fill {n}");
        }
    }

    /// Places on thick limbs, and which way is up there: any, one on a wall between
    /// cells, one on a floor.
    fn walls_near(w: &mut Wood) -> Vec<(V4, V4)> {
        let tree = w.solids[&spawn_slot()].clone();
        let mut out: [Option<(V4, V4)>; 3] = [None; 3];
        for c in tree.caps.iter().filter(|c| c.r0 > 0.1) {
            let mut last: Option<Cell> = None;
            for i in 0..2000 {
                let a = i as f64 / 2000.0 * std::f64::consts::TAU;
                let dir = add(&scale(&c.n0, a.cos()), &scale(&c.m0, a.sin()));
                let (cell, _) = crate::tiling::locate(spawn_slot(), &exp_map(&c.a, &dir, c.r0));
                let kind = match last.replace(cell) {
                    None => 0,
                    Some(b) if b.k != cell.k => 2,
                    Some(b) if b != cell => 1,
                    _ => continue,
                };
                if out[kind].is_none() {
                    let top = w.surface(&c.a, &dir, c.r0);
                    out[kind] = Some((top, scale(&toward(&top, &c.a), -1.0)));
                }
            }
        }
        out.into_iter().flatten().collect()
    }

    /// The volume (m³) of the ground that `ops` took away, counted finely.
    fn hole(w: &mut Wood, ops: &[EditOp]) -> f64 {
        let r_m = w.r_m;
        let mid = ops[ops.len() / 2].center;
        let step = 0.12 / r_m;
        let basis = complete_basis(&mid, &[]);
        let n = (9.0 / r_m / step) as i32;
        let mut count = 0u64;
        for i in -n..=n {
            for j in -n..=n {
                for k in -n..=n {
                    let v = [i, j, k].map(|x| x as f64 * step);
                    let d = lin(&lin(&basis[0], v[0], &basis[1], v[1]), 1.0, &basis[2], v[2]);
                    let len = mdot(&d, &d).max(0.0).sqrt();
                    let p = if len > 0.0 {
                        exp_map(&mid, &scale(&d, 1.0 / len), len)
                    } else {
                        mid
                    };
                    if !ops.iter().any(|o| hdist(&o.center, &p) < o.radius) {
                        continue;
                    }
                    let (c, m) = crate::tiling::locate(spawn_slot(), &p);
                    count += (w.field(c).eval_base(&m.apply(&p)) < 0.0) as u64;
                }
            }
        }
        count as f64 * (step * r_m).powi(3)
    }

    /// Filling and digging the same place again and again gives nothing, and what was
    /// filled in is packed; digging on below it gives wood as if nobody had filled.
    #[test]
    fn filling_a_hole_makes_no_wood() {
        let mut w = Wood::new(2000.0);
        let mut plain = Wood::new(2000.0);
        let (axis, _, r) = w.limb();
        // on the first side without resin
        let tops = (0..60).map(|i| {
            let n = w.side(0.1 * i as f64);
            w.surface(&axis, &n, r)
        });
        let tops: Vec<V4> = tops.collect();
        let clean = |t: &&V4| w.at(&exp_map(t, &toward(t, &axis), 3.5 / 2000.0)) == BARK;
        let top = *tops.iter().find(clean).unwrap();
        let up = scale(&toward(&top, &axis), -1.0);
        let at = |d: f64| exp_map(&top, &up, -d / 2000.0);
        let dig = |w: &mut Wood, d: f64| w.scoop(&at(d), &up, 3.0, EditMode::Dig).1;
        let first = dig(&mut w, 0.0);
        assert_eq!(first, dig(&mut plain, 0.0));
        assert!(first[BARK] > 300_000 && first[PACKED] == 0, "{first:?}");
        // among them the very place that is filled below
        for d in [0.35, 0.5, 0.7, 1.05, 1.4, 1.75] {
            dig(&mut w, d);
            dig(&mut plain, d);
        }
        for _ in 0..100 {
            let filled = w.scoop(&at(0.5), &up, 3.0, EditMode::Fill).1;
            assert_eq!(filled, Tally::default());
            assert_eq!(w.at(&at(0.7)), PACKED);
            assert_eq!(dig(&mut w, 0.5), Tally::default());
        }
        assert_eq!(w.at(&at(3.5)), BARK, "nobody touched this");
        for d in [2.1, 2.4, 2.7, 5.0] {
            assert_eq!(dig(&mut w, d), dig(&mut plain, d), "{d} m down");
        }
        // built on top of the bark: gives nothing, and the bark is still there
        let mut w = Wood::new(2000.0);
        w.scoop(&at(-0.5), &up, 3.0, EditMode::Fill);
        assert_eq!(w.at(&at(-0.7)), PACKED);
        let (mut a, mut b) = (0, 0);
        let mut plain = Wood::new(2000.0);
        for d in [-0.6, -0.3, 0.0, 0.3] {
            a += dig(&mut w, d)[BARK];
            b += dig(&mut plain, d)[BARK];
        }
        assert!(a.abs_diff(b) < 100, "{a} and {b} cm³");
    }

    /// A cell baked again (after a load, or when its tree comes back) remembers what
    /// was filled in and gives nothing for what was dug before.
    #[test]
    fn baking_again_changes_nothing() {
        let mut w = Wood::new(2000.0);
        let (axis, n, r) = w.limb();
        let top = w.surface(&axis, &n, r);
        let up = scale(&toward(&top, &axis), -1.0);
        let mut ops = vec![];
        for (d, mode) in [
            (0.0, EditMode::Dig),
            (0.3, EditMode::Dig),
            (0.6, EditMode::Fill),
            (0.4, EditMode::Dig),
        ] {
            ops.push(w.scoop(&exp_map(&top, &up, -d / 2000.0), &up, 3.0, mode).0);
        }
        let mut again = Wood::new(2000.0);
        for op in ops {
            again.index.push_edit_later(op);
        }
        let below = exp_map(&top, &up, -0.7 / 2000.0);
        let (a, b) = (
            w.scoop(&below, &up, 3.0, EditMode::Dig).1,
            again.scoop(&below, &up, 3.0, EditMode::Dig).1,
        );
        assert_eq!(a, b);
        assert!(a[BARK] > 0);
    }
}
