//! Trees, whichever rules they grow by. Every generator version ever used in a saved
//! world is kept as a module of its own and never changes again; [`version_of`] says
//! which one a slot has, and nobody outside this file needs to know.
//!
//! What they share is a promise to the rest of the game: ground you stood on can't get a
//! version that puts the tree elsewhere. Versions 1 and 2 have the same slots, and a tree
//! of either is rooted at the slot's [`anchor`]; which one it is, is chosen by that point.
//! Version 3 has slots of its own, and a tree of its there only if its own root is not near
//! an old place. So no slot has two, though a few cells are slots of both. How far a tree
//! reaches from its root says its [`Lattice`]. The general geometry (chains, capsules,
//! [`Solid`], chunk pieces) lives in [`crate::solid`].

use crate::features::Feature;
use crate::frame::Position;
use crate::fruits::hangs;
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
pub mod v3;

/// The slots of some versions: which cells they are, and what every tree in them keeps to.
#[derive(Debug, PartialEq)]
pub struct Lattice {
    /// The order of the blocks of cells that the slots are, and the top layer of one.
    pub order: i64,
    pub top: i64,
    /// Where in its slot a root can be: the range of both horizontal half-space
    /// coordinates, and that of the height.
    pub roots: ([f64; 2], [f64; 2]),
    /// No tree is farther (R) than this from its root.
    pub solid: f64,
    /// How far from its root a tree is looked for when it is only drawn. This keeps the
    /// cost down: 0.5 R more is three times as many trees. Limbs reach out farther, but
    /// taper, so what is left out is a thousandth of what there is to see: thin limbs less
    /// than 10 pixels wide near the edge of the view, in the haze. The clumps of leaves on
    /// them are up to 40 pixels wide. They appear when you come closer.
    pub visible: f64,
}

/// The slots of versions 1 and 2, and of the test worlds.
pub static OLD: Lattice = Lattice {
    order: SLOT,
    top: SLOT - 1,
    roots: ([0.25, 0.75], [1.0 / 32.0, 6.0 / 32.0]),
    solid: SOLID_REACH,
    visible: VISIBLE_REACH,
};
/// Those of version 3.
pub static NEW: Lattice = Lattice {
    order: v3::lines::ORDER,
    top: 0,
    roots: ([0.0, 1.0], v3::lines::HEIGHTS),
    solid: v3::REACH,
    visible: 0.5 * VISIBLE_REACH,
};

impl Lattice {
    /// Those that a world has trees in.
    pub fn of(params: &WorldParams) -> &'static [&'static Lattice] {
        static ALL: [&Lattice; 2] = [&OLD, &NEW];
        if params.test != TestWorld::Default {
            &ALL[..1]
        } else if params.older.is_empty() {
            &ALL[1..]
        } else {
            &ALL
        }
    }

    /// Whether one of its slots has its top layer at `k`.
    pub fn on_layer(&self, k: i64) -> bool {
        (k - self.top).rem_euclid(self.order) == 0
    }

    /// Whether `slot`, one of these, may have a tree of these versions: quicker to ask than
    /// whether it has.
    pub fn may_grow(&self, params: &WorldParams, slot: Cell) -> bool {
        let (seed, rules) = (params.seed, &params.rules);
        if *self == NEW {
            return v3::may_grow(seed, rules, slot);
        }
        let first = v1::Seed::of(seed, slot);
        // test worlds put a solid in every slot
        params.test != TestWorld::Default || first.grows(rules)
    }

    /// Where the tree of these versions is rooted, if `slot` has one.
    pub fn root(&self, params: &WorldParams, slot: Cell) -> V4 {
        if *self == NEW {
            v3::root(params.seed, slot)
        } else {
            v1::Seed::of(params.seed, slot).root()
        }
    }

    /// Whether `slot` has a tree of these versions, rooted at `root`.
    pub fn grows(&self, params: &WorldParams, slot: Cell, root: &V4) -> bool {
        let rules = &params.rules;
        if params.test != TestWorld::Default {
            return true;
        }
        let old = params.older.at(&Position::new(slot, *root));
        if *self == NEW {
            // a cell that is a slot of both has the old tree
            let free = old.is_none() && version_of(params, slot) == v3::VERSION;
            return free && v3::grows(params.seed, rules, slot);
        }
        let first = v1::Seed::of(params.seed, slot);
        match old {
            None => false,
            Some(v2::VERSION) => v2::grows(rules, &first),
            Some(_) => first.grows(rules),
        }
    }
}

/// The slots that a tree's is one of.
pub fn lattice_of(params: &WorldParams, slot: Cell) -> &'static Lattice {
    match version_of(params, slot) {
        v3::VERSION => &NEW,
        _ => &OLD,
    }
}

/// Where the tree of a slot is rooted in versions 1 and 2.
pub fn anchor(seed: u32, slot: Cell) -> Position {
    Position::new(slot, v1::Seed::of(seed, slot).root())
}

/// The rules the tree of a slot grows by: those of the oldest place near it that was ever
/// visited, else the newest. Test worlds are of version 1 for good.
pub fn version_of(params: &WorldParams, slot: Cell) -> i64 {
    if params.test != TestWorld::Default {
        return v1::VERSION;
    }
    if params.older.is_empty() || !OLD.on_layer(slot.k) {
        return GEN_VERSION;
    }
    let at = anchor(params.seed, slot);
    params.older.at(&at).unwrap_or(GEN_VERSION)
}

/// Where a slot's tree is rooted and whether it has one.
pub fn seed_of(params: &WorldParams, slot: Cell) -> (V4, bool) {
    let lattice = lattice_of(params, slot);
    let root = lattice.root(params, slot);
    (root, lattice.grows(params, slot, &root))
}

/// The points and radii of a limb.
pub type Limb = (Vec<V4>, Vec<f64>);

/// A tree as it grows, before anything is built from it: enough to draw one that is far
/// away. In the slot's chart.
pub struct Growth {
    pub root: V4,
    pub grain: Grain,
    /// See [`Solid::g_rel`].
    pub pull: f64,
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
        // near an old place it may stand in the way of what is there
        v3::VERSION if !seed_of(params, slot).1 => v3::nothing(params.seed, slot),
        v3::VERSION => v3::grow(params.seed, &params.rules, slot),
        v => unreachable!("generator {v}"),
    }
}

/// The limbs and leaves of a tree, without what is too small to be seen from afar.
pub fn grow_bare(params: &WorldParams, slot: Cell) -> Growth {
    match version_of(params, slot) {
        v2::VERSION => v2::grow_bare(params.seed, &params.rules, slot),
        v3::VERSION if seed_of(params, slot).1 => v3::grow_bare(params.seed, &params.rules, slot),
        _ => grow(params, slot),
    }
}

/// Where the limbs of a tree are, and no more: the quickest there is to ask for.
fn grow_limbs(params: &WorldParams, slot: Cell) -> Growth {
    match version_of(params, slot) {
        v2::VERSION => v2::grow_limbs(params.seed, &params.rules, slot),
        v3::VERSION if seed_of(params, slot).1 => v3::grow_limbs(params.seed, &params.rules, slot),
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
        v2::VERSION => v2::LARGEST_FRUIT,
        _ => v3::LARGEST_FRUIT,
    }
}

/// How far from the surface of what [`grow_bare`] grows the wood of twigs and stalks can be.
pub fn around_limbs(params: &WorldParams, slot: Cell) -> f64 {
    match version_of(params, slot) {
        v1::VERSION => 0.0,
        v2::VERSION => v2::AROUND_LIMBS,
        _ => v3::AROUND_LIMBS,
    }
}

/// What hangs in a tree that is otherwise forgotten, in few digits.
pub struct Fruits(Vec<([f32; 8], BallKind)>);

impl Fruits {
    pub fn of(params: &WorldParams, slot: Cell) -> Fruits {
        let balls = grow(params, slot).balls;
        let hang = balls.iter().filter(|b| hangs(b.kind));
        // the last number of a point follows from the others, and so does that of `way`
        let small = |b: &Ball| {
            let ([x, y, z, _], [u, v, w, _]) = (b.c, b.way);
            ([x, y, z, u, v, w, b.r, b.hue].map(|x| x as f32), b.kind)
        };
        Fruits(hang.map(small).collect())
    }
    pub fn balls(&self) -> impl Iterator<Item = Ball> + '_ {
        self.0.iter().map(|(f, kind)| {
            let [x, y, z, u, v, w, r, hue] = f.map(|x| x as f64);
            let c = [x, y, z, (1.0 + x * x + y * y + z * z).sqrt()];
            let way = [u, v, w, (u * x + v * y + w * z) / c[3]];
            let (kind, way) = (*kind, snorm(&way));
            Ball {
                c,
                r,
                kind,
                hue,
                way,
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
        let around = around_limbs(params, slot);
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
        g_rel: g.pull,
    };
    if !tree.chains.is_empty() {
        build_caps(&mut tree);
        build_pieces(&mut tree);
    }
    tree
}

/// The trees of a world of version 2 near the start, nearest first: a new one has none.
#[cfg(test)]
pub(crate) fn old_slots(seed: u32, slot: Cell, by: f64) -> Vec<Cell> {
    // a test world has something in each of their slots
    let every = WorldParams {
        seed,
        test: TestWorld::Cylinder,
        ..WorldParams::default()
    };
    let root = anchor(seed, slot).p;
    let near = crate::visibility::rooted_within(&every, slot, &root, by);
    let slots = near.into_iter().map(|c| c.slot);
    let rules = WorldParams::default().rules;
    let grows = |s: &Cell| v2::grows(&rules, &v1::Seed::of(seed, *s));
    slots.filter(grows).collect()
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
