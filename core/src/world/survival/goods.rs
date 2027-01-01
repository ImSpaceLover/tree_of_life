//! What there is to carry in the living tree, what it is made from, and what it does for
//! you: food, sap, and charms that work from the pouch.

use super::super::*;
use super::wand::Spell;
use h3_game::items::{Kind as Item, KindId, Shape};
use h3_space::h2::Tiling;
use std::sync::OnceLock;

/// A thing you can carry.
pub struct Good {
    /// Its name in saves. The four that are dug out of wood as well have another there.
    pub id: &'static str,
    pub label: &'static str,
    /// Its picture and model: a file in `godot/models/items`.
    pub model: &'static str,
    /// What it is for, in a few words.
    pub about: &'static str,
    pub most: u64,
    /// What eating or drinking it gives: health and mana.
    pub feeds: (f64, f64),
}

const fn raw(
    id: &'static str,
    label: &'static str,
    model: &'static str,
    about: &'static str,
) -> Good {
    Good {
        id,
        label,
        model,
        about,
        most: 40,
        feeds: (0.0, 0.0),
    }
}
const fn food(
    id: &'static str,
    label: &'static str,
    model: &'static str,
    about: &'static str,
    feeds: (f64, f64),
) -> Good {
    Good {
        id,
        label,
        model,
        about,
        most: 20,
        feeds,
    }
}
const fn one(
    id: &'static str,
    label: &'static str,
    model: &'static str,
    about: &'static str,
) -> Good {
    Good {
        id,
        label,
        model,
        about,
        most: 5,
        feeds: (0.0, 0.0),
    }
}

pub static GOODS: &[Good] = &[
    Good {
        most: 1,
        ..one(
            "twig_wand",
            "Twig wand",
            "twig_wand",
            "Casts Sever and Light",
        )
    },
    Good {
        most: 1,
        ..one("ash_wand", "Ash wand", "ash_wand", "Takes grafts")
    },
    Good {
        most: 1,
        ..one(
            "splinter_wand",
            "Splinter wand",
            "splinter_wand",
            "Holds one spell",
        )
    },
    raw(
        "piece_wood",
        "Wood",
        "wood",
        "Builds stations and repairs projections",
    ),
    raw("piece_bark", "Bark", "bark", "Dry scales"),
    raw("fibre", "Fibre", "fibre", "Ties things. Feeds a quick knot"),
    raw("piece_resin", "Resin", "resin", "Glues and seals"),
    raw("amber", "Amber", "amber", "Holds what is bound into it"),
    raw("moss", "Moss", "moss", "Feeds a sap heart"),
    raw("spores", "Spores", "spores", "Lighter than air"),
    food(
        "leaf",
        "Fern leaf",
        "leaf",
        "Patches small wounds",
        (8.0, 0.0),
    ),
    food(
        "mushroom",
        "Mushroom",
        "mushroom",
        "Heals a little",
        (12.0, 0.0),
    ),
    food("fruit", "Emberfruit", "emberfruit", "Heals", (25.0, 5.0)),
    raw("seed", "Seed", "seed", "Something living to graft"),
    food("sap", "Sap", "sap", "Gives some mana back", (0.0, 20.0)),
    raw(
        "minerals",
        "Minerals",
        "minerals",
        "Ground stone from the lichen",
    ),
    raw("chitin", "Chitin", "chitin", "A shard of a shell"),
    raw("lichen", "Lichen", "lichen_piece", "Dry and bitter"),
    raw(
        "glowcap",
        "Glowcap",
        "nightcap",
        "Draws a spell out. Feeds a clear lens",
    ),
    raw("silk", "Silk", "silk", "Strong thread. Feeds an ember seed"),
    raw(
        "piece_heartwood",
        "Heartwood",
        "heartwood",
        "Dense. Feeds a feather stone",
    ),
    food(
        "sap_flask",
        "Sap flask",
        "sap_flask",
        "Fills the wand",
        (0.0, 75.0),
    ),
    one(
        "organ_needle",
        "Needle gland",
        "organ_needle",
        "Raw. A station can draw Bolt from it",
    ),
    one(
        "organ_silk",
        "Silk gland",
        "organ_silk",
        "Raw. For a loom, or to draw Silk from",
    ),
    one(
        "organ_pulse",
        "Pulse organ",
        "organ_pulse",
        "Raw. Impulse, or a quick knot",
    ),
    one(
        "organ_sieve",
        "Sieve organ",
        "organ_sieve",
        "Raw. Perception, or a clear lens",
    ),
    one(
        "organ_gravity",
        "Float organ",
        "organ_gravity",
        "Raw. Float, or refine it",
    ),
    one(
        "organ_sail",
        "Sail organ",
        "organ_sail",
        "Raw. A station can draw Sail from it",
    ),
    one(
        "refined_stone",
        "Refined stone",
        "refined_stone",
        "Has to be imbued before it does anything",
    ),
    one(
        "ember_seed",
        "Ember seed",
        "ember_seed",
        "Heals you slowly. Fed by silk",
    ),
    one(
        "sap_heart",
        "Sap heart",
        "sap_heart",
        "Holds more mana. Fed by moss",
    ),
    one(
        "quick_knot",
        "Quick knot",
        "quick_knot",
        "Quickens your steps. Fed by fibre",
    ),
    one(
        "clear_lens",
        "Clear lens",
        "clear_lens",
        "Light goes farther. Fed by glowcap",
    ),
    one(
        "feather_stone",
        "Feather stone",
        "feather_stone",
        "Takes weight off you. Fed by heartwood",
    ),
    one(
        "graft_light",
        "Light",
        "graft_light",
        "Graft. Lights what is around it",
    ),
    one(
        "graft_sever",
        "Sever",
        "graft_sever",
        "Graft. Cuts what grows",
    ),
    one(
        "graft_construct",
        "Construct",
        "graft_construct",
        "Graft. Builds plans and repairs timber",
    ),
    one(
        "graft_bind",
        "Bind",
        "graft_bind",
        "Graft. Adhere to surfaces inside the field",
    ),
    one(
        "graft_pursuit",
        "Pursuit",
        "graft_pursuit",
        "Steers an active spell and extends its travel",
    ),
    one("graft_bolt", "Bolt", "graft_bolt", "Graft. Flies and hurts"),
    one(
        "graft_silk",
        "Silk",
        "graft_silk",
        "Graft. Tethers two points",
    ),
    one(
        "graft_impulse",
        "Impulse",
        "graft_impulse",
        "Graft. Throws things apart",
    ),
    one(
        "graft_perception",
        "Perception",
        "graft_perception",
        "Graft. Shows currents and life",
    ),
    one(
        "graft_float",
        "Float",
        "graft_float",
        "Graft. Reverses gravity inside a field",
    ),
    one(
        "graft_sail",
        "Sail",
        "graft_sail",
        "Graft. Wings that catch whatever flows",
    ),
    one(
        "graft_swift",
        "Swift",
        "graft_swift",
        "Next spell: faster and farther",
    ),
    one(
        "graft_heavy",
        "Heavy",
        "graft_heavy",
        "Next spell: twice the power, slower wand",
    ),
    one(
        "graft_wide",
        "Wide",
        "graft_wide",
        "Next spell: twice as wide",
    ),
    one(
        "graft_lasting",
        "Lasting",
        "graft_lasting",
        "Next spell: lasts three times as long",
    ),
    one(
        "graft_frugal",
        "Frugal",
        "graft_frugal",
        "Next spell: half as strong, for less mana",
    ),
    one(
        "graft_fork",
        "Branch",
        "graft_fork",
        "Splits left and right",
    ),
    one(
        "graft_hatch",
        "Hatch",
        "graft_echo",
        "The rest happens where the spell ends",
    ),
    one(
        "graft_bloom",
        "Late Bloom",
        "graft_bloom",
        "The rest happens a second later, there",
    ),
];

pub fn all_goods() -> impl Iterator<Item = &'static Good> {
    GOODS.iter().chain(
        super::super::mods::active()
            .into_iter()
            .flat_map(|r| r.items.iter()),
    )
}
pub fn all_recipes() -> impl Iterator<Item = &'static Recipe> {
    RECIPES.iter().chain(
        super::super::mods::active()
            .into_iter()
            .flat_map(|r| r.recipes.iter()),
    )
}
pub fn good(id: &str) -> Option<&'static Good> {
    all_goods().find(|g| g.id == id)
}

/// What a growth's `gives` calls it, as the table has it.
pub(super) fn id_of(name: &str) -> &'static str {
    let all = GOODS.iter().map(|g| g.id);
    let mut all = all.filter(|id| *id == name || id.strip_prefix("piece_") == Some(name));
    all.next().unwrap_or("piece_wood")
}

pub(in crate::world) fn kinds() -> impl Iterator<Item = Item> {
    all_goods().map(|g| Item {
        id: g.id.into(),
        label: g.label.into(),
        color: [0.8, 0.6, 0.35],
        shape: Shape::Lump,
        most: g.most,
    })
}

/// Where something is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    /// Anywhere on bark: a station.
    Hand,
    Grafting,
}

pub struct Recipe {
    /// A good, or `ash_wand`, or a station.
    pub makes: &'static str,
    pub label: &'static str,
    pub needs: &'static [(&'static str, u64)],
    pub at: At,
}

pub static RECIPES: &[Recipe] = &[
    Recipe {
        makes: "grafting",
        label: "Grafting station",
        needs: &[("piece_wood", 4), ("fibre", 3), ("piece_resin", 2)],
        at: At::Hand,
    },
    Recipe {
        makes: "loom",
        label: "Spider loom",
        needs: &[
            ("piece_wood", 6),
            ("piece_heartwood", 2),
            ("silk", 6),
            ("organ_silk", 1),
        ],
        at: At::Hand,
    },
    Recipe {
        makes: "twig_wand",
        label: "Twig wand",
        needs: &[("piece_wood", 3)],
        at: At::Hand,
    },
    Recipe {
        makes: "ash_wand",
        label: "Ash wand",
        needs: &[("piece_heartwood", 3), ("fibre", 2), ("amber", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_bind",
        label: "Bind",
        needs: &[("piece_resin", 2), ("fibre", 2), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_pursuit",
        label: "Pursuit",
        needs: &[("organ_sieve", 1), ("seed", 1), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_construct",
        label: "Construct",
        needs: &[("piece_heartwood", 2), ("seed", 1), ("sap", 2)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_bolt",
        label: "Bolt",
        needs: &[("organ_needle", 1), ("sap", 1), ("glowcap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_silk",
        label: "Silk",
        needs: &[("organ_silk", 1), ("sap", 1), ("glowcap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_impulse",
        label: "Impulse",
        needs: &[("organ_pulse", 1), ("sap", 1), ("glowcap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_perception",
        label: "Perception",
        needs: &[("organ_sieve", 1), ("sap", 1), ("glowcap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_float",
        label: "Float",
        needs: &[("organ_gravity", 1), ("sap", 1), ("glowcap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_sail",
        label: "Sail",
        needs: &[("organ_sail", 1), ("sap", 1), ("glowcap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_light",
        label: "Light",
        needs: &[("glowcap", 1), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_sever",
        label: "Sever",
        needs: &[("chitin", 2), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_swift",
        label: "Swift",
        needs: &[("leaf", 2), ("spores", 1), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_heavy",
        label: "Heavy",
        needs: &[("minerals", 3), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_wide",
        label: "Wide",
        needs: &[("moss", 2), ("spores", 1), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_lasting",
        label: "Lasting",
        needs: &[("piece_resin", 2), ("amber", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_frugal",
        label: "Frugal",
        needs: &[("lichen", 2), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_fork",
        label: "Branch",
        needs: &[("piece_wood", 2), ("fibre", 1), ("amber", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_hatch",
        label: "Hatch",
        needs: &[("seed", 1), ("chitin", 1), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "graft_bloom",
        label: "Late Bloom",
        needs: &[("seed", 2), ("glowcap", 1), ("sap", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "sap_flask",
        label: "Sap flask",
        needs: &[("sap", 2), ("piece_resin", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "ember_seed",
        label: "Ember seed",
        needs: &[("seed", 2), ("sap", 2), ("piece_resin", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "sap_heart",
        label: "Sap heart",
        needs: &[("sap", 3), ("amber", 1), ("moss", 2)],
        at: At::Grafting,
    },
    Recipe {
        makes: "quick_knot",
        label: "Quick knot",
        needs: &[("organ_pulse", 1), ("fibre", 3), ("piece_resin", 1)],
        at: At::Grafting,
    },
    Recipe {
        makes: "clear_lens",
        label: "Clear lens",
        needs: &[("organ_sieve", 1), ("amber", 1), ("minerals", 2)],
        at: At::Grafting,
    },
    Recipe {
        makes: "refined_stone",
        label: "Refined stone",
        needs: &[("organ_gravity", 1), ("minerals", 3)],
        at: At::Grafting,
    },
    Recipe {
        makes: "feather_stone",
        label: "Feather stone",
        needs: &[
            ("refined_stone", 1),
            ("sap", 2),
            ("spores", 2),
            ("lichen", 1),
        ],
        at: At::Grafting,
    },
];

pub fn recipe(makes: &str) -> Option<&'static Recipe> {
    all_recipes().find(|r| r.makes == makes)
}

/// What works from the pouch, and what makes it stronger when it lies next to it.
pub const CHARMS: [(&str, &str); 5] = [
    ("ember_seed", "silk"),
    ("sap_heart", "moss"),
    ("quick_knot", "fibre"),
    ("clear_lens", "glowcap"),
    ("feather_stone", "piece_heartwood"),
];

/// What the pouch does for you. 0 is nothing, 1 a charm on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Boons {
    pub heal: f64,
    pub mana: f64,
    pub quick: f64,
    pub shine: f64,
    pub light: f64,
}

/// Your pouch has this many rings of pockets: 29 of them.
pub const RINGS: usize = 2;
pub const POCKETS: u16 = 29;

/// The pouch and hotbar share one range of cell numbers.
pub fn slot_of(cell: u16) -> Option<(u32, u16)> {
    if cell < POCKETS {
        Some((items::SATCHEL, cell))
    } else if cell < POCKETS + items::PLACES as u16 {
        Some((items::HOTBAR, cell - POCKETS))
    } else {
        None
    }
}

/// The pockets: where they are, and which are next to each other.
pub fn pockets() -> &'static Tiling {
    static T: OnceLock<Tiling> = OnceLock::new();
    T.get_or_init(|| Tiling::new(RINGS))
}

impl World {
    pub(super) fn good_kind(&self, id: &str) -> KindId {
        let all = &self.items.kinds;
        all.by_id(id).expect("everything in the table is an item")
    }
    /// How much of it you carry.
    pub fn have(&self, id: &str) -> u64 {
        let Some(k) = self.items.kinds.by_id(id) else {
            return 0;
        };
        [items::SATCHEL, items::HOTBAR]
            .into_iter()
            .filter_map(|id| self.items.containers.get(id))
            .fold(0u64, |sum, c| sum.saturating_add(c.total(k)))
    }
    /// The id and count in a pocket or a place on the hotbar.
    pub fn pocket(&self, cell: usize) -> Option<(&str, u64)> {
        let (container, slot) = slot_of(u16::try_from(cell).ok()?)?;
        let s = (*self
            .items
            .containers
            .get(container)?
            .slots()
            .get(slot as usize)?)?;
        Some((&self.items.kinds.get(s.kind).id, s.n))
    }

    /// How strong the charm in a pocket is, and which neighbours feed it.
    pub fn charm(&self, slot: usize) -> Option<(f64, Vec<u16>)> {
        let id = self.pocket(slot)?.0;
        let food = CHARMS.iter().find(|c| c.0 == id)?.1;
        let next = pockets().slots.get(slot)?.next.iter().flatten();
        let feeds = |n: &&u16| self.pocket(**n as usize).is_some_and(|p| p.0 == food);
        let by: Vec<u16> = next.filter(feeds).copied().collect();
        Some((1.0 + 0.5 * by.len() as f64, by))
    }

    /// Two charms of a kind count as the better one.
    pub(super) fn boons(&self) -> Boons {
        let mut b = Boons::default();
        for slot in 0..self.items.satchel().map_or(0, |c| c.slots().len()) {
            let Some((strong, _)) = self.charm(slot) else {
                continue;
            };
            let one = match self.pocket(slot).map_or("", |p| p.0) {
                "ember_seed" => &mut b.heal,
                "sap_heart" => &mut b.mana,
                "quick_knot" => &mut b.quick,
                "clear_lens" => &mut b.shine,
                _ => &mut b.light,
            };
            *one = one.max(strong);
        }
        b
    }

    /// Pay for something, all or nothing.
    pub(super) fn pay(&mut self, needs: &[(&str, u64)]) -> bool {
        if needs.iter().any(|&(id, n)| self.have(id) < n) {
            return false;
        }
        for &(id, n) in needs {
            let k = self.good_kind(id);
            let mut left = n;
            for container in [items::SATCHEL, items::HOTBAR] {
                if let Some(c) = self.items.containers.get_mut(container) {
                    let take = left.min(c.total(k));
                    c.pay(k, take);
                    left -= take;
                    if left == 0 {
                        break;
                    }
                }
            }
        }
        true
    }

    /// Whether `n` more of it would fit in.
    pub(super) fn fits(&self, id: &str, n: u64) -> bool {
        let k = self.good_kind(id);
        let bar = self.items.containers.get(items::HOTBAR);
        let left = bar.map_or(n, |c| c.clone().join(&self.items.kinds, k, n));
        left == 0
            || self
                .items
                .satchel()
                .is_some_and(|c| c.room(&self.items.kinds, k) >= left)
    }
}

/// The item that a spell is grafted from.
pub fn graft_of(s: Spell) -> &'static str {
    s.about().graft
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_graft_has_one_name() {
        let name = |id| RECIPES.iter().find(|r| r.makes == id).map(|r| r.label);
        assert_eq!(good("graft_fork").unwrap().label, "Branch");
        assert_eq!(name("graft_fork"), Some("Branch"));
    }
    #[test]
    fn the_tables_agree() {
        let shown = concat!(env!("CARGO_MANIFEST_DIR"), "/../godot");
        for g in GOODS {
            for file in [
                format!("models/items/{}.glb", g.model),
                format!("ui/art/items/{}.png", g.model),
            ] {
                let path = std::path::Path::new(shown).join(&file);
                assert!(path.exists(), "{} has no {file}", g.id);
            }
        }
        for r in RECIPES {
            let known =
                ["ash_wand", "grafting", "loom"].contains(&r.makes) || good(r.makes).is_some();
            assert!(known, "{}", r.makes);
            for (id, n) in r.needs {
                assert!(good(id).is_some() && *n > 0, "{} needs {id}", r.makes);
            }
        }
        for (charm, food) in CHARMS {
            assert!(good(charm).is_some() && good(food).is_some());
        }
        for s in Spell::ALL {
            assert!(good(graft_of(s)).is_some());
        }
        for k in KINDS.iter() {
            assert!(good(k.leaves).is_some(), "{}", k.name);
        }
        let find = |p: &super::super::growths::Prefab| {
            p.gives
                .iter()
                .all(|g| id_of(g.0).trim_start_matches("piece_") == g.0)
        };
        assert!(super::super::growths::PREFABS.iter().all(find));
        assert_eq!(pockets().slots.len(), 29);
        // everything a recipe wants can be found, cut or made
        for r in RECIPES {
            for (id, _) in r.needs {
                let grows = super::super::growths::PREFABS
                    .iter()
                    .any(|p| p.gives.iter().any(|g| id_of(g.0) == *id));
                let left = KINDS.iter().any(|k| k.leaves == *id);
                assert!(grows || left || recipe(id).is_some(), "nothing gives {id}");
            }
        }
    }
    #[test]
    fn every_knot_can_be_made_again() {
        use super::super::{growths::PREFABS, web::Knot};
        let mut sources: std::collections::BTreeSet<_> = PREFABS
            .iter()
            .flat_map(|p| p.gives.iter().map(|g| id_of(g.0)))
            .chain(KINDS.iter().map(|k| k.leaves))
            .collect();
        // Follow recipes all the way back to their sources. A cycle is not a source.
        loop {
            let old = sources.len();
            for r in RECIPES {
                if r.needs.iter().all(|(id, _)| sources.contains(id)) {
                    sources.insert(r.makes);
                }
            }
            if old == sources.len() {
                break;
            }
        }
        for r in RECIPES {
            assert!(sources.contains(r.makes), "{}", r.makes);
        }
        for id in [
            "light", "sever", "swift", "heavy", "wide", "lasting", "frugal", "fork", "hatch",
            "bloom",
        ]
        .map(|s| format!("graft_{s}"))
        {
            assert!(sources.contains(id.as_str()), "{id}");
            assert_eq!(good(&id).unwrap().most, 5);
            assert_eq!(Knot::of_graft(&id).unwrap().graft(), Some(id.as_str()));
        }
        for s in Spell::ALL {
            assert_eq!(Knot::of_graft(graft_of(s)), Some(Knot::Spell(s)));
            assert_eq!(Knot::Spell(s).graft(), Some(graft_of(s)));
        }
        assert_eq!(Knot::Empty.graft(), None);
        assert!(Knot::of_graft("piece_wood").is_none());
    }
}
