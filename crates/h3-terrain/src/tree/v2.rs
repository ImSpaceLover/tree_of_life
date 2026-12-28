//! Generator 2: few, giant trees of four kinds, with trunks that look like trunks and
//! fruits on twigs. You see one or two at a time, rarely more than four.
//!
//! Every limb throws dice of its own, which it has from the limb it grows on. So one that
//! is left out, or gets another feature, changes nothing about the others. All lengths and
//! angles come from [`h3_space::exact`], so a tree is the same to the last digit on every
//! computer; `tests/golden.rs` holds it to that.

use super::v1::Seed;
use super::{Grain, Growth, Limb};
use crate::features::{Feature, Stuff};
use crate::lorentz::*;
use crate::mushrooms::{self, Room};
use crate::params::{Rules, SLOT_MARGIN, SOLID_REACH};
use crate::rng::{hash_n, Rng};
use crate::solid::{spawn_slot, Ball, BallKind};
use crate::tiling::*;
use h3_space::exact::{self, cos, pow, sin};
use std::collections::VecDeque;
use std::f64::consts::TAU;

pub(super) mod finds;
pub(super) mod kinds;
pub(super) mod twigs;
pub use kinds::{kind_of, Kind};

/// Mixed into every seed.
pub const VERSION: i64 = 2;

/// Step length of the turtle.
pub(super) const STEP: f64 = 0.2;
/// Turning rate range (radians per R).
const CURVATURE: (f64, f64) = (0.2, 0.55);
/// How much of that a trunk turns.
const TRUNK_CURVATURE: f64 = 0.4;
/// Pull toward the light (the ideal point the sky glows from), per R.
const TROPISM: f64 = 0.1;
/// A fork comes this much earlier or later than the usual spacing.
const FORK_JITTER: (f64, f64) = (0.6, 1.6);
/// Pipe-model exponent: r^e = Σ rᵢ^e. The higher, the thicker the limbs of a crown.
const PIPE_EXPONENT: f64 = 3.3;
/// Smallest radius before a branch ends.
const MIN_RADIUS: f64 = 0.012;
/// How much wider a side branch is where it leaves.
const FLARE: f64 = 1.3;
/// Each side branch leaves this much farther around the limb than the last (radians).
const AROUND: f64 = 2.4;
/// Steps a whole tree may take. No tree of the usual rules comes near it.
const MAX_NODES: usize = 60_000;
/// Distance from the reach/slot boundary where limbs start to turn back and taper out.
const BOUNDARY_SOFT: f64 = 1.2;
/// Leaf clump size at branch tips, and along thin branches.
const TIP_CLUMP: (f64, f64) = (0.13, 0.24);
const SIDE_CLUMP: (f64, f64) = (0.08, 0.13);
/// Limbs thinner than this carry leaves.
const LEAFY: f64 = 0.05;
/// How many places for a tree have one, next to version 1. Each has as much wood, leaves
/// and fruits as dozens of those had.
const SPARSE: f64 = 0.008;
/// Nothing of a tree but its leaves and fruits is farther (R) than this from the surface
/// of what [`grow_bare`] grows.
pub const AROUND_LIMBS: f64 = twigs::FAR;
pub const LARGEST_FRUIT: f64 = twigs::LARGEST;
/// How far outside its slot, and how far from its root, limbs may grow; and the lowest `w`
/// inside a slot.
const MARGIN: f64 = 2.0;
const REACH: f64 = 4.5;
const SLOT_BOTTOM: f64 = 1.0 / 64.0;
const _: () = assert!(MARGIN + AROUND_LIMBS <= SLOT_MARGIN && REACH + AROUND_LIMBS <= SOLID_REACH);

/// What later versions change about the way a tree grows. All lengths of these rules are
/// those of a tree of size 1.
pub(super) struct Plan {
    pub size: f64,
    /// How far from its root limbs may grow, and how far outside its slot if that matters.
    pub reach: f64,
    pub margin: Option<f64>,
}

const PLAN: Plan = Plan {
    size: 1.0,
    reach: REACH,
    margin: Some(MARGIN),
};

/// Whether a slot has a tree. Those that do had one in version 1 as well.
pub fn grows(rules: &Rules, first: &Seed) -> bool {
    first.slot == spawn_slot() || first.roll < SPARSE * rules.density
}

/// Where it is rooted: where version 1 roots it, to the last digit.
fn root_of(first: &Seed) -> V4 {
    let [x, y, z] = first.at;
    to_h(0.25 + 0.5 * x, 0.25 + 0.5 * y, pow(6.0, z) / 32.0)
}

fn rand_tan(p: &V4, r: &mut Rng) -> V4 {
    let v = [r.next() - 0.5, r.next() - 0.5, r.next() - 0.5, 0.0];
    snorm(&tangent_at(p, &v))
}

/// Where a tree may grow: so far from its root, and so far outside its slot.
struct Bounds<'a> {
    plan: &'a Plan,
    root: V4,
    /// cosh of the distances from the root and from the slot where its edge begins.
    soft: (f64, f64),
}

impl Bounds<'_> {
    fn new(plan: &Plan, root: V4) -> Bounds<'_> {
        let soft = |far: f64| exact::cosh((far - BOUNDARY_SOFT) * plan.size);
        Bounds {
            plan,
            root,
            soft: (soft(plan.reach), plan.margin.map_or(f64::INFINITY, soft)),
        }
    }
    /// How far a point may still go before it leaves, if it is near the edge.
    fn left(&self, p: &V4) -> Option<f64> {
        let far = |cosh: f64| exact::acosh(cosh) / self.plan.size;
        let root = -mdot(&self.root, p);
        let Some(margin) = self.plan.margin else {
            return (root > self.soft.0).then(|| self.plan.reach - far(root));
        };
        let slot = box_cosh(to_half(p), 0.0, 0.0, 1.0, SLOT_BOTTOM, 2.0);
        let near = root > self.soft.0 || slot > self.soft.1;
        near.then(|| (self.plan.reach - far(root)).min(margin - far(slot)))
    }
}

/// The two directions a limb can turn to, kept at right angles to it as it goes on.
fn turned(p: &V4, t: &V4, n1: &V4, n2: &V4) -> (V4, V4) {
    let n1 = snorm(&orth_to(&tangent_at(p, n1), t));
    let n2 = snorm(&orth_to(&orth_to(&tangent_at(p, n2), t), &n1));
    (n1, n2)
}

/// A limb that is still to grow.
struct Bud {
    p: V4,
    t: V4,
    /// Its radius, and how much wider it starts.
    r: f64,
    flare: f64,
    depth: u32,
    len: f64,
    /// What its dice come from.
    id: u32,
}

struct Tree<'a> {
    kind: &'a Kind,
    rules: &'a Rules,
    bounds: Bounds<'a>,
    girth: f64,
    nodes: usize,
    buds: VecDeque<Bud>,
    limbs: Vec<Limb>,
    balls: Vec<Ball>,
}

impl Tree<'_> {
    fn clump(&mut self, p: &V4, size: f64, dice: &mut Rng) {
        let size = size * self.bounds.plan.size;
        let n = 1 + self.rules.foliage.round() as usize;
        for _ in 0..n {
            let dir = rand_tan(p, dice);
            let c = exact::exp_map(p, &dir, size * (0.3 + 0.9 * dice.next()));
            self.balls.push(Ball {
                c,
                r: size * (0.45 + 0.55 * dice.next()),
                kind: BallKind::Leaf,
                hue: dice.next(),
                way: [0.0; 4],
            });
        }
    }

    /// Grow one limb. Its side branches wait in `buds`.
    fn grow(&mut self, bud: Bud) -> Limb {
        let Bud {
            mut p,
            mut t,
            mut r,
            flare,
            depth,
            len,
            id,
        } = bud;
        let k = self.kind;
        let size = self.bounds.plan.size;
        let trunk = depth == 0;
        let mut dice = Rng::new(id);
        let mut limb = (vec![p], vec![r * flare * size]);
        let [_, mut n1, mut n2] = complete_basis(&p, &[t]);
        let ph: [f64; 4] = std::array::from_fn(|_| dice.next() * TAU);
        let f: [f64; 4] = std::array::from_fn(|i| match i % 2 {
            0 => dice.range(0.5, 1.2),
            _ => dice.range(1.6, 3.0),
        });
        let turns = k.bend * if trunk { TRUNK_CURVATURE } else { 1.0 };
        let curv = turns * dice.range(CURVATURE.0, CURVATURE.1);
        let spacing = k.spacing.0 + (k.spacing.1 - k.spacing.0) * self.rules.branching;
        let decay = pow(k.taper, STEP / len);
        let step = STEP * size;
        let (ch, sh) = (exact::cosh(step), exact::sinh(step));
        let mut s = 0.0;
        let gap = spacing * dice.range(FORK_JITTER.0, FORK_JITTER.1);
        let mut next = if trunk {
            dice.range(k.clear.0, k.clear.1)
        } else {
            0.5 * gap
        };
        let mut az = dice.next() * TAU;
        let mut forks = 0;
        let mut cut = false;
        while s < len && self.nodes < MAX_NODES {
            let wave =
                |i: usize| curv * (sin(s * f[i] + ph[i]) + 0.6 * sin(s * f[i + 1] + ph[i + 1]));
            let mut nt = lin(&lin(&t, 1.0, &n1, wave(0) * STEP), 1.0, &n2, wave(2) * STEP);
            nt = lin(&nt, 1.0, &toward(&p, &LIGHT), TROPISM * STEP);
            // near the edge of the allowed region, turn back toward the root and taper out
            // quickly, so limbs end as thin tips
            let left = self.bounds.left(&p);
            let edge = left.map_or(0.0, |l| (1.0 - l / BOUNDARY_SOFT).clamp(0.0, 1.0));
            if edge > 0.0 {
                nt = lin(&nt, 1.0, &toward(&p, &self.bounds.root), 1.5 * edge * STEP);
            }
            t = snorm(&tangent_at(&p, &nt));
            (n1, n2) = turned(&p, &t, &n1, &n2);
            (p, t) = (hnorm(&lin(&p, ch, &t, sh)), lin(&p, sh, &t, ch));
            r *= decay * (1.0 - 0.35 * edge);
            s += STEP;
            self.nodes += 1;
            limb.0.push(p);
            limb.1.push(r * size);
            // one more step after this one, or the tip that closes it, stays inside
            if left.is_some_and(|l| l <= 3.0 * STEP) {
                cut = true;
                break;
            }
            if r < MIN_RADIUS {
                break;
            }
            if r < LEAFY && dice.next() < 0.1 * k.leaves * self.rules.foliage {
                let size = dice.range(SIDE_CLUMP.0, SIDE_CLUMP.1);
                self.clump(&p, size, &mut dice);
            }
            // where they are close together, several leave from one place
            while s >= next && depth < k.depth && edge < 0.5 && r > MIN_RADIUS {
                next += spacing * dice.range(FORK_JITTER.0, FORK_JITTER.1);
                let share = dice.range(k.side.0, k.side.1);
                let r_side = r * pow(share, 1.0 / PIPE_EXPONENT);
                r *= pow(1.0 - share, 1.0 / PIPE_EXPONENT);
                az += AROUND;
                let a = dice.range(k.angle.0, k.angle.1);
                let radial = lin(&n1, cos(az), &n2, sin(az));
                let side = snorm(&lin(&t, cos(a), &radial, sin(a)));
                let more = dice.range(1.5, 3.5) * (r_side / self.girth).sqrt();
                forks += 1;
                self.buds.push_back(Bud {
                    p,
                    t: side,
                    r: r_side,
                    flare: FLARE,
                    depth: depth + 1,
                    len: ((len - s) * 0.6 + more).max(1.0),
                    id: hash_n(id, &[forks]),
                });
                // the limb gives way a little
                t = snorm(&tangent_at(&p, &lin(&t, 1.0, &radial, -0.18)));
                (n1, n2) = turned(&p, &t, &n1, &n2);
            }
        }
        // if the edge still cut a thick limb, close it with a short, fast taper
        if cut && r > MIN_RADIUS * 2.0 {
            for _ in 0..3 {
                (p, t) = exact::step(&p, &t, step * 0.3);
                r *= 0.4;
                limb.0.push(p);
                limb.1.push(r * size);
            }
        }
        if r < 0.07 || depth >= 2 {
            let size = k.puff * dice.range(TIP_CLUMP.0, TIP_CLUMP.1);
            self.clump(&p, size, &mut dice);
        }
        limb
    }
}

/// Grow the tree of a slot (nothing if the slot has none).
pub fn grow(seed: u32, rules: &Rules, slot: Cell) -> Growth {
    let (mut g, rooms) = with_finds(seed, rules, slot);
    if !g.limbs.is_empty() {
        // dice of their own: they came later than the rest, which may not change
        let holes: Vec<Feature> = g
            .features
            .iter()
            .filter(|f| f.stuff == Stuff::Hole)
            .copied()
            .collect();
        g.glow = mushrooms::grow(hash_n(id_of(seed, slot), &[mushrooms::TAG]), &rooms, &holes);
        let mut dice = Rng::new(hash_n(seed, &[slot.i, slot.j, slot.k, twigs::TAG, VERSION]));
        let rate = kind_of(seed, slot).twigs;
        twigs::hang(rate, &mut g.limbs, &mut g.balls, &g.taken, &mut dice);
    }
    g
}

/// The same without twigs and fruits, which are too small to be seen from afar and take
/// longer to grow than all the rest.
pub fn grow_bare(seed: u32, rules: &Rules, slot: Cell) -> Growth {
    with_finds(seed, rules, slot).0
}

/// The same, and where mushrooms may grow.
fn with_finds(seed: u32, rules: &Rules, slot: Cell) -> (Growth, Vec<Room>) {
    let mut growth = grow_limbs(seed, rules, slot);
    if growth.limbs.is_empty() {
        return (growth, vec![]);
    }
    let mut dice = Rng::new(hash_n(id_of(seed, slot), &[finds::TAG]));
    let found = finds::place(kind_of(seed, slot), &growth.limbs, STEP, &mut dice);
    growth.balls.extend(found.balls);
    (growth.features, growth.taken) = (found.features, found.taken);
    growth.halls = found.halls;
    (growth, found.rooms)
}

/// What the dice of a slot's tree start from.
fn id_of(seed: u32, slot: Cell) -> u32 {
    hash_n(seed, &[slot.i, slot.j, slot.k, 65, VERSION])
}

/// Limbs and leaves alone, without what there is to find on them.
pub fn grow_limbs(seed: u32, rules: &Rules, slot: Cell) -> Growth {
    let first = Seed::of(seed, slot);
    let root = root_of(&first);
    let kind = kind_of(seed, slot);
    let mut dice = Rng::new(id_of(seed, slot));
    let growth = sprout(root, kind, &mut dice);
    if !grows(rules, &first) {
        return growth;
    }
    let axis = rand_tan(&root, &mut dice);
    crown(&PLAN, rules, kind, growth, axis, id_of(seed, slot), dice)
}

/// A tree of a kind that has nothing yet.
pub(super) fn sprout(root: V4, kind: &Kind, dice: &mut Rng) -> Growth {
    Growth {
        root,
        grain: Grain {
            tint: dice.range(0.9, 1.1),
            ..kind.grain
        },
        pull: 1.0,
        moon: 0.0,
        limbs: vec![],
        balls: vec![],
        features: vec![],
        taken: vec![],
        glow: vec![],
        halls: vec![],
    }
}

/// Grow the trunk along `axis`, both ways from the root, and all limbs on it.
pub(super) fn crown(
    plan: &Plan,
    rules: &Rules,
    kind: &Kind,
    mut growth: Growth,
    axis: V4,
    id: u32,
    mut dice: Rng,
) -> Growth {
    let root = growth.root;
    let girth = rules.girth * kind.girth;
    let mut tree = Tree {
        kind,
        rules,
        bounds: Bounds::new(plan, root),
        girth,
        nodes: 0,
        buds: VecDeque::new(),
        limbs: vec![],
        balls: vec![],
    };
    let mut half = |t: V4, r: f64, n: i64| {
        let len = dice.range(kind.length.0, kind.length.1);
        let id = hash_n(id, &[-n]);
        tree.grow(Bud {
            p: root,
            t,
            r,
            flare: 1.0,
            depth: 0,
            len,
            id,
        })
    };
    let a = half(axis, girth, 1);
    let b = half(scale(&axis, -1.0), girth, 2);
    let trunk = (
        a.0.into_iter()
            .rev()
            .chain(b.0.into_iter().skip(1))
            .collect(),
        a.1.into_iter()
            .rev()
            .chain(b.1.into_iter().skip(1))
            .collect(),
    );
    tree.limbs.push(trunk);
    while let Some(bud) = tree.buds.pop_front() {
        if tree.nodes >= MAX_NODES {
            break;
        }
        let limb = tree.grow(bud);
        tree.limbs.push(limb);
    }
    (growth.limbs, growth.balls) = (tree.limbs, tree.balls);
    growth
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::tree::build;
    use rayon::prelude::*;

    const SEED: u32 = 7;

    /// Trees around the start, up to `n` of each kind.
    pub fn some_trees(n: usize) -> Vec<(&'static Kind, Cell, Growth)> {
        let rules = WorldParams::default().rules;
        let mut found: Vec<(&Kind, Cell)> = vec![];
        for i in 0..160_000 {
            let slot = spawn_slot().offset(i % 400 - 200, i / 400 - 200);
            let kind = kind_of(SEED, slot);
            let enough = found.iter().filter(|f| f.0 == kind).count() >= n;
            if !enough && grows(&rules, &Seed::of(SEED, slot)) {
                found.push((kind, slot));
            }
        }
        assert_eq!(
            found.len(),
            n * kinds::KINDS.len(),
            "not enough of every kind"
        );
        let trees = found.into_par_iter();
        trees.map(|(k, s)| (k, s, grow(SEED, &rules, s))).collect()
    }

    /// Whatever its kind, a tree is wide and full, its trunk is thick and long, and it
    /// stays where a tree may be.
    #[test]
    fn trees_are_giant_and_stay_in_their_place() {
        let rules = WorldParams::default().rules;
        for (kind, slot, g) in some_trees(6) {
            let name = kind.name;
            let wood = g.limbs.iter().flat_map(|l| l.0.iter().zip(&l.1));
            let fruits = g.balls.iter().filter(|b| b.kind == BallKind::Fruit);
            let fruits = fruits.map(|b| (&b.c, &b.r));
            for (p, r) in wood.chain(fruits.clone()) {
                let far = hdist(p, &g.root) + r;
                assert!(far < SOLID_REACH, "{name}: {far} R from its root");
                let out = box_cosh(to_half(p), 0.0, 0.0, 1.0, SLOT_BOTTOM, 2.0);
                let out = out.acosh() + r;
                assert!(out < SLOT_MARGIN, "{name}: {out} R outside {slot:?}");
            }
            let bare = grow_bare(SEED, &rules, slot);
            let forks: Vec<V4> = bare.limbs[1..].iter().map(|l| l.0[0]).collect();
            assert!(forks.len() > 500, "{name}: only {} limbs", forks.len());
            let (pts, rs) = &bare.limbs[0];
            assert!(fruits.clone().all(|f| *f.1 <= LARGEST_FRUIT), "{name}");
            let new = g.limbs[bare.limbs.len()..].iter();
            let on_trunk = new.filter(|l| pts.contains(&l.0[0])).count();
            assert_eq!(on_trunk, 0, "{name}: twigs on the trunk");
            let widest = rs.iter().fold(0.0, |m: f64, r| m.max(*r));
            assert_eq!(widest, rules.girth * kind.girth, "{name}");
            let forks = |p: &V4| forks.iter().any(|f| f == p);
            let clear = pts.split(|p| forks(p)).map(|x| x.len() + 1).max().unwrap();
            let clear = clear as f64 * STEP;
            assert!(clear > 1.7, "{name}: {clear} R of trunk without a fork");
        }
    }

    /// However many forks the world's settings ask for, a tree is grown to its last limb
    /// and there is room for fruits.
    #[test]
    fn the_fullest_trees_are_whole() {
        let full = Rules {
            branching: 1.0,
            foliage: 1.0,
            ..WorldParams::default().rules
        };
        let mut all = [0; 2];
        for (kind, slot, usual) in some_trees(2) {
            let g = grow(SEED, &full, slot);
            let steps = |g: &Growth| g.limbs.iter().map(|l| l.0.len()).sum::<usize>();
            assert!(steps(&grow_bare(SEED, &full, slot)) < MAX_NODES);
            (all[0], all[1]) = (all[0] + steps(&usual), all[1] + steps(&g));
            let fruits = |g: &Growth| g.balls.iter().filter(|b| b.kind == BallKind::Fruit).count();
            let (n, some) = (fruits(&g), fruits(&usual) / 2);
            assert!(n > some, "{}: only {n} fruits", kind.name);
        }
        assert!(5 * all[1] > 6 * all[0], "not fuller: {all:?}");
    }

    /// Fruits hang free: they touch no wood but the stalk they hang on, no leaves and no
    /// other fruit of their tree. And they hang alone, or in bunches of every size.
    #[test]
    fn fruits_hang_free_and_in_bunches() {
        let mut bunches = [0; 6];
        let mut fruits = 0;
        for (kind, slot, g) in some_trees(4) {
            let limbs = grow_bare(SEED, &WorldParams::default().rules, slot)
                .limbs
                .len();
            // each twig is followed by its stalks
            let mut stalks = 0;
            for l in g.limbs[limbs..].iter().rev() {
                if l.0.len() == g.limbs[limbs].0.len() {
                    bunches[std::mem::take(&mut stalks)] += 1;
                } else {
                    stalks += 1;
                }
            }
            let t = build(slot, g);
            let hang: Vec<&Ball> = t
                .balls
                .iter()
                .filter(|b| b.kind == BallKind::Fruit)
                .collect();
            assert!(hang.len() > 300, "{}: {} fruits", kind.name, hang.len());
            fruits += hang.len();
            hang.par_iter().for_each(|f| {
                let (cell, _) = locate(slot, &f.c);
                let mut stalks = vec![];
                for &i in t.by_cell().get(&cell).into_iter().flat_map(|h| &h.caps) {
                    let c = &t.caps[i as usize];
                    if c.sdf(&f.c) < f.r && !stalks.contains(&c.chain) {
                        stalks.push(c.chain);
                    }
                }
                assert_eq!(stalks.len(), 1, "{}: a fruit in the wood", kind.name);
                for b in t.balls.iter().filter(|b| !std::ptr::eq(*b, *f)) {
                    let gap = hdist(&b.c, &f.c) - f.r;
                    let touch = if b.kind == BallKind::Leaf { 0.84 } else { 1.0 } * b.r;
                    assert!(gap > touch, "{}: a fruit in {:?}", kind.name, b.kind);
                }
            });
        }
        let all: usize = bunches.iter().sum();
        assert_eq!((1..6).map(|n| n * bunches[n]).sum::<usize>(), fruits);
        assert_eq!((bunches[0], bunches[4]), (0, 0));
        for n in [1, 2, 3, 5] {
            assert!(10 * bunches[n] >= all, "{} of {all} have {n}", bunches[n]);
        }
    }

    /// What is drawn from afar and what is there are the same tree.
    #[test]
    fn a_tree_without_fruits_is_otherwise_the_same() {
        let rules = WorldParams::default().rules;
        for (_, slot, g) in some_trees(1) {
            let bare = grow_bare(SEED, &rules, slot);
            assert_eq!(g.limbs[..bare.limbs.len()], bare.limbs[..]);
            let same = |(a, b): (&Ball, &Ball)| (a.c, a.r, a.hue) == (b.c, b.r, b.hue);
            assert!(g.balls.iter().zip(&bare.balls).all(same));
            let rest = &g.balls[bare.balls.len()..];
            assert!(rest.iter().all(|b| b.kind == BallKind::Fruit));
        }
    }
}
