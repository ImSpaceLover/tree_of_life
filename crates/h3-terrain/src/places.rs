//! Where you have been, and by which rules the trees grew there.
//!
//! New generator versions must not change ground you know. So a world remembers
//! [`Place`]s, one for each R you go, and a slot whose tree is rooted within [`KEEP`] of
//! one keeps the oldest version that was seen there. Everywhere else the newest rules
//! hold. A place of the newest version changes nothing, so walking about never does.
//!
//! [`Places`] is the list a save keeps. [`Older`] is what the generator asks: only the
//! places of older versions, in an order that finds the near ones fast. It never changes
//! while you play.

use crate::frame::{Position, EDGE};
use crate::lorentz::{to_half, valid_point};
use crate::params::SOLID_REACH;
use crate::tiling::{half_in, Cell};
use std::sync::Arc;

/// Trees rooted this close (R) to a place stay as they were. You can be [`APART`] from the
/// place that stands for you, and trees reach `SOLID_REACH` toward it, so everything
/// within `KEEP - APART - SOLID_REACH` of where you have been is kept, whole.
pub const KEEP: f64 = 8.0;
const _: () = assert!(KEEP - APART - SOLID_REACH >= 2.0);
/// Places are at least this far (R) apart.
pub const APART: f64 = 1.0;

/// Somewhere you have been, and the newest generator version of that time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub at: Position,
    pub version: i64,
}

impl Place {
    /// Whether it can be in a world. Creatures walk a little past the edge.
    pub fn is_valid(&self) -> bool {
        valid_point(&self.at.p) && self.at.from_start() <= EDGE + 5.0
    }
}

/// All the places of a world, in the order you came to them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    all: Vec<Place>,
    /// The one you were near last.
    here: usize,
    /// Whether they come from a save that didn't have the list: then some may be missing.
    pub guessed: bool,
}

impl Places {
    pub fn new(all: Vec<Place>) -> Places {
        Places {
            all,
            ..Default::default()
        }
    }
    pub fn all(&self) -> &[Place] {
        &self.all
    }
    /// You are at `at`: a new place, unless there is one near.
    pub fn visit(&mut self, at: Position, version: i64) {
        let near = |p: &Place| p.at.dist(&at) <= APART;
        if self.all.get(self.here).is_some_and(near) {
            return;
        }
        let new = Place { at, version };
        if let Some(i) = self.all.iter().position(near) {
            self.here = i;
        } else if new.is_valid() {
            self.here = self.all.len();
            self.all.push(new);
        }
    }
    /// Those the generator has to respect.
    pub fn older(&self, newest: i64) -> Older {
        Older::of(self.all.iter().filter(|p| p.version < newest))
    }
}

/// The places of older generator versions, as balls within balls.
#[derive(Clone, Debug, Default)]
pub struct Older(Arc<Vec<Ball>>);

/// A ball around places. The balls inside it follow it in the list.
///
/// A look at the trees around you asks for tens of thousands of slots, so there are no
/// logarithms and no matrices in here: distances are compared by `sinh² (d / 2)`, which in
/// half-space is a square over two heights.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ball {
    cell: Cell,
    /// Its middle in half-space coordinates of `cell`.
    at: [f64; 3],
    /// Closer than this (as `sinh²`), all its places are within [`KEEP`]...
    all_within: f64,
    /// ...and farther than this, none is.
    none_beyond: f64,
    /// The oldest version among them.
    oldest: i64,
    /// Where the list goes on after the balls inside this one.
    next: usize,
}

impl PartialEq for Older {
    fn eq(&self, o: &Older) -> bool {
        Arc::ptr_eq(&self.0, &o.0) || self.0 == o.0
    }
}

impl Older {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn of<'a>(places: impl Iterator<Item = &'a Place>) -> Older {
        enum Step {
            Open(Vec<Place>),
            Close(usize),
        }
        let mut balls: Vec<Ball> = vec![];
        // a list of steps and no recursion: a damaged save must not overflow the stack
        let mut steps = vec![Step::Open(places.copied().collect())];
        while let Some(step) = steps.pop() {
            let mut some = match step {
                Step::Close(i) => {
                    balls[i].next = balls.len();
                    continue;
                }
                Step::Open(some) => some,
            };
            let Some(first) = some.first().map(|p| p.at) else {
                continue;
            };
            // two places far apart, and the one nearest to the middle between them
            let far = |from: Position| {
                let d = |p: &&Place| p.at.dist(&from);
                let p = some.iter().max_by(|a, b| d(a).total_cmp(&d(b)));
                p.map_or(from, |p| p.at)
            };
            let a = far(first);
            let b = far(a);
            let worse = |p: &Place| p.at.dist(&a).max(p.at.dist(&b));
            let mid = some
                .iter()
                .min_by(|p, q| worse(p).total_cmp(&worse(q)))
                .map_or(first, |p| p.at);
            let reach = some.iter().map(|p| p.at.dist(&mid)).fold(0.0, f64::max);
            let i = balls.len();
            let sinh2 = |d: f64| (0.5 * d).sinh().powi(2);
            balls.push(Ball {
                cell: mid.cell,
                at: to_half(&mid.p),
                // nowhere, if the ball is too wide for that
                all_within: if reach > KEEP {
                    -1.0
                } else {
                    sinh2(KEEP - reach)
                },
                none_beyond: sinh2(KEEP + reach),
                oldest: some.iter().map(|p| p.version).min().unwrap_or_default(),
                next: i + 1,
            });
            // places at one point are one place, of the oldest version
            if reach > 0.0 {
                let split = |p: &Place| p.at.dist(&a) < p.at.dist(&b);
                let near_a: Vec<Place> = some.iter().copied().filter(split).collect();
                some.retain(|p| !split(p));
                if !near_a.is_empty() && !some.is_empty() {
                    steps.push(Step::Close(i));
                    steps.push(Step::Open(some));
                    steps.push(Step::Open(near_a));
                }
            }
        }
        Older(Arc::new(balls))
    }

    /// The oldest version of the places within [`KEEP`] of `at`.
    pub fn at(&self, at: &Position) -> Option<i64> {
        let to = to_half(&at.p);
        let mut best: Option<i64> = None;
        let mut i = 0;
        while let Some(b) = self.0.get(i) {
            i += 1;
            if best.is_some_and(|v| v <= b.oldest) {
                i = b.next;
                continue;
            }
            let from = half_in(b.at, b.cell, at.cell);
            let square: f64 = (0..3).map(|i| (from[i] - to[i]) * (from[i] - to[i])).sum();
            let heights = 4.0 * from[2] * to[2];
            if square <= b.all_within * heights {
                best = Some(b.oldest);
                i = b.next;
            } else if square > b.none_beyond * heights {
                i = b.next;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lorentz::*;
    use crate::rng::Rng;

    /// A walk that turns now and then, `n` steps of 0.3 R.
    fn walk(r: &mut Rng, n: usize) -> Vec<Position> {
        let mut at = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.4));
        let mut out = vec![at];
        let mut way = [0.0; 3];
        for i in 0..n {
            if i % 7 == 0 {
                way = [r.next() - 0.5, r.next() - 0.5, r.next() - 0.5];
            }
            let to = |v: [f64; 3]| {
                let d = snorm(&tangent_at(&at.p, &[v[0], v[1], v[2], 0.0]));
                // straight steps in a row add up their rounding errors
                let q = exp_map(&at.p, &d, 0.3);
                let mut p = Position::new(at.cell, hnorm(&q));
                p.rechart();
                p
            };
            let next = to(way);
            // back when it gets far
            at = if next.from_start() < 20.0 {
                next
            } else {
                out[out.len() / 2]
            };
            out.push(at);
        }
        out
    }

    #[test]
    fn a_new_place_for_each_r_you_go() {
        let mut r = Rng::new(5);
        let way = walk(&mut r, 600);
        let mut been = Places::default();
        for at in &way {
            been.visit(*at, 1);
            // wherever you are, one is near
            assert!(been.all().iter().any(|p| p.at.dist(at) <= APART));
        }
        let all = been.all();
        assert!(all.len() > 20 && all.len() < 200, "{}", all.len());
        for (i, p) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|q| p.at.dist(&q.at) > APART));
        }
        // the same way again adds nothing, whatever the version
        let n = all.len();
        way.iter().for_each(|at| been.visit(*at, 2));
        assert_eq!(been.all().len(), n);
        // nor does a point that is nowhere
        let nowhere = Position::new(Cell::new(1 << 60, 3, -40), to_h(0.5, 0.5, 1.0));
        been.visit(nowhere, 1);
        // or one that isn't on the hyperboloid: a save with it could not be read
        been.visit(Position::new(way[0].cell, [40.0, 0.0, 0.0, 9.0]), 1);
        assert_eq!(been.all().len(), n);
    }

    /// The balls answer what asking every place would.
    #[test]
    fn the_oldest_place_near_decides() {
        let mut r = Rng::new(9);
        let mut been = Places::default();
        for (i, at) in walk(&mut r, 3000).into_iter().enumerate() {
            been.visit(at, 1 + (i / 500) as i64);
        }
        let newest = 5;
        let older = been.older(newest);
        let slow = |at: &Position| {
            let near = been.all().iter().filter(|p| p.at.dist(at) <= KEEP);
            near.map(|p| p.version).filter(|v| *v < newest).min()
        };
        let mut seen = std::collections::HashSet::new();
        for p in been.all().iter().map(|p| p.at).cycle().take(700) {
            let d = snorm(&tangent_at(
                &p.p,
                &[r.next() - 0.5, r.next() - 0.5, 0.1, 0.0],
            ));
            let mut at = Position::new(p.cell, exp_map(&p.p, &d, r.range(0.0, 11.0)));
            at.rechart();
            assert_eq!(older.at(&at), slow(&at), "at {at:?}");
            seen.insert(older.at(&at));
        }
        assert!(seen.len() >= 3, "{seen:?}");
        assert!(been.older(1).is_empty() && !older.is_empty());
        assert_eq!(been.older(1).at(&been.all()[0].at), None);
    }

    /// Places of the newest version change nothing, so the trees around you don't
    /// depend on how you walked.
    #[test]
    fn going_somewhere_changes_no_tree() {
        let mut been = Places::default();
        let way = walk(&mut Rng::new(2), 900);
        way[..300].iter().for_each(|at| been.visit(*at, 1));
        let before = been.older(2);
        way[300..].iter().for_each(|at| been.visit(*at, 2));
        assert!(been.all().iter().any(|p| p.version == 2));
        assert_eq!(been.older(2), before);
        // and the version after that finds them as they were
        let later = been.older(3);
        for at in way.iter().step_by(11) {
            assert_eq!(later.at(at), Some(before.at(at).unwrap_or(2)));
        }
    }

    #[test]
    fn many_places_at_one_point_are_no_trouble() {
        let at = Position::new(Cell::new(0, 0, 0), to_h(0.5, 0.5, 1.4));
        let same = |version| Place { at, version };
        let all = (0..100_000).map(|i| same(1 + i % 3)).collect();
        assert_eq!(Places::new(all).older(4).at(&at), Some(1));
        assert_eq!(Places::default().older(4).at(&at), None);
    }
}
