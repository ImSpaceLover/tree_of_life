//! What kinds of creatures there are. Spawning, saving, minds and fights all look here,
//! so a new kind is an entry in this table, a gait, a script and a model.

use h3_sim::walker::Gait;

/// Entity kinds are in saves: they never change their numbers.
pub const KIND_SPIDER: u32 = 2;
pub const KIND_CENTIPEDE: u32 = 3;
pub const KIND_BEETLE: u32 = 4;
// 5 is an item
pub const KIND_THREADLING: u32 = 6;
pub const KIND_WEAVER: u32 = 7;
pub const KIND_FEEDER: u32 = 8;
pub const KIND_MAYFLY: u32 = 9;

/// What it does to you when it gets close: health, how far (m) from its middle it reaches,
/// ticks between two, and how fast (m/s) it throws you.
#[derive(Clone)]
pub(super) struct Bite {
    pub damage: f64,
    pub reach: f64,
    pub every: u64,
    pub push: f64,
}

/// What it throws at you from afar.
#[derive(Clone)]
pub(super) struct Shot {
    pub damage: f64,
    /// How far it aims (m) and how fast the thing flies (m/s).
    pub reach: f64,
    pub speed: f64,
    pub every: u64,
    /// For so many ticks you can hardly move.
    pub binds: u64,
    pub color: [f32; 3],
}

#[derive(Clone)]
pub struct Kind {
    pub id: u32,
    pub name: &'static str,
    gait: fn() -> Gait,
    /// Its script's name in the content folder, and the copy built in.
    pub(super) script: (&'static str, &'static str),
    /// Damage is divided by this: everything starts with 100 health.
    pub(super) tough: f64,
    pub(super) bite: Bite,
    pub(super) shot: Option<Shot>,
    /// The item it leaves when it dies in the living tree.
    pub(super) leaves: &'static str,
    /// The middle of each part of its body, metres above the feet, and how close a bolt
    /// has to pass to hit it.
    pub(super) middle: f64,
    pub(super) hit: f64,
    /// Its share of the creatures that come by themselves.
    pub(super) wild: f64,
}

pub static KINDS: [Kind; 7] = [
    Kind {
        id: KIND_SPIDER,
        name: "spider",
        gait: Gait::spider,
        script: (
            "spider.luau",
            include_str!("../../../content/creatures/spider.luau"),
        ),
        tough: 1.0,
        bite: Bite {
            damage: 12.0,
            reach: 2.8,
            every: 60,
            push: 0.0,
        },
        shot: None,
        leaves: "organ_silk",
        middle: 0.5,
        hit: 0.9,
        wild: 0.5,
    },
    Kind {
        id: KIND_CENTIPEDE,
        name: "centipede",
        gait: Gait::centipede,
        script: (
            "centipede.luau",
            include_str!("../../../content/creatures/centipede.luau"),
        ),
        tough: 1.3,
        bite: Bite {
            damage: 9.0,
            reach: 2.2,
            every: 45,
            push: 0.0,
        },
        shot: None,
        leaves: "organ_pulse",
        middle: 0.26,
        hit: 0.6,
        wild: 0.25,
    },
    Kind {
        id: KIND_BEETLE,
        name: "beetle",
        gait: Gait::beetle,
        script: (
            "beetle.luau",
            include_str!("../../../content/creatures/beetle.luau"),
        ),
        tough: 2.0,
        bite: Bite {
            damage: 25.0,
            reach: 2.3,
            every: 90,
            push: 9.0,
        },
        shot: None,
        leaves: "organ_gravity",
        middle: 0.55,
        hit: 1.0,
        wild: 0.25,
    },
    Kind {
        id: KIND_THREADLING,
        name: "threadling",
        gait: Gait::threadling,
        script: (
            "threadling.luau",
            include_str!("../../../content/creatures/threadling.luau"),
        ),
        tough: 0.6,
        bite: Bite {
            damage: 4.0,
            reach: 1.6,
            every: 60,
            push: 0.0,
        },
        shot: Some(Shot {
            damage: 6.0,
            reach: 16.0,
            speed: 15.0,
            every: 100,
            binds: 0,
            color: [1.0, 0.62, 0.25],
        }),
        leaves: "organ_needle",
        middle: 0.25,
        hit: 0.6,
        wild: 0.0,
    },
    Kind {
        id: KIND_WEAVER,
        name: "weaver",
        gait: Gait::weaver,
        script: (
            "weaver.luau",
            include_str!("../../../content/creatures/weaver.luau"),
        ),
        tough: 2.2,
        bite: Bite {
            damage: 14.0,
            reach: 3.6,
            every: 75,
            push: 0.0,
        },
        shot: Some(Shot {
            damage: 2.0,
            reach: 14.0,
            speed: 13.0,
            every: 240,
            binds: 110,
            color: [0.85, 0.8, 0.7],
        }),
        leaves: "organ_silk",
        middle: 0.75,
        hit: 1.3,
        wild: 0.0,
    },
    Kind {
        id: KIND_FEEDER,
        name: "feeder",
        gait: Gait::feeder,
        script: (
            "feeder.luau",
            include_str!("../../../content/creatures/feeder.luau"),
        ),
        tough: 0.5,
        bite: Bite {
            damage: 0.0,
            reach: 0.0,
            every: 60,
            push: 0.0,
        },
        shot: None,
        leaves: "organ_sieve",
        middle: 0.6,
        hit: 0.8,
        wild: 0.0,
    },
    Kind {
        id: KIND_MAYFLY,
        name: "mayfly",
        gait: Gait::mayfly,
        script: (
            "mayfly.luau",
            include_str!("../../../content/creatures/mayfly.luau"),
        ),
        tough: 0.4,
        bite: Bite {
            damage: 0.0,
            reach: 0.0,
            every: 60,
            push: 0.0,
        },
        shot: None,
        leaves: "organ_sail",
        middle: 0.6,
        hit: 0.9,
        wild: 0.0,
    },
];

impl Kind {
    pub fn all() -> impl Iterator<Item = &'static Kind> + Clone {
        KINDS.iter().map(|k| Self::of(k.id).unwrap()).chain(
            super::mods::active()
                .into_iter()
                .flat_map(|r| r.creatures.range(10000..).map(|(_, k)| k)),
        )
    }
    pub fn template(&self) -> &'static str {
        super::mods::active()
            .and_then(|r| r.templates.get(&self.id).copied())
            .unwrap_or(self.name)
    }
    /// The kind of creature with this number, if it is one.
    pub fn of(id: u32) -> Option<&'static Kind> {
        super::mods::active()
            .and_then(|r| r.creatures.get(&id))
            .or_else(|| KINDS.iter().find(|k| k.id == id))
    }

    /// It never hurts you.
    pub(super) fn is_harmless(&self) -> bool {
        self.bite.damage == 0.0 && self.shot.is_none()
    }

    /// The gaits of all kinds, in the table's order.
    pub(super) fn gaits() -> Vec<Gait> {
        Self::all().map(|k| (k.gait)()).collect()
    }

    /// Its place in the table.
    pub(super) fn index(&self) -> usize {
        let at = Self::all().position(|k| k.id == self.id);
        at.expect("a kind from the table")
    }

    /// The names of all of them, for messages.
    pub fn names() -> String {
        Self::all().map(|k| k.name).collect::<Vec<_>>().join(", ")
    }
}

/// The number of the kind called `name`: a number, or the name of a creature.
pub fn kind_named(name: &str) -> Option<u32> {
    let known = Kind::all().find(|k| k.name == name);
    known.map(|k| k.id).or_else(|| name.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::super::creatures::tests::{creature, put, run, small_branch, spider};
    use super::super::*;
    use super::*;
    use h3_sim::walker::Order;

    fn gap(w: &World, e: Entity) -> f64 {
        w.engine.store.pos(e).unwrap().dist(&w.body_pos()) * w.params.r_meters
    }

    /// Run until something has hurt you; how many ticks that took.
    fn until_hurt(w: &mut World, most: usize) -> usize {
        for tick in 0..most {
            run(w, 1);
            if w.body_health() != Some(100.0) {
                return tick;
            }
        }
        panic!("nothing in {most} ticks: {:?}", w.creatures().next())
    }

    #[test]
    fn the_table_is_sound() {
        let mut ids: Vec<u32> = KINDS.iter().map(|k| k.id).collect();
        ids.dedup();
        assert_eq!(ids, [2, 3, 4, 6, 7, 8, 9]);
        let share: f64 = KINDS.iter().map(|k| k.wild).sum();
        assert!((share - 1.0).abs() < 1e-9);
        for k in &KINDS {
            assert_eq!(kind_named(k.name), Some(k.id));
            assert_eq!(Kind::of(k.id).unwrap().name, k.name);
        }
        assert_eq!(kind_named("7"), Some(7));
        assert_eq!(kind_named("dragon"), None);
        assert!(Kind::of(KIND_BODY).is_none() && Kind::of(KIND_CAMERA).is_none());
    }

    /// From above, from the side and from straight below you, both come and hurt you.
    #[test]
    fn they_find_you_and_hurt_you() {
        std::thread::scope(|s| {
            for kind in [KIND_CENTIPEDE, KIND_BEETLE] {
                for (ahead, round) in [(12.0, 0.0), (15.0, 2.0), (6.0, 3.1)] {
                    s.spawn(move || {
                        let mut w = small_branch(3.0);
                        let e = creature(&mut w, kind);
                        put(&mut w, e, 3.0, ahead, round);
                        w.order_creatures(None);
                        until_hurt(&mut w, 60 * 30);
                        let bite = &Kind::of(kind).unwrap().bite;
                        let health = w.body_health().unwrap();
                        assert!((health - 100.0 + bite.damage).abs() < 0.5, "{health}");
                    });
                }
            }
        });
    }

    /// It runs on after a bite, comes round again, and bites again.
    #[test]
    fn the_centipede_bites_in_passing() {
        let mut w = small_branch(40.0);
        let e = creature(&mut w, KIND_CENTIPEDE);
        put(&mut w, e, 40.0, 10.0, 0.0);
        w.order_creatures(None);
        let (mut bites, mut health, mut far) = (0, 100.0, 0.0f64);
        for _ in 0..60 * 20 {
            run(&mut w, 1);
            let Some(now) = w.body_health() else { break };
            if now < health - 1.0 {
                bites += 1;
                assert!(bites < 2 || far > 2.2, "it stayed at {far} m");
                far = 0.0;
            }
            (health, far) = (now, far.max(gap(&w, e)));
        }
        assert!(bites >= 3, "{bites} bites in 20 s");
    }

    /// Hit by the horn you fly, but never into wood; then the beetle rests on the ground.
    #[test]
    fn the_beetle_throws_you_and_rests() {
        let mut w = small_branch(40.0);
        let e = creature(&mut w, KIND_BEETLE);
        put(&mut w, e, 40.0, 14.0, 0.0);
        w.order_creatures(None);
        until_hurt(&mut w, 60 * 20);
        let from = w.body_pos();
        let mut up = 0.0f64;
        let mut far = 0.0f64;
        for _ in 0..90 {
            run(&mut w, 1);
            let at = w.body_pos();
            let off = w.query().sample(&at).unwrap() * w.params.r_meters;
            assert!(off > 0.5, "thrown into the wood: {off}");
            up = up.max(off);
            far = far.max(at.dist(&from) * w.params.r_meters);
        }
        assert!(up > 1.2 && far > 3.0, "thrown {far} m, {up} m up");
        assert!(far < 25.0, "thrown {far} m");
        run(&mut w, 60);
        assert!(!w.creatures.walkers[&e].flies(), "it rests on its feet");
    }

    /// The hop is about as high on a twig, whose pull is soon behind you.
    #[test]
    fn the_throw_is_no_trip_into_space() {
        for r in [1.0, 3.0, 40.0] {
            let mut w = small_branch(r);
            w.throw([1.0, 0.0, 0.0], 9.0);
            let mut up = 0.0f64;
            for tick in 0.. {
                run(&mut w, 1);
                let off = w.query().sample(&w.body_pos()).unwrap() * w.params.r_meters;
                up = up.max(off);
                if tick > 10 && w.player.grounded {
                    break;
                }
                assert!(tick < 60 * 10, "r = {r}: {off} m up after 10 s");
            }
            assert!(up > 1.4 && up < 15.0, "r = {r}: {up} m up");
        }
    }

    /// You can't get rid of it by walking on.
    #[test]
    fn the_beetle_catches_up_with_a_walker() {
        let mut w = small_branch(40.0);
        let e = creature(&mut w, KIND_BEETLE);
        put(&mut w, e, 40.0, -12.0, 0.0);
        w.order_creatures(None);
        let on = FrameInput {
            player: Input {
                forward: 1.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut most = 0.0f64;
        for _ in 0..60 * 25 {
            w.update(TICK_S, &on);
            w.sync_streamer();
            most = most.max(w.creatures.walkers[&e].speed());
            if w.body_health() != Some(100.0) {
                return;
            }
        }
        panic!("not hit in 25 s; its fastest was {most} m/s");
    }

    /// However high it met you, it comes down and rests.
    #[test]
    fn the_beetle_rests_on_its_feet() {
        let mut w = small_branch(40.0);
        let e = creature(&mut w, KIND_BEETLE);
        put(&mut w, e, 40.0, 14.0, 0.0);
        // you hover 10 m up
        w.player.mode = Mode::Fly;
        let up = crate::lorentz::boost([0.0, 1.0, 0.0], 10.0 / w.params.r_meters);
        w.player.frame = w.player.frame.mul(&up);
        w.order_creatures(None);
        until_hurt(&mut w, 60 * 20);
        let mut stood = 0;
        for _ in 0..60 * 8 {
            run(&mut w, 1);
            stood += !w.creatures.walkers[&e].flies() as usize;
        }
        assert!(stood > 90, "on its feet for {stood} ticks of 480");
    }

    /// Where the ground was dug it knows how high it is, too: once it climbed away for
    /// ever there, and you were ever farther below.
    #[test]
    fn a_dug_branch_does_not_send_it_up() {
        let mut w = small_branch(8.0);
        let r_m = w.params.r_meters;
        let mut f = w.stand_ahead(0.0, 0.0).unwrap();
        f.step([0.0, 0.0, 9.0]);
        let hole = w.stand(&f).unwrap().anchor.pos();
        w.push_edit(&hole, 2.0 / r_m, true);
        run(&mut w, 120);
        let e = creature(&mut w, KIND_BEETLE);
        put(&mut w, e, 8.0, 3.0, 3.1);
        w.order_creatures(None);
        let mut far = 0.0f64;
        for _ in 0..60 * 30 {
            run(&mut w, 1);
            if w.body_health() != Some(100.0) {
                return;
            }
            far = far.max(gap(&w, e));
        }
        panic!("not hit in 30 s; it was up to {far} m away");
    }

    /// Whoever walks across its way is missed.
    #[test]
    fn a_charge_can_be_dodged() {
        let mut w = small_branch(40.0);
        let e = creature(&mut w, KIND_BEETLE);
        put(&mut w, e, 40.0, 14.0, 0.0);
        w.order_creatures(None);
        run(&mut w, 1);
        let mut fast = 0;
        for _ in 0..60 * 12 {
            // stand still until it comes, then run aside
            let charging = w.creatures.walkers[&e].speed() > 7.0;
            fast += charging as u32;
            let aside = FrameInput {
                player: Input {
                    right: charging as u32 as f64,
                    sprint: true,
                    ..Default::default()
                },
                ..Default::default()
            };
            w.update(TICK_S, &aside);
            w.sync_streamer();
            if fast > 0 && !charging {
                break;
            }
        }
        assert!(fast > 30, "it never charged");
        assert_eq!(w.body_health(), Some(100.0));
    }

    /// Tougher ones take more bolts.
    #[test]
    fn they_take_their_number_of_bolts() {
        for (kind, bolts) in [(KIND_SPIDER, 3), (KIND_CENTIPEDE, 4), (KIND_BEETLE, 5)] {
            let mut w = small_branch(3.0);
            let e = creature(&mut w, kind);
            for n in 1..=bolts {
                assert!(w.engine.store.alive(e), "{kind} died of {} bolts", n - 1);
                w.hurt(e, 40.0);
            }
            assert!(!w.engine.store.alive(e), "{kind} survived {bolts} bolts");
        }
    }

    /// Among the trees all kinds turn up in time.
    #[test]
    fn every_kind_comes_by_itself() {
        let mut w = World::new(WorldParams {
            view: 1.0,
            voxel_range: 0.2,
            voxel_m: 1.0,
            ..WorldParams::default()
        });
        w.wait_for_ground(Duration::from_secs(60));
        run(&mut w, 60);
        w.wild = true;
        w.order_creatures(Some(Order::default()));
        let mut seen = std::collections::BTreeSet::new();
        // nobody waits 20 s for each here
        for _ in 0..1500 {
            w.engine.now += 60;
            w.fights.come_now();
            run(&mut w, 1);
            for c in w.creatures().collect::<Vec<_>>() {
                seen.insert(c.kind);
                w.remove_creature(c.entity);
            }
            if seen.len() == KINDS.iter().filter(|k| k.wild > 0.0).count() {
                return;
            }
        }
        panic!("only {seen:?} came");
    }

    /// Two of a kind and one of another: each has its own mind and gait.
    #[test]
    fn kinds_live_side_by_side() {
        let mut w = small_branch(3.0);
        spider(&mut w);
        creature(&mut w, KIND_CENTIPEDE);
        creature(&mut w, KIND_BEETLE);
        w.order_creatures(None);
        run(&mut w, 120);
        let mut legs: Vec<_> = w.creatures().map(|c| (c.kind, c.feet.len())).collect();
        legs.sort();
        let want = [(KIND_SPIDER, 8), (KIND_CENTIPEDE, 24), (KIND_BEETLE, 6)];
        assert_eq!(legs, want);
        let e = w.drain_events();
        let failed = |e: &&Event| matches!(e, Event::ScriptFailed { .. });
        assert!(!e.iter().any(|e| failed(&e)), "{e:?}");
    }
}
