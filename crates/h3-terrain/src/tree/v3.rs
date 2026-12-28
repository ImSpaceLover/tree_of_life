//! Generator 3: trees half as large as those of version 2 and nearer to each other, that
//! stand on straight lines (see [`lines`]).
//!
//! They grow by the rules of version 2, with fewer limbs and at half its size: a trunk is
//! 570 m thick and a tree 8 km long. Its trunk lies across the line, which goes through its
//! thickest part.

use super::{v2, Growth};
use crate::features::{Feature, Stuff};
use crate::lorentz::*;
use crate::mushrooms::{self, Room};
use crate::params::{Rules, SOLID_REACH};
use crate::rng::{hash_n, Rng};
use crate::tiling::*;
use h3_space::exact::{cos, sin};
use std::f64::consts::TAU;

mod hang;
mod kinds;
pub mod lines;
pub use kinds::kind_of;

/// Mixed into every seed.
pub const VERSION: i64 = 3;

/// How large the trees are, next to version 2.
const SIZE: f64 = 0.5;
/// Its limbs pull so much as hard as those of version 2. All that are near pull together,
/// and in a smaller crown they are nearer: this way you weigh about the same in both.
const PULL: f64 = 0.65;
const PLAN: v2::Plan = v2::Plan {
    size: SIZE,
    reach: 4.5,
    margin: None,
};
/// How far (R) from its root a tree reaches.
pub const REACH: f64 = 2.5;
/// Nothing of a tree but its leaves and fruits is farther (R) than this from the surface
/// of what [`grow_bare`] grows.
pub const AROUND_LIMBS: f64 = hang::FAR;
pub const LARGEST_FRUIT: f64 = hang::LARGEST;
const _: () = assert!(4.5 * SIZE + AROUND_LIMBS <= REACH && REACH <= SOLID_REACH);

/// Where the root of a tree is, of which there may be one in `slot`.
pub fn root(seed: u32, slot: Cell) -> V4 {
    lines::root_point(seed, slot)
}

/// Whether there may be a tree in a slot, and whether there is.
pub fn may_grow(seed: u32, rules: &Rules, slot: Cell) -> bool {
    lines::on_layer(slot.k) && lines::may_live(seed, rules, slot)
}
pub fn grows(seed: u32, rules: &Rules, slot: Cell) -> bool {
    lines::on_layer(slot.k) && lines::lives(seed, rules, slot)
}

/// What the dice of a slot's tree start from.
fn id_of(seed: u32, slot: Cell) -> u32 {
    hash_n(seed, &[slot.i, slot.j, slot.k, 65, VERSION])
}

/// Grow the tree of a slot (nothing if the slot has none).
pub fn grow(seed: u32, rules: &Rules, slot: Cell) -> Growth {
    let (mut g, rooms) = with_finds(seed, rules, slot);
    if !g.limbs.is_empty() {
        let hole = |f: &&Feature| f.stuff == Stuff::Hole;
        let holes: Vec<Feature> = g.features.iter().filter(hole).copied().collect();
        g.glow = mushrooms::grow(hash_n(id_of(seed, slot), &[mushrooms::TAG]), &rooms, &holes);
        let mut dice = Rng::new(hash_n(id_of(seed, slot), &[hang::TAG]));
        let rate = kind_of(seed, slot).twigs;
        hang::hang(rate, &mut g.limbs, &mut g.balls, &g.taken, &mut dice);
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
    let mut dice = Rng::new(hash_n(id_of(seed, slot), &[v2::finds::TAG]));
    let step = v2::STEP * SIZE;
    let found = v2::finds::place(kind_of(seed, slot), &growth.limbs, step, &mut dice);
    growth.balls.extend(found.balls);
    (growth.features, growth.taken) = (found.features, found.taken);
    growth.halls = found.halls;
    (growth, found.rooms)
}

/// A slot without a tree.
pub fn nothing(seed: u32, slot: Cell) -> Growth {
    let (root, kind) = (root(seed, slot), kind_of(seed, slot));
    v2::sprout(root, kind, &mut Rng::new(id_of(seed, slot)))
}

/// Limbs and leaves alone, without what there is to find on them.
pub fn grow_limbs(seed: u32, rules: &Rules, slot: Cell) -> Growth {
    let root = root(seed, slot);
    let kind = kind_of(seed, slot);
    let id = id_of(seed, slot);
    let mut dice = Rng::new(id);
    let mut growth = v2::sprout(root, kind, &mut dice);
    growth.pull = PULL;
    if !grows(seed, rules, slot) {
        return growth;
    }
    // across the line
    let [_, a, b] = complete_basis(&root, &[toward(&root, &LIGHT)]);
    let turn = TAU * dice.next();
    let axis = lin(&a, cos(turn), &b, sin(turn));
    v2::crown(&PLAN, rules, kind, growth, axis, id, dice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fruits::{hangs, is_fruit, Body};
    use crate::params::WorldParams;
    use crate::solid::{spawn_slot, Ball, BallKind};
    use crate::tree::v2::Kind;
    use rayon::prelude::*;
    use std::collections::HashMap;

    const SEED: u32 = 7;

    /// `n` trees of every kind.
    fn some_trees(n: usize) -> Vec<(&'static Kind, Cell, Growth)> {
        let rules = WorldParams::default().rules;
        let mut found: Vec<(&Kind, Cell)> = vec![];
        for i in 0..40_000 {
            let slot = spawn_slot().offset(i % 200 - 100, i / 200 - 100);
            let kind = kind_of(SEED, slot);
            let enough = found.iter().filter(|f| f.0 == kind).count() >= n;
            if !enough && grows(SEED, &rules, slot) {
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

    /// Half as large as those of version 2, with the trunk across the line at its thickest.
    #[test]
    fn trees_are_half_as_large_and_lie_across_their_line() {
        let rules = WorldParams::default().rules;
        for (kind, slot, g) in some_trees(4) {
            let name = kind.name;
            let wood = g.limbs.iter().flat_map(|l| l.0.iter().zip(&l.1));
            let fruits = g.balls.iter().filter(|b| hangs(b.kind));
            let all = wood.chain(fruits.map(|b| (&b.c, &b.r)));
            let far = all.map(|(p, r)| hdist(p, &g.root) + r).fold(0.0, f64::max);
            assert!((1.8..REACH).contains(&far), "{name}: {far} R from its root");
            let (pts, rs) = &g.limbs[0];
            let k = pts.iter().position(|p| hdist(p, &g.root) < 1e-6);
            let k = k.expect("the trunk goes through the root");
            let widest = rs.iter().fold(0.0, |m: f64, r| m.max(*r));
            assert_eq!(widest, SIZE * rules.girth * kind.girth, "{name}");
            assert!(rs[k] > 0.95 * widest, "{name}: {} of {widest}", rs[k]);
            let along = toward(&pts[k], &pts[k + 1]);
            let turned = mdot(&along, &toward(&g.root, &LIGHT)).abs();
            assert!(turned < 0.3, "{name}: {turned} along the line, {slot:?}");
            assert!(g
                .balls
                .iter()
                .all(|b| !hangs(b.kind) || b.r <= LARGEST_FRUIT));
        }
    }

    /// Fruits come in bunches of large and small ones that nearly touch, a quarter of them
    /// not ripe. Some branches bloom instead.
    #[test]
    fn fruits_hang_in_bunches_and_some_branches_bloom() {
        let mut count: HashMap<BallKind, usize> = HashMap::new();
        let mut sizes = vec![];
        let (mut near, mut all) = (0, 0);
        for (kind, _, g) in some_trees(3) {
            let fruits: Vec<_> = g.balls.iter().filter(|b| is_fruit(b.kind)).collect();
            for b in g.balls.iter().filter(|b| hangs(b.kind)) {
                *count.entry(b.kind).or_default() += 1;
            }
            assert!(fruits.len() > 150, "{}: {}", kind.name, fruits.len());
            sizes.extend(fruits.iter().map(|b| b.r));
            for b in &fruits {
                let body = Body::of(b);
                let gap = |o: &&&Ball| {
                    let (o, mut least) = (Body::of(o), f64::MAX);
                    for (p, r) in body.balls() {
                        for (q, s) in o.balls() {
                            least = least.min(hdist(&p, &q) - r - s);
                        }
                    }
                    least
                };
                let close = |o: &&&Ball| hdist(&o.c, &b.c) < b.r + o.r + 0.01 && o.c != b.c;
                let gaps: Vec<f64> = fruits.iter().filter(close).map(|o| gap(&o)).collect();
                let least = gaps.iter().fold(f64::MAX, |m, g| m.min(*g));
                assert!(least > 0.0, "{}: two fruits touch: {least}", kind.name);
                near += (least < 0.006) as usize;
                all += 1;
            }
        }
        assert!(
            near * 10 > all * 7,
            "{near} of {all} hang close to another one"
        );
        let share = count[&BallKind::Unripe] as f64 / all as f64;
        assert!((0.2..0.36).contains(&share), "{share} aren't ripe");
        assert!(count[&BallKind::Flower] > all, "{count:?}");
        sizes.sort_by(f64::total_cmp);
        let (small, large) = (sizes[all / 20], sizes[all * 19 / 20]);
        assert!(large > 3.5 * small, "from {small} to {large}");
    }

    /// What hangs doesn't stick in the wood.
    #[test]
    fn what_hangs_is_clear_of_limbs() {
        for (kind, slot, g) in some_trees(1) {
            let t = crate::tree::build(slot, g);
            let thick: Vec<_> = t.caps.iter().filter(|c| c.r0 > 0.008).collect();
            for b in t.balls.iter().filter(|b| is_fruit(b.kind)).step_by(5) {
                for (p, r) in Body::of(b).balls() {
                    let d = thick.iter().map(|c| c.sdf(&p)).fold(f64::MAX, f64::min);
                    assert!(d > 0.9 * r, "{}: {d} for {r}", kind.name);
                }
            }
        }
    }

    /// Near a place somebody was at long ago old trees stand on, and no new one among them.
    #[test]
    fn old_and_new_trees_share_a_world() {
        use crate::params::GEN_VERSION;
        use crate::places::{Place, Places, KEEP};
        use crate::tree::{anchor, seed_of, version_of};
        use crate::visibility::rooted_within;
        let mut p = WorldParams::default();
        let fresh = rooted_within(&p, spawn_slot(), &ORIGIN, 8.0);
        assert!(fresh.iter().all(|c| version_of(&p, c.slot) == VERSION));
        let at = anchor(p.seed, spawn_slot());
        let place = Place { at, version: 2 };
        p.older = Places::new(vec![place]).older(GEN_VERSION);
        let all = rooted_within(&p, spawn_slot(), &at.p, KEEP + 2.0);
        let (mut old, mut new) = (0, 0);
        for c in &all {
            let (root, grows) = seed_of(&p, c.slot);
            assert!(grows && std::ptr::eq(c.lattice, crate::tree::lattice_of(&p, c.slot)));
            let far = chart_dist(spawn_slot(), &at.p, c.slot, &root);
            assert!((far - c.d).abs() < 1e-6);
            match version_of(&p, c.slot) {
                2 => old += (far <= KEEP) as usize,
                _ => new += (far > KEEP) as usize,
            }
            assert_eq!(version_of(&p, c.slot) == 2, far <= KEEP, "{c:?} {far}");
        }
        let mut slots: Vec<Cell> = all.iter().map(|c| c.slot).collect();
        slots.sort_by_key(|c| (c.k, c.i, c.j));
        slots.dedup();
        assert_eq!(slots.len(), all.len(), "a slot has two trees");
        assert_eq!(
            old,
            crate::tree::old_slots(p.seed, spawn_slot(), KEEP).len()
        );
        assert!(old > 5 && new > 50, "{old} old, {new} new");
    }

    fn chart_dist(a: Cell, p: &V4, b: Cell, q: &V4) -> f64 {
        crate::frame::Position::new(a, *p).dist(&crate::frame::Position::new(b, *q))
    }
}
