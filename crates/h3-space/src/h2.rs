//! The hyperbolic plane H² and its tiling {7,3}: heptagons, three at each corner. The
//! slots of a satchel are such heptagons.
//!
//! Points are `[X, Y, T]` with `X² + Y² − T² = −1`, as in [`crate::lorentz`] with one
//! number less. The curvature radius is 1; nothing here has to do with metres.
//!
//! Slots are numbered outward, ring by ring, and round each ring the way angles grow.
//! So a larger piece of the plane begins with the numbers of a smaller one, and a number
//! can be saved.

use std::f64::consts::{PI, TAU};

pub type V3 = [f64; 3];

pub const ORIGIN: V3 = [0.0, 0.0, 1.0];
/// Sides of a slot.
pub const SIDES: usize = 7;
/// Rings around the middle in the largest piece there can be.
pub const MOST_RINGS: usize = 5;

#[inline]
pub fn mdot(a: &V3, b: &V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] - a[2] * b[2]
}
#[inline]
pub fn hdist(a: &V3, b: &V3) -> f64 {
    (-mdot(a, b)).max(1.0).acosh()
}
/// The point at distance `r` from the middle, at the angle `a`.
pub fn polar(r: f64, a: f64) -> V3 {
    [r.sinh() * a.cos(), r.sinh() * a.sin(), r.cosh()]
}

/// A move of the plane: a 3×3 Lorentz matrix, by columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M3(pub [V3; 3]);

impl M3 {
    pub const IDENTITY: M3 = M3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], ORIGIN]);

    /// Turn about the middle.
    pub fn turn(a: f64) -> M3 {
        let (s, c) = a.sin_cos();
        M3([[c, s, 0.0], [-s, c, 0.0], ORIGIN])
    }
    /// Move by `d` along x.
    pub fn along_x(d: f64) -> M3 {
        let (s, c) = (d.sinh(), d.cosh());
        M3([[c, 0.0, s], [0.0, 1.0, 0.0], [s, 0.0, c]])
    }
    #[inline]
    pub fn apply(&self, p: &V3) -> V3 {
        let m = &self.0;
        std::array::from_fn(|i| m[0][i] * p[0] + m[1][i] * p[1] + m[2][i] * p[2])
    }
    /// First `other`, then this.
    pub fn times(&self, other: &M3) -> M3 {
        M3(other.0.map(|c| self.apply(&c)))
    }
    /// Where the middle goes.
    pub fn middle(&self) -> V3 {
        self.0[2]
    }
}

/// From the middle of a slot to the middle of a side.
pub fn inradius() -> f64 {
    ((PI / 3.0).cos() / (PI / 7.0).sin()).acosh()
}
/// From the middle of a slot to a corner.
pub fn circumradius() -> f64 {
    (1.0 / ((PI / 7.0).tan() * (PI / 3.0).tan())).acosh()
}

/// One heptagon.
#[derive(Clone, Debug)]
pub struct Slot {
    /// Takes the slot in the middle to this one. Side `k` is at the angle `k`/7 of a turn;
    /// side 0 looks to the lowest numbered neighbour, so inward.
    pub frame: M3,
    pub ring: usize,
    /// What is behind each side. None is outside of this piece.
    pub next: [Option<u16>; SIDES],
}

impl Slot {
    pub fn middle(&self) -> V3 {
        self.frame.middle()
    }
    /// Corner `k` is between the sides `k` and `k + 1`.
    pub fn corners(&self) -> [V3; SIDES] {
        let r = circumradius();
        std::array::from_fn(|k| self.frame.apply(&polar(r, (k as f64 + 0.5) * TAU / 7.0)))
    }
    /// The frame of what is behind side `k`; its side 0 looks back here.
    fn beyond(&self, k: usize) -> M3 {
        let out = M3::turn(k as f64 * TAU / SIDES as f64);
        let go = M3::along_x(2.0 * inradius());
        self.frame.times(&out).times(&go).times(&M3::turn(PI))
    }
}

/// How many slots `rings` rings around the middle have, with it.
pub const fn slots_within(rings: usize) -> usize {
    // a ring has a(n) = 3 a(n-1) - a(n-2) slots
    let (mut before, mut ring, mut all, mut n) = (0, 7, 1, 0);
    while n < rings {
        all += ring;
        (before, ring) = (ring, 3 * ring - before);
        n += 1;
    }
    all
}

/// The middle and the rings around it.
#[derive(Clone, Debug)]
pub struct Tiling {
    pub slots: Vec<Slot>,
}

impl Tiling {
    /// Slots are told apart by the distance of their middles, once, here: it is either
    /// next to nothing or more than 1.
    pub fn new(rings: usize) -> Tiling {
        assert!(rings <= MOST_RINGS, "{rings} rings");
        let mut slots = vec![Slot {
            frame: M3::IDENTITY,
            ring: 0,
            next: [None; SIDES],
        }];
        let mut i = 0;
        while i < slots.len() {
            for k in 0..SIDES {
                let frame = slots[i].beyond(k);
                let at = frame.middle();
                let known = slots.iter().position(|s| hdist(&s.middle(), &at) < 0.5);
                let ring = slots[i].ring + 1;
                if known.is_none() && ring <= rings {
                    slots.push(Slot {
                        frame,
                        ring,
                        next: [None; SIDES],
                    });
                    slots[i].next[k] = Some(slots.len() as u16 - 1);
                } else {
                    slots[i].next[k] = known.map(|n| n as u16);
                }
            }
            i += 1;
        }
        Tiling { slots }
    }

    /// The slot a point is in, if it is in one.
    pub fn find(&self, p: &V3) -> Option<u16> {
        // the farther, the lower
        let near = |q: &V3| mdot(q, p);
        let all = self.slots.iter().enumerate();
        let (i, s) = all.max_by(|a, b| near(&a.1.middle()).total_cmp(&near(&b.1.middle())))?;
        let own = near(&s.middle());
        // a slot is what is nearer to its middle than to any other, those outside too
        let outside = |k: usize| s.next[k].is_none() && near(&s.beyond(k).middle()) > own;
        (own.is_finite() && !(0..SIDES).any(outside)).then_some(i as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::{hash_n, Rng};

    #[test]
    fn rings_have_as_many_slots_as_they_should() {
        let t = Tiling::new(MOST_RINGS);
        let ring = |n| t.slots.iter().filter(|s| s.ring == n).count();
        let all: Vec<usize> = (0..=MOST_RINGS).map(ring).collect();
        assert_eq!(all, [1, 7, 21, 56, 147, 385]);
        let within: Vec<usize> = (0..=MOST_RINGS).map(slots_within).collect();
        assert_eq!(within, [1, 8, 29, 85, 232, 617]);
        assert!(t.slots.windows(2).all(|w| w[0].ring <= w[1].ring));
    }

    #[test]
    fn neighbours_agree_and_share_a_side() {
        let t = Tiling::new(4);
        for (i, s) in t.slots.iter().enumerate() {
            let near: Vec<u16> = s.next.iter().flatten().copied().collect();
            assert!(s.ring == 4 || near.len() == SIDES, "slot {i}");
            let mut once = near.clone();
            once.sort();
            once.dedup();
            assert_eq!(once.len(), near.len(), "slot {i}: {near:?}");
            assert!(!near.contains(&(i as u16)));
            if i > 0 {
                assert_eq!(s.next[0], Some(once[0]), "slot {i}: side 0 looks inward");
            }
            for (k, n) in s.next.iter().enumerate() {
                let Some(n) = n else { continue };
                let other = &t.slots[*n as usize];
                assert_eq!(
                    other.next.iter().filter(|b| **b == Some(i as u16)).count(),
                    1
                );
                assert!((hdist(&s.middle(), &other.middle()) - 2.0 * inradius()).abs() < 1e-9);
                // the two corners of side k are corners of the other, too
                for c in [s.corners()[(k + SIDES - 1) % SIDES], s.corners()[k]] {
                    let same = |o: &V3| (0..3).all(|j| (o[j] - c[j]).abs() < 1e-7);
                    assert!(other.corners().iter().any(same), "slot {i}, side {k}");
                }
            }
        }
    }

    /// Going round a ring, each slot touches the one before, and angles grow.
    #[test]
    fn a_ring_is_numbered_round() {
        let t = Tiling::new(4);
        for ring in 1..=4 {
            let (a, b) = (slots_within(ring - 1), slots_within(ring));
            let mut turned = 0.0;
            for i in a..b {
                let n = if i + 1 == b { a } else { i + 1 };
                assert!(t.slots[i].next.contains(&Some(n as u16)), "{i} and {n}");
                let angle = |i: usize| {
                    let m = t.slots[i].middle();
                    m[1].atan2(m[0])
                };
                let step = (angle(n) - angle(i)).rem_euclid(TAU);
                assert!(step < PI, "{i} to {n}");
                turned += step;
            }
            assert!((turned - TAU).abs() < 1e-9);
        }
    }

    /// Saves hold these numbers: which slot is where must never change.
    #[test]
    fn numbers_never_change() {
        let t = Tiling::new(4);
        assert_eq!(t.slots[1].next[1..].iter().flatten().count(), 6);
        let of = |s: &Slot| s.next.map(|n| n.map_or(-1, |n| n as i64));
        let all: Vec<i64> = t.slots.iter().flat_map(of).collect();
        assert_eq!(all.len(), 232 * SIDES);
        assert_eq!(hash_n(0, &all), GOLDEN, "the numbers of slots changed");
        // a larger piece begins with the smaller one
        for rings in 0..4 {
            let small = Tiling::new(rings);
            for (a, b) in small.slots.iter().zip(&t.slots) {
                assert_eq!(a.frame, b.frame);
                assert!((0..SIDES).all(|k| a.next[k].is_none() || a.next[k] == b.next[k]));
            }
        }
    }
    const GOLDEN: u32 = 2_646_877_058;

    #[test]
    fn every_point_is_in_the_slot_around_it() {
        let t = Tiling::new(3);
        let mut rng = Rng::new(7);
        for (i, s) in t.slots.iter().enumerate() {
            assert_eq!(t.find(&s.middle()), Some(i as u16));
            for _ in 0..50 {
                let p = polar(rng.range(0.0, 0.999 * inradius()), rng.range(0.0, TAU));
                assert_eq!(t.find(&s.frame.apply(&p)), Some(i as u16));
            }
            for k in 0..SIDES {
                // just past the middle of a side
                let p = polar(1.001 * inradius(), k as f64 * TAU / 7.0);
                assert_eq!(t.find(&s.frame.apply(&p)), s.next[k], "slot {i}, side {k}");
            }
        }
        assert_eq!(t.find(&polar(9.0, 1.0)), None);
        assert_eq!(t.find(&[f64::NAN; 3]), None);
    }
}
