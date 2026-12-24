//! A spatial hash over the tiling: entities bucketed by cell, radius queries
//! answered exactly.
//!
//! The hash stores only occupied cells — no global grid. A query sweeps the
//! occupied buckets whose cell could hold a point within `r` of the query and
//! exact-tests every candidate entity through the store, so correctness never
//! depends on the bounds, only completeness does (and the exactness test in
//! the tests pins that down).
//!
//! The bound is the exact distance from the query to the cell's box, worked out
//! in the query's own chart. Cell indices are only ever subtracted as integers:
//! far from the start they outgrow a float's 53 bits, and a global coordinate
//! would put entities in the wrong place.

use std::collections::HashMap;

use h3_space::frame::Position;
use h3_space::lorentz::to_half;
use h3_space::tiling::{cell_dist, Cell};

use crate::entities::{Entity, Store};

#[derive(Default)]
pub struct SpatialHash {
    buckets: HashMap<Cell, Vec<Entity>>,
    /// The bucket each entity is in, so moving one never searches for it.
    cell_of: HashMap<Entity, Cell>,
}

impl SpatialHash {
    pub fn new() -> SpatialHash {
        SpatialHash::default()
    }

    /// Buckets `e` by the cell that contains `at`. An entity sits in at most one
    /// bucket: inserting it again moves it.
    pub fn insert(&mut self, e: Entity, mut at: Position) {
        at.rechart();
        if self.cell_of.get(&e) == Some(&at.cell) {
            return;
        }
        self.remove(e);
        self.buckets.entry(at.cell).or_default().push(e);
        self.cell_of.insert(e, at.cell);
    }

    /// Unbuckets `e`; a no-op if it is not in the hash.
    pub fn remove(&mut self, e: Entity) {
        let Some(k) = self.cell_of.remove(&e) else {
            return;
        };
        if let Some(v) = self.buckets.get_mut(&k) {
            v.retain(|&x| x != e);
            if v.is_empty() {
                self.buckets.remove(&k);
            }
        }
    }

    /// Relocates `e` to `at`.
    pub fn move_to(&mut self, e: Entity, at: Position) {
        self.insert(e, at);
    }

    /// All alive entities with `store.pos(e).dist(at) <= r`, sorted.
    ///
    /// The bucket sweep may over-collect candidates but never misses one, and
    /// every candidate is exact-tested through the store, so dead entities and
    /// entities out of range never appear.
    pub fn nearby(&self, store: &Store, at: &Position, r: f64) -> Vec<Entity> {
        let ph = to_half(&at.p);
        let mut out = Vec::new();
        for (cell, ents) in &self.buckets {
            // the slack covers rounding at a box's edge
            if cell_dist(ph, at.cell, *cell) > r + 1e-6 {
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

    /// Cell indices past 2^53 (about 37 R below the start) still find neighbours.
    #[test]
    fn nearby_works_where_floats_run_out_of_digits() {
        let mut store = Store::default();
        let mut hash = SpatialHash::default();
        let i = (1i64 << 57) + 3;
        let a = Position::new(Cell::new(i, i, -57), h3_space::lorentz::to_h(0.9, 0.5, 1.5));
        let b = Position::new(
            Cell::new(i + 1, i, -57),
            h3_space::lorentz::to_h(0.1, 0.5, 1.5),
        );
        let (ea, eb) = (store.spawn(0, a), store.spawn(0, b));
        hash.insert(ea, a);
        hash.insert(eb, b);
        assert_eq!(hash.nearby(&store, &a, 0.2), vec![ea, eb]);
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
