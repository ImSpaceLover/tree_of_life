//! Digging spells. How much you dig at once, how fast and how far away is up to the
//! spell in your hand. Each is a file in `content/spells`; there is no code for any.

use super::*;
use h3_script::Datum;

/// The name of each file in `content/spells`, and what is in it.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/spells.rs"));

/// The one in your hand when you start.
const FIRST: &str = "gnaw";

/// No scoop is larger (m), whatever the wheel says: it has to be meshed at once.
const LARGEST_M: f64 = 24.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Spell {
    /// Its name in saves: that of its file.
    pub id: String,
    /// Its name for people.
    pub label: String,
    order: f64,
    /// Whether you know it from the start.
    starts: bool,
    /// Of the ball it takes (m).
    pub radius_m: f64,
    /// How deep one bite goes (m).
    pub bite_m: f64,
    /// How often it bites, against the usual.
    pub pace: f64,
    /// How far away it works (m).
    pub reach_m: f64,
    /// Thousandths of what it breaks that are left as items.
    pub leaves: u16,
}

impl Spell {
    /// Every field has to be there, and nothing else.
    fn read(id: &str, source: &str) -> Result<Spell, String> {
        let mut have = h3_script::read_data(&format!("{id}.luau"), source)?;
        let mut take = |name: &str| have.remove(name).ok_or(format!("{id}: no `{name}`"));
        let Datum::Text(label) = take("name")? else {
            return Err(format!("{id}: `name` is not a text"));
        };
        let Datum::Flag(starts) = take("starts")? else {
            return Err(format!("{id}: `starts` is neither true nor false"));
        };
        let mut number = |name: &str, least: f64, most: f64| match take(name)? {
            Datum::Number(x) if (least..=most).contains(&x) => Ok(x),
            _ => Err(format!("{id}: `{name}` is not from {least} to {most}")),
        };
        let spell = Spell {
            id: id.to_string(),
            label,
            order: number("order", 0.0, 1e6)?,
            starts,
            radius_m: number("radius", 0.5, LARGEST_M)?,
            bite_m: number("bite", 0.05, 4.0)?,
            pace: number("pace", 0.05, 5.0)?,
            reach_m: number("reach", 1.0, 100.0)?,
            leaves: (1000.0 * number("leaves", 0.0, 1.0)?).round() as u16,
        };
        match have.keys().next() {
            Some(more) => Err(format!("{id}: what is `{more}`?")),
            None => Ok(spell),
        }
    }

    /// All there are, in their order.
    fn all(files: &[(&str, &str)]) -> Result<Vec<Spell>, String> {
        let all = files.iter().map(|(id, source)| Spell::read(id, source));
        let mut all = all.collect::<Result<Vec<_>, _>>()?;
        all.sort_by(|a, b| a.order.total_cmp(&b.order).then(a.id.cmp(&b.id)));
        Ok(all)
    }
}

/// What you know, and what is in your hand.
#[derive(Clone, Debug)]
pub(super) struct Spells {
    all: Vec<Spell>,
    known: Vec<bool>,
    chosen: usize,
}

impl Default for Spells {
    fn default() -> Spells {
        // the files are part of the game, and a test reads them
        let all = Spell::all(FILES).unwrap_or_else(|e| panic!("content/spells: {e}"));
        let known = all.iter().map(|s| s.starts).collect();
        let first = all.iter().position(|s| s.id == FIRST);
        Spells {
            all,
            known,
            chosen: first.expect("the first spell is there"),
        }
    }
}

/// What a save says about spells.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SavedSpells {
    pub free: bool,
    pub known: Vec<String>,
    pub chosen: String,
}

impl World {
    /// The spells you can use, in their order: with free building all of them.
    pub fn known_spells(&self) -> impl Iterator<Item = &Spell> {
        let known = self.spells.all.iter().zip(&self.spells.known);
        known
            .filter(|(_, &known)| known || self.free_building)
            .map(|(s, _)| s)
    }
    /// The one in your hand.
    pub fn spell(&self) -> &Spell {
        let s = &self.spells;
        let mine = s.known[s.chosen] || self.free_building;
        let first = || s.known.iter().position(|&k| k).unwrap_or(0);
        &s.all[if mine { s.chosen } else { first() }]
    }
    /// Take the `nth` of those you know in your hand. False if there are fewer.
    pub fn choose_spell(&mut self, nth: usize) -> bool {
        let id = self.known_spells().nth(nth).map(|s| s.id.clone());
        id.is_some_and(|id| self.choose_spell_called(&id))
    }
    /// The next larger ones, or the smaller ones if `steps` is negative.
    pub fn turn_spell(&mut self, steps: i32) {
        let n = self.known_spells().count();
        let now = self.known_spells().position(|s| s.id == self.spell().id);
        let to = now.unwrap_or(0) as i64 + steps as i64;
        self.choose_spell(to.clamp(0, n as i64 - 1) as usize);
    }
    /// False if there is none of this name, or you don't know it.
    pub fn choose_spell_called(&mut self, id: &str) -> bool {
        let known = self.known_spells().any(|s| s.id == id);
        let at = self.spells.all.iter().position(|s| s.id == id);
        if let Some(at) = at.filter(|_| known) {
            self.spells.chosen = at;
        }
        known
    }
    /// Now you know it. False if there is none of this name.
    pub fn learn_spell(&mut self, id: &str) -> bool {
        let at = self.spells.all.iter().position(|s| s.id == id);
        at.map(|at| self.spells.known[at] = true).is_some()
    }

    /// The radius (m) of what you dig or fill. The wheel's `scale` counts for free
    /// building only.
    pub fn dig_radius_m(&self, scale: f64) -> f64 {
        let r = self.spell().radius_m;
        if !self.free_building {
            return r;
        }
        (r * scale.max(0.1)).min(LARGEST_M)
    }

    pub(super) fn spells_to_save(&self) -> SavedSpells {
        let s = &self.spells;
        let known = s.all.iter().zip(&s.known).filter(|(_, &k)| k);
        SavedSpells {
            free: self.free_building,
            known: known.map(|(s, _)| s.id.clone()).collect(),
            chosen: s.all[s.chosen].id.clone(),
        }
    }
    /// What a save said. One from before there were spells goes on with free building.
    pub(super) fn take_spells(&mut self, saved: Option<SavedSpells>) {
        self.spells = Spells::default();
        self.free_building = saved.as_ref().is_none_or(|s| s.free);
        let Some(saved) = saved else { return };
        for id in &saved.known {
            self.learn_spell(id);
        }
        self.choose_spell_called(&saved.chosen);
    }
}

#[cfg(test)]
mod tests {
    use super::super::creatures::tests::{run, small_branch};
    use super::super::items::tests::everywhere;
    use super::*;

    fn labels(w: &World) -> Vec<&str> {
        w.known_spells().map(|s| s.label.as_str()).collect()
    }

    /// Look down ahead of you and dig for so many ticks.
    fn dig(w: &mut World, ticks: usize, scale: f64) {
        let f = FrameInput {
            dig: true,
            brush_scale: scale,
            ..Default::default()
        };
        w.player.pitch = -0.7;
        for _ in 0..ticks {
            w.update(TICK_S, &f);
            w.sync_streamer();
        }
        run(w, 60);
    }

    #[test]
    fn you_know_two_and_learn_the_third() {
        let mut w = small_branch(20.0);
        assert_eq!(labels(&w), ["Nibble", "Gnaw"]);
        assert_eq!(w.spell().id, "gnaw");
        assert!(!w.choose_spell(2) && !w.choose_spell_called("hollow"));
        w.turn_spell(5);
        assert_eq!((w.spell().id.as_str(), w.dig_radius_m(4.0)), ("gnaw", 3.0));
        w.turn_spell(-1);
        assert_eq!(
            (w.spell().id.as_str(), w.dig_radius_m(1.0)),
            ("nibble", 0.9)
        );
        assert!(w.learn_spell("hollow") && !w.learn_spell("swallow"));
        assert!(w.choose_spell(2));
        assert_eq!(w.dig_radius_m(1.0), 12.0);
        // free building knows all, and the wheel sets the size as it did
        let mut w = small_branch(20.0);
        w.free_building = true;
        assert_eq!(labels(&w), ["Nibble", "Gnaw", "Hollow"]);
        assert_eq!(w.dig_radius_m(2.0), 6.0);
        assert!(w.choose_spell(2));
        assert_eq!(w.dig_radius_m(8.0), LARGEST_M);
        w.free_building = false;
        assert_eq!(w.spell().id, "nibble", "you don't know Hollow");
    }

    /// Gnaw digs what the brush did, a scoop of 3 m every five ticks in bark; Hollow
    /// bites half as often; and what a spell doesn't leave is nowhere.
    #[test]
    fn a_spell_sets_size_pace_and_what_is_left() {
        let after = |id: &str, leaves: u16| {
            let mut w = small_branch(20.0);
            assert!(w.learn_spell(id) && w.choose_spell_called(id));
            let at = w.spells.chosen;
            w.spells.all[at].leaves = leaves;
            dig(&mut w, 60, 5.0);
            let ops = &w.edits().ops;
            let radius = ops[0].radius * w.params.r_meters;
            let all: u64 = everywhere(&w).iter().sum();
            (ops.len(), (radius * 100.0).round() / 100.0, all)
        };
        std::thread::scope(|s| {
            let of = [("gnaw", 1000), ("gnaw", 250), ("gnaw", 0), ("hollow", 1000)];
            let all = of.map(|(id, leaves)| s.spawn(move || after(id, leaves)));
            let [gnaw, quarter, none, hollow] = all.map(|h| h.join().unwrap());
            assert_eq!((gnaw.0, gnaw.1), (12, 3.0));
            assert_eq!((quarter.0, none.0, none.2), (12, 12, 0));
            let share = quarter.2 as f64 / gnaw.2 as f64;
            assert!((share - 0.25).abs() < 1e-4, "{share}");
            assert_eq!((hollow.0, hollow.1), (6, 12.0));
            assert!(hollow.2 > gnaw.2, "{hollow:?} {gnaw:?}");
        });
    }

    #[test]
    fn a_file_is_all_a_spell_needs() {
        let sip = "return { name = 'Sip', order = 1.5, starts = false, radius = 2, bite = 0.1,
            pace = 3, reach = 5, leaves = 0.125 }";
        let mut files = FILES.to_vec();
        files.push(("sip", sip));
        let all = Spell::all(&files).unwrap();
        let ids: Vec<_> = all.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["nibble", "sip", "gnaw", "hollow"]);
        assert_eq!((all[1].leaves, all[1].reach_m), (125, 5.0));
        for (from, to, says) in [
            ("radius = 2", "radius = 200", "`radius` is not from"),
            ("radius = 2,", "", "no `radius`"),
            ("pace = 3", "pace = 0/0", "`pace` is not from"),
            ("reach", "range = 1, reach", "what is `range`?"),
            ("'Sip'", "7", "`name` is not a text"),
            ("return", "retrun", "sip.luau:1:"),
        ] {
            let e = Spell::read("sip", &sip.replace(from, to)).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
    }

    #[test]
    fn a_save_keeps_what_you_know() {
        let mut w = small_branch(20.0);
        w.learn_spell("hollow");
        w.choose_spell(2);
        let bytes = w.save();
        let mut v = small_branch(20.0);
        v.free_building = true;
        v.load(&bytes).unwrap();
        assert!(!v.free_building);
        assert_eq!(v.spells_to_save(), w.spells_to_save());
        v.enter_world(TestWorld::Default, None);
        assert_eq!(labels(&v), ["Nibble", "Gnaw"]);
        // one that names a spell this version doesn't have
        let mut saved = w.spells_to_save();
        saved.known.push("swallow".into());
        saved.chosen = "swallow".into();
        v.take_spells(Some(saved));
        assert_eq!((labels(&v).len(), v.spell().id.as_str()), (3, "gnaw"));
    }
}
