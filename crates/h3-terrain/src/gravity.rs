//! Gravity: the closest branch pulls you toward its axis, whatever the size of those
//! farther off. How hard, comes from size: thin branches hold you tighter than thick ones,
//! so that you stay on them as you walk round and don't end up circling them.
//!
//! **Which way.** Chains are ranked by the distance to their surface. The closest has the
//! largest share, and one that is `s` farther has e times less, where `s` is a small part
//! ([`BLEND_SHARE`]) of the closest one's distance. So "down" is the branch you are
//! nearest to, and it turns over smoothly, not at once, where two are equally near.
//!
//! **How hard.** As hard as the pulls of all chains together, each toward its own axis,
//! and never less than the strongest of them, which they would be where they cancel out.
//!
//! By Gauss's law on a tube of radius `d` around the axis (area per unit length
//! `π·sinh 2d`, enclosed volume per unit length `π·sinh² d`):
//!
//! * inside the chain (`d < r`): `g = g_s · tanh d / tanh r` — zero on the axis,
//!   strongest at the surface;
//! * outside (`d > r`): `g = g_s · sinh 2r / sinh 2d` — fading over a distance that
//!   grows with the chain's width.
//!
//! The surface gravity itself is a rule of this world, not physics. To circle a chain just
//! above its surface takes a speed of `√(g_s · r)`, so with the same pull everywhere a
//! brisk walk would throw you off a twig. So `g_s` falls with the fourth root of the
//! radius: a main limb (radius `girth`) has the configured surface gravity, one a tenth as
//! thick 1.7 times that, and the thinnest twigs three times, but no more ([`FINE`]). The
//! solid's dimensionless `g_rel` multiplies it. The
//! world's `surface_g`, `r_meters` and `girth` are read live at query time, so a
//! parameter change takes effect without regenerating. The snapshot's capsules are
//! the generated ones — digging does not change gravity, so "down" stays steady in
//! tunnels. Each chain counts once, by its closest capsule.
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
/// How much farther than the closest surface another may be and still share its pull: this
/// part of the closest one's distance, and never less than [`BLEND_MIN`] (R).
pub const BLEND_SHARE: f64 = 0.15;
pub const BLEND_MIN: f64 = 0.002;
/// Chains much thinner than this part of a main limb pull no harder still.
pub const FINE: f64 = 0.0115;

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
/// `girth`: thinner chains pull harder.
#[inline]
pub fn surface_scale(r: f64, girth: f64) -> f64 {
    let girth = girth.max(1e-9);
    let fine = FINE * girth;
    ((girth + fine) / (r + fine)).sqrt().sqrt()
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

/// What one chain does at a point.
struct Pull {
    /// The distance (R) to its surface, negative inside.
    off: f64,
    /// How hard it would pull outside of its wood, as a share of `g_main` ...
    strength: f64,
    /// ... and which way: the unit tangent toward its axis, times what the wood around
    /// takes off, down to nothing on the axis.
    dir: V4,
}

/// Gravity at `p` (a tangent, R/s²) from chains listed contiguously in `caps`.
/// `g_main` is a main limb's surface gravity in R/s² (`surface_g / r_meters`);
/// a chain of radius r alone pulls with `g_main · g_rel · surface_scale(r, girth)` at
/// its surface. `caps` must list each chain's capsules contiguously (as solids
/// store them).
pub fn axis_gravity(caps: &[Capsule], p: &V4, girth: f64, g_main: f64) -> V4 {
    gravity_of(&[caps], p, girth, g_main)
}

/// The same from several such lists.
pub fn gravity_of(lists: &[&[Capsule]], p: &V4, girth: f64, g_main: f64) -> V4 {
    let mut acc = [0.0; 4];
    let mut pulls: Vec<Pull> = Vec::with_capacity(16);
    let chains = lists
        .iter()
        .flat_map(|l| l.chunk_by(|a, b| a.chain == b.chain));
    for caps in chains {
        let mut best: Option<(f64, f64, V4, f64)> = None; // (axis distance, radius there, closest point, g_rel)
        for c in caps {
            let (d, t, q) = c.closest(p);
            if best.map(|b| d < b.0).unwrap_or(true) {
                best = Some((d, c.radius_at(t), q, c.g_rel));
            }
        }
        let Some((d, r, q, g_rel)) = best else {
            continue;
        };
        let last = &caps[caps.len() - 1];
        if last.kind != CapsuleKind::Tube {
            acc = lin(&acc, 1.0, &whole_pull(last, p), g_main * g_rel);
            continue;
        }
        if d - r > CUTOFF || r <= 0.0 || g_rel <= 0.0 {
            continue;
        }
        let within = if d < r { profile(d, r) } else { 1.0 };
        pulls.push(Pull {
            off: d - r,
            strength: g_rel * surface_scale(r, girth) * profile(d.max(r), r),
            dir: if d < 1e-12 {
                [0.0; 4]
            } else {
                scale(&toward(p, &q), within)
            },
        });
    }
    let nearest = pulls.iter().map(|x| x.off).fold(f64::INFINITY, f64::min);
    let blend = (BLEND_SHARE * nearest.abs()).max(BLEND_MIN);
    let (mut shares, mut strongest) = (0.0, 0.0f64);
    let (mut down, mut sum) = ([0.0; 4], [0.0; 4]);
    for x in &pulls {
        let share = (-(x.off - nearest) / blend).exp();
        shares += share;
        down = lin(&down, 1.0, &x.dir, share);
        sum = lin(&sum, 1.0, &x.dir, x.strength);
        strongest = strongest.max(x.strength);
    }
    if shares > 0.0 {
        let strength = mdot(&sum, &sum).max(0.0).sqrt().max(strongest);
        acc = lin(&acc, 1.0, &down, g_main * strength / shares);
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
        // thinner chains pull harder, thicker chains less, and none beyond all bounds
        let at = [2.0, 1.0, 0.1, 0.01, 0.001, 0.0].map(|x| surface_scale(x * girth, girth));
        assert!(at.windows(2).all(|x| x[0] < x[1]), "{at:?}");
        assert!(at[0] > 0.8 && (1.6..1.8).contains(&at[2]) && at[5] < 3.1);
    }

    /// The speed that keeps you circling is far above a walk, on a twig too.
    #[test]
    fn it_takes_speed_to_circle_a_branch() {
        for (r_m, least) in [(1.0, 5.0), (3.0, 8.0), (10.0, 14.0), (100.0, 35.0)] {
            let g = 9.8 * surface_scale(r_m / 2000.0, 0.22);
            let v = (g * r_m).sqrt();
            assert!(v > least, "{v} m/s around {r_m} m");
        }
    }

    #[test]
    fn thinner_chains_pull_harder() {
        let girth = 0.22;
        let a = to_h(0.2, 0.5, 1.0);
        let b = to_h(0.8, 0.5, 1.0);
        let mid = hnorm(&add(&a, &b));
        // Each capsule is measured at its own surface, where `profile` is 1, so
        // the ratio of the pulls is exactly the ratio of surface gravities:
        // how their `surface_scale`s compare.
        let pull_at_surface = |r: f64| {
            let mut c = Capsule::new(a, b, r, r, [0.0, 1.0, 0.0, 0.0], 0.0, r);
            c.g_rel = 1.0;
            let p = exp_map(&mid, &c.n0, r);
            let g = axis_gravity(&[c], &p, girth, 1.0);
            mdot(&g, &g).sqrt()
        };
        let thin = pull_at_surface(0.1 * girth);
        let thick = pull_at_surface(girth);
        let want = surface_scale(0.1 * girth, girth);
        assert!((thin / thick - want).abs() < 1e-6, "{thin} {thick} {want}");
    }

    /// Two parallel branches, `gap` apart between their surfaces, and the point on the
    /// line between them that is `x` (R) above the first one's surface.
    fn two(r0: f64, r1: f64, gap: f64, x: f64) -> ([Capsule; 2], V4, [V4; 2]) {
        let mid = to_h(0.5, 0.5, 1.0);
        let b = complete_basis(&mid, &[]);
        let other = exp_map(&mid, &b[1], r0 + gap + r1);
        let branch = |at: &V4, r: f64, chain: u64| {
            let along = snorm(&tangent_at(at, &b[0]));
            let (p, q) = (exp_map(at, &along, -1.0), exp_map(at, &along, 1.0));
            let n = snorm(&tangent_at(&p, &b[1]));
            let mut c = Capsule::new(p, q, r, r, n, 0.0, r);
            (c.chain, c.g_rel) = (chain, 1.0);
            c
        };
        let caps = [branch(&mid, r0, 1), branch(&other, r1, 2)];
        (caps, exp_map(&mid, &b[1], r0 + x), [mid, other])
    }

    /// The closest branch wins, however thin it is and however thick the other.
    #[test]
    fn the_closest_branch_always_pulls_most() {
        for (r0, r1) in [(0.004, 0.3), (0.02, 0.22), (0.22, 0.22), (0.3, 0.004)] {
            for gap in [0.01, 0.1, 0.6] {
                for part in [0.0, 0.1, 0.3, 0.45, 0.55, 0.7, 0.9, 1.0] {
                    let (caps, p, axes) = two(r0, r1, gap, part * gap);
                    let g = axis_gravity(&caps, &p, 0.22, 1.0);
                    let near = if part < 0.5 { 0 } else { 1 };
                    let pull = mdot(&g, &toward(&p, &axes[near]));
                    assert!(pull > 0.0, "{r0} {r1}: at {part} of {gap}, pulled away");
                }
            }
        }
    }

    /// Where the branches around all pull much the same way, they add up as they always did.
    #[test]
    fn branches_on_the_same_side_add_up() {
        let (caps, _, axes) = two(0.1, 0.15, 0.02, 0.0);
        // on the far side of the first from the second
        let p = exp_map(&axes[0], &toward(&axes[0], &axes[1]), -0.1);
        let each = |c: &[Capsule]| axis_gravity(c, &p, 0.22, 1.0);
        let (both, a, b) = (each(&caps), each(&caps[..1]), each(&caps[1..]));
        let want = add(&a, &b);
        let off = add(&both, &scale(&want, -1.0));
        assert!(mdot(&off, &off).sqrt() < 1e-3, "{both:?}, not {want:?}");
    }

    /// On a twig beside a thick limb you stand as firmly as the limb would hold you there.
    #[test]
    fn a_twig_beside_a_limb_holds_you() {
        let (caps, p, axes) = two(0.004, 0.22, 0.05, 0.0);
        let g = axis_gravity(&caps, &p, 0.22, 1.0);
        let limb = axis_gravity(&caps[1..], &p, 0.22, 1.0);
        let len = |v: &V4| mdot(v, v).sqrt();
        assert!(mdot(&g, &toward(&p, &axes[0])) > 0.99 * len(&limb));
        assert!(len(&limb) > 0.5);
        // alone, too
        let alone = axis_gravity(&caps[..1], &p, 0.22, 1.0);
        assert!((len(&alone) - surface_scale(0.004, 0.22)).abs() < 1e-9);
    }

    /// From one branch to the next, and through the wood of both, the pull changes
    /// gradually: it never jumps.
    #[test]
    fn the_pull_turns_over_without_a_jump() {
        let (r0, r1, gap) = (0.05, 0.22, 0.2);
        let at = |x: f64| {
            let (caps, p, axes) = two(r0, r1, gap, x);
            let g = axis_gravity(&caps, &p, 0.22, 1.0);
            // up the line is away from the first axis, whichever side of it
            let up = scale(&toward(&p, &axes[1]), 1.0);
            mdot(&g, &up)
        };
        let step = 1e-4;
        let mut x = -2.0 * r0;
        let mut last = at(x);
        while x < gap + 0.9 * r1 {
            x += step;
            let g = at(x);
            assert!((g - last).abs() < 0.03, "{last} to {g} at {x}");
            last = g;
        }
        assert!(at(0.0) < -0.2 && at(gap) > 0.99);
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
