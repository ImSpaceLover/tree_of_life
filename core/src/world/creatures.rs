//! Creatures: entities that walk. The store knows where they are; this keeps how they
//! stand, and moves the active ones on every tick.

use super::*;
use h3_engine::query::TerrainQuery;
use h3_sim::walker::{FootState, Gait, Order, Walker};
use h3_space::local::LocalFrame;
use std::collections::BTreeMap;

/// The fastest a creature can be told to go (m/s) and turn (rad/s), on foot and in the
/// air, and to climb there (m/s).
pub const MAX_AHEAD: f64 = 6.0;
pub const MAX_FLY: f64 = 12.0;
pub const MAX_TURN: f64 = 3.0;
pub const MAX_CLIMB: f64 = 6.0;

pub(super) struct Creatures {
    /// How each one stands. One whose ground isn't loaded yet has no entry.
    pub(super) walkers: BTreeMap<Entity, Walker>,
    /// How each kind walks, in the order of `KINDS`.
    gaits: Vec<Gait>,
    lift: BTreeMap<Entity, f64>,
    /// Where the parts of loaded ones stood: they stand there again once the ground is
    /// known.
    waiting: BTreeMap<Entity, Vec<LocalFrame>>,
    /// What all of them are told to do, instead of what they want.
    order: Option<Order>,
}

impl Default for Creatures {
    fn default() -> Creatures {
        Creatures {
            walkers: BTreeMap::new(),
            waiting: BTreeMap::new(),
            gaits: Kind::gaits(),
            lift: Default::default(),
            order: None,
        }
    }
}

impl Creatures {
    /// How this kind walks.
    pub(super) fn gait(&self, kind: &Kind) -> &Gait {
        &self.gaits[kind.index()]
    }

    /// Where the parts of each one are, or will be once its ground is known.
    pub(super) fn places(&self) -> impl Iterator<Item = (Entity, Vec<Frame>)> + '_ {
        let standing = self.walkers.iter();
        let standing = standing.map(|(&e, w)| (e, w.body().map(|f| f.anchor).collect()));
        let waiting = self.waiting.iter();
        standing.chain(waiting.map(|(&e, b)| (e, b.iter().map(|f| f.anchor).collect())))
    }

    /// Put loaded creatures where they stood.
    pub(super) fn set_down(&mut self, at: impl Iterator<Item = (Entity, Vec<LocalFrame>)>) {
        self.walkers.clear();
        self.waiting = at.collect();
    }
}

/// A creature as it is on screen.
#[derive(Debug)]
pub struct Shown {
    pub entity: Entity,
    pub kind: u32,
    /// Its body: metres, y up, −z ahead, the origin on the ground.
    pub frame: LocalFrame,
    /// m/s.
    pub speed: f64,
    /// The feet in the frame's metres, and what they are doing.
    pub feet: Vec<([f64; 3], FootState)>,
    /// The parts of a long body behind the first.
    pub tail: Vec<LocalFrame>,
    /// Whether it is in the air by its own will.
    pub flies: bool,
}

impl World {
    /// Tell every creature where to go; None lets them decide again.
    pub fn order_creatures(&mut self, order: Option<Order>) {
        self.creatures.order = order;
    }

    /// How a kind of creature walks.
    pub fn gait(&self, kind: u32) -> Option<&Gait> {
        Kind::of(kind).map(|k| self.creatures.gait(k))
    }

    /// Every creature that stands somewhere, as of now: between its last tick and this.
    pub fn creatures(&self) -> impl Iterator<Item = Shown> + '_ {
        let k = self.engine.clock.phase();
        self.creatures.walkers.iter().filter_map(move |(&e, w)| {
            let kind = self.engine.store.kind(e)?;
            let (frame, feet) = w.shown(k);
            let states = w.feet().map(|f| f.1);
            Some(Shown {
                entity: e,
                kind,
                frame,
                speed: w.speed(),
                feet: feet.into_iter().zip(states).collect(),
                tail: w.shown_tail(k).collect(),
                flies: w.flies(),
            })
        })
    }

    /// One tick of every creature.
    pub(super) fn tick_creatures(&mut self) {
        let mut all = std::mem::take(&mut self.creatures);
        let store = &self.engine.store;
        let mut minds = std::mem::take(&mut self.minds);
        all.walkers.retain(|&e, _| {
            let alive = store.alive(e);
            if !alive {
                minds.forget(e);
            }
            alive
        });
        all.waiting.retain(|&e, _| store.alive(e));
        for (&e, w) in &mut all.walkers {
            if !store.is_active(e) {
                w.hold_still();
            }
        }
        let mut active = vec![];
        store.each_active(|e, at| {
            if let Some(kind) = store.kind(e).and_then(Kind::of) {
                active.push((e, at, kind));
            }
        });
        let r_m = self.params.r_meters;
        let now = self.engine.now;
        let survival = self.survival.as_ref();
        let mut fell = vec![];
        let mut moved = vec![];
        let mut errors = vec![];
        let mut bites = vec![];
        if !active.is_empty() {
            let ground = Ground(self.field());
            all.lift.retain(|e, _| self.engine.store.is_active(*e));
            for (e, at, kind) in active {
                let gait = &all.gaits[kind.index()];
                match all.walkers.get_mut(&e) {
                    Some(w) => {
                        w.set_scale(r_m);
                        if let Some(s) = survival {
                            use survival::wand::Spell;
                            let contact = s.magic.contains(Spell::Bind, at, r_m)
                                && ground.sample(&at).is_some_and(|d| d * r_m < 0.35);
                            if !contact && s.magic.contains(Spell::Float, at, r_m) {
                                let g = ground.gravity(&at);
                                let a =
                                    [0, 1, 2].map(|i| -mdot(&g, &w.frame.anchor.m.col(i)) * r_m);
                                let magnitude = a.iter().map(|x| x * x).sum::<f64>().sqrt();
                                let speed = all.lift.entry(e).or_default();
                                *speed = (*speed + magnitude * TICK_S).min(MAX_FLY);
                                let mut v = a.map(|x| x * *speed / magnitude.max(1e-8));
                                if let Some(push) = s.shoved.get(&e).filter(|p| p.until > now) {
                                    for i in 0..3 {
                                        v[i] += push.by[i]
                                    }
                                }
                                shift(w, gait, &ground, v);
                                moved.push((e, w.frame.anchor.pos()));
                                continue;
                            }
                            all.lift.remove(&e);
                            if let Some(mut shove) = s.shoved.get(&e).copied() {
                                if contact {
                                    shove.by[1] = 0.;
                                }
                                if now >= shove.until {
                                    let gliding =
                                        s.gliding.get(&e).is_some_and(|&until| now < until);
                                    fell.push((e, if gliding { 0. } else { shove.hurts }));
                                } else {
                                    shift(w, gait, &ground, shove.by);
                                    moved.push((e, w.frame.anchor.pos()));
                                    continue;
                                }
                            }
                            if s.tied.contains_key(&e) {
                                w.tick(gait, &ground, Order::default(), TICK_S);
                                moved.push((e, w.frame.anchor.pos()));
                                continue;
                            }
                        }
                        let order = all.order.unwrap_or_else(|| {
                            let sense = || self.senses(e, w);
                            let (order, bite, error) = minds.order(e, kind, now, sense);
                            errors.extend(error);
                            if bite {
                                bites.push(e);
                            }
                            order
                        });
                        let order = match gait.wings {
                            Some(_) => order,
                            None => {
                                Order::walk(order.ahead.clamp(-MAX_AHEAD, MAX_AHEAD), order.turn)
                            }
                        };
                        let order = self.shy_of_heat(w, kind, order);
                        w.tick(gait, &ground, order, TICK_S);
                    }
                    None => {
                        let w = match all.waiting.get(&e) {
                            Some(body) => Walker::stand_as(gait, &ground, body),
                            None => settle(gait, &ground, at, r_m),
                        };
                        let Some(w) = w else { continue };
                        all.waiting.remove(&e);
                        all.walkers.insert(e, w);
                    }
                }
                moved.push((e, all.walkers[&e].frame.anchor.pos()));
            }
        }
        for (e, at) in moved {
            self.engine.store.set_pos(e, at);
            self.engine.spatial.move_to(e, at);
        }
        for error in errors {
            self.engine.bus.push(Event::ScriptFailed { error });
        }
        self.creatures = all;
        self.minds = minds;
        for (e, hurts) in fell {
            if let Some(s) = &mut self.survival {
                s.shoved.remove(&e);
            }
            if hurts > 0.0 {
                self.hurt(e, hurts);
            }
        }
        for e in bites {
            self.bite(e);
        }
    }

    /// Take a creature out of the world without a word: it did not die.
    pub(super) fn remove_creature(&mut self, e: Entity) {
        self.minds.forget(e);
        self.creatures.walkers.remove(&e);
        self.creatures.waiting.remove(&e);
        self.engine.store.despawn(e);
        self.engine.spatial.remove(e);
    }

    /// Remove every creature: a new world has none.
    pub(super) fn drop_creatures(&mut self) {
        let mut all = vec![];
        let store = &self.engine.store;
        store.each(&mut |e| {
            if store.kind(e).and_then(Kind::of).is_some() {
                all.push(e);
            }
        });
        for e in all {
            self.remove_creature(e);
        }
    }
}

/// Something moves a creature `by` (m/s, in its own axes), but not into the wood.
fn shift(w: &mut Walker, gait: &Gait, q: &Ground<'_>, by: [f64; 3]) {
    let step = by.map(|x| x * TICK_S);
    let r_m = w.frame.r_meters;
    let clear = |step: [f64; 3]| {
        let at = w.frame.to_h([step[0], step[1] + 0.5, step[2]]);
        q.sample(&at).is_some_and(|d| d * r_m > 0.35)
    };
    let up = [0.0, step[1], 0.0];
    if clear(step) {
        w.carry(gait, step);
    } else if clear(up) {
        w.carry(gait, up);
    } else {
        w.hold_still();
    }
}

/// A creature that has just appeared at `at`, put on the ground there. None where
/// there is no ground, or none loaded yet.
fn settle(gait: &Gait, q: &Ground<'_>, at: Position, r_m: f64) -> Option<Walker> {
    let up = scale(&q.gravity(&at), -1.0);
    // it has to look somewhere: along the chart's u axis is as good as any
    let ahead = complete_basis(&at.p, &[])[0];
    let f = LocalFrame::upright(at, &up, &ahead, r_m);
    Walker::stand(gait, q, placing::stand_on(q, &f)?)
}

pub mod probes {
    use super::*;

    /// Every kind of creature walks along, across and slantwise round branches of 1, 3 and
    /// 220 m and the default world's trunk, half a minute each. `gait.failed` counts what
    /// must never happen: a planted foot that slides, a leg pulled longer than it is, a
    /// creature that halts.
    pub fn gait() -> Vec<(String, f64)> {
        const TICKS: usize = 1800;
        // a tenth of a second: nobody sees that a foot was late
        const LONGEST_HALT: usize = 6;
        let mut out = vec![];
        let mut failed = 0;
        let grounds = [Some(1.0), Some(3.0), Some(220.0), None];
        let kinds = [
            (KIND_SPIDER, 2.0),
            (KIND_CENTIPEDE, 3.0),
            (KIND_BEETLE, 1.4),
            (KIND_THREADLING, 1.5),
            (KIND_WEAVER, 1.8),
            (KIND_FEEDER, 0.45),
            (KIND_MAYFLY, 0.9),
        ];
        let mut all = vec![];
        for (kind, speed) in kinds {
            let name = Kind::of(kind).expect("a creature").name;
            let walks = std::thread::scope(|s| {
                let runs = grounds.map(|g| s.spawn(move || walks(kind, g, TICKS, speed)));
                runs.map(|r| r.join().expect("a walk"))
            });
            all.extend(grounds.into_iter().zip(walks).map(|(g, w)| (name, g, w)));
        }
        for (kind, ground, w) in all {
            let name = ground.map_or("trunk".into(), |r| format!("{r}m"));
            let name = format!("{kind}.{name}");
            failed += (w.slide_m > 1e-3) as u32
                + (w.stretch > 1.0) as u32
                + (w.least_went < 0.3) as u32
                + (w.halt > LONGEST_HALT) as u32;
            for (k, v) in [
                ("slide_mm", w.slide_m * 1000.0),
                ("stretch", w.stretch),
                ("least_pace", w.least_went),
                ("waited_ticks", w.waited as f64),
                ("longest_halt_ticks", w.halt as f64),
                ("us_per_tick", w.micros),
            ] {
                out.push((format!("{name}.{k}"), v));
            }
        }
        out.push(("failed".into(), failed as f64));
        out
    }

    #[derive(Default)]
    struct Walks {
        /// The furthest (m) a planted foot got from where it was put; distances are
        /// only good to 0.1 mm.
        slide_m: f64,
        /// The longest a planted leg was, as a share of its length.
        stretch: f64,
        /// The least share of the ordered way that a walk covered.
        least_went: f64,
        /// Ticks spent waiting for the feet or for ground, and the most of them in a row.
        waited: usize,
        halt: usize,
        /// Per tick, on average.
        micros: f64,
    }

    fn walks(kind: u32, radius_m: Option<f64>, ticks: usize, speed: f64) -> Walks {
        let mut w = World::new(WorldParams {
            view: 1.0,
            voxel_range: 0.2,
            voxel_m: 0.5,
            ..WorldParams::default()
        });
        if radius_m.is_some() {
            w.enter_world(TestWorld::Cylinder, radius_m);
        }
        let mut res = Walks {
            least_went: f64::INFINITY,
            ..Default::default()
        };
        let mut took = Duration::ZERO;
        for heading in [0.0, 0.8, std::f64::consts::FRAC_PI_2] {
            w.respawn();
            w.wait_for_ground(Duration::from_secs(30));
            for _ in 0..1200 {
                w.update(TICK_S, &FrameInput::default());
                if w.player.grounded {
                    break;
                }
            }
            let mut start = w.stand_ahead(0.0, 0.0).expect("ground at the spawn");
            start.turn(heading);
            let e = w.engine.store.spawn(kind, start.anchor.pos());
            w.engine.spatial.insert(e, start.anchor.pos());
            // that is decided on a tick, and here only creatures get any
            w.engine.store.set_active(e, true);
            w.creatures.set_down(std::iter::once((e, vec![start])));
            w.order_creatures(Some(Order::walk(speed, 0.0)));
            let mut planted: Vec<Option<Position>> = vec![];
            let mut went = 0.0;
            let mut halt = 0;
            for tick in 0..ticks {
                if tick % 60 == 0 {
                    // the ground is loaded round you: stay with it
                    let at = w.engine.store.pos(e).expect("the creature");
                    w.teleport_to(at);
                    w.wait_for_ground(Duration::from_secs(30));
                    w.update(0.0, &FrameInput::default());
                }
                let t0 = Instant::now();
                w.tick_creatures();
                took += t0.elapsed();
                let gait = w.gait(kind).expect("a creature");
                let walker = w.creatures.walkers.get(&e);
                let waits = tick > 0 && walker.is_none_or(|w| w.speed() == 0.0);
                halt = if waits { halt + 1 } else { 0 };
                res.waited += waits as usize;
                res.halt = res.halt.max(halt);
                let Some(walker) = walker else { continue };
                went += walker.speed() * TICK_S;
                planted.resize(gait.legs.len(), None);
                for ((at, state), (leg, put)) in
                    walker.feet().zip(gait.legs.iter().zip(&mut planted))
                {
                    if state != FootState::Planted {
                        *put = None;
                        continue;
                    }
                    let put = put.get_or_insert(at);
                    let r_m = walker.frame.r_meters;
                    res.slide_m = res.slide_m.max(put.dist(&at) * r_m);
                    let part = walker.body().nth(leg.segment).expect("its part");
                    let p = part.to_m(&at);
                    let long = (0..3).map(|i| (p[i] - leg.hip[i]).powi(2)).sum::<f64>();
                    res.stretch = res.stretch.max(long.sqrt() / leg.length);
                }
            }
            res.least_went = res.least_went.min(went / (speed * ticks as f64 * TICK_S));
            w.drop_creatures();
        }
        res.micros = took.as_secs_f64() * 1e6 / (3 * ticks) as f64;
        res
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use h3_engine::query::{dir_of, Probe};

    pub fn small_branch(radius_m: f64) -> World {
        let mut w = World::new(WorldParams {
            view: 1.5,
            voxel_range: 0.3,
            voxel_m: 0.5,
            ..WorldParams::default()
        });
        w.enter_world(TestWorld::Cylinder, Some(radius_m));
        let f = FrameInput::default();
        for _ in 0..1200 {
            w.update(TICK_S, &f);
            w.sync_streamer();
            if w.player.grounded {
                break;
            }
        }
        assert!(w.player.grounded);
        w
    }

    /// A spider ahead of you, told to stand still.
    pub fn spider(w: &mut World) -> Entity {
        creature(w, KIND_SPIDER)
    }

    /// Any creature ahead of you, told to stand still.
    pub fn creature(w: &mut World, kind: u32) -> Entity {
        w.order_creatures(Some(Order::default()));
        let at = w.stand_ahead(3.0, 0.0).expect("ground ahead").anchor.pos();
        w.enqueue(Command::Spawn { kind, at });
        run(w, 2);
        let last = w.creatures().last();
        last.expect("a creature that stands").entity
    }

    /// Put the only creature somewhere else: `ahead` metres on, `round` radians round a
    /// branch of `radius` metres that you stand on top of.
    pub fn put(w: &mut World, e: Entity, radius: f64, ahead: f64, round: f64) {
        let mut f = w.stand_ahead(0.0, 0.0).unwrap();
        for _ in 0..40 {
            f.step([0.0, 0.0, -ahead / 40.0]);
            f = w.stand(&f).unwrap();
        }
        f.turn(std::f64::consts::FRAC_PI_2);
        for _ in 0..40 {
            f.step([0.0, 0.0, -radius * round / 40.0]);
            f = w.stand(&f).unwrap();
        }
        w.creatures.set_down(std::iter::once((e, vec![f])));
        w.engine.store.set_pos(e, f.anchor.pos());
        w.engine.spatial.move_to(e, f.anchor.pos());
    }

    pub fn run(w: &mut World, ticks: usize) {
        let f = FrameInput::default();
        for _ in 0..ticks {
            w.update(TICK_S, &f);
            w.sync_streamer();
        }
    }

    #[test]
    fn a_spider_stands_and_walks_when_told_to() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        let place = |w: &World| w.engine.store.pos(e).unwrap();
        run(&mut w, 60);
        let from = place(&w);
        run(&mut w, 60);
        assert!(
            from.dist(&place(&w)) * w.params.r_meters < 0.02,
            "it stands"
        );
        w.order_creatures(Some(Order::walk(1.5, 0.0)));
        run(&mut w, 240);
        let went = from.dist(&place(&w)) * w.params.r_meters;
        assert!(went > 3.0, "it went {went} m");
        // the store, the hash and the walker agree, and it is on the bark
        assert!(w.nearby(&place(&w), 1e-3).contains(&e));
        let off = w.query().sample(&place(&w)).unwrap() * w.params.r_meters;
        assert!(off.abs() < 0.2, "{off} m off the bark");
        let shown = w.creatures().next().unwrap();
        assert!(shown.speed > 1.0);
        assert_eq!(shown.feet.len(), 8);
        // gone is gone
        w.enqueue(Command::Despawn { e });
        run(&mut w, 1);
        assert_eq!(w.creatures().count(), 0);
        assert!(w.creatures.walkers.is_empty());
    }

    /// Dig (or fill) `times` at the same place, `ahead` metres in front of `from`.
    fn scoops(w: &mut World, from: &LocalFrame, ahead: f64, dig: bool, times: usize) {
        let r_m = w.params.r_meters;
        let (over, on) = (
            from.to_h([0.0, 10.0, -ahead]),
            from.to_h([0.0, 0.0, -ahead]),
        );
        let down = dir_of(&over.p, &toward(&over.p, &on.in_chart(over.cell)));
        for _ in 0..times {
            let Probe::Hit { point, .. } = w.query().probe(over, down, 60.0 / r_m) else {
                panic!("nothing to dig");
            };
            w.push_edit(&point, 3.0 / r_m, dig);
            run(w, 2);
        }
    }

    /// Pits and hills, ahead of it and made right under it: a spider walks on through all
    /// of them at its usual pace, feet on the ground.
    #[test]
    fn a_spider_walks_over_dug_and_filled_ground() {
        let cases = [
            (6.0, true, 6),
            (6.0, true, 30),
            (6.0, false, 6),
            (6.0, false, 20),
            (3.0, true, 20),
            (3.0, false, 20),
        ];
        let walk = |(ahead, dig, times): (f64, bool, usize)| {
            let what = format!("{times} scoops at {ahead} m, dig: {dig}");
            let mut w = World::new(WorldParams {
                view: 1.0,
                voxel_range: 0.25,
                voxel_m: 1.0,
                ..WorldParams::default()
            });
            w.enter_world(TestWorld::Cylinder, Some(40.0));
            w.wait_for_ground(Duration::from_secs(30));
            for _ in 0..1200 {
                run(&mut w, 1);
                if w.player.grounded {
                    break;
                }
            }
            let start = w.stand_ahead(0.0, 0.0).expect("ground");
            spider(&mut w);
            scoops(&mut w, &start, ahead, dig, times);
            run(&mut w, 60);
            w.order_creatures(Some(Order::walk(2.0, 0.0)));
            let (mut went, mut standing) = (0.0, 0);
            const TICKS: usize = 480;
            for _ in 0..TICKS {
                run(&mut w, 1);
                let s = w.creatures().next().expect("the spider");
                went += s.speed * TICK_S;
                let held = |f: &&([f64; 3], FootState)| f.1 == FootState::Planted;
                standing += s.feet.iter().filter(held).count();
                let off = w.query().sample(&s.frame.anchor.pos()).expect("ground");
                assert!(
                    (off * w.params.r_meters).abs() < 0.5,
                    "{what}: off the ground"
                );
            }
            let most = 2.0 * TICKS as f64 * TICK_S;
            assert!(went > 0.75 * most, "{what}: it went {went} of {most} m");
            let feet = standing as f64 / TICKS as f64;
            assert!(feet > 3.0, "{what}: {feet} feet on the ground on average");
        };
        std::thread::scope(|s| {
            for c in cases {
                s.spawn(move || walk(c));
            }
        });
    }

    /// Ground dug and filled all over, as after an hour of play: spiders walking about on
    /// it never stop for good.
    #[test]
    fn spiders_never_freeze_on_ground_dug_all_over() {
        let walk = |seed: u64| {
            let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let mut dice = move || {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 11) as f64 / (1u64 << 53) as f64
            };
            let mut w = World::new(WorldParams {
                view: 1.0,
                voxel_range: 0.25,
                voxel_m: 1.0,
                ..WorldParams::default()
            });
            w.enter_world(TestWorld::Cylinder, Some([3.0, 40.0][seed as usize % 2]));
            w.wait_for_ground(Duration::from_secs(30));
            for _ in 0..1200 {
                run(&mut w, 1);
                if w.player.grounded {
                    break;
                }
            }
            let r_m = w.params.r_meters;
            let start = w.stand_ahead(0.0, 0.0).expect("ground");
            for i in 0..80 {
                let mut f = start;
                f.turn(dice() * std::f64::consts::TAU);
                f.step([0.0, 0.0, -14.0 * dice().sqrt()]);
                // onto the surface, as it is by now
                let off = w.query().sample(&f.anchor.pos()).expect("ground") * r_m;
                f.step([0.0, 1.5 * dice() - 0.75 - off, 0.0]);
                w.push_edit(&f.anchor.pos(), (1.5 + 2.5 * dice()) / r_m, i % 3 != 2);
                run(&mut w, 1);
            }
            run(&mut w, 60);
            for _ in 0..6 {
                if let Some(f) = w.stand_ahead(16.0 * dice() - 8.0, 16.0 * dice() - 8.0) {
                    let (kind, at) = (KIND_SPIDER, f.anchor.pos());
                    w.enqueue(Command::Spawn { kind, at });
                }
            }
            w.order_creatures(Some(Order::walk(2.6, 0.4)));
            run(&mut w, 60);
            let mut all: BTreeMap<Entity, (Position, usize)> = BTreeMap::new();
            for tick in 0..60 * 40 {
                run(&mut w, 1);
                for s in w.creatures() {
                    let at = s.frame.anchor.pos();
                    let (from, still) = all.entry(s.entity).or_insert((at, 0));
                    *still += 1;
                    if at.dist(from) * r_m > 0.05 {
                        (*from, *still) = (at, 0);
                    }
                    assert!(*still < 300, "world {seed}: froze in tick {tick}: {s:?}");
                }
            }
            assert!(all.len() > 2, "world {seed}: only {} spiders", all.len());
        };
        std::thread::scope(|s| {
            // worlds in which a leg at its full length used to hold the body for good
            for seed in [5, 10, 14, 28] {
                s.spawn(move || walk(seed));
            }
        });
    }

    /// Out of range it stops where it is, on screen too; back in range it walks on.
    #[test]
    fn a_far_spider_sleeps_and_walks_on_later() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        w.order_creatures(Some(Order::walk(1.5, 0.0)));
        run(&mut w, 60);
        let home = w.body_pos();
        // 3 R away along the chart's w axis
        let [u, v, z] = to_half(&home.p);
        let mut far = Position::new(home.cell, to_h(u, v, z * 3f64.exp()));
        far.rechart();
        w.teleport_to(far);
        run(&mut w, 5);
        assert!(!w.engine.store.is_active(e));
        let asleep = w.creatures().next().unwrap().frame.anchor.pos();
        for _ in 0..30 {
            w.update(TICK_S / 2.5, &FrameInput::default());
            let now = w.creatures().next().unwrap().frame.anchor.pos();
            assert_eq!(asleep, now, "it twitches in its sleep");
        }
        w.teleport_to(home);
        w.wait_for_ground(Duration::from_secs(30));
        run(&mut w, 120);
        assert!(w.engine.store.is_active(e));
        let went = asleep.dist(&w.engine.store.pos(e).unwrap()) * w.params.r_meters;
        assert!(went > 1.0, "it went on {went} m");
    }

    #[test]
    fn creatures_walk_the_same_at_every_frame_rate() {
        let end = |fps: f64| {
            let mut w = small_branch(3.0);
            // the drop to the ground is over; from here on every tick is the same
            spider(&mut w);
            w.order_creatures(Some(Order::walk(2.0, 0.3)));
            let last = w.engine_tick() + 180;
            while w.engine_tick() < last {
                let left = (last - w.engine_tick()) as f64 - w.engine.clock.phase();
                w.update(
                    (1.0 / fps).min(left * TICK_S + 1e-9),
                    &FrameInput::default(),
                );
                w.sync_streamer();
            }
            (w.fingerprint(), w.engine_tick())
        };
        let runs: Vec<_> = std::thread::scope(|s| {
            let runs = [30.0, 60.0, 100.0].map(|fps| s.spawn(move || end(fps)));
            runs.map(|r| r.join().unwrap()).into()
        });
        assert_eq!(runs[0], runs[1]);
        assert_eq!(runs[1], runs[2]);
    }

    #[test]
    fn a_new_world_has_no_old_creatures() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        w.enter_world(TestWorld::Cylinder, Some(5.0));
        assert_eq!(w.creatures().count(), 0);
        assert!(!w.engine.store.alive(e));
    }
}
