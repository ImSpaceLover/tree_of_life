//! Things to find on a branch: knots and knotholes, burls, resin that ran down the bark,
//! and hollow limbs.
//!
//! All of them keep away from each other and from where branches leave. Holes are only cut
//! into limbs so thick that you see their terrain wherever there is terrain, not their
//! tube, which has no holes.

use super::Kind;
use crate::features::{Feature, Stuff};
use crate::lorentz::*;
use crate::mushrooms::Room;
use crate::rng::Rng;
use crate::solid::{Ball, BallKind};
use crate::tree::Limb;
use h3_space::exact::{self, cos, cosh, sin, sinh};
use std::f64::consts::TAU;

/// Tells these dice from those of the limbs.
pub const TAG: i64 = 0xf17d;

/// Limbs at least this thick have something to find (R). Terrain goes out to 0.5 R, and
/// shows limbs thicker than a sixteenth of their distance.
const FROM: f64 = 0.032;
/// This many for each R² of bark.
const EACH: f64 = 26.0;
/// Hollow limbs are between these. Thinner walls would be too thin, and thicker limbs
/// would have halls.
const HOLLOW: (f64, f64) = (0.04, 0.12);
/// How far from the axis the middle of the hollow is, and how wide it is, in radii of the
/// limb. Down is toward the axis: the core that is left is the floor.
const ASIDE: f64 = 0.52;
const WIDE: f64 = 0.27;
/// The hollow is within this much of the limb, and leaves end there: in the wood.
const CORE: f64 = 0.9;
/// How far (R) above the bark a place is kept free where you start.
const START: f64 = 0.03;
/// How often a find looks for a free place.
const TRIES: usize = 4;

/// Of ten finds that aren't hollow, so many are knots, knotholes and burls; the others are
/// resin. And how many of the pieces of a limb that could be hollow are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finds {
    pub knots: f64,
    pub holes: f64,
    pub burls: f64,
    pub hollow: f64,
}

/// A place on a limb.
struct Spot {
    /// The nearest point of the axis, and the limb's radius.
    axis: V4,
    r: f64,
    /// Along the limb, away from the axis, and across: at the axis, square to each other.
    along: V4,
    out: V4,
    across: V4,
}

impl Spot {
    /// The point `far` from the axis there, and which way is out.
    fn up(&self, far: f64) -> (V4, V4) {
        let (c, s) = (cosh(far), sinh(far));
        (
            lin(&self.axis, c, &self.out, s),
            lin(&self.axis, s, &self.out, c),
        )
    }
    /// The same place, `by` further along and turned `around` the limb.
    fn moved(&self, by: f64, around: f64) -> Spot {
        let (c, s) = (cosh(by), sinh(by));
        let (cos, sin) = (cos(around), sin(around));
        Spot {
            axis: hnorm(&lin(&self.axis, c, &self.along, s)),
            along: lin(&self.axis, s, &self.along, c),
            out: lin(&self.out, cos, &self.across, sin),
            across: lin(&self.across, cos, &self.out, -sin),
            r: self.r,
        }
    }
}

/// What a tree has, and balls around all of it: nothing else may grow there.
#[derive(Default)]
pub struct Found {
    pub features: Vec<Feature>,
    /// What to draw of them from afar.
    pub balls: Vec<Ball>,
    pub taken: Vec<(V4, f64)>,
    /// Where no light reaches, and mushrooms may grow.
    pub rooms: Vec<Room>,
    /// See [`Solid::halls`](crate::solid::Solid::halls).
    pub halls: Vec<Feature>,
    /// The radii of `taken` again.
    sizes: Vec<Len>,
}

/// A length in the form in which it adds up with others by products alone. The exact
/// `cosh` is slow, and this is asked millions of times.
#[derive(Clone, Copy)]
struct Len(f64, f64);

impl Len {
    fn new(x: f64) -> Len {
        Len(cosh(x), sinh(x))
    }
    /// Whether `p` and `q` are farther apart than this and `more`.
    fn parts(&self, more: &Len, p: &V4, q: &V4) -> bool {
        -mdot(p, q) > self.0 * more.0 + self.1 * more.1
    }
}

/// A piece of another limb: four balls on its axis, which overlap.
struct Wood([V4; 4], Len);

impl Wood {
    fn new(p: &[V4], r: &[f64], step: f64) -> Wood {
        let at = |i: usize| {
            let f = (i as f64 + 0.5) / 4.0;
            hnorm(&lin(&p[0], 1.0 - f, &p[1], f))
        };
        let size = 1.15 * r[0].max(r[1]) + 0.125 * step;
        Wood(std::array::from_fn(at), Len::new(size))
    }
}

/// What is near the piece of limb at hand.
struct Around {
    others: Vec<Wood>,
    taken: Vec<(V4, Len)>,
}

impl Around {
    fn free(&self, p: &V4, size: f64) -> bool {
        let size = Len::new(size);
        let clear = |w: &Wood| w.0.iter().all(|q| w.1.parts(&size, p, q));
        self.taken.iter().all(|x| x.1.parts(&size, p, &x.0)) && self.others.iter().all(clear)
    }
}

impl Found {
    fn take(&mut self, p: V4, size: f64) {
        self.taken.push((p, size));
        self.sizes.push(Len::new(size));
    }
    /// All from `n` on that were taken.
    fn since(&self, n: usize) -> impl Iterator<Item = (V4, Len)> + '_ {
        let sizes = self.sizes[n..].iter();
        self.taken[n..].iter().zip(sizes).map(|(x, s)| (x.0, *s))
    }
    /// No leaves in the limb from here to there along it.
    fn clear(&mut self, at: &Spot, from: f64, to: f64) {
        let ends = [from, to].map(|x| at.moved(x, 0.0).axis);
        let rod = Feature::rod(Stuff::Hole, ends[0], ends[1], [CORE * at.r; 2], 0.0);
        self.halls.push(rod);
    }
    /// A swelling with a rim, as wide as `size` in all. Open, it is a hole so `deep`.
    fn knot(&mut self, at: &Spot, size: f64, deep: Option<f64>, dice: &mut Rng) {
        let (wide, thick) = (0.72 * size, 0.28 * size);
        let (c, out) = at.up(at.r + 0.1 * thick);
        let ring = Feature::ring(Stuff::Knot, c, out, wide, thick, 0.5 * size);
        self.features.push(ring);
        let Some(deep) = deep else {
            // the wood that grew over it
            let (c, _) = at.up(at.r - 0.3 * size);
            let over = Feature::ball(Stuff::Knot, c, 0.5 * size, 0.2 * size);
            self.features.push(over);
            return;
        };
        let (from, _) = at.up(at.r + size);
        let (to, _) = at.moved(dice.range(-0.4, 0.4) * deep, 0.0).up(at.r - deep);
        let r = wide - 0.75 * thick;
        let hole = Feature::rod(Stuff::Hole, from, to, [r, 0.75 * r], 0.3 * r);
        // it is rotten at the bottom, and wider
        let end = Feature::ball(Stuff::Hole, to, dice.range(0.9, 1.3) * r, 0.5 * r);
        self.features.extend([hole, end]);
        self.rooms.push(Room(vec![(to, 0.9 * r, out)]));
        let side = 0.4 * deep + 1.5 * r;
        self.clear(at, -side, side);
    }

    /// A heap of round lumps, `size` in radius.
    fn burl(&mut self, at: &Spot, size: f64, dice: &mut Rng) {
        let turn = TAU * dice.next();
        let n = 4 + (dice.next() * 4.0) as usize;
        for i in 0..n {
            let (r, off) = match i {
                0 => (0.72 * size, 0.0),
                _ => (dice.range(0.3, 0.5) * size, dice.range(0.35, 0.6) * size),
            };
            let around = turn + TAU * i as f64 / (n - 1) as f64;
            let aside = off * sin(around) / sinh(at.r);
            let (c, _) = at.moved(off * cos(around), aside).up(at.r + 0.1 * r);
            let melt = 0.35 * size;
            self.features.push(Feature::ball(Stuff::Burl, c, r, melt));
            self.balls.push(Ball {
                c,
                r,
                kind: BallKind::Burl,
                hue: at.r,
                way: [0.0; 4],
            });
        }
    }

    /// Resin that ran out of a crack, `long` in all and in several runs.
    fn resin(&mut self, at: &Spot, long: f64, dice: &mut Rng) {
        const PARTS: usize = 3;
        let thick = (0.03 * at.r).clamp(0.0013, 0.004);
        let n = 1 + (dice.next() * 3.0) as usize;
        let way = if dice.next() < 0.5 { -1.0 } else { 1.0 };
        for i in 0..n {
            let aside = (i as f64 - 0.5 * (n - 1) as f64) * dice.range(1.6, 2.4) * thick;
            let r = thick * dice.range(0.7, 1.1);
            let long = long * dice.range(0.4, 1.0);
            let bend = dice.range(-0.12, 0.12) * long;
            let run: [V4; PARTS + 1] = std::array::from_fn(|k| {
                let f = k as f64 / PARTS as f64;
                let aside = (aside + bend * f * f) / sinh(at.r);
                let at = at.moved(way * (f - 0.5) * long, aside);
                at.up(at.r + 0.3 * r).0
            });
            let thin = |k: usize| r * (0.45 + 0.45 * k as f64 / PARTS as f64);
            for k in 0..PARTS {
                let ends = [thin(k), thin(k + 1)];
                let part = Feature::rod(Stuff::Resin, run[k], run[k + 1], ends, 0.5 * r);
                self.features.push(part);
            }
            // where it stopped it is thickest
            let end = Feature::ball(Stuff::Resin, run[PARTS], 1.25 * r, 0.8 * r);
            self.features.push(end);
            for (k, r) in [(1, thin(1)), (2, thin(2)), (PARTS, 1.25 * r)] {
                self.balls.push(Ball {
                    c: run[k],
                    r,
                    kind: BallKind::Resin,
                    hue: 0.0,
                    way: [0.0; 4],
                });
            }
        }
    }

    /// A cave `long` along the limb from here, beside its core, with a way in that slopes
    /// down along it.
    fn hollow(&mut self, at: &Spot, long: f64, around: &Around, dice: &mut Rng) -> bool {
        const PARTS: usize = 5;
        let r = at.r;
        let wind = dice.range(-0.7, 0.7);
        let wide: [f64; PARTS + 1] = std::array::from_fn(|k| {
            let end = if k == 0 || k == PARTS { 0.75 } else { 1.0 };
            WIDE * r * end * dice.range(0.8, 1.12)
        });
        let path: [V4; PARTS + 1] = std::array::from_fn(|k| {
            let f = k as f64 / PARTS as f64;
            at.moved(f * long, wind * f).up(ASIDE * r).0
        });
        // the way in, from the second place in there to the bark
        let (k, f) = (1, 1.0 / PARTS as f64);
        let door = at.moved(f * long + 0.55 * r, wind * f);
        // a branch that leaves here would hang on nothing
        let room = path.iter().zip(&wide).all(|(p, w)| around.free(p, 1.3 * w));
        if !room || !around.free(&door.up(r).0, 0.45 * r) {
            return false;
        }
        for k in 0..PARTS {
            let ends = [wide[k], wide[k + 1]];
            let part = Feature::rod(Stuff::Hole, path[k], path[k + 1], ends, 0.1 * r);
            self.features.push(part);
        }
        let narrow = dice.range(0.13, 0.17) * r;
        let (from, _) = door.up(1.06 * r);
        // it goes on outside, or the bark would close it
        let out = toward(&path[k], &from);
        let more = exact::hdist(&path[k], &from) + 1.5 * narrow;
        let from = exact::exp_map(&path[k], &out, more);
        let hole = Feature::rod(Stuff::Hole, path[k], from, [1.3 * narrow, narrow], 0.08 * r);
        self.features.push(hole);
        // what is left of the branch that broke off there
        let (c, up) = door.up(r);
        let lip = Feature::ring(
            Stuff::Knot,
            c,
            up,
            1.75 * narrow,
            0.45 * narrow,
            0.6 * narrow,
        );
        self.features.push(lip);
        let middle = |k: usize| {
            let f = k as f64 / PARTS as f64;
            let (p, out) = at.moved(f * long, wind * f).up(ASIDE * r);
            (p, wide[k], out)
        };
        self.clear(at, -0.3 * r, long + 0.3 * r);
        self.rooms.push(Room((0..=PARTS).map(middle).collect()));
        for (p, w) in path.iter().zip(&wide) {
            self.take(*p, 1.2 * w);
        }
        self.take(door.up(r).0, 0.4 * r);
        true
    }
}

/// A ball around a limb, and how far each of its pieces can be from where that begins.
struct Reach {
    middle: V4,
    whole: Len,
    piece: Len,
}

impl Reach {
    fn new((pts, rs): &Limb, step: f64) -> Reach {
        let r = rs.iter().fold(0.0, |m: f64, r| m.max(*r));
        let middle = pts[pts.len() / 2];
        let far = pts.iter().fold(1.0, |m: f64, p| m.max(-mdot(p, &middle)));
        Reach {
            middle,
            whole: Len::new(exact::acosh(far) + r + step + 0.1),
            piece: Len::new(r + step),
        }
    }
}

/// Finds for the limbs of a tree, the first of which is its trunk. Their points are `step`
/// apart.
pub fn place(kind: &Kind, limbs: &[Limb], step: f64, dice: &mut Rng) -> Found {
    let mut found = Found::default();
    let share = &kind.finds;
    // you start where the trunk is thickest, and not in the middle of a burl
    let (pts, rs) = &limbs[0];
    let k = (0..pts.len()).max_by(|&a, &b| rs[a].total_cmp(&rs[b]));
    let k = k.expect("a trunk has points");
    found.take(pts[k], rs[k] + START);
    let all: Vec<Reach> = limbs.iter().map(|l| Reach::new(l, step)).collect();
    for (me, (pts, rs)) in limbs.iter().enumerate() {
        let wide = |k: &usize| rs[*k].min(rs[*k + 1]) >= FROM;
        if !(1..pts.len().saturating_sub(2)).any(|k| wide(&k)) {
            continue;
        }
        let me_all = &all[me];
        let mut others: Vec<usize> = (0..limbs.len()).collect();
        // as far as a find of this limb can reach
        let far = |n: usize| {
            me_all
                .whole
                .parts(&all[n].whole, &me_all.middle, &all[n].middle)
        };
        others.retain(|&n| n != me && !far(n));
        // the first piece is inside the limb it grows on, and the last a thin end
        for k in 1..pts.len().saturating_sub(2) {
            let (r0, r1) = (rs[k], rs[k + 1]);
            // the end of one that had to stop goes in short steps: no place for anything
            if r0.min(r1) < FROM || exact::hdist(&pts[k], &pts[k + 1]) < 0.9 * step {
                continue;
            }
            let along = toward(&pts[k], &pts[k + 1]);
            let [_, out, across] = complete_basis(&pts[k], &[along]);
            let start = Spot {
                axis: pts[k],
                r: r0,
                along,
                out,
                across,
            };
            let spot = |by: f64, around: f64| Spot {
                r: r0 + (r1 - r0) * by / step,
                ..start.moved(by, around)
            };
            let mid = start.moved(0.5 * step, 0.0).axis;
            let far = Len::new(step + r0.max(r1) + 0.1);
            let mut around = Around {
                others: vec![],
                taken: vec![],
            };
            for &n in &others {
                if far.parts(&all[n].whole, &mid, &all[n].middle) {
                    continue;
                }
                let (pts, rs) = &limbs[n];
                for (p, r) in pts.windows(2).zip(rs.windows(2)) {
                    if !far.parts(&all[n].piece, &mid, &p[0]) {
                        around.others.push(Wood::new(p, r, step));
                    }
                }
            }
            let taken = found.since(0);
            around
                .taken
                .extend(taken.filter(|x| !far.parts(&x.1, &mid, &x.0)));
            let mut known = found.taken.len();
            if r1 > HOLLOW.0 && r0 < HOLLOW.1 && dice.next() < share.hollow {
                for _ in 0..TRIES {
                    let long = dice.range(0.5, 0.75) * step;
                    let at = spot(0.1 * step, TAU * dice.next());
                    if found.hollow(&at, long, &around, dice) {
                        break;
                    }
                }
            }
            let many = EACH * step * TAU * sinh(0.5 * (r0 + r1));
            let many = (many + dice.next()) as usize;
            for _ in 0..many {
                around.taken.extend(found.since(known));
                known = found.taken.len();
                let (what, size) = (dice.next(), dice.next());
                let (knots, holes) = (share.knots, share.knots + share.holes);
                let burls = holes + share.burls;
                for _ in 0..TRIES {
                    let at = spot(step * dice.next(), TAU * dice.next());
                    let (p, _) = at.up(at.r);
                    let knot = (at.r * (0.10 + 0.12 * size)).clamp(0.003, 0.016);
                    let burl = (at.r * (0.3 + 0.3 * size)).clamp(0.008, 0.045);
                    let long = 0.012 + 0.025 * size;
                    let size = if what < holes {
                        1.3 * knot
                    } else if what < burls {
                        1.2 * burl
                    } else {
                        0.65 * long
                    };
                    if !around.free(&p, size) {
                        continue;
                    }
                    if what < knots {
                        found.knot(&at, knot, None, dice);
                    } else if what < holes {
                        let deep = (knot * dice.range(1.5, 3.0)).min(0.6 * at.r);
                        found.knot(&at, knot, Some(deep), dice);
                    } else if what < burls {
                        found.burl(&at, burl, dice);
                    } else {
                        found.resin(&at, long, dice);
                    }
                    found.take(p, size);
                    break;
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::tests::some_trees;
    use super::super::{grow_bare, AROUND_LIMBS, STEP};
    use super::*;
    use crate::features::{near, shape};
    use crate::params::WorldParams;
    use crate::solid::Solid;
    use crate::tiling::Cell;
    use crate::tree::{build, Growth};
    use rayon::prelude::*;

    /// How far away the wood of the tree is, features and all.
    fn ground(t: &Solid, p: &V4) -> f64 {
        let bare = t.caps.iter().map(|c| c.sdf(p)).fold(f64::MAX, f64::min);
        shape(&near(&t.features, p, 0.1), p, bare).f
    }
    /// The tree without its twigs, and only what is within `r` of `p`: quicker to ask.
    fn around(t: &Solid, p: &V4, r: f64) -> Solid {
        let mut t = t.clone();
        t.caps.retain(|c| c.sdf(p) < r);
        t.features = near(&t.features, p, r);
        t
    }
    fn bare(slot: Cell) -> Growth {
        grow_bare(7, &WorldParams::default().rules, slot)
    }
    /// The holes of each hollow: six in a row, the last of which leads out.
    fn hollows(t: &Solid) -> Vec<&[Feature]> {
        let holes = |x: &&[Feature]| x[..6].iter().all(|f| f.stuff == Stuff::Hole);
        let all = t.features.windows(7);
        all.filter(|x| holes(x) && x[6].is_ring()).collect()
    }

    /// Every kind of tree has all there is to find, and no more in one place than can be
    /// asked quickly.
    #[test]
    fn there_is_something_to_find() {
        let mut caves = 0;
        for (kind, slot, _) in some_trees(3) {
            let t = build(slot, bare(slot));
            let count = |s| t.features.iter().filter(|f| f.stuff == s).count();
            for s in [Stuff::Knot, Stuff::Burl, Stuff::Hole, Stuff::Resin] {
                assert!(count(s) > 20, "{}: {} of {s:?}", kind.name, count(s));
            }
            caves += hollows(&t).len();
            let most = t.by_cell().values().map(|h| h.features.len()).max();
            assert!(most.unwrap() < 800, "{}: {most:?} in a cell", kind.name);
        }
        assert!(caves > 40, "{caves} hollow limbs in 12 trees");
    }

    /// You can walk into a hollow limb and through it, and see out of it nowhere but where
    /// you came in.
    #[test]
    fn hollows_have_one_way_in() {
        let mut looked = 0;
        for (kind, slot, _) in some_trees(2) {
            let t = build(slot, bare(slot));
            for cave in hollows(&t).iter().take(8) {
                let t = around(&t, &cave[2].at, 0.35);
                let (inside, door) = (&cave[..5], &cave[5]);
                let mut way: Vec<V4> = inside.iter().map(|f| f.at).collect();
                way.push(inside[4].end());
                let steps = way.windows(2).map(|x| (x[0], x[1]));
                for (a, b) in steps.chain([(door.at, door.end())]) {
                    for i in 0..=10 {
                        let p = hnorm(&lin(&a, 1.0 - i as f64 / 10.0, &b, i as f64 / 10.0));
                        let room = ground(&t, &p);
                        assert!(room > 0.003, "{}: {room} R of room", kind.name);
                    }
                }
                let (mut out, mut rays) = (0, 0);
                for eye in &way {
                    let own = complete_basis(eye, &[]);
                    for i in 0..60 {
                        let z = 1.0 - (i as f64 + 0.5) / 30.0;
                        let (s, a) = ((1.0 - z * z).sqrt(), 2.4 * i as f64);
                        let dir = lin(&own[0], s * a.cos(), &own[1], s * a.sin());
                        let dir = lin(&dir, 1.0, &own[2], z);
                        let hit = (1..100).any(|k| {
                            ground(&t, &exact::exp_map(eye, &dir, 0.002 * k as f64)) < 0.0
                        });
                        out += !hit as usize;
                        rays += 1;
                    }
                }
                assert!(30 * out < rays, "{}: {out} of {rays} see out", kind.name);
                looked += 1;
            }
        }
        assert!(looked > 20, "{looked}");
    }

    /// Whatever the dice say, nothing grows where you start: on the bark around the trunk
    /// where it is thickest.
    #[test]
    fn the_start_stays_free() {
        let (kind, slot, _) = some_trees(1).swap_remove(0);
        let limbs = bare(slot).limbs;
        let (pts, rs) = &limbs[0];
        let k = (1..pts.len()).max_by(|&a, &b| rs[a].total_cmp(&rs[b]));
        let k = k.unwrap();
        let [_, u, v] = complete_basis(&pts[k], &[toward(&pts[k], &pts[k + 1])]);
        let bark: Vec<V4> = (0..12)
            .map(|i| (TAU * i as f64 / 12.0).sin_cos())
            .map(|(s, c)| exp_map(&pts[k], &lin(&u, c, &v, s), rs[k] + 0.005))
            .collect();
        (0..80u32).into_par_iter().for_each(|n| {
            let found = place(kind, &limbs, STEP, &mut Rng::new(n));
            for f in &found.features {
                let gap = bark.iter().map(|p| f.sdf(p)).fold(f64::MAX, f64::min);
                assert!(gap > 0.005, "a {:?} {gap} R from the start", f.stuff);
            }
        });
    }

    /// Every branch, twig and stalk is held by wood from its first point to its last: no
    /// hole comes near its axis, which is what holds up all that is farther out.
    #[test]
    fn no_hole_cuts_a_limb_through() {
        some_trees(3).into_par_iter().for_each(|(kind, _, g)| {
            let holes = g.features.iter().filter(|f| f.stuff == Stuff::Hole);
            let holes: Vec<(&Feature, V4, f64)> = holes
                .map(|h| (h, h.bound()))
                .map(|(h, (mid, r))| (h, mid, r))
                .collect();
            let mut least = f64::MAX;
            for (pts, rs) in &g.limbs {
                for k in 1..pts.len() {
                    for i in 0..4 {
                        let f = i as f64 / 4.0;
                        let p = hnorm(&lin(&pts[k - 1], 1.0 - f, &pts[k], f));
                        let r = rs[k - 1] + (rs[k] - rs[k - 1]) * f;
                        let near = holes.iter().filter(|h| -mdot(&h.1, &p) < cosh(h.2 + r));
                        for (h, ..) in near {
                            least = least.min(h.sdf(&p) / r);
                        }
                    }
                }
            }
            println!("{}: {least:.3} of the radius is left", kind.name);
            assert!(least > 0.15, "{}: {least} of a limb is left", kind.name);
        });
    }

    /// The balls that stand for burls and resin far away are no larger than those, and as
    /// far out as other balls may be.
    #[test]
    fn far_lumps_are_where_the_near_ones_are() {
        let mut seen = 0;
        for (kind, slot, _) in some_trees(1) {
            let t = build(slot, bare(slot));
            let lumps = |b: &&Ball| matches!(b.kind, BallKind::Burl | BallKind::Resin);
            for b in t.balls.iter().filter(lumps).step_by(37) {
                let t = around(&t, &b.c, 0.15);
                assert!(ground(&t, &b.c) < 0.0, "{}: it floats", kind.name);
                let limb = t.caps.iter().map(|c| c.sdf(&b.c)).fold(f64::MAX, f64::min);
                assert!(limb + b.r < AROUND_LIMBS, "{}: {limb}", kind.name);
                for dir in complete_basis(&b.c, &[]) {
                    for s in [-0.95, 0.95] {
                        let f = ground(&t, &exact::exp_map(&b.c, &dir, s * b.r));
                        assert!(f < 0.05 * b.r, "{}: {f} R outside", kind.name);
                    }
                }
                seen += 1;
            }
        }
        assert!(seen > 100, "{seen}");
    }
}
