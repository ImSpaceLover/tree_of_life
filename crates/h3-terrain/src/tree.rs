//! Trees, whichever rules they grow by. Every generator version ever used in a saved
//! world is kept as a module of its own and never changes again; [`version_of`] says
//! which one a slot has, and nobody outside this file needs to know.
//!
//! What versions share is a promise to the rest of the game. A slot's tree is rooted at
//! its [`anchor`] in every version: the version is chosen by that point, so ground you
//! stood on can't get a version that puts the tree elsewhere. The anchor is within
//! [`ROOT_BOX`] of the slot, and the tree stays within `SOLID_REACH` of it and
//! `SLOT_MARGIN` of the slot. Whether there is a tree depends on one throw that all
//! versions share. The general geometry (chains, capsules, [`Solid`], chunk pieces) lives in
//! [`crate::solid`].

use crate::features::Feature;
use crate::frame::Position;
use crate::lorentz::*;
use crate::mushrooms::Cluster;
use crate::params::*;
use crate::shine::Shine;
use crate::solid::{build_caps, build_pieces, make_chain, Ball, BallKind, Chain, Grain, Solid};
use crate::testworld::TestWorld;
use crate::tiling::*;
use std::sync::Arc;

pub mod v1;
pub mod v2;
pub use v2::AROUND_LIMBS;

/// Where in its slot a root can be: the range of both horizontal half-space
/// coordinates, and that of the height.
pub const ROOT_BOX: ([f64; 2], [f64; 2]) = ([0.25, 0.75], [1.0 / 32.0, 6.0 / 32.0]);

/// Where the tree of a slot is rooted, whatever its version.
pub fn anchor(seed: u32, slot: Cell) -> Position {
    Position::new(slot, v1::Seed::of(seed, slot).root())
}

/// The rules the tree of a slot grows by: those of the oldest place near it that was ever
/// visited, else the newest. Test worlds are of version 1 for good.
pub fn version_of(params: &WorldParams, slot: Cell) -> i64 {
    if params.test != TestWorld::Default {
        return v1::VERSION;
    }
    if params.older.is_empty() {
        return GEN_VERSION;
    }
    let at = anchor(params.seed, slot);
    params.older.at(&at).unwrap_or(GEN_VERSION)
}

/// Where a slot's tree is rooted and whether it has one. Cheap: used to reject slots
/// before generating them.
pub fn seed_of(params: &WorldParams, slot: Cell) -> (V4, bool) {
    let seed = Seed::of(params, slot);
    (seed.root(), seed.grows(params))
}

/// What there is to know about a slot before asking for its version.
///
/// A look around asks hundreds of thousands of slots: ask first whether there may be a
/// tree, then whether its root is near enough to matter, and last whether there is one.
pub struct Seed {
    slot: Cell,
    first: v1::Seed,
}

impl Seed {
    pub fn of(params: &WorldParams, slot: Cell) -> Seed {
        let first = v1::Seed::of(params.seed, slot);
        Seed { slot, first }
    }

    pub fn root(&self) -> V4 {
        self.first.root()
    }

    fn grows_by(&self, params: &WorldParams, version: i64) -> bool {
        // test worlds put a solid in every slot
        params.test != TestWorld::Default
            || match version {
                v1::VERSION => self.first.grows(&params.rules),
                v2::VERSION => v2::grows(&params.rules, &self.first),
                v => unreachable!("generator {v}"),
            }
    }

    /// Whether the slot has a tree in one of the versions this world may have.
    pub fn may_grow(&self, params: &WorldParams) -> bool {
        self.grows_by(params, GEN_VERSION)
            || !params.older.is_empty()
                && (v1::VERSION..GEN_VERSION).any(|v| self.grows_by(params, v))
    }

    /// Whether the slot has a tree.
    pub fn grows(&self, params: &WorldParams) -> bool {
        self.grows_by(params, version_of(params, self.slot))
    }
}

/// The points and radii of a limb.
pub type Limb = (Vec<V4>, Vec<f64>);

/// A tree as it grows, before anything is built from it: enough to draw one that is far
/// away. In the slot's chart.
pub struct Growth {
    pub root: V4,
    pub grain: Grain,
    /// How hard it pulls, next to what the world says (see [`Solid::g_rel`]).
    pub g_rel: f64,
    /// The light from infinity on it (see [`Shine`]).
    pub moon: f64,
    /// The trunk first.
    pub limbs: Vec<Limb>,
    pub balls: Vec<Ball>,
    pub features: Vec<Feature>,
    /// Balls around them, where nothing else may grow.
    pub taken: Vec<(V4, f64)>,
    pub glow: Vec<Cluster>,
    /// See [`Solid::halls`].
    pub halls: Vec<Feature>,
}

/// Grow the tree of a slot (nothing if the slot has none). Deterministic. Test worlds
/// have no trees: see [`generate`].
pub fn grow(params: &WorldParams, slot: Cell) -> Growth {
    match version_of(params, slot) {
        v1::VERSION => v1::grow(params.seed, &params.rules, slot),
        v2::VERSION => v2::grow(params.seed, &params.rules, slot),
        v => unreachable!("generator {v}"),
    }
}

/// The limbs and leaves of a tree, without what is too small to be seen from afar.
pub fn grow_bare(params: &WorldParams, slot: Cell) -> Growth {
    match version_of(params, slot) {
        v2::VERSION => v2::grow_bare(params.seed, &params.rules, slot),
        _ => grow(params, slot),
    }
}

/// Where the limbs of a tree are, and no more: the quickest there is to ask for.
fn grow_limbs(params: &WorldParams, slot: Cell) -> Growth {
    match version_of(params, slot) {
        v2::VERSION => v2::grow_limbs(params.seed, &params.rules, slot),
        _ => grow(params, slot),
    }
}

/// The limb of a slot's tree that you start on: its trunk. In version 1 it is the one that
/// begins thickest, as it always was.
pub fn first_limb(params: &WorldParams, slot: Cell) -> Option<Chain> {
    if params.test != TestWorld::Default {
        return generate(params, slot).chains.into_iter().next();
    }
    let g = grow_limbs(params, slot);
    let mut limbs = g.limbs.into_iter();
    let (pts, rs) = match version_of(params, slot) {
        v1::VERSION => limbs.max_by(|a, b| a.1[0].total_cmp(&b.1[0])),
        _ => limbs.next(),
    }?;
    make_chain(pts, rs, &g.grain)
}

/// Radius of the largest fruit [`grow_bare`] leaves out.
pub fn largest_fruit(params: &WorldParams, slot: Cell) -> f64 {
    match version_of(params, slot) {
        v1::VERSION => 0.0,
        _ => v2::LARGEST_FRUIT,
    }
}

/// The fruits of a tree that is otherwise forgotten: `[x, y, w]` in the half-space of its
/// slot, radius and hue.
pub struct Fruits(Vec<[f32; 5]>);

impl Fruits {
    pub fn of(params: &WorldParams, slot: Cell) -> Fruits {
        let balls = grow(params, slot).balls;
        let fruits = balls.iter().filter(|b| b.kind == BallKind::Fruit);
        let small = |b: &Ball| {
            let [x, y, w] = to_half(&b.c);
            [x, y, w, b.r, b.hue].map(|x| x as f32)
        };
        Fruits(fruits.map(small).collect())
    }
    pub fn balls(&self) -> impl Iterator<Item = Ball> + '_ {
        self.0.iter().map(|f| {
            let [x, y, w, r, hue] = f.map(|x| x as f64);
            Ball {
                c: to_h(x, y, w),
                r,
                kind: BallKind::Fruit,
                hue,
            }
        })
    }
}

/// About where the wood of a tree is: enough to tell whether it comes near a place, for a
/// tenth of the work of making all of it.
pub struct Outline {
    slot: Cell,
    /// Balls that hold all of it: middle, cosh and sinh of the radius.
    balls: Vec<(V4, f64, f64)>,
}

impl Outline {
    pub fn of(params: &WorldParams, slot: Cell) -> Outline {
        /// So many steps along a limb share a ball.
        const STEPS: usize = 6;
        let around = match version_of(params, slot) {
            v1::VERSION => 0.0,
            _ => AROUND_LIMBS,
        };
        let mut balls = vec![];
        let limbs = match params.test {
            TestWorld::Default => grow_limbs(params, slot).limbs,
            // these are quick to make
            _ => {
                let chains = generate(params, slot).chains.into_iter();
                chains.map(|c| (c.pts, c.rs)).collect()
            }
        };
        for (pts, rs) in &limbs {
            let mut k = 0;
            while k + 1 < pts.len() {
                let end = (k + STEPS).min(pts.len() - 1);
                let mid = hnorm(&add(&pts[k], &pts[end]));
                let reach = |i: usize| hdist(&mid, &pts[i]) + rs[i];
                let r = (k..=end).map(reach).fold(0.0, f64::max) + around;
                balls.push((mid, r.cosh(), r.sinh()));
                k = end;
            }
        }
        balls.shrink_to_fit();
        Outline { slot, balls }
    }
    /// How much memory it takes, in balls.
    pub fn size(&self) -> usize {
        self.balls.len()
    }
    /// Whether any wood may be within `d` of `at`.
    pub fn comes_within(&self, d: f64, at: &Position) -> bool {
        let p = at.in_chart(self.slot);
        let (c, s) = (d.cosh(), d.sinh());
        self.balls
            .iter()
            .any(|b| -mdot(&b.0, &p) < c * b.1 + s * b.2)
    }
}

/// Generate the solid of a slot (empty if the slot has none). Deterministic.
pub fn generate(params: &WorldParams, slot: Cell) -> Solid {
    // Test worlds replace the tree rules entirely.
    if params.test != TestWorld::Default {
        let (root, _) = seed_of(params, slot);
        return crate::testworld::synthetic(params, slot, root);
    }
    build(slot, grow(params, slot))
}

/// Make the solid of a slot from the tree that grew in it.
pub fn build(slot: Cell, g: Growth) -> Solid {
    let chain = |(pts, rs)| make_chain(pts, rs, &g.grain);
    let mut tree = Solid {
        slot,
        chains: g.limbs.into_iter().filter_map(chain).collect(),
        shine: Arc::new(Shine::of(&g.balls, g.moon).and_glow(g.glow)),
        balls: g.balls,
        features: g.features,
        halls: g.halls,
        caps: vec![],
        pieces: vec![],
        piece_of: vec![],
        by_cell: Default::default(),
        grain: g.grain,
        root: g.root,
        g_rel: g.g_rel,
    };
    if !tree.chains.is_empty() {
        build_caps(&mut tree);
        build_pieces(&mut tree);
    }
    tree
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use crate::solid::{spawn_slot, Capsule};

    /// The trees nearest to the start.
    fn some_trees() -> Vec<Solid> {
        let p = WorldParams::default();
        let near = crate::visibility::rooted_within(&p, spawn_slot(), &ORIGIN, 7.5);
        (near.iter().take(12))
            .map(|c| generate(&p, c.slot))
            .collect()
    }

    #[test]
    fn a_tree_near_an_old_place_keeps_its_version() {
        use crate::places::{Place, Places, KEEP};
        let mut p = WorldParams::default();
        let old = v1::VERSION - 1;
        let here = anchor(p.seed, spawn_slot());
        assert_eq!(version_of(&p, spawn_slot()), GEN_VERSION);
        let at = |at| Place { at, version: old };
        p.older = Places::new(vec![at(here)]).older(GEN_VERSION);
        let (mut near, mut far) = (0, 0);
        for a in -40..=40 {
            for b in [-300, -9, 0, 9, 300] {
                let slot = spawn_slot().offset(a, b);
                let kept = anchor(p.seed, slot).dist(&here) <= KEEP;
                let want = if kept { old } else { GEN_VERSION };
                assert_eq!(version_of(&p, slot), want);
                near += kept as u32;
                far += !kept as u32;
            }
        }
        assert!(near > 5 && far > 20, "{near} near, {far} far");
        // test worlds stay what they are
        p.test = TestWorld::Cylinder;
        assert_eq!(version_of(&p, spawn_slot()), v1::VERSION);
    }

    #[test]
    fn spawn_tree_exists_and_is_deterministic() {
        let p = WorldParams::default();
        let a = generate(&p, spawn_slot());
        let b = generate(&p, spawn_slot());
        assert!(!a.chains.is_empty());
        assert_eq!(a.caps.len(), b.caps.len());
        assert_eq!(a.chains[0].pts[5], b.chains[0].pts[5]);
    }

    #[test]
    fn limbs_taper_out_instead_of_being_cut() {
        let trees = some_trees();
        assert!(trees.len() >= 5);
        for t in &trees {
            for ch in &t.chains {
                let r_end = *ch.rs.last().unwrap();
                assert!(r_end < 0.07, "chain ends with radius {r_end}");
                for p in &ch.pts {
                    assert!(hdist(&t.root, p) < SOLID_REACH + 0.3);
                }
            }
        }
    }

    /// An outline never misses wood: whoever stands on a limb is near its tree.
    #[test]
    fn outlines_hold_all_the_wood() {
        for test in [TestWorld::Default, TestWorld::Cylinder] {
            let p = WorldParams {
                test,
                ..WorldParams::default()
            };
            let mut slots: Vec<Cell> = (-1..=1).map(|i| spawn_slot().offset(i, 0)).collect();
            slots.extend(some_trees().iter().take(3).map(|t| t.slot));
            for slot in slots {
                let (t, o) = (generate(&p, slot), Outline::of(&p, slot));
                assert!(test == TestWorld::Default || !t.caps.is_empty());
                for c in &t.caps {
                    let skin = exp_map(&c.a, &c.n0, c.r0);
                    let here = Position::new(slot, skin);
                    assert!(o.comes_within(1e-6, &here), "{test:?}: {slot:?} not there");
                }
            }
        }
    }

    #[test]
    fn pieces_cover_every_chain_segment() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let total: usize = t
            .pieces
            .iter()
            .flat_map(|p| p.runs.iter())
            .map(|r| r.2 - r.1)
            .sum();
        let segs: usize = t.chains.iter().map(|c| c.pts.len() - 1).sum();
        assert_eq!(total, segs);
    }

    #[test]
    fn capsule_closest_point_matches_brute_force() {
        let c = Capsule::new(
            to_h(0.2, 0.3, 0.5),
            to_h(0.8, 0.6, 0.3),
            0.1,
            0.05,
            [1.0, 0.0, 0.0, 0.0],
            0.0,
            0.1,
        );
        let mut r = Rng::new(3);
        for _ in 0..30 {
            let q = to_h(r.next(), r.next(), 0.2 + r.next());
            let (d, _, _) = c.closest(&q);
            let mut m = f64::MAX;
            for i in 0..=4000 {
                let tt = c.len * i as f64 / 4000.0;
                m = m.min(hdist(&q, &lin(&c.a, tt.cosh(), &c.t0, tt.sinh())));
            }
            assert!((m - d).abs() < 1e-6);
        }
    }
}
