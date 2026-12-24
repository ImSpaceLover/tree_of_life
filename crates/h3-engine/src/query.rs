//! Terrain queries: the one interface physics and AI ask the world's shape with.
//! Everything is in units of the curvature radius R — `dist` in, `dist` out.
//!
//! The world implements [`TerrainQuery`] over its streamed snapshot (`core`); tests
//! implement it over fakes. The questions are the same either way, and unknown is
//! never [`Probe::Miss`] — it is [`Probe::NotLoaded`].
//!
//! # Direction convention
//!
//! A `[f64; 3]` direction is the coefficient triple of a unit tangent vector at the
//! given point, in the Minkowski-orthonormal tangent basis
//! [`complete_basis`][h3_space::lorentz::complete_basis] of that point's chart
//! coordinate. [`ground_frame`] returns "up" in the same convention, so frames built
//! from it feed [`TerrainQuery::probe`] directly.
//!
//! ```rust
//! use h3_engine::query::*;
//! use h3_space::frame::Position;
//! use h3_space::lorentz::*;
//! use h3_space::tiling::Cell;
//!
//! struct Flat; // the plane w = 1.5 in every chart
//! impl TerrainQuery for Flat {
//!     fn sample(&self, at: &Position) -> Option<f64> {
//!         Some(to_half(&at.p)[2] - 1.5)
//!     }
//!     fn gravity(&self, at: &Position) -> V4 {
//!         let [u, v, w] = to_half(&at.p);
//!         scale(&toward(&at.p, &to_h(u, v, w / 2.0)), 9.8)
//!     }
//!     fn max_step(&self) -> f64 {
//!         0.5
//!     }
//! }
//!
//! // Stand on the flat terrain and look at what you are standing on.
//! let at = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.9));
//! let (hit, _up) = ground_frame(&Flat, at, 1.0).expect("ground");
//! assert!(matches!(hit, Probe::Hit { dist, .. } if dist > 0.2 && dist < 0.3));
//! ```

use h3_space::frame::Position;
use h3_space::lorentz::*;

/// What a ray probe answers. `material` is a content id (0 = wood-like
/// surface in M1); unknown is never [`Probe::Miss`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Probe {
    Hit {
        point: Position,
        /// Outward normal (away from the solid), unit, in the hit point's
        /// tangent basis — see the module's direction convention.
        normal: [f64; 3],
        /// Geodesic distance from the ray's origin to the hit (R).
        dist: f64,
        material: u32,
    },
    Miss,
    NotLoaded,
}

/// The world's shape, as physics and AI see it.
pub trait TerrainQuery {
    /// Signed distance to the surface, or `None` where the snapshot does
    /// not cover the point (→ [`Probe::NotLoaded`]).
    fn sample(&self, at: &Position) -> Option<f64>;
    /// Gravitational acceleration, a tangent in `at`'s chart (R/s²).
    fn gravity(&self, at: &Position) -> V4;
    /// Largest safe sphere-trace step (R).
    fn max_step(&self) -> f64;

    /// Sphere-trace a ray; `dir` is a unit tangent ([f64; 3]) at `from`
    /// (see the module's direction convention). Provided: steps at most
    /// `max_step()` at a time, returns the first crossing of the surface
    /// (to [`PRECISION`]) with the outward normal by central
    /// differences, [`Probe::NotLoaded`] if any sample is `None`, and
    /// [`Probe::Miss`] past `max_dist`.
    fn probe(&self, from: Position, dir: [f64; 3], max_dist: f64) -> Probe {
        let basis = complete_basis(&from.p, &[]);
        let mut dv = [0.0; 4];
        for (c, e) in dir.iter().zip(basis.iter()) {
            dv = add(&dv, &scale(e, *c));
        }
        let dv = snorm(&tangent_at(&from.p, &dv));
        let step = self.max_step();
        let mut t = 0.0;
        let mut above = (0.0, 0.0); // the last distance and sample above the surface
        for _ in 0..MAX_STEPS {
            if t > max_dist {
                return Probe::Miss;
            }
            let q = at_distance(&from, &dv, t);
            let s = match self.sample(&q) {
                None => return Probe::NotLoaded,
                Some(s) => s,
            };
            if s <= 0.0 {
                return hit(self, &from, &dv, above, (t, s), step);
            }
            above = (t, s);
            // the smallest step carries the ray through the surface, so the crossing
            // is always bracketed; stopping just short of it would leave feet hanging
            t += s.clamp(step * MIN_STEP, step);
        }
        Probe::Miss
    }

    /// Batched probes for packed arrays (8 legs × N spiders, clicks).
    /// Default: sequential map of `probe`. Parallelism is a later probe.
    fn probe_batch(&self, qs: &[(Position, [f64; 3], f64)]) -> Vec<Probe> {
        qs.iter().map(|&(p, d, m)| self.probe(p, d, m)).collect()
    }
}

/// The point `t` along the geodesic from `from` in direction `dv`, in its own cell.
fn at_distance(from: &Position, dv: &V4, t: f64) -> Position {
    let mut point = Position::new(from.cell, exp_map(&from.p, dv, t));
    point.rechart();
    point
}
/// How exactly (R) a hit's distance is known: 0.1 µm where R is a kilometre.
const PRECISION: f64 = 1e-10;

/// Refine the crossing between `above` and `below` (distances along the ray and the
/// samples there) and build the [`Probe::Hit`]. Terrain is nearly straight at this
/// scale, so aim where the line between the samples crosses zero; an end that stays
/// put is given half its weight (the Illinois method), so the bracket always closes.
fn hit(
    q: &(impl TerrainQuery + ?Sized),
    from: &Position,
    dv: &V4,
    above: (f64, f64),
    below: (f64, f64),
    step: f64,
) -> Probe {
    let (mut lo, mut at_lo) = above;
    let (mut hi, mut at_hi) = below;
    // which end moved last: 1 = lo, -1 = hi
    let mut moved = 0;
    for _ in 0..48 {
        if hi - lo <= PRECISION || at_hi == 0.0 {
            break;
        }
        let aim = lo + (hi - lo) * at_lo / (at_lo - at_hi);
        // never on an end: just inside, so that a good guess closes the bracket
        let mid = aim.clamp(lo + 0.4 * PRECISION, hi - 0.4 * PRECISION);
        let point = at_distance(from, dv, mid);
        match q.sample(&point) {
            None => return Probe::NotLoaded,
            Some(s) if s <= 0.0 => {
                (hi, at_hi) = (mid, s);
                if moved == -1 {
                    at_lo *= 0.5;
                }
                moved = -1;
            }
            Some(s) => {
                (lo, at_lo) = (mid, s);
                if moved == 1 {
                    at_hi *= 0.5;
                }
                moved = 1;
            }
        }
    }
    let point = at_distance(from, dv, hi);
    let h = (step * 0.002).max(1e-6); // ~0.3 m at R = 1 km, like the player's feet
    Probe::Hit {
        normal: normal_at(q, &point, h),
        point,
        dist: hi,
        material: 0,
    }
}
/// The outward normal at `at`, by central differences along its tangent basis.
/// Degenerate (a sample missing, or no gradient) gives `[0.0; 3]`.
fn normal_at(q: &(impl TerrainQuery + ?Sized), at: &Position, h: f64) -> [f64; 3] {
    let basis = complete_basis(&at.p, &[]);
    let mut g = [0.0; 3];
    let mut ok = true;
    for (i, e) in basis.iter().enumerate() {
        let mut a = Position::new(at.cell, exp_map(&at.p, e, h));
        a.rechart();
        let mut b = Position::new(at.cell, exp_map(&at.p, e, -h));
        b.rechart();
        match (q.sample(&a), q.sample(&b)) {
            (Some(sa), Some(sb)) => g[i] = (sa - sb) / (2.0 * h),
            _ => ok = false,
        }
    }
    let n = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
    if ok && n > 1e-12 {
        [g[0] / n, g[1] / n, g[2] / n]
    } else {
        [0.0; 3]
    }
}

/// Smallest sphere-trace step, as a fraction of the largest.
const MIN_STEP: f64 = 1e-3;
/// Sphere-trace iteration cap; grazing rays converge slowly, past this it is a miss.
const MAX_STEPS: usize = 4096;

/// The unit tangent `v` at `p` in the direction convention of [`TerrainQuery::probe`].
pub fn dir_of(p: &V4, v: &V4) -> [f64; 3] {
    let b = complete_basis(p, &[]);
    [mdot(v, &b[0]), mdot(v, &b[1]), mdot(v, &b[2])]
}
/// The tangent at `p` that a direction or normal of a probe stands for.
pub fn tangent_of(p: &V4, d: [f64; 3]) -> V4 {
    let b = complete_basis(p, &[]);
    lin(&lin(&b[0], d[0], &b[1], d[1]), 1.0, &b[2], d[2])
}

/// Stand on terrain: probe straight "down" (against local gravity) from `at`, and
/// on a hit return the [`Probe::Hit`] and "up" there (the outward normal, in the
/// hit point's tangent basis — see the module's direction convention).
pub fn ground_frame(
    q: &(impl TerrainQuery + ?Sized),
    at: Position,
    max: f64,
) -> Option<(Probe, [f64; 3])> {
    let g = q.gravity(&at);
    let dir = dir_of(&at.p, &g);
    let n = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    if n < 1e-12 {
        return None; // no gravity here: nothing to stand against
    }
    match q.probe(at, [dir[0] / n, dir[1] / n, dir[2] / n], max) {
        hit @ Probe::Hit { normal, .. } => Some((hit, normal)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use h3_space::tiling::Cell;

    /// Fake terrain: the plane `w = 1.5` in every cell's chart (world `z = 1.5·2^k`),
    /// with gravity straight down and a 0.5 R step.
    struct Plane;
    impl TerrainQuery for Plane {
        fn sample(&self, at: &Position) -> Option<f64> {
            Some(to_half(&at.p)[2] - 1.5)
        }
        fn gravity(&self, at: &Position) -> V4 {
            let [u, v, w] = to_half(&at.p);
            scale(&toward(&at.p, &to_h(u, v, w / 2.0)), 9.8)
        }
        fn max_step(&self) -> f64 {
            0.5
        }
    }

    /// The same plane, but a disc around `(0.5, 0.5, 1.5)` is unloaded: `None` there.
    struct Hole;
    impl TerrainQuery for Hole {
        fn sample(&self, at: &Position) -> Option<f64> {
            let ph = to_half(&at.p);
            let d2 = (ph[0] - 0.5).powi(2) + (ph[1] - 0.5).powi(2) + (ph[2] - 1.5).powi(2);
            if d2 < 0.09 {
                None
            } else {
                Some(ph[2] - 1.5)
            }
        }
        fn gravity(&self, at: &Position) -> V4 {
            Plane.gravity(at)
        }
        fn max_step(&self) -> f64 {
            0.5
        }
    }

    /// A unit tangent's coefficients in `p`'s basis, for building probe directions.
    fn to_dir(p: &V4, v: &V4) -> [f64; 3] {
        let b = complete_basis(p, &[]);
        [mdot(v, &b[0]), mdot(v, &b[1]), mdot(v, &b[2])]
    }

    #[test]
    fn probe_from_above_hits_at_the_analytic_distance() {
        let c = Cell::new(0, 0, 0);
        // Above the chart's plane: world (0.5, 0.5, 1.9), plane at z = 1.5.
        let from = Position::new(c, to_h(0.5, 0.5, 1.9));
        let hit = Position::new(c, to_h(0.5, 0.5, 1.5));
        // The vertical geodesic's distance is the log of the height ratio.
        let analytic = hdist(&from.p, &hit.p);
        assert!((analytic - (1.9f64 / 1.5f64).ln()).abs() < 1e-12);
        let down = toward(&from.p, &to_h(0.5, 0.5, 1.0));
        match Plane.probe(from, to_dir(&from.p, &down), 1.0) {
            Probe::Hit {
                point,
                normal,
                dist,
                material,
            } => {
                assert!((dist - analytic).abs() < 1e-6, "dist {dist} vs {analytic}");
                assert!(point.dist(&hit) < 1e-6, "hit point drifted: {point:?}");
                assert_eq!(material, 0);
                let n =
                    (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
                assert!((n - 1.0).abs() < 1e-9, "normal not unit: {normal:?}");
                // The plane's outward normal points up.
                let b = complete_basis(&point.p, &[]);
                let nv = add(
                    &add(&scale(&b[0], normal[0]), &scale(&b[1], normal[1])),
                    &scale(&b[2], normal[2]),
                );
                let up = toward(&point.p, &to_h(0.5, 0.5, 4.0));
                assert!(mdot(&nv, &up) > 0.9, "normal not up: {normal:?}");
            }
            other => panic!("expected a hit, got {other:?}"),
        }
    }

    #[test]
    fn probe_inside_the_terrain_hits_immediately() {
        // Below the plane: inside the solid, any direction hits at once.
        let from = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.2));
        let up = toward(&from.p, &to_h(0.5, 0.5, 1.9));
        match Plane.probe(from, to_dir(&from.p, &up), 1.0) {
            Probe::Hit { point, dist, .. } => {
                assert!(dist.abs() < 1e-12, "dist {dist}");
                // exp_map at t = 0 is the identity, and the point is inside its
                // own cell, so the hit is exactly the start.
                assert_eq!(point, from);
            }
            other => panic!("expected an immediate hit, got {other:?}"),
        }
    }

    #[test]
    fn rays_that_never_reach_the_plane_miss() {
        let from = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.9));
        // Sideways, nearly parallel to the plane: the geodesic arcs over the
        // nearby point (1.0, 0.5, 1.9), staying above w = 1.5 and inside this
        // cell the whole way — the per-chart fake cannot jump onto the ray.
        let side = toward(&from.p, &to_h(1.0, 0.5, 1.9));
        assert_eq!(Plane.probe(from, to_dir(&from.p, &side), 0.5), Probe::Miss);
    }

    #[test]
    fn probe_into_unloaded_terrain_is_not_loaded() {
        // The downward ray would hit at (0.5, 0.5, 1.5) — inside the unloaded disc.
        let from = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.9));
        let down = toward(&from.p, &to_h(0.5, 0.5, 1.0));
        assert_eq!(
            Hole.probe(from, to_dir(&from.p, &down), 1.0),
            Probe::NotLoaded
        );
    }

    #[test]
    fn probe_batch_matches_individual_probes() {
        let mut qs: Vec<(Position, [f64; 3], f64)> = vec![];
        for i in 0..1000 {
            // Mixed: above the plane at all heights, straight down, some ranges
            // too short to reach — hits and misses in one batch.
            let w = 1.05 + (i % 90) as f64 * 0.01;
            let u = 0.1 + (i % 7) as f64 * 0.1;
            let from = Position::new(Cell::new(0, 0, 0), to_h(u, u, w));
            let down = toward(&from.p, &to_h(u, u, w / 2.0));
            let max = if i % 4 == 0 { 0.01 } else { 2.0 };
            qs.push((from, to_dir(&from.p, &down), max));
        }
        let batch = Plane.probe_batch(&qs);
        assert_eq!(batch.len(), qs.len());
        let mut hits = 0;
        let mut misses = 0;
        for (q, b) in qs.iter().zip(batch.iter()) {
            assert_eq!(&Plane.probe(q.0, q.1, q.2), b);
            match b {
                Probe::Hit { .. } => hits += 1,
                Probe::Miss => misses += 1,
                Probe::NotLoaded => panic!("the plane is always loaded"),
            }
        }
        assert!(
            hits > 500 && misses > 50,
            "batch not mixed: {hits} hits {misses} misses"
        );
        // The same holds for a query that can answer NotLoaded.
        let hqs: Vec<_> = qs.iter().take(100).cloned().collect();
        let hbatch = Hole.probe_batch(&hqs);
        for (q, b) in hqs.iter().zip(hbatch.iter()) {
            assert_eq!(&Hole.probe(q.0, q.1, q.2), b);
        }
        assert!(hbatch.contains(&Probe::NotLoaded), "no NotLoaded in batch");
    }

    #[test]
    fn ground_frame_finds_the_ground() {
        let at = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.9));
        let (hit, up) = ground_frame(&Plane, at, 1.0).expect("ground below");
        match hit {
            Probe::Hit { dist, .. } => assert!((dist - (1.9f64 / 1.5f64).ln()).abs() < 1e-6),
            other => panic!("expected a hit, got {other:?}"),
        }
        let n = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
        assert!((n - 1.0).abs() < 1e-9, "up not unit: {up:?}");
    }

    /// Hits are exact and take few samples on a curved surface, and are no less exact
    /// where the surface has a kink.
    #[test]
    fn a_hit_is_exact_and_takes_few_samples() {
        struct Crooked {
            /// How fast the field falls below the surface; it is 0.3 above.
            below: f64,
            samples: std::cell::Cell<u32>,
        }
        impl TerrainQuery for Crooked {
            fn sample(&self, at: &Position) -> Option<f64> {
                self.samples.set(self.samples.get() + 1);
                let d = to_half(&at.p)[2] - 1.5;
                Some(if d > 0.0 {
                    0.3 * d + d * d
                } else {
                    self.below * d
                })
            }
            fn gravity(&self, at: &Position) -> V4 {
                Plane.gravity(at)
            }
            fn max_step(&self) -> f64 {
                0.05
            }
        }
        let cases = [1.501, 1.51, 1.6, 1.9].map(|f| [(f, 0.3, 8), (f, 2.0, 24)]);
        for (from, below, most) in cases.into_iter().flatten() {
            let at = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, from));
            let down = toward(&at.p, &to_h(0.5, 0.5, 1.0));
            let q = Crooked {
                below,
                samples: Default::default(),
            };
            let Probe::Hit { dist, .. } = q.probe(at, to_dir(&at.p, &down), 1.0) else {
                panic!("no hit from {from}");
            };
            let want = (from / 1.5f64).ln();
            assert!((dist - want).abs() < 1e-10, "{dist} vs {want}");
            // the trace to the surface, then the crossing, then six for the normal
            let mut t = 0.0;
            let mut trace = 1;
            while t < want {
                let d = 1.5 * (want - t).exp() - 1.5;
                t += (0.3 * d + d * d).clamp(0.05 * MIN_STEP, 0.05);
                trace += 1;
            }
            let crossing = q.samples.get() - trace - 6;
            assert!(crossing <= most, "{crossing} samples for the crossing");
        }
    }
}
