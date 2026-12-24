//! Creatures: entities that walk. The store knows where they are; this keeps how they
//! stand, and moves the active ones on every tick.

use super::*;
use h3_engine::query::TerrainQuery;
use h3_sim::walker::{FootState, Gait, Order, Walker};
use h3_space::local::LocalFrame;
use std::collections::BTreeMap;

/// The entity kind of a spider.
pub const KIND_SPIDER: u32 = 2;

/// The kind called `name`: a number, or the name of a creature.
pub fn kind_named(name: &str) -> Option<u32> {
    match name {
        "spider" => Some(KIND_SPIDER),
        _ => name.parse().ok(),
    }
}

pub(super) struct Creatures {
    /// How each one stands. One whose ground isn't loaded yet has no entry.
    pub(super) walkers: BTreeMap<Entity, Walker>,
    gait: Gait,
    /// Where loaded ones stood: they stand there again once the ground is known.
    waiting: BTreeMap<Entity, LocalFrame>,
    /// What all of them are told to do.
    order: Order,
}

impl Default for Creatures {
    fn default() -> Creatures {
        Creatures {
            walkers: BTreeMap::new(),
            waiting: BTreeMap::new(),
            gait: Gait::spider(),
            order: Order::default(),
        }
    }
}

impl Creatures {
    /// Where each one stands, or will once its ground is known.
    pub(super) fn places(&self) -> impl Iterator<Item = (Entity, Frame)> + '_ {
        let standing = self.walkers.iter().map(|(&e, w)| (e, w.frame.anchor));
        standing.chain(self.waiting.iter().map(|(&e, f)| (e, f.anchor)))
    }

    /// Put loaded creatures where they stood.
    pub(super) fn set_down(&mut self, at: impl Iterator<Item = (Entity, LocalFrame)>) {
        self.walkers.clear();
        self.waiting = at.collect();
    }
}

/// A creature as it is on screen.
pub struct Shown {
    pub entity: Entity,
    pub kind: u32,
    /// Its body: metres, y up, −z ahead, the origin on the ground.
    pub frame: LocalFrame,
    /// m/s.
    pub speed: f64,
    /// The feet in the frame's metres, and what they are doing.
    pub feet: Vec<([f64; 3], FootState)>,
}

impl World {
    /// Tell every creature where to go.
    pub fn order_creatures(&mut self, order: Order) {
        self.creatures.order = order;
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
            })
        })
    }

    /// One tick of every creature.
    pub(super) fn tick_creatures(&mut self) {
        let mut all = std::mem::take(&mut self.creatures);
        let store = &self.engine.store;
        all.walkers.retain(|&e, _| store.alive(e));
        all.waiting.retain(|&e, _| store.alive(e));
        for (&e, w) in &mut all.walkers {
            if !store.is_active(e) {
                w.hold_still();
            }
        }
        let mut active = vec![];
        store.each_active(|e, at| {
            if store.kind(e) == Some(KIND_SPIDER) {
                active.push((e, at));
            }
        });
        let r_m = self.params.r_meters;
        let mut moved = vec![];
        if !active.is_empty() {
            let ground = Ground(self.field());
            for (e, at) in active {
                match all.walkers.get_mut(&e) {
                    Some(w) => {
                        w.set_scale(r_m);
                        w.tick(&all.gait, &ground, all.order, TICK_S);
                    }
                    None => {
                        let w = match all.waiting.get(&e) {
                            Some(f) => Walker::stand(&all.gait, &ground, *f),
                            None => settle(&all.gait, &ground, at, r_m),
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
        self.creatures = all;
    }

    /// Remove every creature: a new world has none.
    pub(super) fn drop_creatures(&mut self) {
        let mut all = vec![];
        let store = &self.engine.store;
        store.each(&mut |e| {
            if store.kind(e) == Some(KIND_SPIDER) {
                all.push(e);
            }
        });
        for e in all {
            self.engine.store.despawn(e);
            self.engine.spatial.remove(e);
        }
        self.creatures.set_down(std::iter::empty());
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

#[cfg(test)]
pub(super) mod tests {
    use super::*;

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

    pub fn spider(w: &mut World) -> Entity {
        let at = w.stand_ahead(3.0, 0.0).expect("ground ahead").anchor.pos();
        w.enqueue(Command::Spawn {
            kind: KIND_SPIDER,
            at,
        });
        run(w, 2);
        let last = w.creatures().last();
        last.expect("a spider that stands").entity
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
        assert!(from.dist(&place(&w)) * 1000.0 < 0.02, "it stands");
        w.order_creatures(Order {
            ahead: 1.5,
            turn: 0.0,
        });
        run(&mut w, 240);
        let went = from.dist(&place(&w)) * 1000.0;
        assert!(went > 3.0, "it went {went} m");
        // the store, the hash and the walker agree, and it is on the bark
        assert!(w.nearby(&place(&w), 1e-3).contains(&e));
        let off = w.query().sample(&place(&w)).unwrap() * 1000.0;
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

    /// Out of range it stops where it is, on screen too; back in range it walks on.
    #[test]
    fn a_far_spider_sleeps_and_walks_on_later() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        w.order_creatures(Order {
            ahead: 1.5,
            turn: 0.0,
        });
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
        let went = asleep.dist(&w.engine.store.pos(e).unwrap()) * 1000.0;
        assert!(went > 1.0, "it went on {went} m");
    }

    #[test]
    fn creatures_walk_the_same_at_every_frame_rate() {
        let end = |fps: f64| {
            let mut w = small_branch(3.0);
            // the drop to the ground is over; from here on every tick is the same
            spider(&mut w);
            w.order_creatures(Order {
                ahead: 2.0,
                turn: 0.3,
            });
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
