//! Interest regions: chunk tickets, one per tiling cell.
//!
//! Whoever streams content holds the cells near every alive entity and loads
//! what enters the union and unloads what leaves it. [`Interest::update`]
//! re-derives that union from the entities' current positions and reports the
//! difference, so the caller never has to diff sets itself.
//!
//! The cell sweep is the same walk the terrain field uses: from the cell
//! containing a point, consider the tiling's neighbours (parent, lateral,
//! children) and keep those whose box can come within the radius. The bounds
//! are conservative supersets, so the result is a superset of the truly
//! near cells and completeness never depends on them.

use std::collections::{HashSet, VecDeque};

use h3_space::frame::Position;
use h3_space::lorentz::to_half;
use h3_space::tiling::{cell_dist, locate, Cell};

use crate::entities::{Entity, Store};

/// The cells currently held, one ticket per tiling cell.
#[derive(Default)]
pub struct Interest {
    held: HashSet<Cell>,
}

impl Interest {
    /// Re-derive from every alive entity: the cells within `radius` of its
    /// position. Returns `(newly loaded, no-longer-needed)`, each sorted by
    /// cell, as `AreaLoaded`/`AreaUnloaded` material. Entities that are not
    /// alive in `store` contribute nothing, so killing one releases its cells.
    pub fn update(
        &mut self,
        store: &Store,
        at: &[(Entity, Position)],
        radius: f64,
    ) -> (Vec<Cell>, Vec<Cell>) {
        let mut want: HashSet<Cell> = HashSet::new();
        for &(e, pos) in at {
            if store.alive(e) {
                want.extend(cells_within(&pos, radius));
            }
        }
        let mut loaded: Vec<Cell> = want.difference(&self.held).copied().collect();
        let mut unloaded: Vec<Cell> = self.held.difference(&want).copied().collect();
        loaded.sort();
        unloaded.sort();
        self.held = want;
        (loaded, unloaded)
    }

    /// The held cells, sorted (for tests and debug views).
    pub fn held(&self) -> Vec<Cell> {
        let mut v: Vec<Cell> = self.held.iter().copied().collect();
        v.sort();
        v
    }

    /// Whether `cell` is currently held. The world's activation check reads
    /// this: an active entity holds its own cell, so the cell stays loaded
    /// while the entity stays active — that self-hold is the hysteresis.
    pub fn contains(&self, cell: Cell) -> bool {
        self.held.contains(&cell)
    }
}

/// The cells whose boxes come within `radius` of `at`, in a BFS down the
/// tiling from the cell containing `at`. A cell is only visited if its box
/// can be within `radius`, so the walk stops where the ball ends.
fn cells_within(at: &Position, radius: f64) -> Vec<Cell> {
    let (start, m) = locate(at.cell, &at.p);
    let q = m.apply(&at.p);
    let ph = to_half(&q);
    let mut seen: HashSet<Cell> = HashSet::new();
    let mut out = vec![];
    let mut queue = VecDeque::new();
    seen.insert(start);
    queue.push_back(start);
    while let Some(c) = queue.pop_front() {
        out.push(c);
        let mut nb: Vec<Cell> = vec![c.parent()];
        for a in -1..=1 {
            for b in -1..=1 {
                if a != 0 || b != 0 {
                    nb.push(c.offset(a, b));
                }
            }
        }
        for a in 0..2 {
            for b in 0..2 {
                nb.push(Cell::new(2 * c.i + a, 2 * c.j + b, c.k - 1));
            }
        }
        for n in nb {
            if seen.insert(n) && cell_dist(ph, start, n) < radius {
                queue.push_back(n);
            }
        }
        if out.len() > 4000 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use h3_space::lorentz::to_h;

    /// The centre of the cell `(i, j, k)`, in its own chart.
    fn at(i: i64, j: i64, k: i64) -> Position {
        Position::new(Cell::new(i, j, k), to_h(0.5, 0.5, 1.5))
    }

    #[test]
    fn first_update_loads_everything_and_the_second_changes_nothing() {
        let mut store = Store::default();
        let mut interest = Interest::default();
        let a = store.spawn(0, at(0, 0, 0));
        let (loaded, unloaded) = interest.update(&store, &[(a, at(0, 0, 0))], 0.3);
        assert!(unloaded.is_empty());
        assert!(loaded.contains(&Cell::new(0, 0, 0)), "own cell missing");
        // stable order: sorted by cell
        let mut sorted = loaded.clone();
        sorted.sort();
        assert_eq!(loaded, sorted);
        let (l2, u2) = interest.update(&store, &[(a, at(0, 0, 0))], 0.3);
        assert!(l2.is_empty() && u2.is_empty(), "second update churned");
    }

    #[test]
    fn crossing_a_cell_boundary_swaps_exactly_that_ticket() {
        let mut store = Store::default();
        let mut interest = Interest::default();
        let a = store.spawn(0, at(0, 0, 0));
        // A tight radius holds exactly the containing cell, so the swap is
        // one ticket out and one in.
        interest.update(&store, &[(a, at(0, 0, 0))], 0.01);
        assert_eq!(interest.held(), vec![Cell::new(0, 0, 0)]);
        let (loaded, unloaded) = interest.update(&store, &[(a, at(1, 0, 0))], 0.01);
        assert_eq!(unloaded, vec![Cell::new(0, 0, 0)]);
        assert_eq!(loaded, vec![Cell::new(1, 0, 0)]);
        assert_eq!(interest.held(), vec![Cell::new(1, 0, 0)]);
    }

    #[test]
    fn several_entities_share_the_union_and_killing_releases_cells() {
        let mut store = Store::default();
        let mut interest = Interest::default();
        let a = store.spawn(0, at(0, 0, 0));
        let b = store.spawn(0, at(1, 0, 0));
        let (loaded, unloaded) =
            interest.update(&store, &[(a, at(0, 0, 0)), (b, at(1, 0, 0))], 0.01);
        assert!(unloaded.is_empty());
        assert_eq!(loaded, vec![Cell::new(0, 0, 0), Cell::new(1, 0, 0)]);
        // b dies: its cell goes, a's stays.
        store.despawn(b);
        let (loaded, unloaded) =
            interest.update(&store, &[(a, at(0, 0, 0)), (b, at(1, 0, 0))], 0.01);
        assert!(loaded.is_empty());
        assert_eq!(unloaded, vec![Cell::new(1, 0, 0)]);
        // a follows: everything empties.
        let (loaded, unloaded) = interest.update(&store, &[(a, at(4, 4, 4))], 0.01);
        assert_eq!(unloaded, vec![Cell::new(0, 0, 0)]);
        assert_eq!(loaded, vec![Cell::new(4, 4, 4)]);
    }
}
