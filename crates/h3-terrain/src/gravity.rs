//! Gravity: every chain pulls toward its own axis, like a solid cylinder of
//! uniform density in H³, with the surface gravity growing with width.
//!
//! By Gauss's law on a tube of radius `d` around the axis (area per unit length
//! `π·sinh 2d`, enclosed volume per unit length `π·sinh² d`):
//!
//! * inside the chain (`d < r`): `g = g_s · tanh d / tanh r` — zero on the axis,
//!   strongest at the surface;
//! * outside (`d > r`): `g = g_s · sinh 2r / sinh 2d` — fading over a distance that
//!   grows with the chain's width.
//!
//! The surface gravity itself grows with width, `g_s ∝ tanh r` (a cylinder's mass
//! per length over its perimeter), normalized so a main limb (radius `girth`) has
//! the configured surface gravity, times the solid's dimensionless `g_rel`. The
//! world's `surface_g`, `r_meters` and `girth` are read live at query time, so a
//! parameter change takes effect without regenerating. The snapshot's capsules are
//! the generated ones — digging does not change gravity, so "down" stays steady in
//! tunnels. Each chain contributes once, from its closest capsule.
//!
//! The test worlds' ball and half-space pull as hard as a main limb at their surface,
//! whatever their size, and follow Gauss's law from there: `sinh² r / sinh² d` around a
//! ball, `1 / cosh² d` above a plane.
//!
//! [`GravityModifier`] is the thin runtime layer: a global scale on the summed
//! pull, which spells and the console can set. Point and area sources (planets,
//! sheets) come later as entities; this module is the shared profile library
//! they will draw from.

use crate::lorentz::*;
use crate::solid::{Capsule, CapsuleKind};

/// Branches farther than this outside their surface (R) are ignored.
pub const CUTOFF: f64 = 2.5;

/// Strength of one chain at axis distance `d` (R), as a fraction of its surface gravity.
#[inline]
pub fn profile(d: f64, r: f64) -> f64 {
    if d < r {
        d.tanh() / r.tanh().max(1e-12)
    } else {
        (2.0 * r).sinh() / (2.0 * d).sinh()
    }
}

/// Surface gravity of a chain of radius `r`, relative to a main limb of radius
/// `girth`: thicker chains pull harder.
#[inline]
pub fn surface_scale(r: f64, girth: f64) -> f64 {
    r.tanh() / girth.tanh().max(1e-12)
}

/// A global runtime scale on terrain gravity. Spells and the console can weaken,
/// strengthen or zero ("weightless") the world's pull; 1 leaves it as declared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GravityModifier {
    /// Multiplier on the summed terrain gravity.
    pub scale: f64,
}

impl Default for GravityModifier {
    fn default() -> Self {
        GravityModifier { scale: 1.0 }
    }
}

/// Apply a [`GravityModifier`] to a summed gravity vector.
#[inline]
pub fn apply_mod(g: &V4, m: GravityModifier) -> V4 {
    scale(g, m.scale)
}

/// Gravity at `p` (a tangent, R/s²) from chains listed contiguously in `caps`.
/// `g_main` is a main limb's surface gravity in R/s² (`surface_g / r_meters`);
/// a chain of radius r pulls with `g_main · g_rel · surface_scale(r, girth)` at
/// its surface. `caps` must list each chain's capsules contiguously (as solids
/// store them).
pub fn axis_gravity(caps: &[Capsule], p: &V4, girth: f64, g_main: f64) -> V4 {
    let mut acc = [0.0; 4];
    let mut i = 0;
    while i < caps.len() {
        let chain = caps[i].chain;
        let mut best: Option<(f64, f64, V4, f64)> = None; // (axis distance, radius there, closest point, g_rel)
        while i < caps.len() && caps[i].chain == chain {
            let c = &caps[i];
            let (d, t, q) = c.closest(p);
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, c.radius_at(t), q, c.g_rel));
            }
            i += 1;
        }
        let Some((d, r, q, g_rel)) = best else {
            continue;
        };
        if caps[i - 1].kind != CapsuleKind::Tube {
            acc = lin(&acc, 1.0, &whole_pull(&caps[i - 1], p), g_main * g_rel);
            continue;
        }
        if d - r > CUTOFF || d < 1e-12 || r <= 0.0 {
            continue;
        }
        let g = g_main * g_rel * surface_scale(r, girth) * profile(d, r);
        acc = lin(&acc, 1.0, &toward(p, &q), g);
    }
    tangent_at(p, &acc)
}

/// The pull of a ball or half-space at `p`, 1 at its surface.
fn whole_pull(c: &Capsule, p: &V4) -> V4 {
    let (d, _, _) = c.closest(p);
    if c.kind == CapsuleKind::Plane {
        // the plane's normal, carried to `p`: the way straight up from it
        let up = snorm(&tangent_at(p, &c.n0));
        return scale(&up, -1.0 / d.max(0.0).cosh().powi(2));
    }
    if d < 1e-9 {
        return [0.0; 4];
    }
    // what is inside a radius, by volume
    let inside = |x: f64| {
        if x < 1e-3 {
            x.powi(3) * 4.0 / 3.0
        } else {
            (2.0 * x).sinh() - 2.0 * x
        }
    };
    let mass = inside(d.min(c.r0)) / inside(c.r0);
    let g = mass * (c.r0.sinh() / d.sinh()).powi(2);
    scale(&toward(p, &c.a), g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_on_axis_max_at_surface_fading_outside() {
        let r = 0.22;
        assert!(profile(0.0, r).abs() < 1e-12);
        assert!((profile(r, r) - 1.0).abs() < 1e-9);
        assert!(
            (profile(r + 1e-9, r) - 1.0).abs() < 1e-6,
            "continuous at the surface"
        );
        let mut prev = 1.0;
        for k in 1..20 {
            let g = profile(r + 0.1 * k as f64, r);
            assert!(g < prev);
            prev = g;
        }
        // wider chains reach farther
        assert!(profile(0.6, 0.3) > profile(0.6 - 0.3 + 0.1, 0.1));
    }

    #[test]
    fn surface_scale_is_one_at_the_girth() {
        let girth = 0.22;
        assert!((surface_scale(girth, girth) - 1.0).abs() < 1e-12);
        // thinner chains pull less, thicker chains more
        assert!(surface_scale(girth / 4.0, girth) < 1.0);
        assert!(surface_scale(2.0 * girth, girth) > 1.0);
    }

    #[test]
    fn thicker_chains_pull_harder() {
        let girth = 0.22;
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mid = hnorm(&add(&a, &b));
        // Each capsule is measured at its own surface, where `profile` is 1, so
        // the ratio of the pulls is exactly the ratio of surface gravities:
        // tanh(2·girth) / tanh(girth).
        let pull_at_surface = |r: f64| {
            let mut c = Capsule::new(a, b, r, r, [0.0, 1.0, 0.0, 0.0], 0.0, r);
            c.g_rel = 1.0;
            let p = exp_map(&mid, &c.n0, r);
            let g = axis_gravity(&[c], &p, girth, 1.0);
            mdot(&g, &g).sqrt()
        };
        let thin = pull_at_surface(girth);
        let thick = pull_at_surface(2.0 * girth);
        let want = surface_scale(2.0 * girth, girth);
        assert!((thick / thin - want).abs() < 1e-6, "{thin} {thick} {want}");
    }

    #[test]
    fn zero_g_rel_pulls_nothing() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.g_rel = 0.0;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15);
        let g = axis_gravity(&[c], &p, 0.1, 1.0);
        assert!(mdot(&g, &g).abs() < 1e-12);
    }

    #[test]
    fn pulls_toward_the_axis() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.chain = 1;
        c.g_rel = 1.0;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15); // outside, 0.05 above the surface
        let g = axis_gravity(&[c], &p, 0.1, 1.0);
        let n = mdot(&g, &g).sqrt();
        assert!((n - profile(0.15, 0.1)).abs() < 1e-6);
        assert!(mdot(&g, &toward(&p, &mid)) > 0.999 * n);
    }

    #[test]
    fn each_chain_pulls_with_its_g_rel() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.g_rel = 2.0;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15);
        let g = axis_gravity(&[c], &p, 0.1, 1.0);
        let n = mdot(&g, &g).sqrt();
        assert!((n - 2.0 * profile(0.15, 0.1)).abs() < 1e-6);
        // zero g_rel means the chain does not pull at all
        let mut zero = c;
        zero.g_rel = 0.0;
        let gz = axis_gravity(&[zero], &p, 0.1, 1.0);
        assert!(mdot(&gz, &gz).abs() < 1e-12);
    }

    #[test]
    fn modifier_scales_the_pull() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.g_rel = 2.0;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15);
        let g = axis_gravity(&[c], &p, 0.1, 1.0);
        let s = apply_mod(&g, GravityModifier { scale: 0.5 });
        let z = apply_mod(&g, GravityModifier { scale: 0.0 });
        assert!((mdot(&s, &s).sqrt() - 0.5 * mdot(&g, &g).sqrt()).abs() < 1e-9);
        assert!(mdot(&z, &z).abs() < 1e-12);
    }
}
