//! Test worlds: synthetic solids that stand in for the tree rules when
//! `WorldParams::test` is not [`TestWorld::Default`]. Every slot holds the
//! same shape, so a world is one rule everywhere and a scenario replays
//! exactly.
//!
//! * [`TestWorld::Cylinder`] — a constant-radius geodesic through each
//!   slot's root: a straight branch to walk on, with the declared surface
//!   gravity pulling toward its axis.
//! * [`TestWorld::Sphere`] — a sphere with its top at the start.
//! * [`TestWorld::Hyperplane`] — a flat (geodesic) plane through the start, at right
//!   angles to the light, solid below: straight lines between points on it
//!   stay on it.
//!
//! The last two are one shape for the whole world. Every slot's solid holds it whole
//! and answers for it in its own cells only, so copies never add up.
//!
//! The default path is untouched: `generate` branches here only when
//! `params.test != Default`, so golden hashes and probes stay bit-identical.

use crate::lorentz::*;
use crate::params::*;
use crate::shine::{Shine, MOON};
use crate::solid::{build_caps, build_pieces, make_chain, spawn_slot, Capsule, Grain, Solid};
use crate::tiling::*;
use std::sync::Arc;

/// Which synthetic world a slot's solid is built as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TestWorld {
    /// The tree rules (the default; unchanged behaviour).
    #[default]
    Default,
    /// A constant-radius cylinder through every slot's root.
    Cylinder,
    /// A sphere to walk around.
    Sphere,
    /// A flat plane, solid below.
    Hyperplane,
}

impl TestWorld {
    /// The scenario-file name of this world.
    pub fn name(self) -> &'static str {
        match self {
            TestWorld::Default => "default",
            TestWorld::Cylinder => "cylinder",
            TestWorld::Sphere => "sphere",
            TestWorld::Hyperplane => "hyperplane",
        }
    }
    /// Parse a scenario-file `world =` value; `None` if unknown.
    pub fn parse(name: &str) -> Option<TestWorld> {
        match name {
            "default" => Some(TestWorld::Default),
            "cylinder" => Some(TestWorld::Cylinder),
            "sphere" => Some(TestWorld::Sphere),
            "hyperplane" => Some(TestWorld::Hyperplane),
            _ => None,
        }
    }
    /// Whether the world is one shape rather than a solid per slot.
    pub fn is_whole(self) -> bool {
        matches!(self, TestWorld::Sphere | TestWorld::Hyperplane)
    }
    /// The smallest and the biggest radius (metres) that may be asked for, if this
    /// world has one.
    pub fn radii_m(self) -> Option<(f64, f64)> {
        match self {
            TestWorld::Cylinder => Some((1.0, 400.0)),
            TestWorld::Sphere => Some((3.0, 10_000.0)),
            _ => None,
        }
    }
    /// The radius (R) it is built with: the one asked for, or the usual one.
    pub fn radius(self, metres: Option<f64>, r_meters: f64) -> f64 {
        let (usual, most) = match self {
            TestWorld::Sphere => (SPHERE_R, 5.0),
            _ => (CYL_R, 1.0),
        };
        let (min, max) = self.radii_m().unwrap_or((0.0, f64::MAX));
        metres.map_or(usual, |m| (m.clamp(min, max) / r_meters).min(most))
    }
    /// A radius (metres) as typed.
    pub fn parse_radius(self, typed: &str) -> Result<f64, String> {
        let Some((min, max)) = self.radii_m() else {
            return Err(format!("the {} world has no radius", self.name()));
        };
        match typed.parse::<f64>() {
            Ok(r) if (min..=max).contains(&r) => Ok(r),
            _ => Err(format!("the radius must be {min} to {max} metres")),
        }
    }
}

/// Default cylinder radius (R): the tree's default girth, so the test world feels
/// like walking a trunk.
pub const CYL_R: f64 = 0.22;
/// Half the cylinder's length (R); the whole chain stays within
/// `SOLID_REACH` of the root.
const CYL_HALF: f64 = 1.5;
/// Default sphere radius (R).
const SPHERE_R: f64 = 0.5;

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

/// The bark a test solid gets: the same RNG stream `generate` gives the
/// spawn slot's tree, so test solids look like tree trunks.
fn solid_grain(params: &WorldParams, slot: Cell) -> Grain {
    Grain::plates(crate::tree::v1::dice(params.seed, slot).1)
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
    let grain = solid_grain(params, slot);
    let mut solid = Solid {
        slot,
        chains: vec![make_chain(pts, vec![r; 2], &grain).expect("two distinct points")],
        balls: vec![],
        shine: Arc::new(Shine::of(&[], MOON)),
        features: vec![],
        halls: vec![],
        caps: vec![],
        pieces: vec![],
        piece_of: vec![],
        by_cell: Default::default(),
        grain,
        root: *root,
        g_rel: CYL_R.tanh() / r.tanh(),
    };
    build_caps(&mut solid);
    build_pieces(&mut solid);
    solid
}

/// A solid that is one whole shape, the same in every slot (see `Solid::whole`).
fn whole(params: &WorldParams, slot: Cell, root: &V4, mut shape: Capsule) -> Solid {
    shape.chain = 1;
    shape.g_rel = 1.0;
    shape.grain = solid_grain(params, spawn_slot());
    Solid {
        slot,
        chains: vec![],
        balls: vec![],
        shine: Arc::new(Shine::of(&[], MOON)),
        features: vec![],
        halls: vec![],
        caps: vec![shape],
        pieces: vec![],
        piece_of: vec![],
        by_cell: Default::default(),
        grain: shape.grain,
        root: *root,
        g_rel: 1.0,
    }
}

/// A sphere with its top at the start.
fn sphere(params: &WorldParams, slot: Cell, root: &V4) -> Solid {
    let r = params.test_radius;
    let centre = chart_map(Cell::default(), slot).apply(&to_h(0.0, 0.0, (-r).exp()));
    whole(params, slot, root, Capsule::ball(centre, r))
}

/// The unit normal, away from the ground, of the plane through the start at right
/// angles to the light, in the chart of `slot`. In half-space it is the unit hemisphere
/// around the origin. Far out its terms are huge and nearly cancel, so they are summed
/// as whole numbers.
fn plane_normal(slot: Cell) -> V4 {
    // around (-i, -j) in the slot's chart, with radius 2^-k
    let rho = pow2(-slot.k);
    let (i, j) = (slot.i as f64, slot.j as f64);
    // |centre|² − radius²
    let power = if (-60..=0).contains(&slot.k) {
        let (i, j) = (slot.i as i128, slot.j as i128);
        (i * i + j * j - (1i128 << (-2 * slot.k))) as f64
    } else {
        i * i + j * j - rho * rho
    };
    // mdot(p, n) = (|x − centre|² + z² − radius²) / (2 z radius) = sinh(height)
    let k = 0.5 / rho;
    [
        2.0 * i * k,
        2.0 * j * k,
        (1.0 - power) * k,
        -(1.0 + power) * k,
    ]
}

/// A flat plane: everything below the geodesic plane at right angles to the light.
fn hyperplane(params: &WorldParams, slot: Cell, root: &V4) -> Solid {
    whole(params, slot, root, Capsule::half_space(plane_normal(slot)))
}

/// The solid for one slot of a test world. Called from `generate` only when
/// `params.test != Default`; `root` is the slot's `seed_of` root.
pub fn synthetic(params: &WorldParams, slot: Cell, root: V4) -> Solid {
    match params.test {
        TestWorld::Cylinder => cylinder(params, slot, &root),
        TestWorld::Sphere => sphere(params, slot, &root),
        TestWorld::Hyperplane => hyperplane(params, slot, &root),
        TestWorld::Default => unreachable!("generate branches on params.test != Default"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::FieldIndex;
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
            let mut idx = FieldIndex::new();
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

    /// Heights above the ground, worked out from the start, at places all around it.
    fn heights(world: TestWorld, height: impl Fn(&V4) -> f64) {
        let p = params(world);
        for d in [0.0, 0.1, 0.7, 2.0, 5.0] {
            for n in 0..40 {
                let t = n as f64 * 0.7;
                let z = (n as f64 * 0.37).sin();
                let s = (1.0 - z * z).sqrt();
                let dir = [s * t.cos(), s * t.sin(), z, 0.0];
                let at = exp_map(&ORIGIN, &dir, d);
                let (cell, m) = locate(Cell::default(), &at);
                let slot = block_of(cell, SLOT);
                let solid = Arc::new(crate::tree::generate(&p, slot));
                let mut idx = FieldIndex::new();
                idx.add_solid(&solid);
                let got = idx.eval(&HashMap::from([(slot, solid)]), cell, &m.apply(&at));
                let want = height(&at).min(crate::field::FAR);
                // it levels off a little before FAR
                let ok = (got - want).abs() < if want < 3.9 { 1e-6 } else { 1e-2 };
                assert!(ok, "{d} R out: {got}, not {want}");
            }
        }
    }

    #[test]
    fn the_sphere_is_one_sphere() {
        let r = params(TestWorld::Sphere).test_radius;
        let centre = to_h(0.0, 0.0, (-r).exp());
        assert!((hdist(&ORIGIN, &centre) - r).abs() < 1e-12);
        heights(TestWorld::Sphere, |p| hdist(p, &centre) - r);
    }

    #[test]
    fn the_hyperplane_is_flat() {
        let up = toward(&ORIGIN, &LIGHT);
        heights(TestWorld::Hyperplane, |p| mdot(p, &up).asinh());
        // geodesics between points of it stay on it, however far out
        let mut f = crate::frame::Frame {
            cell: Cell::default(),
            m: {
                let [a, b, c] = complete_basis(&ORIGIN, &[up]);
                M4::from_cols([b, a, c, ORIGIN])
            },
        };
        for _ in 0..30 {
            f.m = f.m.mul(&boost([0.8, 0.0, 0.6], 1.0));
            f.rechart();
            let slot = block_of(f.cell, SLOT);
            let ground = crate::tree::generate(&params(TestWorld::Hyperplane), slot);
            let ground = ground
                .whole()
                .unwrap()
                .transformed(&chart_map(slot, f.cell));
            let h = ground.sdf(&f.m.col(3));
            assert!(h.abs() < 1e-3, "{h} R off the plane");
            assert!((mdot(&ground.n0, &ground.n0) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn whole_shapes_pull_down_at_full_strength() {
        for world in [TestWorld::Sphere, TestWorld::Hyperplane] {
            let s = crate::tree::generate(&params(world), spawn_slot());
            let m = chart_map(spawn_slot(), Cell::default());
            let cap = s.whole().unwrap().transformed(&m);
            let up = toward(&ORIGIN, &LIGHT);
            let pull = |h: f64| {
                let p = exp_map(&ORIGIN, &up, h);
                let g = crate::gravity::axis_gravity(&[cap], &p, 0.22, 1.0);
                -mdot(&g, &toward(&p, &LIGHT))
            };
            assert!((pull(1e-9) - 1.0).abs() < 1e-6, "{world:?}: {}", pull(1e-9));
            assert!(pull(0.3) < 0.95 && pull(0.3) > 0.0);
            assert!(pull(-0.05) > 0.5, "down is down inside too");
        }
    }

    #[test]
    fn default_world_is_untouched() {
        let p = WorldParams::default();
        assert_eq!(p.test, TestWorld::Default);
        let a = crate::tree::generate(&p, spawn_slot());
        let b = crate::tree::generate(&WorldParams::default(), spawn_slot());
        assert_eq!(a.caps.len(), b.caps.len());
        assert_eq!(a.grain, b.grain);
        assert_eq!(a.chains[0].pts[5], b.chains[0].pts[5]);
    }
}
