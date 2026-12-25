//! Trees, whichever rules they grow by. Every generator version ever used in a saved
//! world is kept as a module of its own and never changes again; [`version_of`] says
//! which one a slot has, and nobody outside this file needs to know.
//!
//! What versions share is a promise to the rest of the game: a tree is rooted within
//! [`ROOT_BOX`] of its slot, stays within `SOLID_REACH` of its root and `SLOT_MARGIN` of
//! its slot. The general geometry (chains, capsules, [`Solid`], chunk pieces) lives in
//! [`crate::solid`].

use crate::frame::Position;
use crate::lorentz::*;
use crate::params::*;
use crate::solid::{build_caps, build_pieces, make_chain, Ball, Solid};
use crate::testworld::TestWorld;
use crate::tiling::*;

pub mod v1;

/// Where in its slot a root can be: the range of both horizontal half-space
/// coordinates, and that of the height.
pub const ROOT_BOX: ([f64; 2], [f64; 2]) = ([0.25, 0.75], [1.0 / 32.0, 6.0 / 32.0]);

/// The point of a slot that decides which version it has: where version 1 roots its tree,
/// whatever the version.
pub fn anchor(seed: u32, rules: &Rules, slot: Cell) -> Position {
    Position::new(slot, v1::seed_of(seed, rules, slot).0)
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
    let at = anchor(params.seed, &params.rules, slot);
    params.older.at(&at).unwrap_or(GEN_VERSION)
}

/// Where a slot's tree is rooted and whether it has one. Cheap: used to reject slots
/// before generating them.
pub fn seed_of(params: &WorldParams, slot: Cell) -> (V4, bool) {
    let (root, grows) = match version_of(params, slot) {
        v1::VERSION => v1::seed_of(params.seed, &params.rules, slot),
        v => unreachable!("generator {v}"),
    };
    // Test worlds put a solid in every slot: `candidate_slots` rejects slots
    // through this, so there they must all exist.
    (root, grows || params.test != TestWorld::Default)
}

/// A tree as it grows, before anything is built from it: enough to draw one that is far
/// away. In the slot's chart.
pub struct Growth {
    pub root: V4,
    pub tint: f64,
    /// The points and radii of each limb, the trunk first.
    pub limbs: Vec<(Vec<V4>, Vec<f64>)>,
    pub balls: Vec<Ball>,
}

/// Grow the tree of a slot (nothing if the slot has none). Deterministic. Test worlds
/// have no trees: see [`generate`].
pub fn grow(params: &WorldParams, slot: Cell) -> Growth {
    match version_of(params, slot) {
        v1::VERSION => v1::grow(params.seed, &params.rules, slot),
        v => unreachable!("generator {v}"),
    }
}

/// Generate the solid of a slot (empty if the slot has none). Deterministic.
pub fn generate(params: &WorldParams, slot: Cell) -> Solid {
    // Test worlds replace the tree rules entirely.
    if params.test != TestWorld::Default {
        let (root, _) = seed_of(params, slot);
        return crate::testworld::synthetic(params, slot, root);
    }
    let g = grow(params, slot);
    let mut tree = Solid {
        slot,
        chains: g
            .limbs
            .into_iter()
            .filter_map(|(pts, rs)| make_chain(pts, rs))
            .collect(),
        balls: g.balls,
        caps: vec![],
        pieces: vec![],
        tint: g.tint,
        root: g.root,
        g_rel: 1.0,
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

    fn some_trees() -> Vec<Solid> {
        let p = WorldParams::default();
        let s = spawn_slot();
        let mut v = vec![];
        for a in -2..=2 {
            for b in -2..=2 {
                let t = generate(&p, s.offset(a, b));
                if !t.chains.is_empty() {
                    v.push(t);
                }
            }
        }
        v
    }

    #[test]
    fn a_tree_near_an_old_place_keeps_its_version() {
        use crate::places::{Place, Places, KEEP};
        let mut p = WorldParams::default();
        let old = v1::VERSION - 1;
        let here = anchor(p.seed, &p.rules, spawn_slot());
        assert_eq!(version_of(&p, spawn_slot()), GEN_VERSION);
        let at = |at| Place { at, version: old };
        p.older = Places::new(vec![at(here)]).older(GEN_VERSION);
        let (mut near, mut far) = (0, 0);
        for a in -40..=40 {
            for b in [-300, -9, 0, 9, 300] {
                let slot = spawn_slot().offset(a, b);
                let kept = anchor(p.seed, &p.rules, slot).dist(&here) <= KEEP;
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
