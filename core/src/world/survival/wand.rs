//! The wand and its nine spells. A wand has four sockets that never move: what the first
//! button does, what the second does, what goes on all the time, and what happens where a
//! bolt lands. Mana is the only limit.

use super::super::*;
use super::growths::Spot;
use super::{goods::POCKETS, Ride, Survival, Way};
use h3_engine::query::{dir_of, Probe};
use h3_game::items::Stack;

/// A wand keeps its spells and mana wherever the stack goes.
#[derive(Clone, Debug)]
pub struct Wand {
    pub mana: f64,
    pub sockets: [Option<Spell>; 4],
    pub(super) ready: [u64; 4],
}

impl Wand {
    pub fn new(mana: f64) -> Self {
        Self {
            mana,
            sockets: [Some(Spell::Sever), None, Some(Spell::Light), None],
            ready: [0; 4],
        }
    }
}

impl World {
    pub fn select_place(&mut self, place: u8) {
        if place as usize >= items::PLACES || self.is_dead() {
            return;
        }
        if let Some(s) = &mut self.survival {
            s.selected = (s.selected != Some(place)).then_some(place);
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
        let twig = w.good_kind("twig_wand");
        let ash = w.good_kind("ash_wand");
        let mut assign = |stack: &mut Stack| {
            if (stack.kind == twig || stack.kind == ash) && !self.wands.contains_key(&stack.own) {
                let mut n = 1;
                while self.wands.contains_key(&n) {
                    n += 1;
                }
                self.wands.insert(n, Wand::new(super::MANA));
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
        let most = self.most_mana();
        for place in 0..items::PLACES as u8 {
            let Some((_, n)) = self.on_bar(w, place) else {
                continue;
            };
            let wand = self.wands.get_mut(&n).unwrap();
            let drain = match wand.sockets[STEADY] {
                Some(spell) if self.selected == Some(place) && self.shines => spell.about().mana,
                _ => 0.0,
            };
            let gain = super::MANA_S * (1.0 + 0.25 * self.boons.mana);
            wand.mana = if dead {
                most
            } else {
                (wand.mana + (gain - drain) * TICK_S).clamp(0.0, most)
            };
        }
    }
}

/// The sockets.
pub const FIRST: usize = 0;
pub const SECOND: usize = 1;
pub const STEADY: usize = 2;
pub const ON_HIT: usize = 3;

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
    /// Ticks from one cast to the next.
    pub every: u64,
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
        const fn a(
            graft: &'static str,
            label: &'static str,
            mana: f64,
            every: u64,
            has_power: bool,
        ) -> About {
            About {
                graft,
                label,
                mana,
                every,
                has_power,
            }
        }
        static ALL: [About; 9] = [
            a("graft_light", "Light", 0.3, 1, false),
            a("graft_sever", "Sever", 4.0, 22, true),
            a("graft_bind", "Bind", 15.0, 40, false),
            a("graft_bolt", "Bolt", 12.0, 24, true),
            a("graft_silk", "Silk strand", 15.0, 40, false),
            a("graft_impulse", "Impulse", 20.0, 45, true),
            a("graft_perception", "Perception", 5.0, 1, false),
            a("graft_gravity", "Gravity", 30.0, 60, true),
            a("graft_sail", "Glide", 1.0, 20, false),
        ];
        &ALL[self as usize]
    }

    pub fn of_graft(id: &str) -> Option<Spell> {
        Spell::ALL.into_iter().find(|s| s.about().graft == id)
    }

    /// Whether it goes on all the time instead of being cast.
    pub fn steady(self) -> bool {
        matches!(self, Spell::Light | Spell::Perception)
    }

    pub fn fits(self, socket: usize) -> bool {
        match socket {
            STEADY => self.steady(),
            // a bolt that casts a bolt would never end
            ON_HIT => !matches!(self, Spell::Bolt | Spell::Perception | Spell::Sail),
            _ => !self.steady(),
        }
    }
}

/// How far Sever reaches, and what it takes from a creature.
pub const REACH_M: f64 = 3.8;
const SEVER_HURTS: f64 = 25.0;
/// How far the others can be aimed (m).
const SILK_M: f64 = 32.0;
const IMPULSE_M: f64 = 26.0;
const GRAVITY_M: f64 = 45.0;
/// How long (ticks) silk holds a creature, and a strand can be seen.
const HELD: u64 = 300;
const STRAND_LASTS: u64 = 900;
/// An impulse: how far around it reaches (m), how fast what it throws goes (m/s) and what
/// it takes.
const BLAST_M: f64 = 6.5;
const BLAST_MS: f64 = 9.0;
const BLAST_HURTS: f64 = 15.0;
/// Creatures hang in the air for so long (ticks) and are hurt when they fall.
const LIFTED: u64 = 240;
const FALL_HURTS: f64 = 30.0;
/// How long (ticks) a sail stays spread, and how long before its end you can renew it.
pub const SAILS: u64 = 600;
const SAIL_AGAIN: u64 = 60;
/// A light left where a bolt landed.
const LEFT_LIGHT: u64 = 90 * 60;
/// Wood for a Bind.
pub const BIND_WOOD: u64 = 2;

/// What is grown with Bind: how long and thick it is (m).
const BRIDGE_M: f64 = 8.0;
const BRIDGE_R_M: f64 = 0.9;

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
        let q = self.aimed_at(&self.player, far)?;
        let mut at = Position::new(self.player.cell, q);
        at.rechart();
        Some(at)
    }

    /// Your eyes as of the last tick, not as they are on screen.
    pub(super) fn eyes_now(&self) -> LocalFrame {
        let m = self.player.camera();
        let cell = self.player.cell;
        LocalFrame::new(Frame { cell, m }, self.params.r_meters)
    }

    /// The creature nearest to the line of sight, no farther than `far` (m).
    fn creature_ahead(&self, far: f64) -> Option<Entity> {
        let eyes = self.eyes_now();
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
    /// What Sever would cut now.
    pub fn target(&self, w: &World) -> Option<Target> {
        if let Some(e) = w.creature_ahead(REACH_M) {
            return Some(Target::Creature(e));
        }
        let eyes = w.eyes_now();
        let from = eyes.anchor.pos();
        let r_m = w.params.r_meters;
        let near = |at: &Position, far: f64| at.dist(&from) * r_m < far;
        let mut best: Option<(f64, Target)> = None;
        for (spot, p) in self.growths.patches() {
            if !near(&p.at, REACH_M + 6.0) {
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
                if z > 0.0 || x * x + y * y + z * z > REACH_M * REACH_M {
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

    /// Cast what is in a socket, if it is time and there is mana for it.
    pub(super) fn cast(&mut self, w: &mut World, socket: usize) {
        let now = w.engine.now;
        let Some(own) = self.in_hand(w) else { return };
        let wand = &self.wands[&own];
        let Some(spell) = wand.sockets[socket] else {
            return;
        };
        if now < wand.ready[socket] {
            return;
        }
        let about = spell.about();
        if wand.mana < about.mana {
            if spell != Spell::Sever || self.target(w).is_some() {
                self.notice(w, "Not enough mana");
            }
            return;
        }
        let done = match spell {
            Spell::Sever => self.sever(w),
            Spell::Bolt => w.cast_bolt(w.engine.body),
            Spell::Bind => self.bind(w),
            Spell::Silk => match w.creature_ahead(SILK_M) {
                Some(e) => self.tie(w, e),
                None => match w.sight(SILK_M) {
                    Some(at) => self.string(w, at),
                    None => false,
                },
            },
            Spell::Impulse => {
                let at = w
                    .creature_ahead(IMPULSE_M)
                    .and_then(|e| w.engine.store.pos(e));
                match at.or_else(|| w.sight(IMPULSE_M)) {
                    Some(at) => self.blast(w, at),
                    None => false,
                }
            }
            Spell::Gravity => match w.creature_ahead(GRAVITY_M) {
                Some(e) => self.lift(w, e),
                None => match w.sight(GRAVITY_M) {
                    Some(at) => self.fall_to(w, at),
                    None => false,
                },
            },
            Spell::Sail => self.spread(now),
            Spell::Light | Spell::Perception => false,
        };
        if done {
            if spell == Spell::Bolt {
                self.last_bolt = Some(own);
            }
            let wand = self.wands.get_mut(&own).unwrap();
            wand.mana -= about.mana;
            wand.ready[socket] = now + about.every;
            self.swung = now;
        }
    }

    /// A bolt landed: do what the last socket says.
    pub(super) fn landed(&mut self, w: &mut World, at: Position, hit: Option<Entity>) {
        let Some(own) = self.last_bolt else { return };
        let wand = &self.wands[&own];
        let Some(spell) = wand.sockets[ON_HIT] else {
            return;
        };
        let mana = if spell == Spell::Light {
            5.0
        } else {
            spell.about().mana
        };
        if wand.mana < mana {
            return;
        }
        let hit = hit.filter(|&e| w.engine.store.alive(e));
        let done = match spell {
            Spell::Light => {
                self.lit.push((at, w.engine.now + LEFT_LIGHT));
                true
            }
            Spell::Sever => self.reap(w, &at),
            Spell::Bind => self.sprout(w, &at),
            Spell::Silk => match hit {
                Some(e) => self.tie(w, e),
                None => self.string(w, at),
            },
            Spell::Impulse => self.blast(w, at),
            Spell::Gravity => match hit {
                Some(e) => self.lift(w, e),
                None => self.fall_to(w, at),
            },
            Spell::Bolt | Spell::Perception | Spell::Sail => false,
        };
        if done {
            self.wands.get_mut(&own).unwrap().mana -= mana;
        }
    }

    /// Spread your sail. While it is, only its last second can be made longer: hold the
    /// button and it stays.
    fn spread(&mut self, now: u64) -> bool {
        if self.sail > now + SAIL_AGAIN {
            return false;
        }
        self.unfurled = !self.sails(now) || self.ride.is_none();
        self.sail = now.max(self.sail) + SAILS;
        true
    }

    fn sever(&mut self, w: &mut World) -> bool {
        match self.target(w) {
            Some(Target::Creature(e)) => {
                w.hurt(e, SEVER_HURTS);
                true
            }
            Some(Target::Growth(spot, index)) => self.cut(w, spot, index),
            None => false,
        }
    }

    /// Cut a growth and take what it gives. False if there is no room for it.
    pub(super) fn cut(&mut self, w: &mut World, spot: Spot, index: u8) -> bool {
        let Some(patch) = self.growths.get(&spot) else {
            return false;
        };
        let Some(g) = patch.growths.iter().find(|g| g.index == index) else {
            return false;
        };
        let gives: Vec<_> = g
            .prefab()
            .gives
            .iter()
            .map(|g| (super::goods::id_of(g.0), g.1))
            .collect();
        if !gives.iter().all(|&(id, n)| w.fits(id, n)) {
            self.notice(w, "The pouch is full");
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

    /// Sever where a bolt lands: everything ripe around it.
    fn reap(&mut self, w: &mut World, at: &Position) -> bool {
        let r_m = w.params.r_meters;
        let near = |g: &super::growths::Growth| g.frame.pos().dist(at) * r_m < 2.2;
        let all = self.growths.standing();
        let all = all.filter(|(_, _, g)| !g.prefab().gives.is_empty() && near(g));
        let all: Vec<_> = all.map(|(s, _, g)| (*s, g.index)).collect();
        let mut any = false;
        for (spot, index) in all {
            any |= self.cut(w, spot, index);
        }
        any
    }

    /// Grow a branch from under your feet to where you look, or straight on if you look
    /// down.
    fn bind(&mut self, w: &mut World) -> bool {
        if !w.player.grounded {
            self.notice(w, "Stand on something first");
            return false;
        }
        if !w.pay(&[("piece_wood", BIND_WOOD)]) {
            self.notice(w, "Bind takes 2 wood");
            return false;
        }
        let you = w.body_frame();
        let look = w.player.cam_forward();
        let way = [0.0, look[1].max(0.0), look[2]];
        let foot = 0.9 + BRIDGE_R_M - 0.12;
        let from = you.to_h([0.0, -foot, 0.6]);
        w.grow_bridge(from, you, way);
        true
    }

    /// Bind where a bolt lands: a branch straight up.
    fn sprout(&mut self, w: &mut World, at: &Position) -> bool {
        let g = Ground(w.field()).gravity(at);
        if mdot(&g, &g) < 1e-24 || !w.pay(&[("piece_wood", BIND_WOOD)]) {
            return false;
        }
        let up = scale(&g, -1.0);
        let any = complete_basis(&at.p, &[snorm(&up)])[1];
        let f = LocalFrame::upright(*at, &up, &any, w.params.r_meters);
        w.grow_bridge(f.to_h([0.0, -0.5, 0.0]), f, [0.0, 1.0, 0.0]);
        true
    }

    /// Hold a creature with silk.
    fn tie(&mut self, w: &mut World, e: Entity) -> bool {
        self.tied.insert(e, w.engine.now + HELD);
        true
    }

    /// Glide along a strand to `to`.
    fn string(&mut self, w: &mut World, to: Position) -> bool {
        let from = w.body_pos();
        let now = w.engine.now;
        self.strands.push((from, to, now + STRAND_LASTS));
        self.ride = Some(Ride {
            way: Way::Strand,
            from,
            to,
            until: now + 420,
        });
        true
    }

    fn fall_to(&mut self, w: &mut World, to: Position) -> bool {
        self.ride = Some(Ride {
            way: Way::Fall,
            from: w.body_pos(),
            to,
            until: w.engine.now + 600,
        });
        true
    }

    fn lift(&mut self, w: &mut World, e: Entity) -> bool {
        let shove = Shove {
            by: [0.0, 1.1, 0.0],
            until: w.engine.now + LIFTED,
            hurts: FALL_HURTS,
        };
        self.shoved.insert(e, shove);
        true
    }

    /// Throw everything near `at` away from there, you too.
    fn blast(&mut self, w: &mut World, at: Position) -> bool {
        let r_m = w.params.r_meters;
        let mut hurt = vec![];
        for (&e, walker) in &w.creatures.walkers {
            let f = &walker.frame;
            let [x, _, z] = f.to_m(&at);
            if f.anchor.pos().dist(&at) * r_m > BLAST_M {
                continue;
            }
            let flat = x.hypot(z).max(0.2);
            let by = [-x / flat * BLAST_MS, 0.45 * BLAST_MS, -z / flat * BLAST_MS];
            let shove = Shove {
                by,
                until: w.engine.now + 24,
                hurts: 0.0,
            };
            self.shoved.insert(e, shove);
            hurt.push(e);
        }
        for e in hurt {
            w.hurt(e, BLAST_HURTS);
        }
        let you = w.body_frame();
        let from = you.to_m(&at);
        let far = (from[0] * from[0] + from[1] * from[1] + from[2] * from[2]).sqrt();
        if far < BLAST_M {
            let speed = BLAST_MS * (1.3 - far / BLAST_M);
            w.throw(from.map(|x| -x), speed);
            // off the ground, or your feet hold you
            w.player.vel[1] += 0.45 * speed / r_m;
        }
        self.bursts.push((at, w.engine.now));
        true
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
    fn grow_bridge(&mut self, from: Position, f: LocalFrame, way: [f64; 3]) {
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
                -(BRIDGE_M / 6.0) * (2 * i + 1) as f64,
            ]);
            let roll = rot([0.0, 0.0, 1.0], dice.range(0.0, 1.5));
            let bend = rot([0.0, 1.0, 0.0], 0.12 * (dice.next() - 0.5));
            let m = piece.anchor.m.mul(&bend).mul(&roll);
            let half = [thick, thick, BRIDGE_M / 6.0 + 0.35].map(|x| x / r_m);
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
            to: along.to_h([0.0, 0.0, -BRIDGE_M]),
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
    fn every_spell_has_a_socket() {
        for s in Spell::ALL {
            assert_eq!(Spell::of_graft(s.about().graft), Some(s));
            assert!((0..4).any(|k| s.fits(k)), "{s:?}");
        }
        assert!(!Spell::Bolt.fits(ON_HIT) && !Spell::Light.fits(FIRST));
    }
}
