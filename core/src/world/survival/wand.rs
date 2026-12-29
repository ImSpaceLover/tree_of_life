//! Wand ownership and spell effects. Pulses handle timing and payment.

use super::super::*;
use super::growths::{Spot, SPLINTER};
use super::web::{self, Button, Numbers, WandKind, Web};
use super::{goods::POCKETS, Ride, Survival, Way};
use h3_engine::query::{dir_of, Probe};
use h3_game::items::Stack;

/// A wand keeps its spells and mana wherever the stack goes.
#[derive(Clone, Debug)]
pub struct Wand {
    pub mana: f64,
    pub web: Web,
    pub(super) rests: f64,
    pub(super) ready: [u64; 3],
}

impl Wand {
    pub fn new(mana: f64) -> Self {
        Self {
            mana,
            web: Web::handmade(),
            rests: 0.,
            ready: [0; 3],
        }
    }
}

impl World {
    pub fn select_place(&mut self, place: u8) {
        if place as usize >= items::PLACES || self.is_dead() {
            return;
        }
        let old = self.held();
        if let Some(s) = &mut self.survival {
            s.selected = (s.selected != Some(place)).then_some(place);
            if let Some(stack) = old {
                s.put_away(stack.own, self.engine.now)
            }
        }
    }

    pub fn held(&self) -> Option<Stack> {
        self.stack_at(POCKETS + self.survival.as_ref()?.selected? as u16)
    }

    pub fn wand_in_use(&self) -> Option<(u16, u32)> {
        self.survival.as_ref()?.in_use(self)
    }

    pub(super) fn stack_at(&self, cell: u16) -> Option<Stack> {
        let (id, slot) = super::goods::slot_of(cell)?;
        *self.items.containers.get(id)?.slots().get(slot as usize)?
    }

    pub fn wand_kind(&self, cell: u16) -> Option<&'static WandKind> {
        web::kind(self.pocket(cell as usize)?.0)
    }

    pub(super) fn replace_stack(&mut self, cell: u16, stack: Stack) {
        let (id, slot) = super::goods::slot_of(cell).unwrap();
        let c = self.items.containers.get_mut(id).unwrap();
        c.take_from(slot as usize, u64::MAX);
        c.put(slot as usize, stack);
    }
}

impl Survival {
    fn on_bar(&self, w: &World, i: u8) -> Option<(u16, u32)> {
        let cell = POCKETS + i as u16;
        let stack = w.stack_at(cell)?;
        self.wands
            .contains_key(&stack.own)
            .then_some((cell, stack.own))
    }

    pub(super) fn in_hand(&self, w: &World) -> Option<u32> {
        Some(self.on_bar(w, self.selected?)?.1)
    }

    pub(super) fn in_use(&self, w: &World) -> Option<(u16, u32)> {
        self.selected
            .and_then(|i| self.on_bar(w, i))
            .or_else(|| (0..items::PLACES as u8).find_map(|i| self.on_bar(w, i)))
    }

    /// The console and older saves can supply wands without a number.
    pub(super) fn number_wands(&mut self, w: &mut World) {
        let kinds = web::KINDS.each_ref().map(|k| (w.good_kind(k.id), k));
        let mut assign = |stack: &mut Stack| {
            let kind = kinds.iter().find(|k| k.0 == stack.kind);
            if let Some((_, kind)) = kind.filter(|_| !self.wands.contains_key(&stack.own)) {
                let mut n = 1;
                while self.wands.contains_key(&n) {
                    n += 1;
                }
                let mut wand = Wand::new(kind.mana);
                wand.web = Web::of_kind(kind);
                self.wands.insert(n, wand);
                stack.own = n;
            }
        };
        for cell in 0..POCKETS + items::PLACES as u16 {
            if let Some(mut item) = w.stack_at(cell) {
                let old = item.own;
                assign(&mut item);
                if old != item.own {
                    w.replace_stack(cell, item);
                }
            }
        }
        for item in w.items.lying.values_mut() {
            assign(&mut item.stack);
        }
    }

    pub(super) fn refill(&mut self, w: &World, dead: bool) {
        for place in 0..items::PLACES as u8 {
            let Some((cell, n)) = self.on_bar(w, place) else {
                continue;
            };
            let Some(kind) = w.wand_kind(cell) else {
                continue;
            };
            let most = self.most_mana(kind);
            let wand = self.wands.get_mut(&n).unwrap();
            let gain = kind.mana_s * (1.0 + 0.25 * self.boons.mana);
            wand.mana = if dead {
                most
            } else {
                (wand.mana + gain * TICK_S).clamp(0.0, most)
            };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Spell {
    Light,
    Sever,
    Bind,
    Bolt,
    Silk,
    Impulse,
    Perception,
    Gravity,
    Sail,
}

pub struct About {
    /// Its name in saves is that of its graft.
    pub graft: &'static str,
    pub label: &'static str,
    /// Base cost of one cast.
    pub mana: f64,
    pub has_power: bool,
}

impl Spell {
    pub const ALL: [Spell; 9] = [
        Spell::Light,
        Spell::Sever,
        Spell::Bind,
        Spell::Bolt,
        Spell::Silk,
        Spell::Impulse,
        Spell::Perception,
        Spell::Gravity,
        Spell::Sail,
    ];

    pub fn about(self) -> &'static About {
        const fn a(graft: &'static str, label: &'static str, mana: f64, has_power: bool) -> About {
            About {
                graft,
                label,
                mana,

                has_power,
            }
        }
        static ALL: [About; 9] = [
            a("graft_light", "Light", 0.3, false),
            a("graft_sever", "Sever", 4.0, true),
            a("graft_bind", "Bind", 15.0, false),
            a("graft_bolt", "Bolt", 12.0, true),
            a("graft_silk", "Silk strand", 15.0, false),
            a("graft_impulse", "Impulse", 20.0, true),
            a("graft_perception", "Perception", 5.0, false),
            a("graft_gravity", "Gravity", 30.0, true),
            a("graft_sail", "Glide", 1.0, false),
        ];
        &ALL[self as usize]
    }

    pub fn of_graft(id: &str) -> Option<Spell> {
        Spell::ALL.into_iter().find(|s| s.about().graft == id)
    }
}

/// A piece of wood can cut the materials for a replacement wand.
pub const STRIKE_POWER: f64 = 10.;
pub const STRIKE_M: f64 = 2.2;
pub const STRIKE_EVERY: u64 = 30;

/// How far Sever reaches, and what it takes.
pub const REACH_M: f64 = 3.8;
const SEVER_HURTS: f64 = 25.0;
/// How far the others can be aimed (m).
const SILK_M: f64 = 32.0;
const IMPULSE_M: f64 = 26.0;
const GRAVITY_M: f64 = 45.0;
/// How long (ticks) silk holds a creature, and a strand can be seen.
const HELD: u64 = 300;

/// An impulse: how far around it reaches (m), how fast what it throws goes (m/s) and what
/// it takes.
const BLAST_M: f64 = 6.5;
const BLAST_MS: f64 = 9.0;
const BLAST_HURTS: f64 = 15.0;
/// What grows loses only this part of what an impulse or a bolt takes from a creature, and a
/// bolt hurts what is so near to where it lands (m).
const BLAST_CUTS: f64 = 0.5;
const BOLT_CUTS: f64 = 0.3;
const BOLT_M: f64 = 1.2;
/// Creatures hang in the air for so long (ticks) and are hurt when they fall.
const LIFTED: u64 = 240;
const FALL_HURTS: f64 = 30.0;
/// Base duration of Glide in ticks.
pub const SAILS: u64 = 240;
/// The chance that a splinter is a wand: while you have none, and later.
const WAND_FIRST: f64 = 0.5;
const WAND_LATER: f64 = 0.05;
/// Wood for a Bind.
pub const BIND_WOOD: u64 = 2;

/// What is grown with Bind: how long and thick it is (m).
const BRIDGE_M: f64 = 8.0;
const BRIDGE_R_M: f64 = 0.9;

#[derive(Clone, Copy, Debug)]
pub enum From {
    Wand,
    Place {
        at: Position,
        way: V4,
        on: Option<Entity>,
    },
}
#[derive(Clone, Copy, Debug)]
pub enum End {
    Bolt(u64),
    Light(u64),
    On(Entity),
    Place { at: Position, way: V4 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub wand: u32,
    pub button: Button,
    pub cell: u16,
}
#[derive(Clone, Copy, Debug)]
pub struct Worn {
    pub spell: Spell,
    pub source: Source,
    pub range: f64,
    pub lasts: u64,
    pub until: u64,
    pub held: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Lit {
    pub id: u64,
    pub at: Position,
    pub until: u64,
    pub lasts: u64,
    pub range: f64,
}
fn fade(until: u64, lasts: u64, now: u64) -> f64 {
    (until.saturating_sub(now) as f64 / lasts.clamp(1, 30) as f64).min(1.)
}
impl Worn {
    pub fn strength(&self, now: u64) -> f64 {
        if self.held {
            1.
        } else {
            fade(self.until, self.lasts, now)
        }
    }
    pub fn release(&mut self, now: u64) {
        if self.held {
            self.held = false;
            self.until = now + self.lasts;
        }
    }
}
impl Lit {
    pub fn strength(&self, now: u64) -> f64 {
        fade(self.until, self.lasts, now)
    }
}
impl World {
    fn in_radius(&self, at: &Position, radius: f64) -> Vec<(Entity, f64)> {
        let store = &self.engine.store;
        self.creatures
            .walkers
            .keys()
            .copied()
            .filter(|&e| store.alive(e) && store.is_active(e))
            .filter_map(|e| {
                let d = store.pos(e)?.dist(at) * self.params.r_meters;
                (d <= radius).then_some((e, d))
            })
            .collect()
    }
    fn outward(&self, at: Position, incoming: V4) -> V4 {
        let p = Position::new(
            at.cell,
            exp_map(&at.p, &incoming, -0.25 / self.params.r_meters),
        );
        let direction = toward(&p.p, &at.p);
        match Ground(self.field()).probe(p, dir_of(&p.p, &direction), 0.6 / self.params.r_meters) {
            Probe::Hit { point, normal, .. } => {
                let n = h3_engine::query::tangent_of(&point.p, normal);
                snorm(&tangent_at(
                    &at.p,
                    &chart_map(point.cell, at.cell).apply(&n),
                ))
            }
            _ => scale(&incoming, -1.),
        }
    }
}

/// What the wand points at.
#[derive(Clone, Copy, Debug)]
pub enum Target {
    Growth(Spot, u8),
    Creature(Entity),
}

/// Something that moves a creature against its will.
#[derive(Clone, Copy, Debug)]
pub struct Shove {
    /// In its own axes (m/s).
    pub by: [f64; 3],
    pub until: u64,
    /// What it takes from it when that ends.
    pub hurts: f64,
}

impl World {
    /// Whether nothing is between two places.
    pub(in crate::world) fn clear_between(&self, from: &Position, to: &Position) -> bool {
        let way = toward(&from.p, &to.in_chart(from.cell));
        let far = from.dist(to);
        let probe = Ground(self.field()).probe(*from, dir_of(&from.p, &way), far);
        !matches!(probe, Probe::Hit { .. })
    }

    /// The place on the ground that you look at, if it is no farther than `far` (m).
    pub(super) fn sight(&self, far: f64) -> Option<Position> {
        self.sight_of(&self.player, far)
    }
    fn sight_of(&self, body: &Player, far: f64) -> Option<Position> {
        let q = self.aimed_at(body, far)?;
        let mut at = Position::new(self.player.cell, q);
        at.rechart();
        Some(at)
    }

    /// Your eyes as of the last tick, not as they are on screen.
    pub(super) fn eyes_now(&self) -> LocalFrame {
        self.eyes_of(&self.player)
    }
    fn eyes_of(&self, body: &Player) -> LocalFrame {
        let m = body.camera();
        let cell = body.cell;
        LocalFrame::new(Frame { cell, m }, self.params.r_meters)
    }

    /// `way` at `at`, turned (radians) toward what is left for you.
    pub(in crate::world) fn turn_left(&self, at: &Position, way: V4, turn: f64) -> V4 {
        if turn == 0. {
            return way;
        }
        let way = snorm(&way);
        let eyes = self.eyes_now();
        let to = chart_map(eyes.anchor.cell, at.cell);
        // where it goes to a side itself, left is ahead of you
        let sides = [[-1., 0., 0.], [0., 0., -1.]];
        let left = sides.iter().find_map(|&v| {
            let v = snorm(&tangent_at(&at.p, &to.apply(&eyes.dir_to_h(v))));
            let along = mdot(&v, &way);
            (along.abs() < 0.95).then(|| snorm(&lin(&v, 1., &way, -along)))
        });
        left.map_or(way, |left| lin(&way, turn.cos(), &left, turn.sin()))
    }

    /// The creature nearest to where the body looks, no farther than `far` (m).
    fn creature_ahead(&self, body: &Player, far: f64, melee: bool) -> Option<Entity> {
        let eyes = self.eyes_of(body);
        let from = eyes.anchor.pos();
        let mut best = None;
        for (&e, w) in &self.creatures.walkers {
            let store = &self.engine.store;
            let Some(kind) = store.kind(e).and_then(Kind::of) else {
                continue;
            };
            if !store.is_active(e) || !store.alive(e) {
                continue;
            }
            for part in w.body() {
                let at = part.to_h([0.0, kind.middle, 0.0]);
                if melee && self.body_pos().dist(&at) * self.params.r_meters > far {
                    continue;
                }
                let [x, y, z] = eyes.to_m(&at);
                if z > 0.0 || -z > far + kind.hit {
                    continue;
                }
                // up close a banked branch hides where you point
                let miss = x.hypot(y) - kind.hit - 0.3 + 0.03 * z;
                if miss < best.map_or(0.0, |b: (f64, Entity)| b.0) && self.clear_between(&from, &at)
                {
                    best = Some((miss, e));
                }
            }
        }
        best.map(|b| b.1)
    }
}

impl Survival {
    pub(super) fn strike(&mut self, w: &mut World) {
        self.swung = w.now();
        self.strike_ready = self.swung + STRIKE_EVERY;
        if let Some(e) = w.creature_ahead(&w.player, STRIKE_M, true) {
            w.hurt(e, STRIKE_POWER);
        } else if let Some(Target::Growth(spot, i)) = self.growth_ahead(w, &w.player, STRIKE_M) {
            self.hit(w, spot, i, STRIKE_POWER, false);
        }
    }

    /// What Sever would cut now.
    fn target_at(&self, w: &World, body: &Player, reach: f64) -> Option<Target> {
        if let Some(e) = w.creature_ahead(body, reach, false) {
            return Some(Target::Creature(e));
        }
        self.growth_ahead(w, body, reach)
    }
    fn growth_ahead(&self, w: &World, body: &Player, reach: f64) -> Option<Target> {
        let eyes = w.eyes_of(body);
        let from = eyes.anchor.pos();
        let r_m = w.params.r_meters;
        let near = |at: &Position, far: f64| at.dist(&from) * r_m < far;
        let mut best: Option<(f64, Target)> = None;
        for (spot, p) in self.growths.patches() {
            if !near(&p.at, reach + 6.0) {
                continue;
            }
            for g in &p.growths {
                let kind = g.prefab();
                if kind.gives.is_empty() || self.growths.is_cut(spot, g.index) {
                    continue;
                }
                let f = LocalFrame::new(g.frame, r_m);
                let at = f.to_h([0.0, kind.middle * g.size as f64, 0.0]);
                let [x, y, z] = eyes.to_m(&at);
                if z > 0.0 || x * x + y * y + z * z > reach * reach {
                    continue;
                }
                // on banked ground you look past what lies there
                let wide = 0.35 + 0.35 * kind.wide * g.size as f64;
                let miss = x.hypot(0.5 * y) / (wide - 0.12 * z);
                if miss < best.map_or(1.0, |b| b.0) && w.clear_between(&from, &at) {
                    best = Some((miss, Target::Growth(*spot, g.index)));
                }
            }
        }
        best.map(|b| b.1)
    }

    pub fn target(&self, w: &World) -> Option<Target> {
        self.target_at(w, &w.player, REACH_M)
    }
    fn wear(
        &mut self,
        w: &World,
        spell: Spell,
        source: Source,
        range: f64,
        lasts: u64,
        held: bool,
    ) {
        if spell == Spell::Sail && !self.sails(w.now()) {
            self.unfurled = true;
        }
        self.worn.retain(|a| a.source != source);
        self.worn.push(Worn {
            spell,
            source,
            range,
            lasts,
            held,
            until: w.now() + lasts,
        });
    }

    /// Payment and timing belong to the pulse. Even a miss has an endpoint.
    pub(super) fn cast_spell(
        &mut self,
        w: &mut World,
        s: Spell,
        by: &Numbers,
        from: &From,
        source: Source,
        holds: bool,
    ) -> End {
        let now = w.now();
        let ticks = |n: u64| (n as f64 * by.duration).round() as u64;
        let aims = w.player.turned(by.turn);
        let eyes = w.eyes_of(&aims);
        let you = w.body_pos();
        let forward = |at: Position| {
            let v = chart_map(eyes.anchor.cell, at.cell).apply(&eyes.dir_to_h([0., 0., -1.]));
            snorm(&tangent_at(&at.p, &v))
        };
        let miss = |d: f64| {
            let at = eyes.to_h([0., 0., -d * by.reach]);
            End::Place {
                at,
                way: forward(at),
            }
        };
        let local = matches!(from, From::Wand);
        // it would say the same again several times a second
        let quiet = source.button == Button::Steady;
        let mut from = *from;
        let (origin, way) = match &mut from {
            From::Wand => (you, forward(you)),
            From::Place { at, way, .. } => {
                *way = w.turn_left(at, *way, by.turn);
                (*at, *way)
            }
        };
        match s {
            Spell::Bolt => End::Bolt(w.cast_bolt(&from, by)),
            Spell::Light => {
                let lasts = ticks(300);
                let range = 45. * by.active;
                self.light_id += 1;
                let id = self.light_id;
                if local {
                    self.wear(w, s, source, range, lasts, holds);
                } else {
                    if self.lit.len() >= 16 {
                        self.lit.remove(0);
                    }
                    self.lit.push(Lit {
                        id,
                        at: origin,
                        until: now + lasts,
                        lasts,
                        range,
                    });
                }
                End::Light(id)
            }
            Spell::Perception | Spell::Sail => {
                let lasts = ticks(if s == Spell::Sail { SAILS } else { 300 });
                let radius = 3. * by.cast;
                let mut closest = None;
                let d = origin.dist(&you) * w.params.r_meters;
                if d <= radius {
                    self.wear(w, s, source, 60. * by.active, lasts, holds);
                    closest = Some((d, w.engine.body));
                }
                let effects = if s == Spell::Sail {
                    &mut self.gliding
                } else {
                    &mut self.keen
                };
                for (e, d) in w.in_radius(&origin, radius) {
                    effects.insert(e, now + lasts);
                    if closest.is_none_or(|(best, _)| d < best) {
                        closest = Some((d, e));
                    }
                }
                closest.map_or(End::Place { at: origin, way }, |(_, e)| End::On(e))
            }
            Spell::Sever => {
                if !local {
                    let hurts = SEVER_HURTS * by.power;
                    self.reap(w, &origin, 2.2 * by.size, hurts, quiet);
                    for (e, _) in w.in_radius(&origin, 2.2 * by.size) {
                        w.hurt(e, SEVER_HURTS * by.power);
                    }
                    return End::Place { at: origin, way };
                }
                match self.target_at(w, &aims, REACH_M * by.reach) {
                    Some(Target::Creature(e)) => {
                        let at = w.engine.store.pos(e).unwrap();
                        w.hurt(e, SEVER_HURTS * by.power);
                        End::Place {
                            at,
                            way: scale(&forward(at), -1.),
                        }
                    }
                    Some(Target::Growth(spot, i)) => {
                        let patch = self.growths.get(&spot).unwrap();
                        let g = patch.growths.iter().find(|g| g.index == i).unwrap();
                        let at = g.frame.pos();
                        let way = g.frame.m.col(1);
                        if self.hit(w, spot, i, SEVER_HURTS * by.power, quiet) {
                            End::Place { at, way }
                        } else {
                            miss(REACH_M)
                        }
                    }
                    None => miss(REACH_M),
                }
            }
            Spell::Bind => {
                let length = BRIDGE_M * by.reach;
                let along = if local {
                    let look = w.player.cam_forward();
                    {
                        let along = [0., look[1].max(0.), look[2]];
                        w.body_frame().dir_to_h(rot3([0., 1., 0.], by.turn, along))
                    }
                } else {
                    way
                };
                if local && !w.player.grounded {
                    if !quiet {
                        self.notice(w, "Stand on something first");
                    }
                } else if !w.pay(&[("piece_wood", BIND_WOOD)]) {
                    if !quiet {
                        self.notice(w, "Bind takes 2 wood");
                    }
                } else {
                    let dir = snorm(&along);
                    let side = complete_basis(&origin.p, &[dir])[1];
                    let frame = LocalFrame::upright(origin, &dir, &side, w.params.r_meters);
                    let start = if local {
                        w.body_frame().to_h([0., -0.9 - BRIDGE_R_M + 0.12, 0.6])
                    } else {
                        frame.to_h([0., -0.5, 0.])
                    };
                    w.grow_bridge(start, frame, [0., 1., 0.], length);
                    let at = w.bridges.last().unwrap().to;
                    let way = snorm(&toward(&at.p, &start.in_chart(at.cell)));
                    return End::Place {
                        at,
                        way: scale(&way, -1.),
                    };
                }
                if local {
                    miss(BRIDGE_M)
                } else {
                    let mut frame = LocalFrame::upright(
                        origin,
                        &way,
                        &complete_basis(&origin.p, &[way])[1],
                        w.params.r_meters,
                    );
                    frame.step([0., length, 0.]);
                    End::Place {
                        at: frame.anchor.pos(),
                        way: frame.anchor.m.col(1),
                    }
                }
            }
            Spell::Silk | Spell::Gravity | Spell::Impulse => {
                let far = match s {
                    Spell::Silk => SILK_M,
                    Spell::Gravity => GRAVITY_M,
                    _ => IMPULSE_M,
                };
                let (at, way) = if !local {
                    (origin, way)
                } else if let Some(at) = w
                    .creature_ahead(&aims, far * by.reach, false)
                    .and_then(|e| w.engine.store.pos(e))
                {
                    (at, scale(&forward(at), -1.))
                } else if let Some(at) = w.sight_of(&aims, far * by.reach) {
                    (at, w.outward(at, forward(at)))
                } else {
                    let end = miss(far);
                    if let End::Place { at, .. } = end {
                        if s == Spell::Impulse {
                            self.blast(w, at, by, quiet);
                        }
                    }
                    return end;
                };
                if s == Spell::Impulse {
                    self.blast(w, at, by, quiet);
                } else {
                    let targets = w.in_radius(&at, 3. * by.cast);
                    if targets.is_empty() {
                        let strand = s == Spell::Silk;
                        let until = now + ticks(if strand { 420 } else { 600 });
                        if strand {
                            self.strands.push((you, at, until));
                        }
                        self.ride = Some(Ride {
                            way: if strand { Way::Strand } else { Way::Fall },
                            from: you,
                            to: at,
                            until,
                        });
                    }
                    for (e, _) in targets {
                        if s == Spell::Silk {
                            self.tied.insert(e, now + ticks(HELD));
                        } else {
                            self.shoved.insert(
                                e,
                                Shove {
                                    by: [0., 1.1, 0.],
                                    until: now + ticks(LIFTED),
                                    hurts: FALL_HURTS * by.power,
                                },
                            );
                        }
                    }
                }
                End::Place { at, way }
            }
        }
    }

    /// Whether this splinter is a wand if you cut it now: rarely, but often for as long as you
    /// have none.
    pub(super) fn finds_wand(&self, w: &World, spot: Spot, index: u8) -> bool {
        let kind = w.good_kind(web::SPLINTER);
        let lies = w.items.lying.values().any(|l| l.stack.kind == kind);
        let chance = if lies || w.have(web::SPLINTER) > 0 {
            WAND_LATER
        } else {
            WAND_FIRST
        };
        let xs = [
            w.engine.now as i64,
            spot.chain as i64,
            spot.ring.into(),
            spot.side.into(),
            index.into(),
        ];
        let dice = h3_space::rng::hash_n(w.params.seed ^ 0x5b1a_7e55, &xs);
        f64::from(dice) < chance * f64::from(u32::MAX)
    }

    /// Take `amount` of a growth's health, and what it gives if that was the last of it. False
    /// if nothing came of it.
    pub(super) fn hit(
        &mut self,
        w: &mut World,
        spot: Spot,
        index: u8,
        amount: f64,
        quiet: bool,
    ) -> bool {
        let patch = self.growths.get(&spot);
        let Some(g) = patch.and_then(|p| p.growths.iter().find(|g| g.index == index)) else {
            return false;
        };
        let now = w.engine.now;
        let health = g.prefab().health;
        let had = self.growths.lost(spot, index, now);
        if had + amount < health - 1e-6 {
            self.growths.wound(spot, index, had + amount, now);
            return true;
        }
        let broke = self.cut(w, spot, index, quiet);
        if broke {
            self.growths.show(spot, index, now, true);
        } else if had > 0.0 {
            self.growths.wound(spot, index, had, now);
        }
        broke
    }

    /// Cut a growth and take what it gives. False if there is no room for it; `quiet` keeps
    /// that to itself.
    pub(super) fn cut(&mut self, w: &mut World, spot: Spot, index: u8, quiet: bool) -> bool {
        let Some(patch) = self.growths.get(&spot) else {
            return false;
        };
        let Some(g) = patch.growths.iter().find(|g| g.index == index) else {
            return false;
        };
        let gives: Vec<_> = if g.what == SPLINTER && self.finds_wand(w, spot, index) {
            vec![(web::SPLINTER, 1)]
        } else {
            let gives = g.prefab().gives.iter();
            gives.map(|g| (super::goods::id_of(g.0), g.1)).collect()
        };
        if !gives.iter().all(|&(id, n)| w.fits(id, n)) {
            if !quiet {
                self.notice(w, "The pouch is full");
            }
            return false;
        }
        let mut told = vec![];
        for (id, n) in gives {
            self.gain(w, id, n);
            let label = super::goods::good(id).map_or(id, |g| g.label);
            told.push(format!("+{n} {label}"));
        }
        self.growths.cut_down(spot, index, w.engine.now);
        self.notice(w, &told.join("   "));
        true
    }

    /// A bolt of yours lands at `at`.
    pub(in crate::world) fn bolt_lands(&mut self, w: &mut World, at: &Position, hurts: f64) {
        self.reap(w, at, BOLT_M, BOLT_CUTS * hurts, false);
    }

    /// Hit everything that gives something around `at`.
    fn reap(&mut self, w: &mut World, at: &Position, radius: f64, hurts: f64, quiet: bool) {
        let r_m = w.params.r_meters;
        let near = |g: &super::growths::Growth| {
            let middle = [0.0, g.prefab().middle * g.size as f64, 0.0];
            let middle = LocalFrame::new(g.frame, r_m).to_h(middle);
            g.frame.pos().dist(at).min(middle.dist(at)) * r_m <= radius
        };
        let all = self.growths.standing();
        let all = all.filter(|(_, _, g)| !g.prefab().gives.is_empty() && near(g));
        let all: Vec<_> = all.map(|(s, _, g)| (*s, g.index)).collect();
        for (spot, index) in all {
            self.hit(w, spot, index, hurts, quiet);
        }
    }

    /// Throw everything near `at` away from there, you too.
    fn blast(&mut self, w: &mut World, at: Position, by: &Numbers, quiet: bool) {
        let radius = BLAST_M * by.size;
        let hurts = BLAST_CUTS * BLAST_HURTS * by.power;
        self.reap(w, &at, radius, hurts, quiet);
        let speed = BLAST_MS * by.power;
        for (e, _) in w.in_radius(&at, radius) {
            let f = &w.creatures.walkers[&e].frame;
            let [x, _, z] = f.to_m(&at);
            let d = x.hypot(z);
            let (x, z) = if d > 1e-6 { (-x / d, -z / d) } else { (0., 1.) };
            let v = if self.gliding.get(&e).is_some_and(|&t| t > w.now()) {
                speed * 2.
            } else {
                speed
            };
            self.shoved.insert(
                e,
                Shove {
                    by: [x * v, 0.45 * v, z * v],
                    until: w.now() + 24,
                    hurts: 0.,
                },
            );
            w.hurt(e, BLAST_HURTS * by.power);
        }
        if w.body_pos().dist(&at) * w.params.r_meters <= radius {
            let [x, _, z] = w.body_frame().to_m(&at);
            let d = x.hypot(z);
            let (x, z) = if d > 1e-6 { (-x / d, -z / d) } else { (0., 1.) };
            for (i, k) in [x, 0.9, z].into_iter().enumerate() {
                w.player.vel[i] += k * speed / w.params.r_meters;
                w.player.fly_vel[i] += k * speed / w.params.r_meters;
            }
        }
        self.bursts.push((at, w.now()));
    }
}

/// A branch you have grown. It pulls you like any other.
#[derive(Clone, Copy, Debug)]
pub struct Bridge {
    pub from: Position,
    pub to: Position,
}

impl World {
    /// Grow one from `from` in the direction `way` of the frame `f`.
    fn grow_bridge(&mut self, from: Position, f: LocalFrame, way: [f64; 3], length: f64) {
        let r_m = self.params.r_meters;
        let long = (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
        let way = way.map(|x| x / long);
        // a frame at its foot that looks along it
        let mut foot = f;
        foot.anchor.move_to(&from);
        let line = snorm(&foot.dir_to_h(way));
        let side = complete_basis(&foot.anchor.pos().p, &[line]);
        let mut m = foot.anchor.m;
        m.set_col(0, &side[1]);
        m.set_col(1, &side[2]);
        m.set_col(2, &scale(&line, -1.0));
        if m.det() < 0.0 {
            m.set_col(0, &scale(&side[1], -1.0));
        }
        let cell = foot.anchor.cell;
        let along = LocalFrame::new(Frame { cell, m }, r_m);
        let mut dice = crate::rng::Rng::new(self.engine.now as u32 ^ self.edits.len() as u32);
        // three crooked pieces that overlap
        let mut ops = vec![];
        for i in 0..3 {
            let thick = BRIDGE_R_M * [0.86, 0.8, 0.74][i];
            let mut piece = along;
            piece.step([
                0.14 * (dice.next() - 0.5),
                0.14 * (dice.next() - 0.5),
                -(length / 6.0) * (2 * i + 1) as f64,
            ]);
            let roll = rot([0.0, 0.0, 1.0], dice.range(0.0, 1.5));
            let bend = rot([0.0, 1.0, 0.0], 0.12 * (dice.next() - 0.5));
            let m = piece.anchor.m.mul(&bend).mul(&roll);
            let half = [thick, thick, length / 6.0 + 0.35].map(|x| x / r_m);
            ops.push(EditOp::cuboid(
                piece.anchor.cell,
                m.col(3),
                [m.col(0), m.col(1), m.col(2)],
                half,
                EditMode::Fill,
            ));
        }
        for op in ops {
            self.edits.push(op);
            // the streamer answers every edit: nothing comes of these
            self.items.owe(self.engine.now, 0);
            self.wake_items(&op);
            let _ = self.tx.send(Cmd::Edit(self.engine.body.0, op));
        }
        self.engine.bus.push(Event::TerrainChanged { at: from });
        self.bridges.push(Bridge {
            from: along.anchor.pos(),
            to: along.to_h([0.0, 0.0, -length]),
        });
        self.place_bridges();
    }

    /// Work out what the bridges pull with, in the chart that the ground is in now.
    pub(in crate::world) fn place_bridges(&mut self) {
        let center = self.snap.center;
        let r_m = self.params.r_meters;
        self.bridge_caps = self
            .bridges
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let (a, b) = (b.from.in_chart(center), b.to.in_chart(center));
                let n0 = complete_basis(&a, &[snorm(&toward(&a, &b))])[1];
                let r = BRIDGE_R_M / r_m;
                let mut c = crate::solid::Capsule::new(a, b, r, 0.85 * r, n0, 0.0, r);
                // no tree has such a chain
                c.chain = 1 << 63 | i as u64;
                c.g_rel = 1.0;
                c
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_spell_has_a_graft() {
        for s in Spell::ALL {
            assert_eq!(Spell::of_graft(s.about().graft), Some(s));
        }
    }
}
