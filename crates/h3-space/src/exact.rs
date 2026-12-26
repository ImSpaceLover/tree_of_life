//! Functions with the same last digit on every computer.
//!
//! Arithmetic and square roots are exact everywhere, but the standard library takes sines,
//! powers and the like from the system, and those of Windows and Linux differ in the last
//! digit. Where one step builds on the one before, that grows. What a world is generated
//! from uses these instead: a pure Rust library, pinned to one version.

use crate::lorentz::{hnorm, lin, V4};
pub use libm::{acos, acosh, cos, cosh, pow, sin, sinh, tanh};

/// The distance of two points.
pub fn hdist(a: &V4, b: &V4) -> f64 {
    acosh((-crate::lorentz::mdot(a, b)).max(1.0))
}
/// The point at distance `s` from `p` along the unit tangent `u`.
pub fn exp_map(p: &V4, u: &V4, s: f64) -> V4 {
    lin(p, cosh(s), u, sinh(s))
}
/// The same, and the tangent there.
pub fn step(p: &V4, u: &V4, s: f64) -> (V4, V4) {
    let (c, s) = (cosh(s), sinh(s));
    (hnorm(&lin(p, c, u, s)), lin(p, s, u, c))
}
