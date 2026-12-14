//! Gravity: every chain pulls toward its own axis, like a solid cylinder of
//! uniform density in H³, with an explicitly declared surface gravity.
//!
//! By Gauss's law on a tube of radius `d` around the axis (area per unit length
//! `π·sinh 2d`, enclosed volume per unit length `π·sinh² d`):
//!
//! * inside the chain (`d < r`): `g = g_s · tanh d / tanh r` — zero on the axis,
//!   strongest at the surface;
//! * outside (`d > r`): `g = g_s · sinh 2r / sinh 2d` — fading over a distance that
//!   grows with the chain's width.
//!
//! The surface gravity `g_s` is declared, not derived: every solid carries the
//! world's surface gravity (`Solid::g`, from `WorldParams::surface_g`), so any
//! terrain rule gets consistent-looking gravity without writing any. The
//! snapshot's capsules are the generated ones — digging does not change gravity,
//! so "down" stays steady in tunnels. Each chain contributes once, from its
//! closest capsule.
//!
//! [`GravityModifier`] is the thin runtime layer: a global scale on the summed
//! pull, which spells and the console can set. Point and area sources (planets,
//! sheets) come later as entities; this module is the shared profile library
//! they will draw from.

use crate::lorentz::*;
use crate::solid::Capsule;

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

/// Gravitational acceleration at `p` (a tangent vector at `p`, in the same chart and
/// units as the capsules' declared surface gravity). `caps` must list each chain's
/// capsules contiguously (as solids store them).
pub fn axis_gravity(caps: &[Capsule], p: &V4) -> V4 {
    let mut acc = [0.0; 4];
    let mut i = 0;
    while i < caps.len() {
        let chain = caps[i].chain;
        let mut best: Option<(f64, f64, V4, f64)> = None; // (axis distance, radius there, closest point, g)
        while i < caps.len() && caps[i].chain == chain {
            let c = &caps[i];
            let (d, t, q) = c.closest(p);
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, c.radius_at(t), q, c.g));
            }
            i += 1;
        }
        let Some((d, r, q, g0)) = best else { continue };
        if d - r > CUTOFF || d < 1e-12 || r <= 0.0 {
            continue;
        }
        let g = g0 * profile(d, r);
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
        // wider chains reach farther
        assert!(profile(0.6, 0.3) > profile(0.6 - 0.3 + 0.1, 0.1));
    }

    #[test]
    fn pulls_toward_the_axis() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.chain = 1;
        c.g = 1.0;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15); // outside, 0.05 above the surface
        let g = axis_gravity(&[c], &p);
        let n = mdot(&g, &g).sqrt();
        assert!((n - profile(0.15, 0.1)).abs() < 1e-6);
        assert!(mdot(&g, &toward(&p, &mid)) > 0.999 * n);
    }

    #[test]
    fn each_chain_pulls_with_its_declared_g() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.g = 2.0;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15);
        let g = axis_gravity(&[c], &p);
        let n = mdot(&g, &g).sqrt();
        assert!((n - 2.0 * profile(0.15, 0.1)).abs() < 1e-6);
        // zero g means the chain does not pull at all
        let mut zero = c;
        zero.g = 0.0;
        let gz = axis_gravity(&[zero], &p);
        assert!(mdot(&gz, &gz).abs() < 1e-12);
    }

    #[test]
    fn modifier_scales_the_pull() {
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mut c = Capsule::new(a, b, 0.1, 0.1, [0.0, 1.0, 0.0, 0.0], 0.0, 0.1);
        c.g = 2.0;
        let mid = hnorm(&add(&a, &b));
        let p = exp_map(&mid, &c.n0, 0.15);
        let g = axis_gravity(&[c], &p);
        let s = apply_mod(&g, GravityModifier { scale: 0.5 });
        let z = apply_mod(&g, GravityModifier { scale: 0.0 });
        assert!((mdot(&s, &s).sqrt() - 0.5 * mdot(&g, &g).sqrt()).abs() < 1e-9);
        assert!(mdot(&z, &z).abs() < 1e-12);
    }
}
