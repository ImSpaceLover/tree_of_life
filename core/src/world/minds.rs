//! Creatures' minds: which script a kind of creature runs, when it thinks, and what
//! happens when its script fails.

use super::creatures::{MAX_AHEAD, MAX_CLIMB, MAX_FLY, MAX_TURN};
use super::*;
use h3_script::{Script, Seen, Senses, Stream};
use h3_sim::walker::{Order, Walker};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::SystemTime;

/// How far (m) a creature sees.
const SIGHT: f64 = 100.0;
/// A creature thinks every this many ticks, and not all of them on the same one.
const THINK_EVERY: u64 = 6;
/// How often to look whether a script's file has changed.
const LOOK_EVERY: Duration = Duration::from_millis(500);

struct Mind {
    /// None if it doesn't load: its creatures stand still.
    script: Option<Script>,
    /// The file it is from, as it was when read; None is the copy built in.
    from: Option<SystemTime>,
    /// Creatures it failed for. They stand still until the script is replaced.
    failed: BTreeSet<Entity>,
    /// Errors reported already.
    told: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Minds {
    minds: BTreeMap<u32, Mind>,
    orders: BTreeMap<Entity, Order>,
    /// The folder with the scripts, if there is one to watch.
    dir: Option<PathBuf>,
    looked: Option<Instant>,
}

impl Minds {
    /// (Re)load the scripts that are new or whose file has changed. Returns errors.
    fn refresh(&mut self) -> Vec<String> {
        let mut errors = vec![];
        for kind in Kind::all() {
            let (name, built_in) = kind.script;
            let file = super::mods::active()
                .and_then(|r| r.scripts.get(kind.name))
                .cloned()
                .or_else(|| self.dir.as_ref().map(|d| d.join(name)));
            let changed = file
                .as_ref()
                .and_then(|f| std::fs::metadata(f).and_then(|m| m.modified()).ok());
            if self.minds.get(&kind.id).is_some_and(|m| m.from == changed) {
                continue;
            }
            let source = match (&file, changed) {
                (Some(f), Some(_)) => {
                    std::fs::read_to_string(f).map_err(|e| format!("{name}: {e}"))
                }
                _ => Ok(built_in.to_string()),
            };
            let script = source.and_then(|s| Script::load(name, &s));
            let script = script.map_err(|e| errors.push(e)).ok();
            self.minds.insert(
                kind.id,
                Mind {
                    script,
                    from: changed,
                    failed: BTreeSet::new(),
                    told: BTreeSet::new(),
                },
            );
            // think afresh
            self.orders.clear();
        }
        errors
    }

    pub(super) fn forget(&mut self, e: Entity) {
        self.orders.remove(&e);
        for m in self.minds.values_mut() {
            m.failed.remove(&e);
            if let Some(s) = &mut m.script {
                s.forget(e.0);
            }
        }
    }

    /// What each creature has in mind, for a save.
    pub(super) fn memories(
        &self,
        all: impl Iterator<Item = (Entity, u32)>,
    ) -> Vec<(Entity, Vec<u8>)> {
        let of = |(e, kind): (Entity, u32)| {
            let script = self.minds.get(&kind)?.script.as_ref()?;
            Some((e, script.memory(e.0))).filter(|(_, m)| !m.is_empty())
        };
        all.filter_map(of).collect()
    }

    /// Give a creature of this kind the memory it had.
    pub(super) fn remind(&mut self, e: Entity, kind: u32, memory: &[u8]) {
        let mind = self.minds.get_mut(&kind);
        if let Some(s) = mind.and_then(|m| m.script.as_mut()) {
            s.remind(e.0, memory);
        }
    }

    /// What creature `e` does now, and whether it has just decided to bite. `sense` is
    /// only asked when it is time to think. An error comes once.
    pub(super) fn order(
        &mut self,
        e: Entity,
        kind: &Kind,
        tick: u64,
        sense: impl FnOnce() -> Senses,
    ) -> (Order, bool, Option<String>) {
        let known = self.orders.get(&e).copied();
        if let Some(o) = known.filter(|_| !(tick + e.0).is_multiple_of(THINK_EVERY)) {
            return (o, false, None);
        }
        let Some(mind) = self.minds.get_mut(&kind.id) else {
            return (Order::default(), false, None);
        };
        let script = mind.script.as_mut().filter(|_| !mind.failed.contains(&e));
        let (mut error, mut bite) = (None, false);
        let order = match script.map(|s| s.think(e.0, sense())) {
            Some(Ok(d)) => {
                bite = d.bite;
                let most = if d.climb.is_some() {
                    MAX_FLY
                } else {
                    MAX_AHEAD
                };
                Order {
                    ahead: d.ahead.clamp(-most, most),
                    turn: d.turn.clamp(-MAX_TURN, MAX_TURN),
                    climb: d.climb.map(|c| c.clamp(-MAX_CLIMB, MAX_CLIMB)),
                }
            }
            Some(Err(text)) => {
                mind.failed.insert(e);
                error = mind.told.insert(text.clone()).then_some(text);
                Order::default()
            }
            None => Order::default(),
        };
        self.orders.insert(e, order);
        (order, bite, error)
    }
}

impl World {
    /// Read creatures' scripts from `dir`, and again whenever they change. Without
    /// this, or where a file is missing, the scripts built in are used.
    pub fn watch_scripts(&mut self, dir: impl Into<PathBuf>) {
        self.minds.dir = Some(dir.into());
        self.minds.looked = None;
        self.refresh_scripts();
    }

    pub(super) fn refresh_scripts(&mut self) {
        let minds = &mut self.minds;
        if minds.looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
            return;
        }
        minds.looked = Some(Instant::now());
        for error in minds.refresh() {
            self.engine.bus.push(Event::ScriptFailed { error });
        }
    }

    /// What the creature `e`, standing as `w`, notices.
    pub(super) fn senses(&self, e: Entity, w: &Walker) -> Senses {
        let keen = self
            .survival
            .as_ref()
            .and_then(|s| s.keen.get(&e))
            .is_some_and(|&until| self.engine.now < until);
        let here = w.frame.anchor.pos();
        let store = &self.engine.store;
        let near = self
            .nearby(
                &here,
                (if keen { 2. * SIGHT } else { SIGHT }) / w.frame.r_meters,
            )
            .into_iter()
            .filter(|&o| o != e)
            .filter_map(|o| {
                let kind = match store.kind(o)? {
                    KIND_CAMERA | items::KIND_ITEM => return None,
                    KIND_BODY => "player".to_string(),
                    other => Kind::of(other).map_or(other.to_string(), |k| k.name.into()),
                };
                Some(Seen {
                    id: o.0,
                    kind,
                    at: w.frame.to_m(&store.pos(o)?),
                })
            })
            .collect();
        let center = self.snap.center;
        let at = here.in_chart(center);
        let current = self.streams().near(&at).filter(|f| f.off < SIGHT).map(|f| {
            let place = |p: V4| w.frame.to_m(&Position::new(center, p));
            let up = w.frame.dir_to_h([0.0, 1.0, 0.0]);
            let up = chart_map(here.cell, center).apply(&up);
            let lean = self.streams().lean(&at, &up);
            Stream {
                at: place(f.mid),
                flow: place(exp_map(&at, &lean, 1.0 / w.frame.r_meters)),
            }
        });
        Senses {
            keen,
            current,
            tick: self.engine.now,
            speed: w.speed(),
            height: Ground(self.field()).height(&here).unwrap_or(0.0) * w.frame.r_meters,
            flies: w.flies(),
            health: store.health(e).unwrap_or(0.0),
            near,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::creatures::tests::{put, run, small_branch, spider};
    use super::*;

    /// How far (m) the spider is from you.
    fn gap(w: &World, e: Entity) -> f64 {
        w.engine.store.pos(e).unwrap().dist(&w.body_pos()) * w.params.r_meters
    }

    /// Wherever it starts within sight, straight below you too, it comes to you and
    /// stops there.
    #[test]
    fn it_finds_you_round_the_branch() {
        let from = [
            (0.0, 3.1),
            (6.0, 3.1),
            (15.0, 2.0),
            (-10.0, -1.2),
            (12.0, 0.0),
        ];
        std::thread::scope(|s| {
            for (ahead, round) in from {
                s.spawn(move || {
                    let mut w = small_branch(3.0);
                    let e = spider(&mut w);
                    put(&mut w, e, 3.0, ahead, round);
                    w.order_creatures(None);
                    let start = gap(&w, e);
                    let mut ticks = 0;
                    while gap(&w, e) > 2.5 {
                        run(&mut w, 1);
                        ticks += 1;
                        assert!(
                            ticks < 60 * 30,
                            "from {ahead}, {round}: {start} m, still {} m",
                            gap(&w, e)
                        );
                    }
                    run(&mut w, 180);
                    let end = gap(&w, e);
                    assert!((0.8..2.6).contains(&end), "it stands {end} m away");
                    assert!(w.creatures().next().unwrap().speed.abs() < 0.1);
                });
            }
        });
    }

    /// Out of its notice it wanders; once it is after you, it gives up far away only.
    #[test]
    fn it_notices_and_gives_up() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        w.order_creatures(None);
        let target = |w: &mut World| {
            let m = w.minds.minds.get_mut(&KIND_SPIDER).unwrap();
            m.script.as_mut().unwrap().remembers(e.0, "target")
        };
        put(&mut w, e, 3.0, 32.0, 0.0);
        run(&mut w, 12);
        assert!(!target(&mut w), "it noticed you from {} m", gap(&w, e));
        put(&mut w, e, 3.0, 20.0, 0.0);
        run(&mut w, 12);
        assert!(target(&mut w));
        put(&mut w, e, 3.0, 36.0, 0.0);
        run(&mut w, 12);
        assert!(target(&mut w), "it forgot you at {} m", gap(&w, e));
        put(&mut w, e, 3.0, 45.0, 0.0);
        run(&mut w, 12);
        assert!(!target(&mut w));
        let from = w.engine.store.pos(e).unwrap();
        run(&mut w, 600);
        let went = from.dist(&w.engine.store.pos(e).unwrap()) * w.params.r_meters;
        assert!(went > 1.0, "it wandered {went} m");
    }

    #[test]
    fn minds_repeat() {
        let end = || {
            let mut w = small_branch(3.0);
            let e = spider(&mut w);
            put(&mut w, e, 3.0, 35.0, 1.0);
            w.order_creatures(None);
            run(&mut w, 600);
            w.engine.store.pos(e).unwrap()
        };
        assert_eq!(end(), end());
    }

    /// Changed scripts are picked up; one that fails is told once and its spider stands.
    #[test]
    fn scripts_reload_and_may_fail() {
        let dir = std::env::temp_dir().join(format!("tol-scripts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("spider.luau");
        let mut stamp = SystemTime::now();
        let mut write = |text: &str| {
            std::fs::write(&file, text).unwrap();
            // file times may be coarse
            stamp += Duration::from_secs(5);
            let f = std::fs::File::options().write(true).open(&file).unwrap();
            f.set_modified(stamp).unwrap();
        };
        let mut w = small_branch(3.0);
        spider(&mut w);
        w.order_creatures(None);
        let speed = |w: &World| w.creatures().next().unwrap().speed;
        let errors = |w: &mut World| -> Vec<String> {
            let all = w.drain_events().into_iter();
            all.filter_map(|e| match e {
                Event::ScriptFailed { error } => Some(error),
                _ => None,
            })
            .collect()
        };
        write("return { think = function(self) self:walk(1) end }");
        w.watch_scripts(&dir);
        run(&mut w, 60);
        assert!(speed(&w) > 0.5);
        assert!(errors(&mut w).is_empty());
        write("return { think = function(self)\n  self:walk(self.nothing.at)\nend }");
        w.minds.looked = None;
        run(&mut w, 60);
        assert_eq!(speed(&w), 0.0);
        let told = errors(&mut w);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told[0].starts_with("spider.luau:2: "), "{told:?}");
        write("return {");
        w.minds.looked = None;
        run(&mut w, 60);
        assert_eq!(errors(&mut w).len(), 1);
        assert_eq!(speed(&w), 0.0);
        // no file: the one built in, which comes for you
        std::fs::remove_dir_all(&dir).unwrap();
        w.minds.looked = None;
        run(&mut w, 30);
        assert!(errors(&mut w).is_empty());
        assert!(w.minds.minds[&KIND_SPIDER].script.is_some());
    }
    #[test]
    fn a_keen_spider_notices_and_pursues_twice_as_far() {
        let mut w = small_branch(60.);
        w.start_survival();
        let e = spider(&mut w);
        w.order_creatures(None);
        let now = w.engine.now;
        w.survival.as_mut().unwrap().keen.insert(e, now + 300);
        for (distance, expected) in [
            (60., false),
            (45., true),
            (72., true),
            (85., false),
            (45., true),
        ] {
            put(&mut w, e, 60., distance, 0.);
            run(&mut w, 12);
            let m = w.minds.minds.get(&KIND_SPIDER).unwrap();
            assert_eq!(
                m.script.as_ref().unwrap().remembers(e.0, "target"),
                expected,
                "{distance}"
            );
        }
        w.survival.as_mut().unwrap().keen.clear();
        run(&mut w, 12);
        assert!(!w.minds.minds[&KIND_SPIDER]
            .script
            .as_ref()
            .unwrap()
            .remembers(e.0, "target"));
    }
}
