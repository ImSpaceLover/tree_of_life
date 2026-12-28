//! The kinds of forest of this version: those of version 2 with fewer limbs. In a crown
//! half as large there is far less than half the room, as space widens so fast.

use super::lines;
use crate::rng::hash_n;
use crate::solid::spawn_slot;
use crate::tiling::*;
use crate::tree::v2::kinds as v2;
pub use crate::tree::v2::Kind;

pub static FOREST: Kind = Kind {
    spacing: (1.0, 0.43),
    depth: 5,
    ..v2::FOREST
};
pub static OLD_GROWTH: Kind = Kind {
    spacing: (1.2, 0.50),
    depth: 5,
    ..v2::OLD_GROWTH
};
pub static THICKET: Kind = Kind {
    spacing: (0.9, 0.38),
    depth: 5,
    ..v2::THICKET
};
pub static AMBER_WOOD: Kind = Kind {
    spacing: (1.2, 0.48),
    depth: 5,
    ..v2::AMBER_WOOD
};
#[cfg(test)]
pub static KINDS: [&Kind; 4] = [&FOREST, &OLD_GROWTH, &THICKET, &AMBER_WOOD];

/// One slot in so many starts a forest of its own; the others are like the one above them.
const NEW_ONE_IN: u32 = 3;
/// Nobody goes up so many slots without meeting one: it is only there to end the search.
const HIGHEST: i64 = 200;
/// Tells this hash from all others made with the world's seed.
const TAG: i64 = 1873;

/// The kind of the tree in a slot. You start in a forest, on whichever side you leave.
pub fn kind_of(seed: u32, slot: Cell) -> &'static Kind {
    let start = spawn_slot();
    let mut at = slot;
    for _ in 0..HIGHEST {
        if at.k >= start.k && (-1..=0).contains(&at.i) && (-1..=0).contains(&at.j) {
            return &FOREST;
        }
        let h = hash_n(seed, &[at.i, at.j, at.k, TAG]);
        if h.is_multiple_of(NEW_ONE_IN) {
            return match h / NEW_ONE_IN % 10 {
                0..4 => &FOREST,
                4..6 => &OLD_GROWTH,
                6..8 => &THICKET,
                _ => &AMBER_WOOD,
            };
        }
        at = lines::above(at);
    }
    &FOREST
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::visibility::rooted_within;

    /// You start in a forest, many neighbours are alike, and no kind is far away.
    #[test]
    fn you_start_in_a_forest_and_find_every_kind() {
        let (mut alike, mut all) = (0, 0);
        for seed in [7, 1, 12345, 99] {
            let p = WorldParams {
                seed,
                ..WorldParams::default()
            };
            let root = lines::root_point(seed, spawn_slot());
            let near = rooted_within(&p, spawn_slot(), &root, 8.5);
            assert_eq!(kind_of(seed, near[0].slot), &FOREST);
            for kind in KINDS {
                let found = near.iter().any(|s| kind_of(seed, s.slot) == kind);
                assert!(found, "no {} with seed {seed}", kind.name);
            }
            for s in near.iter().skip(3).step_by(4).take(20) {
                let root = lines::root_point(seed, s.slot);
                for o in rooted_within(&p, s.slot, &root, 5.0).iter().skip(1) {
                    alike += (kind_of(seed, s.slot) == kind_of(seed, o.slot)) as u32;
                    all += 1;
                }
            }
        }
        let share = alike as f64 / all as f64;
        assert!(
            (0.5..0.95).contains(&share),
            "{alike} of {all} neighbours are alike"
        );
    }
}
