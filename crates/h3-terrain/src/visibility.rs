//! Which solids can reach the view: a best-first search over slots ordered by exact
//! distance, so any cap only ever drops the farthest slots, and every child layer
//! in range is visited.

use crate::lorentz::*;
use crate::params::*;
use crate::tiling::*;
use crate::tree::{seed_of, Lattice, OLD};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};

#[derive(Clone, Copy, Debug)]
pub struct SlotCand {
    pub slot: Cell,
    /// Distance from the viewer to the solid's root (or to the slot, if unknown).
    pub d: f64,
    /// Which slots it is one of: this says how far from its root it reaches.
    pub lattice: &'static Lattice,
}

struct Item(f64, Cell);
impl PartialEq for Item {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0
    }
}
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.partial_cmp(&self.0).unwrap_or(Ordering::Equal) // min-heap
    }
}

/// Slots whose solid's root lies within `lim` of the viewer at chart point `p` of
/// `cell`, sorted by that distance.
pub fn rooted_within(params: &WorldParams, cell: Cell, p: &V4, lim: f64) -> Vec<SlotCand> {
    coming_within(params, cell, p, |_| lim)
}

/// The same, where how far a root may be depends on how far its tree reaches.
///
/// Roots lie in a small box of their slot (`Lattice::roots`), so per layer of slots
/// the ones in question form a disc, and only those are asked for their root.
pub fn coming_within(
    params: &WorldParams,
    cell: Cell,
    p: &V4,
    lim: impl Fn(&Lattice) -> f64,
) -> Vec<SlotCand> {
    let mut out = vec![];
    for lattice in Lattice::of(params) {
        discs(params, lattice, cell, p, lim(lattice), &mut out);
    }
    out.sort_by(|a, b| a.d.total_cmp(&b.d));
    out
}

fn discs(
    params: &WorldParams,
    lattice: &'static Lattice,
    cell: Cell,
    p: &V4,
    lim: f64,
    out: &mut Vec<SlotCand>,
) {
    let [x, y, z] = to_half(p);
    let ([lo, hi], [low, high]) = lattice.roots;
    let cosh = lim.cosh();
    // layers whose boxes reach between the lowest and the highest point in range
    let first = ((z * (-lim).exp() / high).log2().floor()) as i64 + cell.k;
    let last = ((z * lim.exp() / low).log2().ceil()) as i64 + cell.k;
    for k in (first..=last).filter(|k| lattice.on_layer(*k)) {
        let sig = pow2(k - cell.k);
        // cosh d = 1 + (h² + (z − w)²) / (2 z w): the widest reach h over the box's w
        let w = (z * cosh).clamp(low * sig, high * sig);
        let h2 = 2.0 * z * w * (cosh - 1.0) - (z - w) * (z - w);
        if h2 < 0.0 {
            continue;
        }
        let h = h2.sqrt() / sig;
        // the viewer in units of slots, from the slot over the cell's corner; whole
        // numbers and fractions apart, so nothing is lost far from the origin
        let split = |i: i64, x: f64| {
            let n = k - cell.k;
            if n >= 0 {
                let base = i >> n;
                (base, (i - (base << n)) as f64 / sig + x / sig)
            } else {
                (i << -n, x / sig)
            }
        };
        let ((i, u), (j, v)) = (split(cell.i, x), split(cell.j, y));
        for a in (u - h - hi).ceil() as i64..=(u + h - lo).floor() as i64 {
            let da = (a as f64 + lo - u).max(u - a as f64 - hi).max(0.0);
            let hb = (h * h - da * da).max(0.0).sqrt();
            for b in (v - hb - hi).ceil() as i64..=(v + hb - lo).floor() as i64 {
                let slot = Cell::new(i + a, j + b, k);
                if !lattice.may_grow(params, slot) {
                    continue;
                }
                let root = lattice.root(params, slot);
                let r = to_half(&root);
                let at = [r[0] + a as f64, r[1] + b as f64, r[2]];
                let d = half_dist([u, v, z / sig], at);
                if d < lim && lattice.grows(params, slot, &root) {
                    out.push(SlotCand { slot, d, lattice });
                }
            }
        }
    }
}

/// Slots of a test world whose boxes (or, where a shape doesn't fill its slot, roots) lie
/// within `root_lim` of the viewer at chart point `p` of `cell`, nearest first: a search
/// from slot to slot. It is for worlds of one whole shape; trees have [`rooted_within`].
pub fn candidate_slots(
    params: &WorldParams,
    cell: Cell,
    p: &V4,
    root_lim: f64,
    max_visits: usize,
) -> Vec<SlotCand> {
    let ph = to_half(p);
    // a slot's box contains its root, so the box is at least as close
    let dlim = root_lim;
    let cosh_d = dlim.cosh();
    let sb = slot_bottom();
    let slot_d = |s: Cell| block_dist(ph, cell, s, sb, 2.0);
    let start = block_of(cell, SLOT);
    let mut seen: HashSet<Cell> = HashSet::new();
    let mut heap = BinaryHeap::new();
    seen.insert(start);
    heap.push(Item(slot_d(start), start));
    let mut out = vec![];
    let mut visits = 0;
    while let Some(Item(d, s)) = heap.pop() {
        visits += 1;
        if visits > max_visits {
            break;
        }
        let (root, exists) = seed_of(params, s);
        if exists {
            let dr = if params.test.is_whole() {
                // it fills its box, wherever the root is
                d
            } else {
                hdist(p, &chart_map(s, cell).apply(&root))
            };
            if dr < root_lim {
                out.push(SlotCand {
                    slot: s,
                    d: dr,
                    lattice: &OLD,
                });
            }
        }
        let mut visit = |c: Cell, heap: &mut BinaryHeap<Item>| {
            if seen.insert(c) {
                let d = slot_d(c);
                if d < dlim {
                    heap.push(Item(d, c));
                }
            }
        };
        for a in -1..=1 {
            for b in -1..=1 {
                if a != 0 || b != 0 {
                    visit(s.offset(a, b), &mut heap);
                }
            }
        }
        visit(Cell::new(s.i >> SLOT, s.j >> SLOT, s.k + SLOT), &mut heap);
        // Children: only those whose horizontal extent can come within dlim.
        // Lower bound of the distance to a child box at horizontal offset h:
        // cosh d ≥ 1 + (h² + (pz − z1)²₊) / (2 pz z1) with z1 the children's top.
        let sig_c = pow2(s.k - SLOT - cell.k);
        let z1 = 2.0 * sig_c;
        let gap = (ph[2] - z1).max(0.0);
        let h2 = 2.0 * ph[2] * z1 * (cosh_d - 1.0) - gap * gap;
        if h2 <= 0.0 {
            continue;
        }
        let h = h2.sqrt();
        let idx = |x: f64, base: i64, ci: i64| -> i64 {
            // child index along one axis for chart coordinate x
            let g = ((x + ci as f64) / sig_c).floor() as i64;
            (g - SLOT_N * base).clamp(0, SLOT_N - 1)
        };
        let a0 = idx(ph[0] - h, s.i, cell.i);
        let a1 = idx(ph[0] + h, s.i, cell.i);
        let b0 = idx(ph[1] - h, s.j, cell.j);
        let b1 = idx(ph[1] + h, s.j, cell.j);
        for a in a0..=a1 {
            for b in b0..=b1 {
                visit(
                    Cell::new(SLOT_N * s.i + a, SLOT_N * s.j + b, s.k - SLOT),
                    &mut heap,
                );
            }
        }
    }
    out.sort_by(|a, b| a.d.partial_cmp(&b.d).unwrap());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::spawn_slot;
    use crate::tree::NEW;

    /// Counting discs layer by layer finds what the search from slot to slot finds, near
    /// the origin and at the world's edge.
    #[test]
    fn both_searches_agree() {
        let params = WorldParams {
            test: crate::testworld::TestWorld::Cylinder,
            ..WorldParams::default()
        };
        for (cell, p) in [
            (Cell::new(55, 58, 0), to_h(0.6, 0.45, 1.03)),
            (Cell::new(-3, 7, 4), to_h(0.01, 0.99, 1.99)),
            (Cell::new(0, 0, -9), to_h(0.5, 0.5, 1.5)),
            (
                Cell::new(1 << 44, -(1 << 43) + 12345, -44),
                to_h(0.3, 0.2, 1.2),
            ),
            (Cell::new(0, -1, 40), to_h(0.3, 0.2, 1.7)),
        ] {
            for lim in [0.5, 3.0, 5.0] {
                let set = |v: Vec<SlotCand>| {
                    let mut v: Vec<_> = v
                        .iter()
                        .map(|c| (c.slot.k, c.slot.i, c.slot.j, (c.d * 1e6).round() as i64))
                        .collect();
                    v.sort();
                    v
                };
                let search = set(candidate_slots(&params, cell, &p, lim, 2_000_000));
                let discs = set(rooted_within(&params, cell, &p, lim));
                assert_eq!(search, discs, "{cell:?} within {lim}");
            }
        }
    }

    #[test]
    fn larger_range_never_loses_solids() {
        let params = WorldParams::default();
        let cell = Cell::new(55, 58, 0);
        let p = to_h(0.6, 0.45, 1.03);
        let _ = spawn_slot();
        let mut prev: Vec<Cell> = vec![];
        for range in [2.9, 3.5, 4.2, 5.0, 5.5] {
            let c = rooted_within(&params, cell, &p, range + NEW.visible);
            let set: HashSet<Cell> = c.iter().map(|x| x.slot).collect();
            for s in &prev {
                assert!(set.contains(s), "range {range} lost slot {s:?}");
            }
            prev = c.iter().map(|x| x.slot).collect();
        }
        assert!(!prev.is_empty());
    }
}
/// Headless probe: candidate slot counts for two view ranges, and how long the
/// gather takes.
pub mod probes {
    use super::*;
    use crate::tree::NEW;

    pub fn counts() -> Vec<(String, f64)> {
        let params = WorldParams::default();
        let cell = Cell::new(55, 58, 0);
        let p = to_h(0.6, 0.45, 1.03);
        let mut out = vec![];
        for range in [2.9, 4.0, 5.5] {
            let t = std::time::Instant::now();
            let c = rooted_within(&params, cell, &p, range + NEW.visible);
            let us = t.elapsed().as_secs_f64() * 1e6;
            eprintln!("range {range}: {} cands in {:?}", c.len(), t.elapsed());
            out.push((format!("cands_{range}"), c.len() as f64));
            out.push((format!("us_{range}"), us));
        }
        out
    }
}

#[cfg(test)]
mod ignored_probes {
    #[test]
    #[ignore]
    fn probe_counts() {
        super::probes::counts();
    }
}
