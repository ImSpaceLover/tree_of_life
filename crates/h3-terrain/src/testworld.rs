//! Test worlds: synthetic solids that stand in for the tree rules when
//! `WorldParams::test` is not [`TestWorld::Default`]. Every slot holds the
//! same shape, so a world is one rule everywhere and a scenario replays
//! exactly.
//!
//! * [`TestWorld::Cylinder`] — a constant-radius geodesic through each
//!   slot's root: a straight branch to walk on, with the declared surface
//!   gravity pulling toward its axis.
//! * [`TestWorld::Hyperplane`] — the surface of a sphere of radius 2.5 R
//!   centred 2.5 R from the origin (at `to_h(0, 0, e^2.5)`), so the sphere
//!   passes through the origin and its apex sits 5 R up at `to_h(0, 0, e^5)`.
//!   Every slot holds a copy of the same global sphere (chart maps are
//!   isometries), plus a short helper chain at the centre so `respawn` has
//!   a chain to stand on; the helper is deep inside and never felt from the
//!   surface.
//!
//! The default path is untouched: `generate` branches here only when
//! `params.test != Default`, so golden hashes and probes stay bit-identical.

use crate::lorentz::*;
use crate::params::*;
use crate::rng::{hash_n, Rng};
use crate::solid::{build_caps, build_pieces, make_chain, Capsule, Solid};
use crate::tiling::*;

/// Which synthetic world a slot's solid is built as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TestWorld {
    /// The tree rules (the default; unchanged behaviour).
    #[default]
    Default,
    /// A constant-radius cylinder through every slot's root.
    Cylinder,
    /// A sphere of radius 2.5 R through the origin (see the module docs).
    Hyperplane,
}

impl TestWorld {
    /// The scenario-file name of this world.
    pub fn name(self) -> &'static str {
        match self {
            TestWorld::Default => "default",
            TestWorld::Cylinder => "cylinder",
            TestWorld::Hyperplane => "hyperplane",
        }
    }
    /// Parse a scenario-file `world =` value; `None` if unknown.
    pub fn parse(name: &str) -> Option<TestWorld> {
        match name {
            "default" => Some(TestWorld::Default),
            "cylinder" => Some(TestWorld::Cylinder),
            "hyperplane" => Some(TestWorld::Hyperplane),
            _ => None,
        }
    }
}

/// Default cylinder radius (R): the tree's default girth, so the test world feels
/// like walking a trunk.
pub const CYL_R: f64 = 0.22;
/// Half the cylinder's length (R); the whole chain stays within
/// `SOLID_REACH` of the root.
const CYL_HALF: f64 = 1.5;
/// Hyperplane sphere: radius and centre distance from the origin (R). The
/// centre is the timelike point `to_h(0, 0, e^2.5)`, so the sphere passes
/// through the origin and its apex is 5 R up at `to_h(0, 0, e^5)`.
const PLANE_R: f64 = 2.5;
/// The respawn helper chain at the sphere's centre: short and thin, deep
/// inside, never felt from the surface.
const HUB_R: f64 = 0.05;
const HUB_HALF: f64 = 0.2;

/// A mostly-horizontal tangent at `p`, tilted a little toward the light.
/// The cylinder's axis: mostly horizontal so the tube reads as a walkable
/// branch, and never parallel to `toward(p, LIGHT)`, so `respawn`'s
/// perpendicular frame is never degenerate.
fn tilted_axis(p: &V4) -> V4 {
    snorm(&add(
        &tangent_at(p, &[1.0, 0.0, 0.0, 0.0]),
        &scale(&toward(p, &LIGHT), 0.25),
    ))
}

/// The tint a test solid gets: the same RNG stream `generate` gives the
/// spawn slot's tree, so test solids look like tree trunks.
fn solid_tint(params: &WorldParams, slot: Cell) -> f64 {
    Rng::new(hash_n(
        params.seed,
        &[slot.i, slot.j, slot.k, 65, GEN_VERSION],
    ))
    .range(0.9, 1.1)
}

/// A one-capsule solid: a straight, constant-radius chain of length
/// `2·CYL_HALF` through the slot's root. Whatever its radius, its surface pulls as
/// hard as the default one's.
fn cylinder(params: &WorldParams, slot: Cell, root: &V4) -> Solid {
    let r = params.test_radius;
    let axis = tilted_axis(root);
    let pts = vec![
        exp_map(root, &axis, -CYL_HALF),
        exp_map(root, &axis, CYL_HALF),
    ];
    let mut solid = Solid {
        slot,
        chains: vec![make_chain(pts, vec![r; 2]).expect("two distinct points")],
        balls: vec![],
        caps: vec![],
        pieces: vec![],
        tint: solid_tint(params, slot),
        root: *root,
        g_rel: CYL_R.tanh() / r.tanh(),
    };
    build_caps(&mut solid);
    build_pieces(&mut solid);
    solid
}

/// The hyperplane solid: the surface of the global sphere of radius
/// `PLANE_R` centred 2.5 R from the origin, expressed in this slot's chart,
/// plus the short helper chain at the centre. The sphere is one hand-built
/// degenerate capsule (a == b): its signed distance is exactly
/// `hdist(p, centre) − PLANE_R`, the field of a hyperbolic sphere.
fn hyperplane(params: &WorldParams, slot: Cell) -> Solid {
    // Cell (0,0,0)'s chart is global half-space coordinates, and chart maps
    // are isometries, so mapping the global centre into this slot gives the
    // same global sphere in every slot's chart.
    let centre = chart_map(Cell::default(), slot).apply(&to_h(0.0, 0.0, PLANE_R.exp()));
    let axis = tilted_axis(&centre);
    let pts = vec![
        exp_map(&centre, &axis, -HUB_HALF),
        exp_map(&centre, &axis, HUB_HALF),
    ];
    let mut solid = Solid {
        slot,
        chains: vec![make_chain(pts, vec![HUB_R; 2]).expect("two distinct points")],
        balls: vec![],
        caps: vec![],
        pieces: vec![],
        tint: solid_tint(params, slot),
        // the centre: edits on the sphere surface are 2.5 R from it, well
        // inside the edit-cull reach of `generate`'s tree
        root: centre,
        g_rel: 1.0,
    };
    build_caps(&mut solid);
    // The sphere capsule, hand-built: `build_caps` only sweeps chains. Its
    // chain id sits next to the helper's so the two never collide.
    let base = hash_n(0, &[slot.i, slot.j, slot.k]) as u64;
    let mut sphere = Capsule::new(
        centre,
        centre,
        PLANE_R,
        PLANE_R,
        [0.0, 1.0, 0.0, 0.0],
        0.0,
        PLANE_R,
    );
    // `centre` sits on the hyperboloid only to within rounding, so `Capsule::new`
    // can see a tiny positive length and build a near-zero tangent from it; snap
    // the capsule to the exact degenerate sphere it is meant to be, whose
    // closest point is its centre for every input, and rebuild the frame the
    // same way `Capsule::new` would for a true `a == b`.
    sphere.len = 0.0;
    sphere.t0 = complete_basis(&sphere.a, &[])[0];
    sphere.n0 = snorm(&orth_to(
        &tangent_at(&sphere.a, &[0.0, 1.0, 0.0, 0.0]),
        &sphere.t0,
    ));
    sphere.m0 = complete_basis(&sphere.a, &[sphere.t0, sphere.n0])[2];
    sphere.chain = (base << 20) ^ 1;
    sphere.g_rel = solid.g_rel;
    sphere.tint = solid.tint;
    solid.caps.push(sphere);
    build_pieces(&mut solid);
    solid
}

/// The solid for one slot of a test world. Called from `generate` only when
/// `params.test != Default`; `root` is the slot's `seed_of` root.
pub fn synthetic(params: &WorldParams, slot: Cell, root: V4) -> Solid {
    match params.test {
        TestWorld::Cylinder => cylinder(params, slot, &root),
        TestWorld::Hyperplane => hyperplane(params, slot),
        TestWorld::Default => unreachable!("generate branches on params.test != Default"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::FieldIndex;
    use crate::solid::spawn_slot;
    use crate::stream::FIELD_MARGIN;
    use std::collections::HashMap;
    use std::sync::Arc;

    fn params(world: TestWorld) -> WorldParams {
        WorldParams {
            test: world,
            ..Default::default()
        }
    }

    /// The invariants `Capsule::new` promises, for every capsule of a solid:
    /// endpoints on the hyperboloid, unit tangents, orthogonal normals.
    fn assert_caps_valid(s: &Solid) {
        for (ci, c) in s.caps.iter().enumerate() {
            assert!(
                (mdot(&c.a, &c.a) + 1.0).abs() < 1e-9,
                "caps[{ci}] a off hyperboloid: {:?}",
                c.a
            );
            assert!(
                (mdot(&c.b, &c.b) + 1.0).abs() < 1e-9,
                "caps[{ci}] b off hyperboloid: {:?}",
                c.b
            );
            assert!(
                (mdot(&c.t0, &c.t0) - 1.0).abs() < 1e-9,
                "caps[{ci}] t0 not unit: t0={:?} t0²={} len={} r0={}",
                c.t0,
                mdot(&c.t0, &c.t0),
                c.len,
                c.r0
            );
            assert!(mdot(&c.t0, &c.a).abs() < 1e-9, "t0 not tangent");
            assert!((mdot(&c.n0, &c.n0) - 1.0).abs() < 1e-9, "n0 not unit");
            assert!(mdot(&c.n0, &c.t0).abs() < 1e-9, "n0 not orthogonal");
            assert!(mdot(&c.m0, &c.t0).abs() < 1e-9 && mdot(&c.m0, &c.n0).abs() < 1e-9);
            assert!(c.g_rel > 0.0, "capsule carries no gravity");
        }
    }

    #[test]
    fn cylinders_are_valid_and_walkable() {
        let p = params(TestWorld::Cylinder);
        for &(i, j, k) in &[(0, 0, 6), (1, 0, 6), (-2, 3, 5), (0, 0, 0)] {
            let slot = Cell::new(i, j, k);
            let (_root, exists) = crate::tree::seed_of(&p, slot);
            assert!(exists, "test worlds put a solid in every slot");
            let s = crate::tree::generate(&p, slot);
            assert_eq!(s.caps.len(), 1);
            assert_caps_valid(&s);
            // the capsule spans the root, at the declared radius
            let c = &s.caps[0];
            assert!((c.r0 - CYL_R).abs() < 1e-12 && (c.r1 - CYL_R).abs() < 1e-12);
            assert!(hdist(&s.root, &c.a) < SOLID_REACH && hdist(&s.root, &c.b) < SOLID_REACH);
            // the field: on the surface ≈ 0 (bark aside), on the axis ≈ −r
            let mut idx = FieldIndex::new(FIELD_MARGIN);
            idx.add_solid(&s);
            let mid = hnorm(&add(&c.a, &c.b));
            let on_surface = exp_map(&mid, &c.n0, c.r0);
            let d_surf = idx.eval(
                &HashMap::from([(slot, Arc::new(s.clone()))]),
                slot,
                &on_surface,
            );
            assert!(d_surf.abs() < 0.02, "surface field {d_surf}");
            let d_axis = idx.eval(&HashMap::from([(slot, Arc::new(s.clone()))]), slot, &mid);
            assert!((d_axis + CYL_R).abs() < 0.01, "axis field {d_axis}");
        }
    }

    #[test]
    fn hyperplanes_are_the_same_global_sphere() {
        let p = params(TestWorld::Hyperplane);
        let centre0 = to_h(0.0, 0.0, PLANE_R.exp());
        for &(i, j, k) in &[(0, 0, 6), (1, 0, 6), (0, 0, 3), (-2, 3, 5)] {
            let slot = Cell::new(i, j, k);
            let s = crate::tree::generate(&p, slot);
            assert_caps_valid(&s);
            assert_eq!(s.caps.len(), 2, "helper chain + sphere");
            let sphere = s.caps.iter().find(|c| c.len == 0.0).unwrap();
            // the centre is the global one, mapped into this slot's chart
            let want = chart_map(Cell::default(), slot).apply(&centre0);
            assert!(hdist(&sphere.a, &want) < 1e-9);
            // the sphere passes through the global origin and its apex at
            // `to_h(0, 0, e^5)`: both are exactly PLANE_R from the centre, in
            // this slot's chart (chart maps are isometries)
            let to_slot = chart_map(Cell::default(), slot);
            let origin = to_slot.apply(&ORIGIN);
            assert!(
                (hdist(&origin, &sphere.a) - PLANE_R).abs() < 1e-9,
                "sphere misses the origin"
            );
            let apex = to_slot.apply(&to_h(0.0, 0.0, (2.0 * PLANE_R).exp()));
            assert!(
                (hdist(&apex, &sphere.a) - PLANE_R).abs() < 1e-9,
                "sphere misses its apex"
            );
            // the field at the origin is the sphere's: 0 before bark noise
            let mut idx = FieldIndex::new(FIELD_MARGIN);
            idx.add_solid(&s);
            let d = idx.eval(
                &HashMap::from([(slot, Arc::new(s.clone()))]),
                Cell::default(),
                &ORIGIN,
            );
            assert!(d.abs() < 0.05, "origin field {d}");
        }
    }

    #[test]
    fn default_world_is_untouched() {
        let p = WorldParams::default();
        assert_eq!(p.test, TestWorld::Default);
        let a = crate::tree::generate(&p, spawn_slot());
        let b = crate::tree::generate(&WorldParams::default(), spawn_slot());
        assert_eq!(a.caps.len(), b.caps.len());
        assert_eq!(a.tint, b.tint);
        assert_eq!(a.chains[0].pts[5], b.chains[0].pts[5]);
    }
}
