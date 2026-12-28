//! Where trees stand: on straight lines from the pale side of the sky, like beads.
//!
//! All lines lead away from the ideal point the sky glows from, [`LIGHT`]: in the
//! half-space of a chart they are upright, so no two ever cross. Seeds are caught on them
//! at even distances, one for each layer of slots. Space widens so fast that the lines
//! there are would soon be far apart, so new ones spring up between them, each at a tree.
//!
//! A slot asks only its own dice and those of the few slots around, above and below it.
//! Every live slot has one heir among the slots below it, through which its line goes on;
//! where exactly the line is follows from who its heirs are.
//!
//! [`LIGHT`]: crate::lorentz::LIGHT

use crate::frame::Position;
use crate::lorentz::*;
use crate::params::Rules;
use crate::rng::{hash_n, Rng};
use crate::solid::spawn_slot;
use crate::tiling::*;
use h3_space::exact::{cosh, pow};

/// Trees of this version live in blocks of this order: along a line there is one every
/// `ORDER · ln 2` = 4.16 R, or 8.3 km. The top layers of the blocks are the multiples of it.
pub const ORDER: i64 = 6;
/// Slots across one that is above them.
const ACROSS: i64 = 1 << ORDER;
/// How high in its slot a tree is rooted: here, and so much (R) nearer or farther along
/// the line.
const HEIGHT: f64 = 0.0765;
const JITTER: f64 = 0.1;
/// The least and the most height of a root in its slot.
pub const HEIGHTS: [f64; 2] = [0.069, 0.085];
/// No new line springs up nearer (R) than this to a tree that is as far along as its own.
const APART: f64 = 4.0;
/// How many slots have a tree where a new line springs up, where the world's density is 1.
const NEW: f64 = 0.05;
/// So many heirs down, where a line is changes by less than numbers can tell.
const DEEP: usize = 9;

const VERSION: i64 = super::VERSION;

/// Whether slots of this version have their top layer at `k`.
pub fn on_layer(k: i64) -> bool {
    k.rem_euclid(ORDER) == 0
}

/// Which of the slots below the line through `slot` goes on in. The lines above the start
/// all go there.
fn heir(seed: u32, slot: Cell) -> (i64, i64) {
    if slot.i == 0 && slot.j == 0 && slot.k > spawn_slot().k {
        return (0, 0);
    }
    let h = hash_n(seed, &[slot.i, slot.j, slot.k, 0x4e12, VERSION]) as i64;
    (h % ACROSS, h / ACROSS % ACROSS)
}

/// Decides whether a new line springs up in `slot`.
fn roll(seed: u32, slot: Cell) -> f64 {
    Rng::new(hash_n(seed, &[slot.i, slot.j, slot.k, 0x5e3d, VERSION])).next()
}

/// The slot below `slot` in which its line goes on, if it has one.
pub fn below(seed: u32, slot: Cell) -> Cell {
    let (i, j) = heir(seed, slot);
    let at = |n: i64, i: i64| n.wrapping_mul(ACROSS).wrapping_add(i);
    Cell::new(at(slot.i, i), at(slot.j, j), slot.k - ORDER)
}

/// The slot above `slot`.
pub fn above(slot: Cell) -> Cell {
    Cell::new(slot.i >> ORDER, slot.j >> ORDER, slot.k + ORDER)
}

/// Where the line through `slot`, if there is one, goes through its half-space.
pub fn line(seed: u32, slot: Cell) -> [f64; 2] {
    let mut heirs = [(0, 0); DEEP];
    let mut at = slot;
    for h in &mut heirs {
        *h = heir(seed, at);
        at = below(seed, at);
    }
    // in the middle of the last one: nobody can tell
    let (mut x, mut y) = (0.5, 0.5);
    for (i, j) in heirs.into_iter().rev() {
        x = (x + i as f64) / ACROSS as f64;
        y = (y + j as f64) / ACROSS as f64;
    }
    [x, y]
}

/// Where a tree on it is rooted, in half-space.
pub fn root(seed: u32, slot: Cell) -> [f64; 3] {
    let [x, y] = line(seed, slot);
    let mut dice = Rng::new(hash_n(seed, &[slot.i, slot.j, slot.k, 0x4007, VERSION]));
    let by = dice.range(-JITTER, JITTER);
    [x, y, HEIGHT * pow(std::f64::consts::E, by)]
}

/// Whether a line comes to `slot` from above.
fn goes_on(seed: u32, rules: &Rules, slot: Cell) -> bool {
    if slot.i == 0 && slot.j == 0 && slot.k >= spawn_slot().k {
        return true;
    }
    let up = above(slot);
    below(seed, up) == slot && lives(seed, rules, up)
}

/// Whether a line may spring up in `slot`, others aside.
fn may_spring(seed: u32, rules: &Rules, slot: Cell) -> Option<f64> {
    let roll = roll(seed, slot);
    (roll < NEW * rules.density).then_some(roll)
}

/// Whether there may be a tree in `slot`: quicker to ask than whether there is.
pub fn may_live(seed: u32, rules: &Rules, slot: Cell) -> bool {
    may_spring(seed, rules, slot).is_some()
        || below(seed, above(slot)) == slot
        || slot == spawn_slot()
}

/// Whether there is a tree in `slot`.
pub fn lives(seed: u32, rules: &Rules, slot: Cell) -> bool {
    if goes_on(seed, rules, slot) {
        return true;
    }
    let Some(roll) = may_spring(seed, rules, slot) else {
        return false;
    };
    // not near a line that comes from above, or near one that is more likely to spring up
    let here = root(seed, slot);
    let near = cosh(APART);
    !(-1..=1).any(|a| {
        (-1..=1).any(|b| {
            let other = slot.offset(a, b);
            let before = |r: f64| (r, a, b) < (roll, 0, 0);
            if (a, b) == (0, 0)
                || !(may_spring(seed, rules, other).is_some_and(before)
                    || goes_on(seed, rules, other))
            {
                return false;
            }
            let [x, y, z] = root(seed, other);
            let (x, y) = (x + a as f64 - here[0], y + b as f64 - here[1]);
            let h = z - here[2];
            1.0 + (x * x + y * y + h * h) / (2.0 * z * here[2]) < near
        })
    })
}

/// The point where a tree is rooted, in the chart of its slot.
pub fn root_point(seed: u32, slot: Cell) -> V4 {
    let [x, y, z] = root(seed, slot);
    to_h(x, y, z)
}

/// The same in the whole world. None past its edge.
pub fn root_at(seed: u32, slot: Cell) -> Option<Position> {
    Position::from_half(slot, root(seed, slot))
}

/// The stretches of lines that come within `far` (R, not much more than 1) of `at`, each
/// from one tree to the next, away from the light. Lines are everywhere, also where older
/// trees stand that know nothing of them.
pub fn stretches(seed: u32, rules: &Rules, at: &Position, far: f64) -> Vec<(Cell, Cell)> {
    // the slot that `at` is in: what begins or ends in those around it is all there is, for
    // a stretch is as long as a slot is high, and roots are in the middle of theirs
    let up = at.cell.k.rem_euclid(ORDER);
    let up = (ORDER - up) % ORDER;
    let mid = Cell::new(at.cell.i >> up, at.cell.j >> up, at.cell.k + up);
    let [x, y, z] = half_in(to_half(&at.p), at.cell, mid);
    let wide = far.sinh();
    let around = (wide * z).ceil().max(1.0) as i64;
    let mut out = vec![];
    for a in -around..=around {
        for b in -around..=around {
            let slot = mid.offset(a, b);
            let [u, v] = line(seed, slot);
            let off = (u + a as f64 - x).hypot(v + b as f64 - y);
            if off > wide * z {
                continue;
            }
            if goes_on(seed, rules, slot) {
                out.push((above(slot), slot));
            }
            if lives(seed, rules, slot) {
                out.push((slot, below(seed, slot)));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::visibility::rooted_within;
    use std::collections::HashSet;

    fn params(seed: u32) -> WorldParams {
        WorldParams {
            seed,
            ..WorldParams::default()
        }
    }

    /// There is a tree at the start whatever the seed, and it has one before and one after
    /// it on its line, which is straight and leads away from the light.
    #[test]
    fn trees_are_beads_on_straight_lines() {
        for seed in 0..200 {
            let rules = params(seed).rules;
            let mut slot = spawn_slot().offset(0, 0);
            for _ in 0..4 {
                assert!(lives(seed, &rules, slot), "{slot:?} with seed {seed}");
                let next = below(seed, slot);
                assert_eq!(above(next), slot);
                let here = Position::new(slot, root_point(seed, slot));
                let there = Position::new(next, root_point(seed, next));
                let far = here.dist(&there);
                assert!((3.95..4.36).contains(&far), "{far} R to the next");
                // the way on is straight away from the light
                let to = toward(&here.p, &there.in_chart(slot));
                let light = toward(&here.p, &LIGHT);
                assert!(mdot(&to, &light) < -1.0 + 1e-9, "{}", mdot(&to, &light));
                slot = next;
            }
        }
    }

    /// No two trees stand nearer than 7.7 km, and nearly all have another one within 9.
    #[test]
    fn trees_keep_their_distance() {
        let (mut close, mut all) = (0, 0);
        for seed in [7, 1, 12345, 99] {
            let p = params(seed);
            let near = rooted_within(&p, spawn_slot(), &root_point(seed, spawn_slot()), 7.5);
            assert!(near.len() > 25, "{} with seed {seed}", near.len());
            for c in near.iter().take(30) {
                let root = root_point(seed, c.slot);
                let next = rooted_within(&p, c.slot, &root, 5.5)[1].d;
                assert!(next > 3.85, "{next} R apart");
                close += (next < 4.5) as u32;
                all += 1;
            }
        }
        assert!(
            close * 10 >= all * 9,
            "{close} of {all} have a near neighbour"
        );
    }

    /// The quick question never says no where there is a tree, and a search finds all that
    /// asking every slot does.
    #[test]
    fn a_search_misses_no_tree() {
        for seed in [7, 12345] {
            let p = params(seed);
            let at = root_point(seed, spawn_slot());
            let found = rooted_within(&p, spawn_slot(), &at, 6.0);
            let found: HashSet<Cell> = found.iter().map(|c| c.slot).collect();
            let here = Position::new(spawn_slot(), at);
            let mut all = HashSet::new();
            for (k, wide) in [(-6, 40), (0, 40), (6, 6), (12, 3), (18, 2)] {
                let mid = if k <= spawn_slot().k {
                    let up = spawn_slot().k - k;
                    let [x, y] = line(seed, spawn_slot());
                    let to = |x: f64| (x * (1i64 << up) as f64) as i64;
                    Cell::new(to(x), to(y), k)
                } else {
                    Cell::new(0, 0, k)
                };
                for n in 0..(2 * wide + 1) * (2 * wide + 1) {
                    let slot = mid.offset(n % (2 * wide + 1) - wide, n / (2 * wide + 1) - wide);
                    if !lives(seed, &p.rules, slot) {
                        continue;
                    }
                    assert!(may_live(seed, &p.rules, slot));
                    if here.dist(&Position::new(slot, root_point(seed, slot))) < 6.0 {
                        all.insert(slot);
                    }
                }
            }
            assert_eq!(found, all, "seed {seed}");
            assert!(all.len() > 8);
        }
    }

    /// The stretches near a place are those that asking every tree around finds.
    #[test]
    fn a_search_misses_no_stretch() {
        let mut dice = Rng::new(5);
        let (mut some, far) = (0, 0.5);
        for seed in [7, 12345] {
            let p = params(seed);
            let trees = rooted_within(&p, spawn_slot(), &root_point(seed, spawn_slot()), 7.0);
            for c in trees.iter().take(12) {
                let from = Position::new(c.slot, root_point(seed, c.slot));
                for _ in 0..40 {
                    // somewhere along the line below a tree, and beside it
                    let to = root_at(seed, below(seed, c.slot)).unwrap();
                    let way = toward(&from.p, &to.in_chart(c.slot));
                    let q = exp_map(&from.p, &snorm(&way), dice.range(0.05, 4.1));
                    let side = complete_basis(&q, &[])[(dice.next() * 3.0) as usize];
                    let mut at = Position::new(c.slot, exp_map(&q, &side, dice.range(0.0, 0.8)));
                    at.rechart();
                    let found: HashSet<_> =
                        stretches(seed, &p.rules, &at, far).into_iter().collect();
                    let near = rooted_within(&p, at.cell, &at.p, 5.5);
                    let mut all = HashSet::new();
                    for t in near {
                        let next = below(seed, t.slot);
                        let (a, b) = (root_at(seed, t.slot).unwrap(), root_at(seed, next).unwrap());
                        let (a, b) = (a.in_chart(at.cell), b.in_chart(at.cell));
                        let long = hdist(&a, &b);
                        let way = snorm(&toward(&a, &b));
                        let s = (mdot(&at.p, &way) / -mdot(&at.p, &a)).atanh();
                        let on = exp_map(&a, &way, s.clamp(0.0, long));
                        if hdist(&on, &at.p) < far {
                            assert!(
                                found.contains(&(t.slot, next)),
                                "{at:?} misses {:?}",
                                t.slot
                            );
                            all.insert(t.slot);
                        }
                    }
                    some += all.len();
                    assert!(found.len() < all.len() + 3);
                }
            }
        }
        assert!(some > 400, "{some}");
    }

    /// Each coordinate is the same far out, where whole numbers wrap around.
    #[test]
    fn far_places_do_not_overflow() {
        let far = Cell::new(i64::MAX / 3, i64::MIN / 5, -6000);
        let [x, y, z] = root(7, far);
        assert!((0.0..1.0).contains(&x) && (0.0..1.0).contains(&y));
        assert!((HEIGHTS[0]..HEIGHTS[1]).contains(&z));
        lives(7, &WorldParams::default().rules, far);
    }
}
