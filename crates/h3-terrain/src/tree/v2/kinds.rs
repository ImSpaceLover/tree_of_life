//! The kinds of forest, and which one a tree belongs to.

use super::finds::Finds;
use crate::rng::hash_n;
use crate::solid::spawn_slot;
use crate::tiling::*;
use crate::tree::Grain;

/// What sets the trees of a kind apart. Lengths are in R; `girth` is a factor on the
/// world's own.
#[derive(Debug, PartialEq)]
pub struct Kind {
    pub name: &'static str,
    /// How thick the trunk is, next to the world's main limbs.
    pub girth: f64,
    /// How far the trunk goes without a fork, each way from the root.
    pub clear: (f64, f64),
    /// How long each half of the trunk would grow if nothing stopped it.
    pub length: (f64, f64),
    /// From one fork to the next, where `branching` is 0 and where it is 1.
    pub spacing: (f64, f64),
    /// How much of the wood goes to a side branch, and the angle it leaves at (radians).
    pub side: (f64, f64),
    pub angle: (f64, f64),
    /// Side branches of side branches of ... no deeper than this.
    pub depth: u32,
    /// Radius multiplier over one limb length, excluding forks.
    pub taper: f64,
    /// How much limbs bend.
    pub bend: f64,
    /// How often leaves grow along thin branches, and how large the clumps at tips are.
    pub leaves: f64,
    pub puff: f64,
    /// Twigs with fruits for each R of limb.
    pub twigs: f64,
    pub finds: Finds,
    pub grain: Grain,
}

const WOOD: Grain = Grain {
    tint: 1.0,
    gold: 0.0,
    ridges: true,
    heart: 1.0,
    resin: 1.0,
};

/// A thick trunk under a wide crown of a thousand limbs.
pub static FOREST: Kind = Kind {
    name: "forest",
    girth: 1.3,
    clear: (0.9, 1.2),
    length: (6.0, 9.0),
    spacing: (0.79, 0.29),
    side: (0.05, 0.35),
    angle: (0.8, 1.4),
    depth: 8,
    taper: 0.9,
    bend: 1.0,
    leaves: 0.2,
    puff: 1.2,
    twigs: 1.1,
    finds: Finds {
        knots: 0.35,
        holes: 0.25,
        burls: 0.15,
        hollow: 0.12,
    },
    grain: WOOD,
};
/// Fewer, thicker limbs with a lot of heartwood.
pub static OLD_GROWTH: Kind = Kind {
    name: "old growth",
    girth: 1.6,
    clear: (1.4, 1.9),
    spacing: (0.94, 0.35),
    side: (0.1, 0.4),
    bend: 0.7,
    puff: 1.5,
    twigs: 1.6,
    finds: Finds {
        knots: 0.3,
        holes: 0.3,
        burls: 0.25,
        hollow: 0.3,
    },
    grain: Grain { heart: 1.6, ..WOOD },
    ..FOREST
};
/// Thin branches close together, with hardly any heartwood.
pub static THICKET: Kind = Kind {
    name: "thicket",
    girth: 0.6,
    spacing: (0.57, 0.2),
    side: (0.15, 0.45),
    bend: 1.8,
    puff: 1.0,
    twigs: 1.6,
    finds: Finds {
        knots: 0.5,
        holes: 0.15,
        burls: 0.3,
        hollow: 0.05,
    },
    grain: Grain { heart: 0.3, ..WOOD },
    ..FOREST
};
/// Resin everywhere, and golden bark.
pub static AMBER_WOOD: Kind = Kind {
    name: "amber wood",
    girth: 1.1,
    spacing: (0.99, 0.35),
    side: (0.1, 0.4),
    leaves: 0.1,
    finds: Finds {
        knots: 0.15,
        holes: 0.15,
        burls: 0.1,
        hollow: 0.12,
    },
    grain: Grain {
        gold: 1.0,
        resin: 6.0,
        ..WOOD
    },
    ..FOREST
};
#[cfg(test)]
pub static KINDS: [&Kind; 4] = [&FOREST, &OLD_GROWTH, &THICKET, &AMBER_WOOD];

/// One slot in so many starts a forest of its own; the others are like the one above them.
/// So four of five neighbours are alike, and from half of all places you see two kinds.
const NEW_ONE_IN: u32 = 3;
/// Nobody goes up so many slots without meeting one: it is only there to end the search.
const HIGHEST: i64 = 200;
/// Tells this hash from all others made with the world's seed.
const TAG: i64 = 1871;

/// The kind of the tree in a slot. You start in a forest, on whichever side you leave.
pub fn kind_of(seed: u32, slot: Cell) -> &'static Kind {
    let start = spawn_slot();
    let mut at = slot;
    for _ in 0..HIGHEST {
        // the slots around the start, and all those above them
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
        at = Cell::new(
            at.i >> crate::params::SLOT,
            at.j >> crate::params::SLOT,
            at.k + crate::params::SLOT,
        );
    }
    &FOREST
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;

    /// You start in a forest, most neighbours are alike, and no kind is far away.
    #[test]
    fn forests_are_large_and_all_kinds_near() {
        let (mut alike, mut all) = (0, 0);
        for seed in [7, 1, 12345, 99] {
            let p = WorldParams {
                seed,
                ..WorldParams::default()
            };
            let around = |slot: Cell, by: f64| -> Vec<Cell> {
                let root = crate::tree::anchor(seed, slot).p;
                let near = crate::visibility::rooted_within(&p, slot, &root, by);
                near.iter().map(|c| c.slot).collect()
            };
            let near = around(spawn_slot(), 9.0);
            assert_eq!(kind_of(seed, near[0]), &FOREST);
            for kind in KINDS {
                let found = near.iter().any(|s| kind_of(seed, *s) == kind);
                assert!(found, "no {} with seed {seed}", kind.name);
            }
            for s in near.iter().skip(3).step_by(4).take(20) {
                for o in around(*s, 5.8).iter().skip(1) {
                    alike += (kind_of(seed, *s) == kind_of(seed, *o)) as u32;
                    all += 1;
                }
            }
        }
        let share = alike as f64 / all as f64;
        assert!(
            (0.6..0.95).contains(&share),
            "{alike} of {all} neighbours are alike"
        );
    }
}
