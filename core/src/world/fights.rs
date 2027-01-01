//! Fights: what hurts and heals, the bolts you cast, the spiders that come by themselves
//! and the beacon you come back to. All of it happens on the tick.

use super::lights::{Glow, Source, LAMP_RANGE_M};
use super::survival::magic::{Anchor, Cord};
use super::survival::{wand::From as Origin, web::Numbers};
use super::*;
use h3_engine::query::{dir_of, Probe, TerrainQuery};
use h3_sim::walker::Walker;
use h3_space::local::LocalFrame;
use std::collections::{BTreeMap, BTreeSet};

/// The one program there is for [`Command::Cast`]: a bolt.
pub const BOLT: u64 = 1;

/// Something that throws you also lifts you: by this share of the push.
const LIFT: f64 = 0.45;
/// You heal this much a second, once nothing has hurt you for so many ticks.
const HEAL: f64 = 5.0;
const HEAL_AFTER: u64 = 300;
/// Ticks for which nothing bites you after you came back.
const GRACE: u64 = 180;

/// A bolt: what it takes, metres a second, how far it goes, and the ticks between two.
const BOLT_DAMAGE: f64 = 40.0;
const BOLT_SPEED: f64 = 60.0;
const BOLT_RANGE_M: f64 = 90.0;
const BOLT_EVERY: u64 = 24;
/// It looks what it hits this often (m) on its way.
const BOLT_STEP_M: f64 = 0.25;
/// Where it starts: metres right of, above and behind your eyes.
const BOLT_FROM_M: [f64; 3] = [0.15, -0.2, -0.4];
const BOLT_COLOR: [f32; 3] = [1., 0.48, 0.065];
/// How long (ticks) the place it hit glows, and in what color if that was alive.
const FLASH: u64 = 9;
const HURT_COLOR: [f32; 3] = [1.0, 0.45, 0.3];

/// Wild creatures: a try every so many ticks, how many (and within what distance, m) are
/// enough, how far away they appear and beyond what distance they are forgotten.
const WILD_EVERY: u64 = 1200;
const WILD_RETRY: u64 = 60;
const WILD_ENOUGH: usize = 2;
const WILD_NEAR_M: f64 = 150.0;
const WILD_FROM_M: (f64, f64) = (30.0, 45.0);
const WILD_GONE_M: f64 = 300.0;

/// The beacon: a beam from above your head, when you stand at home, to so many metres up,
/// its radius and color.
const BEAM_M: (f64, f64) = (4.0, 90.0);
const BEAM_RADIUS_M: f64 = 0.15;
const BEAM_COLOR: [f32; 3] = [0.45, 1.0, 0.7];

struct Bolt {
    silk: Option<Anchor>,
    id: u64,
    /// It flies toward −z.
    frame: LocalFrame,
    /// Where it was a tick ago.
    last: Frame,
    /// How far it has come (m).
    went: f64,
    by: Numbers,
    /// None: it is yours. Otherwise what a creature shoots at you.
    shot: Option<&'static super::kinds::Shot>,
}

impl Bolt {
    fn color(&self) -> [f32; 3] {
        if self.silk.is_some() {
            [0.6, 0.92, 1.]
        } else {
            self.shot.map_or(BOLT_COLOR, |s| s.color)
        }
    }
}

struct Flash {
    id: u64,
    frame: LocalFrame,
    until: u64,
    color: [f32; 3],
}

/// What a fight remembers from tick to tick. Only who is wild is saved.
#[derive(Default)]
pub(super) struct Fights {
    bolts: Vec<Bolt>,
    // Combat can occur while Survival is borrowed by a sweep.
    pub(super) sounds: survival::magic::SoundQueue,
    flashes: Vec<Flash>,
    /// Ids of bolts and flashes, for the front end; 0 is the lamp in your hand.
    last_id: u64,
    /// The button is down, or was since the last tick.
    pub(super) casting: bool,
    next_cast: u64,
    /// When each creature may bite again.
    next_bite: BTreeMap<Entity, u64>,
    /// When you may heal, and be bitten.
    heal_at: u64,
    bite_at: u64,
    pub(super) wild: BTreeSet<Entity>,
    /// Where your bolts landed since the last tick, and in whom.
    pub(super) landed: Vec<(u64, Position, V4, Option<Entity>)>,
    /// Silk holds you until then.
    pub(super) bound: u64,
    next_wild: u64,
}

impl Fights {
    /// Nothing going on yet, at `tick`.
    pub(super) fn at(tick: u64) -> Fights {
        Fights {
            heal_at: tick + HEAL_AFTER,
            next_wild: tick + WILD_EVERY,
            ..Default::default()
        }
    }

    /// You have just come (back) into the world.
    pub(super) fn arrived(&mut self, tick: u64) {
        self.bite_at = tick + GRACE;
    }

    /// Don't make the next wild creature wait.
    #[cfg(test)]
    pub(super) fn come_now(&mut self) {
        self.next_wild = 0;
    }

    fn new_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}

/// The beacon standing at home.
pub(super) struct Beacon {
    home: Position,
    foot: Position,
    /// The size it was built for: its mesh is in units of R.
    r_meters: f64,
    id: u64,
}

/// A number in 0..1 that depends on `seed` and `n` alone.
fn chance(seed: u64, n: u64) -> f64 {
    let mut z = seed ^ n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

impl World {
    pub fn drain_sounds(&mut self) -> impl Iterator<Item = (String, Position)> + '_ {
        self.fights.sounds.drain().chain(
            self.survival
                .iter_mut()
                .flat_map(|s| s.magic.sounds.drain()),
        )
    }

    /// Stable source id, whether this is silk, and current position.
    pub fn flying_spells(&self) -> impl Iterator<Item = (u64, bool, Position)> + '_ {
        self.fights
            .bolts
            .iter()
            .filter(|b| b.shot.is_none())
            .map(|b| (b.id, b.silk.is_some(), b.frame.anchor.pos()))
    }

    /// Take `amount` health from `e`, or less if it is tough, with all that follows.
    pub(super) fn hurt(&mut self, e: Entity, amount: f64) {
        let kind = self.engine.store.kind(e).and_then(Kind::of);
        let amount = amount / kind.map_or(1.0, |k| k.tough);
        if e == self.engine.body && amount > 0.0 {
            self.fights.heal_at = self.engine.now + HEAL_AFTER;
        }
        if self.in_tree && amount > 0. && self.engine.store.alive(e) {
            if let Some(body) = self.creatures.walkers.get(&e) {
                self.fights
                    .sounds
                    .emit("creature_hit", body.frame.anchor.pos());
            }
        }
        if self.engine.store.damage(e, amount) {
            if let Some(kind) = kind.filter(|_| self.in_tree) {
                self.leave_organ(e, kind);
            }
            self.engine.spatial.remove(e);
            self.engine.bus.push(Event::Died { e });
            if e == self.engine.body {
                self.body_died();
            }
        }
    }

    /// What a creature that dies leaves behind.
    fn leave_organ(&mut self, e: Entity, kind: &Kind) {
        let at = self.creatures.walkers.get(&e).map(|w| w.frame);
        let what = self.items.kinds.by_id(kind.leaves);
        if let (Some(mut f), Some(what)) = (at, what) {
            f.step([0.0, kind.middle.max(0.5), 0.0]);
            let stack = h3_game::items::Stack::of(what, 1);
            self.lay(items::Lying::new(stack, f));
        }
    }

    /// The creature `e` wants to bite you.
    pub(super) fn bite(&mut self, e: Entity) {
        let now = self.engine.now;
        let ready = self.fights.next_bite.get(&e).is_none_or(|&t| now >= t);
        if self.is_dead() || !ready || now < self.fights.bite_at {
            return;
        }
        let kind = self.engine.store.kind(e).and_then(Kind::of);
        let (Some(w), Some(kind)) = (self.creatures.walkers.get(&e), kind) else {
            return;
        };
        let from = w.frame.to_h([0.0, kind.middle, 0.0]);
        let you = self.body_pos();
        let far = from.dist(&you);
        if far * self.params.r_meters > kind.bite.reach {
            self.shoot(e, kind, from, you, far);
            return;
        }
        // not through wood
        let to = toward(&from.p, &you.in_chart(from.cell));
        let way = Ground(self.field()).probe(from, dir_of(&from.p, &to), far);
        if !matches!(way, Probe::Miss) {
            return;
        }
        self.fights.next_bite.insert(e, now + kind.bite.every);
        if self.in_tree && kind.bite.damage > 0. {
            self.fights
                .sounds
                .emit(format!("attack/{}", kind.template()), from);
        }
        if kind.bite.push > 0.0 {
            let frame = LocalFrame::new(self.body_at(), self.params.r_meters);
            let away = frame.to_m(&from).map(|x| -x);
            self.throw(away, kind.bite.push);
        }
        self.hurt(self.engine.body, kind.bite.damage);
    }

    /// The creature `e` shoots at you, if it can and its turn has come.
    fn shoot(&mut self, e: Entity, kind: &'static Kind, from: Position, you: Position, far: f64) {
        let r_m = self.params.r_meters;
        let Some(shot) = kind.shot.as_ref().filter(|s| far * r_m < s.reach) else {
            return;
        };
        if !self.clear_between(&from, &you) {
            return;
        }
        let up = self.creatures.walkers[&e].frame.dir_to_h([0.0, 1.0, 0.0]);
        let way = toward(&from.p, &you.in_chart(from.cell));
        let frame = LocalFrame::upright(from, &up, &way, r_m);
        self.fights
            .next_bite
            .insert(e, self.engine.now + shot.every);
        let id = self.fights.new_id();
        self.fights.bolts.push(Bolt {
            silk: None,
            id,
            frame,
            last: frame.anchor,
            went: 0.0,
            by: Numbers::default(),
            shot: Some(shot),
        });
    }

    /// Throw your body `way` (in its own axes) and up, by `speed` m/s. What is in the way
    /// stops it as it stops any other step of yours. Where little pulls you back, such as
    /// on a twig, it takes less to throw you as far.
    pub(super) fn throw(&mut self, way: [f64; 3], speed: f64) {
        let flat = way[0].hypot(way[2]);
        let (x, z) = if flat > 1e-6 {
            (way[0] / flat, way[2] / flat)
        } else {
            (0.0, 1.0)
        };
        let by = [x, LIFT, z].map(|v| v * speed / self.params.r_meters);
        let light = (self.player.gravity_ms2 / 9.8).sqrt().clamp(0.2, 1.0);
        for (i, b) in by.into_iter().enumerate() {
            self.player.vel[i] += light * b;
            self.player.fly_vel[i] += b;
        }
    }

    /// Cast a bolt from your eyes. False if you can't, or not yet.
    pub(super) fn sandbox_bolt(&mut self, caster: Entity) -> bool {
        let now = self.engine.now;
        if self.survival.is_some()
            || caster != self.engine.body
            || self.is_dead()
            || now < self.fights.next_cast
        {
            return false;
        }
        self.fights.next_cast = now + BOLT_EVERY;
        self.cast_bolt(&Origin::Wand, &Numbers::default(), None);
        true
    }

    pub(super) fn cast_bolt(
        &mut self,
        origin: &Origin,
        by: &Numbers,
        living: Option<&survival::Survival>,
    ) -> u64 {
        let frame = match *origin {
            Origin::Place { at, way, .. } => {
                let up = complete_basis(&at.p, &[snorm(&way)])[1];
                LocalFrame::upright(at, &up, &way, self.params.r_meters)
            }
            Origin::Wand => self.aim_bolt(BOLT_RANGE_M * by.reach, by.turn, living),
        };
        let id = self.fights.new_id();
        self.fights.bolts.push(Bolt {
            silk: None,
            id,
            frame,
            last: frame.anchor,
            went: 0.,
            by: *by,
            shot: None,
        });
        id
    }

    pub(super) fn cast_silk(
        &mut self,
        origin: &Origin,
        by: &Numbers,
        living: &survival::Survival,
    ) -> u64 {
        let id = self.cast_bolt(origin, by, Some(living));
        let a = match *origin {
            Origin::Wand => Anchor {
                at: self.wand_tip(),
                body: Some(self.engine.body),
            },
            Origin::Place { at, on, .. } => Anchor { at, body: on },
        };
        self.fights.bolts.last_mut().unwrap().silk = Some(a);
        id
    }
    pub fn spell_model(&self, id: u64) -> Option<&'static str> {
        let b = self
            .fights
            .bolts
            .iter()
            .find(|b| b.id == id && b.shot.is_none())?;
        Some(if b.silk.is_some() {
            "spells/spindle"
        } else {
            "spells/sap_dart"
        })
    }

    pub(super) fn bolt_frame(&self, id: u64) -> Option<Frame> {
        self.fights
            .bolts
            .iter()
            .find(|b| b.id == id)
            .map(|b| b.frame.anchor)
    }
    fn aim_bolt(&self, reach: f64, turn: f64, living: Option<&survival::Survival>) -> LocalFrame {
        let r_m = self.params.r_meters;
        let anchor = Frame {
            cell: self.player.cell,
            m: self.player.camera(),
        };
        let eyes = LocalFrame::new(anchor, r_m);
        let ahead = scale(&anchor.m.col(2), -1.0);
        let at = anchor.pos();
        let from = if self.in_tree {
            self.wand_tip()
        } else {
            eyes.to_h(BOLT_FROM_M)
        };
        // Converge from the wand tip onto the nearest solid under the crosshair, however
        // near, as long as it lies beyond the tip (not between a camera behind you and you).
        let sight = Ground(self.field()).probe(at, dir_of(&at.p, &ahead), reach / r_m);
        let tip_depth = -eyes.to_m(&from)[2];
        let to = match sight {
            Probe::Hit { point, .. } if -eyes.to_m(&point)[2] > tip_depth + 0.25 => point,
            _ => eyes.to_h([0.0, 0.0, -reach]),
        };
        let mut to = to;
        if self.in_tree {
            let mut best = at.dist(&to) * r_m;
            if let Some(s) = living {
                for (base, wide, high) in s.growths.hard_near(&at, r_m, best + 2.) {
                    let centre = base.to_h([0., high / 2., 0.]);
                    let [x, y, z] = eyes.to_m(&centre);
                    if z < 0. && -z < best && x.hypot(y) <= wide {
                        best = -z;
                        to = centre;
                    }
                }
            }
            for (&e, b) in &self.creatures.walkers {
                let Some(k) = self.engine.store.kind(e).and_then(Kind::of) else {
                    continue;
                };
                for part in b.body() {
                    let p = part.to_h([0., k.middle, 0.]);
                    let [x, y, z] = eyes.to_m(&p);
                    if z < 0. && -z < best && x.hypot(y) <= k.hit {
                        best = -z;
                        to = p
                    }
                }
            }
        }
        let way = toward(&from.p, &to.in_chart(from.cell));
        // all arms of a Branch leave the tip of the wand
        let way = self.turn_left(&from, way, turn);
        // Keep the aim from the offset tip to the crosshair, including its pitch: `upright`
        // makes forward square to up, so up is the camera's, made square to the aim.
        let way = snorm(&way);
        let camera_up = tangent_at(
            &from.p,
            &chart_map(anchor.cell, from.cell).apply(&anchor.m.col(1)),
        );
        let up = h3_space::lorentz::orth_to(&camera_up, &way);
        let up = if mdot(&up, &up) > 1e-6 {
            up
        } else {
            complete_basis(&from.p, &[way])[1]
        };
        LocalFrame::upright(from, &up, &way, r_m)
    }

    /// One tick of everything that fights but the creatures themselves.
    pub(super) fn tick_fights(&mut self) {
        let now = self.engine.now;
        let store = &self.engine.store;
        self.fights.next_bite.retain(|&e, _| store.alive(e));
        self.fights.wild.retain(|&e| store.alive(e));
        self.fights.flashes.retain(|f| f.until > now);
        self.tick_bolts();
        if !self.is_dead() && now >= self.fights.heal_at {
            let heal = if self.in_tree { 0.0 } else { HEAL };
            self.engine.store.heal(self.engine.body, heal * TICK_S);
        }
        self.tick_wild();
    }

    fn tick_bolts(&mut self) {
        let mut bolts = std::mem::take(&mut self.fights.bolts);
        bolts.retain_mut(|b| {
            b.last = b.frame.anchor;
            let mut left = b.shot.map_or(BOLT_SPEED * b.by.speed, |s| s.speed) * TICK_S;
            let range = b.shot.map_or(
                if b.silk.is_some() { 32. } else { BOLT_RANGE_M } * b.by.reach,
                |s| 1.5 * s.reach,
            );
            if b.by.pursuit {
                let p = b.frame.anchor.pos();
                if let Some(to) = self.seek(p, 32.) {
                    if p.dist(&to) * self.params.r_meters > 0.01 {
                        let way = snorm(&toward(&p.p, &to.in_chart(p.cell)));
                        let up = complete_basis(&p.p, &[way])[1];
                        b.frame = LocalFrame::upright(p, &up, &way, self.params.r_meters);
                    }
                }
            }
            // your bolts stop at what you can't walk through
            let growths = self.survival.as_ref().filter(|_| b.shot.is_none());
            let r_m = self.params.r_meters;
            let hard = growths.map_or(vec![], |s| {
                s.growths.hard_near(&b.last.pos(), r_m, left + 2.0)
            });
            let within = |at: &Position, (foot, wide, high): &(LocalFrame, f64, f64)| {
                let [x, y, z] = foot.to_m(at);
                x.hypot(z) < *wide && (0.0..*high).contains(&y)
            };
            while left > 1e-9 {
                let step = left.min(BOLT_STEP_M).min(range - b.went);
                let prev = b.frame.anchor.pos();
                left -= step;
                b.went += step;
                b.frame.step([0.0, 0.0, -step]);
                let hit = match b.shot {
                    None => self.struck(&b.frame),
                    Some(_) => self.struck_you(&b.frame),
                };
                // where nothing is known (in a small world that is near) it flies on
                let ground = Ground(self.field()).sample(&b.frame.anchor.pos());
                let wood = ground.is_some_and(|g| g <= 0.0);
                let at = b.frame.anchor.pos();
                let stem = hard.iter().any(|g| within(&at, g) && !within(&prev, g));
                if hit.is_none() && !wood && !stem && b.went < range {
                    continue;
                }
                if hit.is_some() || wood || stem {
                    if self.in_tree {
                        let cue = if b.shot.is_some() {
                            "web_hit"
                        } else if b.silk.is_some() {
                            "silk_hit"
                        } else {
                            "bolt_hit"
                        };
                        self.fights.sounds.emit(cue, at);
                    }
                    let id = self.fights.new_id();
                    self.fights.flashes.push(Flash {
                        id,
                        frame: b.frame,
                        until: self.engine.now + FLASH,
                        color: if hit.is_some() { HURT_COLOR } else { b.color() },
                    });
                }
                match (b.shot, hit) {
                    (None, hit) => {
                        if self.in_tree {
                            let ahead = scale(&b.frame.anchor.m.col(2), -1.);
                            let way = if hit.is_some() || (stem && !wood) {
                                scale(&ahead, -1.)
                            } else if wood {
                                let dir = toward(&prev.p, &at.in_chart(prev.cell));
                                match Ground(self.field()).probe(
                                    prev,
                                    dir_of(&prev.p, &dir),
                                    (step + 0.01) / self.params.r_meters,
                                ) {
                                    Probe::Hit { normal, point, .. } => {
                                        let out = h3_engine::query::tangent_of(&point.p, normal);
                                        snorm(&tangent_at(
                                            &at.p,
                                            &chart_map(point.cell, at.cell).apply(&out),
                                        ))
                                    }
                                    _ => scale(&ahead, -1.),
                                }
                            } else {
                                ahead
                            };
                            self.fights.landed.push((b.id, at, way, hit));
                        }
                        if let Some(a) = b.silk {
                            if hit.is_some() || wood || stem {
                                let length = a.at.dist(&at) * r_m;
                                let until = self.engine.now + (300. * b.by.duration).round() as u64;
                                if let Some(s) = &mut self.survival {
                                    s.magic.cords.push(Cord {
                                        a,
                                        b: Anchor { at, body: hit },
                                        until,
                                        length,
                                    })
                                }
                            }
                        } else if let Some(e) = hit {
                            self.hurt(e, BOLT_DAMAGE * b.by.power);
                        } else if stem {
                            let hurts = BOLT_DAMAGE * b.by.power;
                            self.with_survival(|s, w| s.bolt_lands(w, &at, hurts));
                        }
                    }
                    (Some(s), Some(you)) => {
                        if s.binds > 0 {
                            if self.in_tree && self.fights.bound <= self.engine.now {
                                self.fights.sounds.emit("effect_apply", at);
                            }
                            self.fights.bound = self.engine.now + s.binds;
                        }
                        self.hurt(you, s.damage);
                    }
                    (Some(_), None) => {}
                }
                return false;
            }
            true
        });
        self.fights.bolts = bolts;
    }

    /// Whether something shot at you strikes you at `f`.
    fn struck_you(&self, f: &LocalFrame) -> Option<Entity> {
        let far = f.anchor.pos().dist(&self.body_pos()) * f.r_meters;
        (!self.is_dead() && far < 0.8).then_some(self.engine.body)
    }

    /// The creature a bolt at `f` strikes.
    fn struck(&self, f: &LocalFrame) -> Option<Entity> {
        let at = f.anchor.pos();
        let all = self.creatures.walkers.iter();
        let near = all.filter_map(|(&e, w)| {
            let store = &self.engine.store;
            let kind = store.kind(e).and_then(Kind::of)?;
            let part = |p: &LocalFrame| p.to_h([0.0, kind.middle, 0.0]).dist(&at) * f.r_meters;
            let far = w.body().map(part).fold(f64::INFINITY, f64::min);
            (store.is_active(e) && far < kind.hit).then_some((far, e))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }

    /// Creatures come by themselves, and are forgotten when you are far away or want none.
    fn tick_wild(&mut self) {
        let now = self.engine.now;
        if !self.wild {
            for e in std::mem::take(&mut self.fights.wild) {
                self.remove_creature(e);
            }
            return;
        }
        if self.is_dead() {
            return;
        }
        let r_m = self.params.r_meters;
        let you = self.body_pos();
        let far = |w: &World, e: Entity| w.engine.store.pos(e).map(|p| p.dist(&you) * r_m);
        let all: Vec<Entity> = self.fights.wild.iter().copied().collect();
        let mut near = 0;
        for e in all {
            match far(self, e) {
                Some(d) if d < WILD_NEAR_M => near += 1,
                Some(d) if d > WILD_GONE_M => {
                    self.remove_creature(e);
                    self.fights.wild.remove(&e);
                }
                _ => {}
            }
        }
        if near >= WILD_ENOUGH {
            // the next one takes its time after there is room for it
            self.fights.next_wild = now + WILD_EVERY;
        }
        if self.params.test != TestWorld::Default || now < self.fights.next_wild {
            return;
        }
        self.fights.next_wild = now + WILD_RETRY;
        let mut dice = chance(self.params.seed as u64, now ^ 0x5eed);
        if super::mods::active().is_some_and(|r| !r.templates.is_empty()) {
            dice *= Kind::all().map(|k| k.wild).sum::<f64>();
        }
        let kind = Kind::all().find(|k| {
            dice -= k.wild;
            dice < 0.0
        });
        let kind = kind.unwrap_or(&KINDS[0]);
        let Some(w) = self.wild_spot(kind) else {
            return;
        };
        let at = w.frame.anchor.pos();
        let e = self.engine.store.spawn(kind.id, at);
        self.engine.spatial.insert(e, at);
        self.engine.bus.push(Event::Spawned { e });
        self.creatures.walkers.insert(e, w);
        self.fights.wild.insert(e);
        self.fights.next_wild = now + WILD_EVERY;
    }

    /// A creature standing somewhere around you, if this tick's direction has a place.
    fn wild_spot(&self, kind: &Kind) -> Option<Walker> {
        let seed = self.params.seed as u64 ^ self.engine.now.rotate_left(32);
        let (near, far) = WILD_FROM_M;
        let mut f = self.body_frame();
        f.turn(std::f64::consts::TAU * chance(seed, 1));
        f.step([0.0, 0.0, -near - (far - near) * chance(seed, 2)]);
        f.turn(std::f64::consts::TAU * chance(seed, 3));
        if !f.anchor.pos().in_world() {
            return None;
        }
        let ground = Ground(self.field());
        let f = placing::stand_on(&ground, &f)?;
        Walker::stand(self.creatures.gait(kind), &ground, f)
    }

    /// Whether the ground around the body is known.
    pub(super) fn ground_known(&self, at: &Position) -> bool {
        let cell = locate(at.cell, &at.p).0;
        self.snap.complete && self.snap.fields.contains_key(&cell)
    }

    /// Keep the beacon at home. It is raised once the ground there is known: only then
    /// is it known which way is up.
    pub(super) fn tend_beacon(&mut self) {
        let home = Position::new(self.player.home.0, self.player.home.1);
        if let Some(b) = &self.beacon {
            if b.home == home && b.r_meters == self.params.r_meters {
                return;
            }
        }
        self.drop_beacon();
        if !self.ground_known(&home) {
            return;
        }
        let r_m = self.params.r_meters;
        let g = Ground(self.field()).gravity(&home);
        let up = if mdot(&g, &g) > 1e-24 {
            snorm(&scale(&g, -1.0))
        } else {
            snorm(&tangent_at(&home.p, &LIGHT))
        };
        // in a small world no higher than it can hold
        let top = BEAM_M.1.min(r_m);
        let end = |m: f64| exp_map(&home.p, &up, m / r_m);
        let mut data = MeshData::default();
        data.rod(
            &end(BEAM_M.0),
            &end(top),
            BEAM_RADIUS_M / r_m,
            BEAM_COLOR,
            crate::mesh::MAT_GLOW,
            8,
        );
        let id = self.lights.new_mesh_id();
        self.events.push(MeshEvent::Add {
            id,
            kind: MeshKind::Tube,
            data,
            order: Order::Now(0.0),
        });
        let foot = Position::new(home.cell, end(1.0));
        self.beacon = Some(Beacon {
            home,
            foot,
            r_meters: r_m,
            id,
        });
    }

    pub(super) fn drop_beacon(&mut self) {
        if let Some(b) = self.beacon.take() {
            self.events.push(MeshEvent::Remove { id: b.id });
        }
    }

    pub(super) fn beacon_draw(&self) -> Option<Draw> {
        self.beacon.as_ref().map(|b| Draw {
            id: b.id,
            cell: b.home.cell,
        })
    }

    /// Bolts and flashes as they are on screen, with their radius (m).
    pub(super) fn fight_glows(&self) -> impl Iterator<Item = Glow> + '_ {
        let k = self.engine.clock.phase();
        let bolts = self.fights.bolts.iter().map(move |b| Glow {
            id: b.id,
            frame: LocalFrame::new(b.last.between(&b.frame.anchor, k), b.frame.r_meters),
            radius: 0.12,
            color: b.color(),
        });
        let flashes = self.fights.flashes.iter().map(|f| Glow {
            id: f.id,
            frame: f.frame,
            radius: 0.35,
            color: f.color,
        });
        bolts.chain(flashes)
    }

    /// The light of all that.
    pub(super) fn fight_sources(&self) -> impl Iterator<Item = Source> + '_ {
        let glows = self.fight_glows().map(|g| Source {
            at: g.frame.anchor.pos(),
            color: g.color,
            range: 15.0,
        });
        glows.chain(self.beacon.as_ref().map(|b| Source {
            at: b.foot,
            color: BEAM_COLOR,
            range: LAMP_RANGE_M,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::creatures::tests::{run, small_branch, spider};
    use super::*;

    fn health(w: &World, e: Entity) -> Option<f64> {
        w.engine.store.health(e)
    }
    fn cast() -> FrameInput {
        FrameInput {
            cast: true,
            ..Default::default()
        }
    }
    fn go(w: &mut World, f: &FrameInput, ticks: usize) {
        for _ in 0..ticks {
            w.update(TICK_S, f);
            w.sync_streamer();
        }
    }
    /// Metres between two places.
    fn gap(w: &World, a: &Position, b: &Position) -> f64 {
        a.dist(b) * w.params.r_meters
    }
    fn home(w: &World) -> Position {
        Position::new(w.player.home.0, w.player.home.1)
    }
    /// Put the spider `ahead` metres on, then `round` radians round a branch of
    /// `radius` metres.
    fn put(w: &mut World, e: Entity, radius: f64, ahead: f64, round: f64) {
        creatures::tests::put(w, e, radius, ahead, round);
        run(w, 1);
    }
    /// Look at a creature.
    fn look_at(w: &mut World, e: Entity) {
        for _ in 0..3 {
            let eyes = w.eyes();
            let at = w.creatures.walkers[&e].frame.to_h([0.0, 0.5, 0.0]);
            let [x, y, z] = eyes.to_m(&at);
            let look = FrameInput {
                player: Input {
                    yaw: (-x).atan2(-z),
                    pitch: y.atan2(x.hypot(z)),
                    ..Default::default()
                },
                ..Default::default()
            };
            go(w, &look, 1);
        }
    }
    fn die(w: &mut World) {
        let e = w.engine.body;
        w.enqueue(Command::Damage { e, amount: 1e9 });
        run(w, 1);
        assert!(w.is_dead());
    }

    /// Left alone with a spider you die, a bite a second at most, and it goes the same
    /// way every time.
    #[test]
    fn a_spider_bites_you_to_death() {
        let fight = || {
            let mut w = small_branch(3.0);
            spider(&mut w);
            w.order_creatures(None);
            let mut bites: Vec<u64> = vec![];
            let mut last = 100.0;
            for _ in 0..60 * 20 {
                run(&mut w, 1);
                let now = w.body_health().unwrap_or(0.0);
                if now < last {
                    bites.push(w.engine_tick());
                }
                last = now;
                if w.is_dead() {
                    break;
                }
            }
            assert!(w.is_dead(), "{last} health left after {bites:?}");
            bites
        };
        let bites = fight();
        assert_eq!(bites.len(), 9);
        assert!(bites.windows(2).all(|b| b[1] - b[0] >= KINDS[0].bite.every));
        assert_eq!(bites, fight());
    }

    #[test]
    fn it_can_not_bite_through_wood_or_from_afar() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        w.fights.bite_at = 0;
        let bitten = |w: &mut World| {
            let before = w.body_health().unwrap();
            w.fights.next_bite.clear();
            w.bite(e);
            w.body_health().unwrap() < before
        };
        put(&mut w, e, 3.0, 6.0, 0.0);
        assert!(!bitten(&mut w), "from 6 m");
        put(&mut w, e, 3.0, 2.0, 0.0);
        assert!(bitten(&mut w), "from 2 m");
        w.bite(e);
        assert_eq!(
            w.body_health(),
            Some(100.0 - KINDS[0].bite.damage),
            "twice at once"
        );
        // a wall between you
        let from = w.creatures.walkers[&e].frame.to_h([0.0, 0.5, 0.0]);
        let you = w.body_pos().in_chart(from.cell);
        let far = from.dist(&w.body_pos());
        let mid = exp_map(&from.p, &toward(&from.p, &you), 0.5 * far);
        w.enqueue(Command::Fill {
            at: Position::new(from.cell, mid),
            radius: 0.5 / w.params.r_meters,
        });
        run(&mut w, 1);
        assert!(!bitten(&mut w), "through a wall");
    }

    #[test]
    fn you_heal_when_nothing_hurts_you() {
        let mut w = small_branch(3.0);
        let e = w.engine.body;
        w.enqueue(Command::Damage { e, amount: 20.0 });
        run(&mut w, HEAL_AFTER as usize - 5);
        assert_eq!(w.body_health(), Some(80.0));
        run(&mut w, 125);
        let some = w.body_health().unwrap();
        assert!((some - 90.0).abs() < 1.0, "{some}");
        run(&mut w, 300);
        assert_eq!(w.body_health(), Some(100.0));
    }

    #[test]
    fn three_bolts_kill_a_spider() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        put(&mut w, e, 3.0, 25.0, 0.0);
        look_at(&mut w, e);
        let mut seen = vec![];
        for _ in 0..120 {
            go(&mut w, &cast(), 1);
            let h = health(&w, e).unwrap_or(0.0);
            if seen.last() != Some(&h) {
                seen.push(h);
            }
        }
        assert_eq!(seen, [100.0, 60.0, 20.0, 0.0]);
        assert_eq!(w.creatures().count(), 0);
        assert!(!w.is_dead());
    }

    /// A bolt stops at what it meets: the spider under the branch is safe from above.
    /// Close up the dart still meets the bark under the crosshair, though it leaves the
    /// wand tip and not your eye.
    #[test]
    fn a_bolt_meets_the_crosshair_up_close() {
        let mut w = small_branch(3.0);
        run(&mut w, 2);
        let r_m = w.params.r_meters;
        let mut tested = 0;
        for _ in 0..80 {
            let down = FrameInput {
                player: Input {
                    pitch: -0.03,
                    ..Default::default()
                },
                ..Default::default()
            };
            go(&mut w, &down, 1);
            let eye = Frame {
                cell: w.player.cell,
                m: w.player.camera(),
            };
            let at = eye.pos();
            let ahead = scale(&eye.m.col(2), -1.0);
            let Probe::Hit { point, .. } =
                Ground(w.field()).probe(at, dir_of(&at.p, &ahead), 3.0 / r_m)
            else {
                continue;
            };
            let d = point.dist(&at) * r_m;
            if !(0.8..1.9).contains(&d) {
                continue;
            }
            let shot = w.aim_bolt(90.0, 0.0, None);
            let along = shot.anchor.pos().dist(&point) * r_m;
            let miss = shot.to_h([0.0, 0.0, -along]).dist(&point) * r_m;
            assert!(miss < 0.05, "{miss} m off at {d} m");
            tested += 1;
        }
        assert!(tested > 0, "the crosshair never met bark within 2 m");
    }

    #[test]
    fn bolts_do_not_pass_through_wood() {
        let mut w = small_branch(1.0);
        let e = spider(&mut w);
        put(&mut w, e, 1.0, 0.0, std::f64::consts::PI);
        look_at(&mut w, e);
        let mut flashed = false;
        for _ in 0..90 {
            go(&mut w, &cast(), 1);
            flashed |= !w.fights.flashes.is_empty();
        }
        assert!(flashed, "it hit nothing");
        assert_eq!(health(&w, e), Some(100.0));
        // into the sky they go out by themselves
        run(&mut w, BOLT_EVERY as usize);
        let up = FrameInput {
            player: Input {
                pitch: 3.0,
                ..Default::default()
            },
            ..cast()
        };
        go(&mut w, &up, 1);
        run(&mut w, 60);
        assert_eq!(w.fights.bolts.len(), 1);
        run(&mut w, 60);
        assert!(w.fights.bolts.is_empty());
        assert!(w.glows().is_empty());
    }

    #[test]
    fn shots_do_not_depend_on_the_frame_rate() {
        let shoot = |fps: f64| {
            let mut w = small_branch(3.0);
            spider(&mut w);
            w.player.pitch = 0.3;
            let end = w.engine_tick() + 40;
            while w.engine_tick() < end {
                let left =
                    (end - w.engine_tick()) as f64 * TICK_S - w.engine.clock.phase() * TICK_S;
                w.update((1.0 / fps).min(left + 1e-9), &cast());
                w.sync_streamer();
            }
            let at: Vec<Position> = w
                .fights
                .bolts
                .iter()
                .map(|b| b.frame.anchor.pos())
                .collect();
            assert!(!at.is_empty());
            (at, w.fingerprint())
        };
        let a = shoot(60.0);
        assert_eq!(a, shoot(30.0));
        assert_eq!(a, shoot(144.0));
    }

    /// It would not notice you from there, but it knows where the bolt came from.
    #[test]
    fn a_hurt_spider_comes_from_afar() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        put(&mut w, e, 3.0, 60.0, 0.0);
        w.order_creatures(None);
        run(&mut w, 30);
        w.enqueue(Command::Damage { e, amount: 40.0 });
        let far = |w: &World| gap(w, &w.engine.store.pos(e).unwrap(), &w.body_pos());
        let from = far(&w);
        assert!(from > 50.0);
        run(&mut w, 500);
        assert!(far(&w) < from - 12.0, "{from} m, then {} m", far(&w));
    }

    /// You die far from home and come back there, standing. The beacon is there all the
    /// time, and moves when home does.
    #[test]
    fn you_come_back_to_your_beacon() {
        let mut w = small_branch(3.0);
        let away = w.stand_ahead(60.0, 0.0).unwrap().anchor.pos();
        let lit = |w: &World| w.beacon.as_ref().map(|b| b.home);
        let set = FrameInput {
            set_home: true,
            ..Default::default()
        };
        go(&mut w, &set, 1);
        let at = home(&w);
        assert!(gap(&w, &at, &w.body_pos()) < 0.5);
        run(&mut w, 1);
        assert_eq!(lit(&w), Some(at));
        // standing at home you must not stand in the beam: it would be all you see
        let id = w.beacon.as_ref().unwrap().id;
        let beam = w.events.iter().find_map(|e| match e {
            MeshEvent::Add { id: i, data, .. } if *i == id => Some(data),
            _ => None,
        });
        let near = beam.expect("its mesh").pos.iter();
        let near = near.map(|p| hdist(&p.map(f64::from), &at.p) * w.params.r_meters);
        let near = near.fold(f64::INFINITY, f64::min);
        assert!((3.0..6.0).contains(&near), "it begins {near} m from you");
        for wait in [true, false] {
            w.teleport_to(away);
            run(&mut w, 60);
            assert_eq!(home(&w), at, "teleports leave home alone");
            die(&mut w);
            if wait {
                run(&mut w, 200);
            } else {
                let back = FrameInput {
                    respawn: true,
                    ..Default::default()
                };
                go(&mut w, &back, 1);
            }
            assert!(!w.is_dead());
            run(&mut w, 60);
            assert!(w.player.grounded);
            assert!(gap(&w, &at, &w.body_pos()) < 1.0);
            assert_eq!((home(&w), lit(&w)), (at, Some(at)));
        }
        let back = FrameInput {
            respawn: true,
            ..Default::default()
        };
        w.teleport_to(away);
        go(&mut w, &back, 1);
        let up = gap(&w, &at, &w.body_pos());
        assert!((10.0..40.0).contains(&up), "alive you go to the spawn");
        assert_eq!(home(&w), at);
        w.enter_world(TestWorld::Cylinder, Some(5.0));
        assert_ne!(home(&w), at, "another world, another home");
    }

    /// Far away nothing is loaded at first. The body waits for it.
    #[test]
    fn you_do_not_fall_through_what_is_not_there_yet() {
        let mut w = small_branch(3.0);
        run(&mut w, 2);
        let set = FrameInput {
            set_home: true,
            ..Default::default()
        };
        go(&mut w, &set, 1);
        let at = home(&w);
        let far = Position::new(at.cell, exp_map(&at.p, &w.player.frame.col(2), 3.0));
        w.teleport_to(far);
        w.wait_for_ground(Duration::from_secs(30));
        run(&mut w, 30);
        die(&mut w);
        w.come_back();
        // no news from the streamer yet
        w.snap = Arc::new(Snapshot::default());
        for tick in 1..=20 {
            w.tick(w.engine.clock.tick() + tick, &mut Input::default());
        }
        assert!(gap(&w, &at, &w.body_pos()) < 1e-3, "it fell");
        run(&mut w, 120);
        assert!(w.player.grounded);
        assert!(gap(&w, &at, &w.body_pos()) < 1.0);
    }

    #[test]
    fn nothing_bites_you_right_after_you_came_back() {
        let mut w = small_branch(3.0);
        let e = spider(&mut w);
        w.player.set_home();
        die(&mut w);
        run(&mut w, 185);
        assert!(!w.is_dead());
        put(&mut w, e, 3.0, 1.5, 0.0);
        w.bite(e);
        assert_eq!(w.body_health(), Some(100.0));
        run(&mut w, GRACE as usize);
        w.bite(e);
        assert_eq!(w.body_health(), Some(100.0 - KINDS[0].bite.damage));
    }

    /// Among the trees, wild spiders come by themselves: never more than enough, the same
    /// ones in every run, known to a save, and gone when you are far away.
    #[test]
    fn wild_spiders_come_and_go() {
        let forest = || {
            let mut w = World::new(WorldParams {
                view: 1.0,
                voxel_range: 0.2,
                voxel_m: 4.0,
                ..WorldParams::default()
            });
            w.order_creatures(Some(h3_sim::walker::Order::default()));
            w
        };
        let come = |w: &mut World| {
            w.wild = true;
            let mut all = vec![];
            for _ in 0..WILD_EVERY as usize * 4 {
                run(w, 1);
                if w.fights.wild.len() > all.len() {
                    let e = *w.fights.wild.iter().find(|e| !all.contains(*e)).unwrap();
                    let d = gap(w, &w.engine.store.pos(e).unwrap(), &w.body_pos());
                    assert!((20.0..60.0).contains(&d), "{d} m away");
                    all.push(e);
                }
            }
            all
        };
        let (mut w, mut v) = (forest(), forest());
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| come(&mut w));
            let b = come(&mut v);
            (a.join().unwrap(), b)
        });
        assert_eq!(a.len(), WILD_ENOUGH);
        assert_eq!((a, w.fingerprint()), (b, v.fingerprint()));

        let bytes = w.save();
        let wild = w.fights.wild.clone();
        w.fights.wild.clear();
        assert_eq!(w.load(&bytes), Ok(Loaded::Whole));
        assert_eq!(w.fights.wild, wild);

        // one dies: the next takes its time, however long there was no room before
        run(&mut w, WILD_EVERY as usize - 60);
        assert_eq!(w.creatures().count(), WILD_ENOUGH);
        let dead = *w.fights.wild.iter().next().unwrap();
        w.hurt(dead, 1000.0);
        run(&mut w, WILD_EVERY as usize - 30);
        assert_eq!(w.fights.wild.len(), WILD_ENOUGH - 1, "back at once");
        run(&mut w, 300);
        assert_eq!(w.fights.wild.len(), WILD_ENOUGH);

        let mut f = w.body_frame();
        f.step([0.0, 0.0, -400.0]);
        w.teleport_to(f.anchor.pos());
        run(&mut w, 5);
        assert_eq!(w.creatures().count(), 0);
        for _ in 0..WILD_EVERY + 600 {
            run(&mut w, 1);
            if !w.fights.wild.is_empty() {
                break;
            }
        }
        assert_eq!(w.creatures().count(), 1);

        // switched off those around you go, the ones you called stay
        spider(&mut w);
        let mut all = w.creatures.walkers.keys().copied();
        let mine = all.find(|e| !w.fights.wild.contains(e)).unwrap();
        w.wild = false;
        run(&mut w, 2);
        assert!(w.creatures.walkers.keys().eq([&mine]));
        w.remove_creature(mine);

        // off, and in test worlds, nobody comes
        run(&mut w, WILD_EVERY as usize + 200);
        assert_eq!(w.creatures().count(), 0);
        w.wild = true;
        w.enter_world(TestWorld::Cylinder, Some(5.0));
        run(&mut w, WILD_EVERY as usize + 200);
        assert_eq!(w.creatures().count(), 0);
    }

    /// Other trees grow where home was: home is the start of the new world, and you can
    /// come back to it. Settings that leave the trees alone leave home alone.
    #[test]
    fn a_rebuilt_world_has_its_home_at_its_start() {
        let mut w = World::new(WorldParams {
            view: 1.0,
            voxel_range: 0.2,
            voxel_m: 4.0,
            ..WorldParams::default()
        });
        w.wait_for_ground(Duration::from_secs(30));
        run(&mut w, 200);
        w.player.set_home();
        let e = spider(&mut w);
        w.fights.wild.insert(e);
        w.wild = true;
        let at = home(&w);
        w.params.surface_g = 9.0;
        w.regenerate();
        assert_eq!(home(&w), at, "the same trees");
        assert_eq!(w.creatures().count(), 1);
        for seed in [8, 9] {
            w.params.seed = seed;
            w.regenerate();
            assert_eq!(w.creatures().count(), 0, "left where its branch was");
            assert!(w.fights.wild.is_empty());
            let (cell, f) = w.start();
            let off = gap(&w, &home(&w), &Position::new(cell, f.col(3)));
            assert!(off < 1e-3, "{off} m from the start");
            die(&mut w);
            w.come_back();
            w.wait_for_ground(Duration::from_secs(30));
            run(&mut w, 400);
            assert!(w.player.grounded, "seed {seed}: in empty space");
            assert_eq!(w.beacon.as_ref().map(|b| b.home), Some(home(&w)));
        }
    }

    /// The beam is so many metres tall, whatever the world's size becomes.
    #[test]
    fn the_beacon_keeps_its_size_in_metres() {
        let mut w = small_branch(3.0);
        w.player.set_home();
        run(&mut w, 2);
        for r_m in [500.0, 3000.0] {
            w.params.r_meters = r_m;
            run(&mut w, 30);
            let foot = w.beacon.as_ref().expect("a beacon").foot;
            let up = gap(&w, &home(&w), &foot);
            assert!((up - 1.0).abs() < 0.01, "R = {r_m}: {up} m up");
        }
    }

    /// The protection after coming back ends on the same tick at any frame rate.
    #[test]
    fn grace_does_not_depend_on_the_frame_rate() {
        let at = |fps: f64| {
            let mut w = small_branch(3.0);
            w.time_scale = 8.0;
            die(&mut w);
            let Life::Dead { tick, .. } = w.life else {
                panic!("alive")
            };
            while w.is_dead() {
                w.update(1.0 / fps, &FrameInput::default());
            }
            w.fights.bite_at - tick
        };
        assert_eq!(at(20.0), at(60.0));
    }

    /// In a small world the known ground ends a few metres away. Bolts fly on.
    #[test]
    fn bolts_fly_their_whole_way_in_a_small_world() {
        let mut w = small_branch(3.0);
        w.params.r_meters = 20.0;
        run(&mut w, 30);
        w.player.pitch = 1.2;
        go(&mut w, &cast(), 1);
        assert_eq!(w.fights.bolts.len(), 1);
        let mut went = 0.0;
        for _ in 0..200 {
            went = w.fights.bolts.first().map_or(went, |b| b.went);
            run(&mut w, 1);
        }
        assert!(went > BOLT_RANGE_M - 2.0, "gone after {went} m");
    }
}
