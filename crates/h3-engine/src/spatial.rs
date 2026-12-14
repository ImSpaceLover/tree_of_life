//! A spatial hash over the tiling: entities bucketed by cell, radius queries
//! answered exactly.
//!
//! The hash stores only occupied cells — no global grid. A query sweeps the
//! occupied buckets whose cell could hold a point within `r` of the query and
//! exact-tests every candidate entity through the store, so correctness never
//! depends on the bounds, only completeness does (and the exactness test in
//! the tests pins that down).
//!
//! The bounds: in the upper half-space, `cosh d = 1 + |p−q|² / (2·z_p·z_q)`,
//! so the ball of hyperbolic radius `r` around `q` is exactly the Euclidean
//! ball centred `(q.x, q.y, q.z·cosh r)` with radius `q.z·sinh r`. Hence a
//! point within `r` of `q` has global `z ∈ [q.z·e^(−r), q.z·e^(r)]` and lies
//! over the disc `|xy − q.xy| ≤ q.z·sinh r`; a cell can contain such a point
//! only if its box meets both.

use std::collections::HashMap;

use h3_space::frame::Position;
use h3_space::lorentz::to_half;
use h3_space::tiling::{pow2, Cell};

use crate::entities::{Entity, Store};

#[derive(Default)]
pub struct SpatialHash {
    buckets: HashMap<Cell, Vec<Entity>>,
}

impl SpatialHash {
    pub fn new() -> SpatialHash {
        SpatialHash::default()
    }

    /// Buckets `e` at `at.cell`. The caller owns the invariant that an entity
    /// sits in at most one bucket: use [`move_to`] to relocate, not a second
    /// [`insert`].
    pub fn insert(&mut self, e: Entity, at: Position) {
        self.buckets.entry(at.cell).or_default().push(e);
    }

    /// Unbuckets `e`; a no-op if it is not in the hash.
    pub fn remove(&mut self, e: Entity) {
        let key = self
            .buckets
            .iter()
            .find(|(_, v)| v.contains(&e))
            .map(|(k, _)| *k);
        if let Some(k) = key {
            if let Some(v) = self.buckets.get_mut(&k) {
                if let Some(i) = v.iter().position(|&x| x == e) {
                    v.swap_remove(i);
                }
            }
            if self.buckets.get(&k).is_some_and(Vec::is_empty) {
                self.buckets.remove(&k);
            }
        }
    }

    /// Relocates `e` to `at`, rebucketing by `at.cell`.
    pub fn move_to(&mut self, e: Entity, at: Position) {
        self.remove(e);
        self.insert(e, at);
    }

    /// All alive entities with `store.pos(e).dist(at) <= r`, sorted.
    ///
    /// The bucket sweep may over-collect candidates but never misses one:
    /// the bounds are conservative supersets of the ball, and every candidate
    /// is exact-tested through the store, so dead entities and entities out
    /// of range never appear.
    pub fn nearby(&self, store: &Store, at: &Position, r: f64) -> Vec<Entity> {
        let q = global_half(at);
        let z_lo = q[2] * (-r).exp();
        let z_hi = q[2] * r.exp();
        let rad = q[2] * r.sinh();
        let (x0, x1) = (q[0] - rad, q[0] + rad);
        let (y0, y1) = (q[1] - rad, q[1] + rad);
        let mut out = Vec::new();
        for (cell, ents) in &self.buckets {
            // Radial: the cell's z band [2^k, 2^(k+1)) must meet [z_lo, z_hi].
            let s = pow2(cell.k);
            if s > z_hi || 2.0 * s < z_lo {
                continue;
            }
            // Horizontal: the cell's xy box must meet the ball's footprint.
            let cx0 = cell.i as f64 * s;
            let cx1 = (cell.i as f64 + 1.0) * s;
            let cy0 = cell.j as f64 * s;
            let cy1 = (cell.j as f64 + 1.0) * s;
            if cx1 < x0 || cx0 > x1 || cy1 < y0 || cy0 > y1 {
                continue;
            }
            for &e in ents {
                if store.pos(e).is_some_and(|p| p.dist(at) <= r) {
                    out.push(e);
                }
            }
        }
        out.sort();
        out
    }
}

/// A position in global half-space coordinates (`x = (u + i)·2^k` and so on).
/// Positions are stored as cell + chart, never globally; the radius bounds
/// need one common frame, and this is the chart→global map.
fn global_half(at: &Position) -> [f64; 3] {
    let [u, v, w] = to_half(&at.p);
    let s = pow2(at.cell.k);
    [
        (u + at.cell.i as f64) * s,
        (v + at.cell.j as f64) * s,
        w * s,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use h3_space::lorentz::to_h;
    use h3_space::rng::Rng;
    use h3_space::tiling::Cell;
    use std::collections::HashMap;

    /// A random point in a cell at level `k ∈ 0..6` near the origin.
    fn random_point(rng: &mut Rng) -> Position {
        let k = (rng.next() * 7.0) as i64;
        let i = (rng.next() * 16.0) as i64 - 8;
        let j = (rng.next() * 16.0) as i64 - 8;
        let u = rng.next();
        let v = rng.next();
        let w = 1.0 + rng.next();
        Position::new(Cell::new(i, j, k), to_h(u, v, w))
    }

    fn census(h: &SpatialHash) -> HashMap<Entity, usize> {
        let mut m = HashMap::new();
        for v in h.buckets.values() {
            for &e in v {
                *m.entry(e).or_insert(0) += 1;
            }
        }
        m
    }

    #[test]
    fn nearby_matches_brute_force() {
        let mut store = Store::default();
        let mut hash = SpatialHash::default();
        let mut rng = Rng::new(777);
        let mut ents = vec![];
        for _ in 0..300 {
            let at = random_point(&mut rng);
            let e = store.spawn(0, at);
            hash.insert(e, at);
            ents.push(e);
        }
        // Kill a few, so stale handles in the hash must not come back.
        for _ in 0..20 {
            let e = ents[(rng.next() * ents.len() as f64) as usize];
            store.despawn(e);
        }
        for _ in 0..60 {
            let at = loop {
                let e = ents[(rng.next() * ents.len() as f64) as usize];
                if let Some(p) = store.pos(e) {
                    break p;
                }
            };
            let r = [0.5, 5.0, 50.0][(rng.next() * 3.0) as usize];
            let mut want = vec![];
            store.each(&mut |e| {
                if store.pos(e).is_some_and(|p| p.dist(&at) <= r) {
                    want.push(e);
                }
            });
            want.sort();
            let got = hash.nearby(&store, &at, r);
            assert_eq!(got, want, "nearby mismatch at r = {r}");
        }
    }

    #[test]
    fn churn_keeps_every_alive_entity_in_exactly_one_bucket() {
        let mut store = Store::default();
        let mut hash = SpatialHash::default();
        let mut rng = Rng::new(4242);
        let mut alive: Vec<Entity> = vec![];
        for _ in 0..3000 {
            let roll = rng.next();
            if roll < 0.4 || alive.is_empty() {
                let at = random_point(&mut rng);
                let e = store.spawn(0, at);
                hash.insert(e, at);
                alive.push(e);
            } else if roll < 0.8 {
                let i = (rng.next() * alive.len() as f64) as usize;
                let e = alive[i];
                let at = random_point(&mut rng);
                store.set_pos(e, at);
                hash.move_to(e, at);
            } else {
                let i = (rng.next() * alive.len() as f64) as usize;
                let e = alive[i];
                store.despawn(e);
                hash.remove(e);
                alive.swap_remove(i);
            }
            let m = census(&hash);
            assert_eq!(m.len(), alive.len(), "census size at churn step");
            for &e in &alive {
                assert_eq!(m.get(&e), Some(&1), "entity not in exactly one bucket");
            }
        }
    }

    #[test]
    fn remove_drops_the_empty_bucket() {
        let mut hash = SpatialHash::default();
        let e = Entity::new(0, 1);
        let at = random_point(&mut Rng::new(9));
        hash.insert(e, at);
        assert_eq!(hash.buckets.len(), 1);
        hash.remove(e);
        assert_eq!(hash.buckets.len(), 0);
        hash.remove(e); // no-op, no panic
        assert_eq!(hash.buckets.len(), 0);
    }
}
