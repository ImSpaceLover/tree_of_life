//! Meshes that wait for the graphics card, which takes a few in each frame.
//!
//! The nearest to where you are now go first. How near they were when they were made says
//! little: at speed, what was near then is behind you, and what was far is all around.

use crate::frame::Position;
use crate::lorentz::hdist;
use crate::mesh::MeshData;
use crate::stream::{MeshKind, Order};
use crate::tiling::Cell;
use h3_space::cull::Ball;

/// You move this far (R) before everything is put in order again.
const AGAIN: f64 = 0.01;

/// One mesh that waits.
pub struct Upload {
    pub id: u64,
    pub kind: MeshKind,
    pub data: MeshData,
    /// Its cell, if it goes by its distance.
    cell: Option<Cell>,
    /// Smallest first.
    rank: f64,
}

#[derive(Default)]
pub struct Uploads {
    /// Last first, so `next` pops.
    waiting: Vec<Upload>,
    /// Where you were when they were put in order.
    from: Option<Position>,
    dirty: bool,
}

impl Upload {
    fn look(&mut self, at: &Position) {
        let Some(cell) = self.cell else { return };
        let here = at.in_chart(cell);
        let off = |b: &Ball| hdist(&here, &b.center) - b.radius();
        // all that has you inside is as near as can be
        let near = self
            .data
            .parts
            .iter()
            .map(off)
            .fold(f64::INFINITY, f64::min);
        self.rank = near.max(0.0);
    }
}

impl Uploads {
    pub fn add(&mut self, id: u64, kind: MeshKind, mut data: MeshData, order: Order) {
        if data.parts.is_empty() {
            data.parts = Ball::around(&data.pos).into_iter().collect();
        }
        let (cell, rank) = match order {
            Order::Now(rank) => (None, rank as f64),
            Order::Near(cell) => (Some(cell), f64::INFINITY),
        };
        self.waiting.push(Upload {
            id,
            kind,
            data,
            cell,
            rank,
        });
        self.dirty = true;
    }

    /// Nobody wants it any more. False if it isn't here.
    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.waiting.len();
        self.waiting.retain(|u| u.id != id);
        self.waiting.len() < before
    }

    /// You are at `at` now: from here on the nearest to there come first, and the oldest of
    /// equals. (The chunks of an edit all matter the same, and those of the next one must
    /// not hold up what the screen waits for.)
    pub fn sort(&mut self, at: &Position) {
        let moved = self.from.is_none_or(|f| f.dist(at) > AGAIN);
        if !(moved || self.dirty) || self.waiting.is_empty() {
            return;
        }
        (self.from, self.dirty) = (Some(*at), false);
        for u in &mut self.waiting {
            if moved || u.rank.is_infinite() {
                u.look(at);
            }
        }
        self.waiting
            .sort_by(|a, b| b.rank.total_cmp(&a.rank).then(b.id.cmp(&a.id)));
    }

    /// The next one to go.
    pub fn next_one(&mut self) -> Option<Upload> {
        self.waiting.pop()
    }

    pub fn len(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lorentz::{exp_map, to_h, V4};

    /// A speck at a place in the middle cell's chart.
    fn speck(p: &V4) -> MeshData {
        let mut m = MeshData::default();
        m.pos.push(p.map(|x| x as f32));
        m
    }

    /// Meshes are made while you fly past them. What is near you now goes first, not what
    /// was near you when it was made; and what was dug before everything.
    #[test]
    fn the_nearest_now_go_first() {
        let cell = Cell::default();
        let from = to_h(0.5, 0.5, 1.4);
        let way = [0.0, 1.0, 0.0, 0.0];
        let way = crate::lorentz::snorm(&crate::lorentz::tangent_at(&from, &way));
        let at = |d: f64| exp_map(&from, &way, d);
        let mut u = Uploads::default();
        for (id, d) in [0.0, 0.1, 0.2, 0.3].into_iter().enumerate() {
            u.add(id as u64, MeshKind::Tube, speck(&at(d)), Order::Near(cell));
        }
        u.sort(&Position::new(cell, from));
        assert_eq!(u.next_one().unwrap().id, 0);
        u.add(9, MeshKind::Voxel, speck(&from), Order::Now(-1.0));
        u.add(8, MeshKind::Voxel, speck(&from), Order::Now(-1.0));
        assert!(u.remove(2) && !u.remove(2));
        // by now you are at the last one
        u.sort(&Position::new(cell, at(0.3)));
        let order: Vec<u64> = std::iter::from_fn(|| u.next_one().map(|u| u.id)).collect();
        assert_eq!(order, [8, 9, 3, 1]);
        assert!(u.is_empty());
    }
}
