//! Axis gravity: every branch pulls toward its own axis, like a solid cylinder of
//! uniform density in H³.
//!
//! By Gauss's law on a tube of radius `d` around the axis (area per unit length
//! `π·sinh 2d`, enclosed volume per unit length `π·sinh² d`):
//!
//! * inside the branch (`d < r`): `g = g_s · tanh d / tanh r` — zero on the axis,
//!   strongest at the surface;
//! * outside (`d > r`): `g = g_s · sinh 2r / sinh 2d` — fading over a distance that
//!   grows with the branch's width.
//!
//! The surface gravity itself grows with width, `g_s ∝ tanh r` (a cylinder's mass
//! per length over its perimeter), normalized so a main limb (radius `girth`) has the
//! configured surface gravity. Digging does not change it, so "down" stays steady in
//! tunnels. Each branch (chain) contributes once, from its closest capsule.

use crate::lorentz::*;
use crate::tree::Capsule;

/// Branches farther than this outside their surface (R) are ignored.
pub const CUTOFF: f64 = 2.5;

/// Strength of one branch at axis distance `d` (R), as a fraction of its surface gravity.
#[inline]
pub fn profile(d: f64, r: f64) -> f64 {
    if d < r {
        d.tanh() / r.tanh().max(1e-12)
    } else {
        (2.0 * r).sinh() / (2.0 * d).sinh()
    }
}

/// Surface gravity of a branch of radius `r`, relative to a main limb of radius `girth`.
#[inline]
pub fn surface_scale(r: f64, girth: f64) -> f64 {
    r.tanh() / girth.tanh().max(1e-12)
}

/// Gravitational acceleration at `p` (a tangent vector at `p`, in the same chart and
/// units as `g_main`, the main limbs' surface gravity). `caps` must list each branch's
/// capsules contiguously (as trees store them).
pub fn axis_gravity(caps: &[Capsule], p: &V4, girth: f64, g_main: f64) -> V4 {
    let mut acc = [0.0; 4];
    let mut i = 0;
    while i < caps.len() {
        let chain = caps[i].chain;
        let mut best: Option<(f64, f64, V4)> = None; // (axis distance, radius there, closest point)
        while i < caps.len() && caps[i].chain == chain {
            let c = &caps[i];
            let (d, t, q) = c.closest(p);
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, c.radius_at(t), q));
            }
            i += 1;
        }
        let Some((d, r, q)) = best else { continue };
        if d - r > CUTOFF || d < 1e-12 || r <= 0.0 {
            continue;
        }
        let g = g_main * surface_scale(r, girth) * profile(d, r);
        acc = lin(&acc, 1.0, &toward(p, &q), g);
    }
    tangent_at(p, &acc)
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
        // wider branches reach farther
        assert!(profile(0.6, 0.3) > profile(0.6 - 0.3 + 0.1, 0.1));
    }

    #[test]
    fn pulls_toward_the_axis() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.chain = 1;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15); // outside, 0.05 above the surface
        let g = axis_gravity(&[c], &p, 0.1, 1.0);
        let n = mdot(&g, &g).sqrt();
        assert!((n - profile(0.15, 0.1)).abs() < 1e-6);
        assert!(mdot(&g, &toward(&p, &mid)) > 0.999 * n);
    }
}
