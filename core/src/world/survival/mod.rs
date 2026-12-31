//! Survival in the living tree: what you gather, what your wand does, what you make of it
//! at stations, what the pouch does for you, and who lives here. A world has it or is a
//! sandbox, as all worlds were before.

pub mod currents;
pub mod goods;
pub mod growths;
#[cfg(test)]
mod health_tests;
pub mod homes;
pub mod magic;
pub mod pieces;
#[cfg(test)]
mod play;
mod pulse;
#[cfg(test)]
mod splinter_tests;
mod start;
#[cfg(test)]
mod tests;
pub mod wand;
pub mod web;

use super::*;
use currents::Current;
use goods::Boons;
use growths::Growths;
use homes::{Region, Tenant};
use std::collections::BTreeMap;
use wand::{Shove, Spell, Wand};
use web::{Knot, No, WandKind, Web};

/// How much of a wand's own mana a sap heart of strength 1 adds to it.
const HEART: f64 = 0.4;
/// Health that comes back in a second by itself, and what an ember seed adds.
pub(super) const HEAL_S: f64 = 0.25;
const EMBER_S: f64 = 1.0;
/// How much faster a quick knot makes you, how much lighter a feather stone, and how much
/// farther a clear lens lets the wand shine.
const KNOT: f64 = 0.22;
const FEATHER: f64 = 0.22;
const LENS: f64 = 0.4;
/// How far (m) the wand shines, with Light and without.
const EMBERS_M: f64 = 4.0;
/// You reach a station from so far (m).
pub const STATION_M: f64 = 3.4;
/// Ticks between two bites or sips.
const EAT_EVERY: u64 = 30;
/// Under a sail you weigh so much of what you do without, and fall no faster than this (m/s).
const SAIL_WEIGHT: f64 = 0.3;
const SAIL_FALL_MS: f64 = 5.0;
/// How long a notice stays (ticks).
const NOTICE: u64 = 150;

/// How you are being moved when you don't walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// Along a strand of silk.
    Strand,
    /// Toward something that pulls you instead of the ground.
    Fall,
    /// In a current, with a sail.
    Current,
}

#[derive(Clone, Copy, Debug)]
pub struct Ride {
    pub way: Way,
    pub from: Position,
    pub to: Position,
    pub until: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationKind {
    Grafting,
    Loom,
}

impl StationKind {
    pub fn name(self) -> &'static str {
        match self {
            StationKind::Grafting => "grafting",
            StationKind::Loom => "loom",
        }
    }
    pub fn named(name: &str) -> Option<StationKind> {
        [StationKind::Grafting, StationKind::Loom]
            .into_iter()
            .find(|k| k.name() == name)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub kind: StationKind,
    pub frame: Frame,
}

/// What the body feels besides the ground, until the next tick.
#[derive(Clone, Copy, Debug)]
pub(super) struct Moved {
    pub bent: Option<field::Bent>,
    /// Dragged toward a place, so fast (m/s).
    pub drag: Option<(Position, f64)>,
    /// Times the usual speed, and the usual weight.
    pub pace: f64,
    pub weight: f64,
    pub bound: bool,
    pub adhere: bool,
    /// You fall no faster than this (m/s).
    pub floats: Option<f64>,
}

impl Default for Moved {
    fn default() -> Moved {
        Moved {
            bent: None,
            drag: None,
            pace: 1.0,
            weight: 1.0,
            bound: false,
            adhere: false,
            floats: None,
        }
    }
}

pub struct Survival {
    pub magic: magic::Magic,
    pub wands: BTreeMap<u32, Wand>,
    pub selected: Option<u8>,
    pub(in crate::world) found_splinter_wand: bool,

    pub stations: Vec<Station>,
    pub growths: Growths,
    pub(super) homes: BTreeMap<Region, Tenant>,
    /// Lights that bolts left, and until when they last.
    pub lit: Vec<wand::Lit>,
    pub(super) light_id: u64,
    /// Where you woke up: a few things lie there that don't lie anywhere by chance.
    pub(super) woke: Option<Frame>,
    // none of the rest is saved
    pulses: pulse::Pulses,
    weaving: bool,
    buttons: [bool; 2],
    /// When a spell was last cast.
    pub swung: u64,
    strike_ready: u64,
    pub ride: Option<Ride>,
    /// Strands of silk: from, to, and until when they can be seen.
    pub strands: Vec<(Position, Position, u64)>,
    /// Where something burst, and when.
    pub bursts: Vec<(Position, u64)>,
    pub(super) tied: BTreeMap<Entity, u64>,
    pub(super) shoved: BTreeMap<Entity, Shove>,
    pub worn: Vec<wand::Worn>,
    pub(super) keen: BTreeMap<Entity, u64>,
    pub(super) gliding: BTreeMap<Entity, u64>,
    unfurled: bool,
    /// The currents around you, the nearest first. Perception shows them.
    pub currents: Vec<Current>,
    riding: Option<currents::Rider>,
    in_stream: bool,
    ate: u64,
    notice: String,
    notice_until: u64,
    pub boons: Boons,
    /// The tree you were on a moment ago.
    tree: Option<u64>,

    /// You were dead in the last tick.
    fell: bool,
}

impl Default for Survival {
    fn default() -> Survival {
        Survival {
            magic: Default::default(),
            wands: BTreeMap::new(),
            found_splinter_wand: false,
            selected: Some(0),

            stations: vec![],
            growths: Growths::default(),
            homes: BTreeMap::new(),
            lit: vec![],
            light_id: 0,
            woke: None,
            pulses: Default::default(),
            weaving: false,
            buttons: [false; 2],
            swung: 0,
            strike_ready: 0,
            ride: None,
            strands: vec![],
            bursts: vec![],
            tied: BTreeMap::new(),
            shoved: BTreeMap::new(),
            worn: vec![],
            keen: BTreeMap::new(),
            gliding: BTreeMap::new(),
            unfurled: false,
            currents: vec![],
            riding: None,
            in_stream: false,
            ate: 0,
            notice: String::new(),
            notice_until: 0,
            boons: Boons::default(),
            tree: None,

            fell: false,
        }
    }
}

/// Of what a player can press, what means something here.
pub(super) fn wand_input(i: &FrameInput, dead: bool) -> FrameInput {
    FrameInput {
        dig: i.dig,
        cast: i.cast || i.fill,
        respawn: i.respawn && dead,
        player: Input {
            hook: false,
            toggle_fly: false,
            brake: false,
            up: 0.0,
            reel_fast: false,
            ..i.player
        },
        ..Default::default()
    }
}

impl Survival {
    pub fn most_mana(&self, kind: &WandKind) -> f64 {
        kind.mana * (1.0 + HEART * self.boons.mana)
    }
    /// What just happened, in a few words, while it is news.
    pub fn notice_at(&self, now: u64) -> &str {
        if now < self.notice_until {
            &self.notice
        } else {
            ""
        }
    }
    pub(super) fn notice(&mut self, w: &World, text: &str) {
        self.notice.clear();
        self.notice.push_str(text);
        self.notice_until = w.engine.now + NOTICE;
    }
    pub fn effect_range(&self, spell: Spell, now: u64) -> f64 {
        self.worn
            .iter()
            .filter(|a| a.spell == spell)
            .map(|a| a.range * a.strength(now))
            .fold(0., f64::max)
    }
    pub fn perceives(&self, w: &World) -> bool {
        self.effect_range(Spell::Perception, w.now()) > 0.
    }
    pub fn lights(&self, w: &World) -> bool {
        self.effect_range(Spell::Light, w.now()) > 0.
    }
    pub fn station(&self, kind: StationKind) -> impl Iterator<Item = &Station> {
        self.stations.iter().filter(move |s| s.kind == kind)
    }

    /// Top up an existing stack in the hotbar before the pouch.
    fn gain(&mut self, w: &mut World, id: &'static str, n: u64) -> u64 {
        let kind = w.good_kind(id);
        w.give(kind, n)
    }

    /// One tick, before anything else.
    pub(super) fn tick(&mut self, w: &mut World) {
        let now = w.engine.now;
        self.growths_and_homes(w);
        self.advance_magic(w);
        self.strands.retain(|s| s.2 > now);
        for light in self.lit.iter().filter(|l| l.until <= now) {
            self.magic.sounds.emit("field_end", light.at);
        }
        for effect in &self.worn {
            if effect.spell == Spell::Light && !effect.held && effect.until <= now {
                self.magic.sounds.emit("field_end", w.body_pos());
            }
        }
        self.lit.retain(|l| l.until > now);
        self.worn.retain(|a| a.held || a.until > now);
        self.keen
            .retain(|&e, t| *t > now && w.engine.store.alive(e));
        self.gliding
            .retain(|&e, t| *t > now && w.engine.store.alive(e));
        self.bursts.retain(|b| b.1 + 40 > now);
        self.tied
            .retain(|&e, t| *t > now && w.engine.store.alive(e));
        self.number_wands(w);
        w.moved = Moved::default();

        if w.is_dead() {
            self.fell = true;
            self.ride = None;
            self.riding = None;
            self.tick_pulses(w, false, false);
            self.buttons = [false; 2];
            return;
        }
        if std::mem::take(&mut self.fell) {
            w.send_home(&mut self.homes);
        }
        if now.is_multiple_of(10) || self.boons == Boons::default() {
            self.boons = w.boons();
        }
        let b = self.boons;
        w.engine
            .store
            .heal(w.engine.body, (HEAL_S + EMBER_S * b.heal) * TICK_S);

        w.moved.pace = 1.0 + KNOT * b.quick;
        w.moved.weight = 1.0 - FEATHER * b.light;
        w.moved.bound = now < w.fights.bound;
        let down = [w.digging.is_some(), w.fights.casting];
        let press = down
            .iter()
            .zip(self.buttons)
            .any(|(&held, was)| held && !was);
        self.buttons = down;
        self.tick_pulses(w, down[0], down[1]);
        if let Some(i) = self
            .selected
            .filter(|_| down.contains(&true) && self.in_hand(w).is_none())
        {
            let cell = goods::POCKETS + i as u16;
            if let Some(g) = w.pocket(cell as usize).and_then(|(id, _)| goods::good(id)) {
                if g.id == "piece_wood" && now >= self.strike_ready {
                    self.strike(w);
                } else if press {
                    self.consume(w, g, goods::slot_of(cell));
                }
            }
        }
        if self.sails(now) && !w.player.grounded {
            w.moved.weight *= SAIL_WEIGHT;
            w.moved.floats = Some(SAIL_FALL_MS);
        }
        self.currents(w);
        self.go_along(w);
        self.apply_fields(w);
        self.watch_tree(w);
        if now.is_multiple_of(10) {
            self.walls(w);
        }
    }

    /// What near you is too hard to walk through.
    fn walls(&self, w: &mut World) {
        let you = w.body_pos();
        let r_m = w.params.r_meters;
        w.walls.clear();
        let near = |at: &Position, far: f64| at.dist(&you) * r_m < far;
        for (spot, p) in self.growths.patches() {
            if !near(&p.at, 12.0) {
                continue;
            }
            for g in &p.growths {
                let k = g.prefab();
                let at = g.frame.pos();
                if k.hard > 0.0 && near(&at, 6.0) && !self.growths.is_cut(spot, g.index) {
                    let size = g.size as f64;
                    w.walls.push((at, k.hard * size, 2.0 * k.middle * size));
                }
            }
        }
        for s in &self.stations {
            if near(&s.frame.pos(), 6.0) {
                w.walls.push((s.frame.pos(), 0.75, 1.1));
            }
        }
    }

    fn growths_and_homes(&mut self, w: &mut World) {
        w.set_out_start(self);
        w.tend_growths(&mut self.growths, false);
        let mut homes = std::mem::take(&mut self.homes);
        w.tend_homes(&mut homes);
        self.homes = homes;
    }

    /// What moves you besides your feet.
    fn go_along(&mut self, w: &mut World) {
        let now = w.engine.now;
        let r_m = w.params.r_meters;
        let Some(ride) = self.ride else { return };
        let you = w.body_pos();
        let left = you.dist(&ride.to) * r_m;
        let let_go = now >= ride.until || w.pressed.jump;
        let done = match ride.way {
            Way::Strand => left < 2.4,
            Way::Fall => left < 1.6 || (left < 6.0 && w.player.grounded),
            Way::Current => !let_go && !self.drift(w),
        };
        if done || let_go {
            w.moved = Moved {
                bent: None,
                drag: None,
                ..w.moved
            };
            self.ride = None;
            if ride.way == Way::Current {
                self.let_go_of_current();
            }
            let fast = w.player.speed_m_s(r_m);
            if fast > 9.0 {
                w.player.vel = w.player.vel.map(|v| v * 9.0 / fast);
            }
            w.pressed.jump &= !let_go;
            return;
        }
        match ride.way {
            Way::Strand => {
                w.moved.bent = Some(field::Bent::Nothing);
                // it slows down before the end
                w.moved.drag = Some((ride.to, 9.0f64.min(2.5 + left)));
            }
            Way::Fall => {
                w.moved.bent = Some(field::Bent::Toward(ride.to, 9.0 / r_m));
                // off the ground first
                if w.player.grounded {
                    w.moved.drag = Some((ride.to, 5.0));
                }
            }
            // see `drift`
            Way::Current => {}
        }
    }

    /// Tell you when you have come to another tree.
    fn watch_tree(&mut self, w: &World) {
        if !w.engine.now.is_multiple_of(30) || !w.player.grounded {
            return;
        }
        let near = w.nearest_tree();
        if near.is_some() && self.tree.is_some() && near != self.tree {
            self.notice(w, "You have left the tree");
        }
        if near.is_some() {
            self.tree = near;
        }
    }
}

impl World {
    /// The tree whose bark is nearest.
    fn nearest_tree(&self) -> Option<u64> {
        let here = self.body_pos().in_chart(self.snap.center);
        let caps = self.snap.gravity.iter();
        let off = caps.map(|c| {
            let (d, t, _) = c.closest(&here);
            (d - c.radius_at(t), c.chain)
        });
        // see `build_caps`: a tree's chains are counted in the last 20 bits
        Some(off.min_by(|a, b| a.0.total_cmp(&b.0))?.1 >> 20)
    }

    /// A living tree from here on: the wand is all you have.
    pub fn start_survival(&mut self) {
        let new = self.survival.is_none();
        self.survival.get_or_insert_with(Survival::default);
        self.live_here();
        if new {
            self.player.pitch = -0.2;
            self.settle_at_start();
        }
    }

    /// Another world: a living tree nobody has been in. What the machine can take stays.
    pub fn new_living_tree(&mut self, seed: u32) {
        let new = WorldParams {
            seed,
            ..Default::default()
        };
        self.params.set_scale(new.r_meters);
        self.params.surface_g = new.surface_g;
        self.params = self.params.with_generation_of(&new);
        self.enter_world(new.test, None);
        self.start_survival();
    }

    /// How the camera and the pouch are in the living tree.
    pub(super) fn live_here(&mut self) {
        self.camera.shoulder = true;
        self.third_person = true;
        self.prepare_pockets();
        self.wild = false;
        self.headlamp = false;
        self.free_building = false;
        self.in_tree = true;
        self.drop_beacon();
    }

    /// Also used after a load, once the saved containers and dropped items are back.
    pub(super) fn prepare_pockets(&mut self) {
        if self.survival.is_none() {
            return;
        }
        if let Some(bag) = self.items.containers.get_mut(items::SATCHEL) {
            bag.grow(goods::RINGS);
        }
        let first = self.items.containers.get(items::HOTBAR).is_none();
        if first {
            let mut bar = h3_game::container::Container::row(items::PLACES);
            bar.put(0, h3_game::items::Stack::of(self.good_kind("twig_wand"), 1));
            self.items.containers.insert(items::HOTBAR, bar);
        }
        self.with_survival(|s, w| {
            s.number_wands(w);
            if first {
                let own = w.stack_at(goods::POCKETS).unwrap().own;
                s.wands.get_mut(&own).unwrap().web = Web::first();
            }
        });
    }

    pub fn traveller_frame(&self) -> LocalFrame {
        LocalFrame::new(self.shown, self.params.r_meters)
    }

    /// Where the tip of the wand is: right of you, in your hand.
    pub fn wand_tip(&self) -> Position {
        self.traveller_frame().to_h(WAND_TIP)
    }

    /// Where on the screen the wand points, in the camera's metres: it aims from the body,
    /// not from the camera.
    pub fn wand_sight(&self) -> [f64; 2] {
        let r = self.params.r_meters;
        let target = self.survival.as_ref().and_then(|s| s.target(self));
        let at = match target {
            Some(wand::Target::Creature(e)) => self.engine.store.pos(e),
            Some(wand::Target::Growth(spot, i)) => self.survival.as_ref().and_then(|s| {
                let p = s.growths.get(&spot)?;
                let g = p.growths.iter().find(|g| g.index == i)?;
                let high = g.prefab().middle * g.size as f64;
                Some(LocalFrame::new(g.frame, r).to_h([0.0, high, 0.0]))
            }),
            None => None,
        };
        let far = at.or_else(|| self.sight(45.0));
        let at = far.unwrap_or_else(|| self.eyes().to_h([0.0, 0.0, -30.0]));
        let [x, y, z] = LocalFrame::new(self.camera.frame, r).to_m(&at);
        if z < -0.01 {
            [-x / z, y / z]
        } else {
            [0.0; 2]
        }
    }

    /// Whether silk holds you.
    pub fn bound(&self) -> bool {
        self.moved.bound
    }

    /// The station you can use from here. Of two, rather the one you face.
    pub fn station_near(&self) -> Option<StationKind> {
        let s = self.survival.as_ref()?;
        let you = self.traveller_frame();
        let near = s.stations.iter().filter_map(|s| {
            let [x, y, z] = you.to_m(&s.frame.pos());
            let far = (x * x + y * y + z * z).sqrt();
            // behind you counts as three times as far
            let ahead = -z / x.hypot(z).max(0.1);
            (far < STATION_M).then_some((far * (2.0 - ahead), s.kind))
        });
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }

    /// Small, loose growths can be taken without casting Sever.
    fn within_reach(&self) -> Option<(growths::Spot, u8, &'static str)> {
        if self.is_dead() {
            return None;
        }
        let s = self.survival.as_ref()?;
        let wand::Target::Growth(spot, i) = s.target(self)? else {
            return None;
        };
        let g = s
            .growths
            .get(&spot)?
            .growths
            .iter()
            .find(|g| g.index == i)?;
        matches!(g.what, growths::TWIG | growths::STUCK | growths::GLOWCAP).then_some((
            spot,
            i,
            g.prefab().label,
        ))
    }

    pub fn pickup_label(&self) -> &'static str {
        self.within_reach().map_or("", |(_, _, label)| label)
    }

    pub fn pick_up_ahead(&mut self) -> bool {
        let Some((spot, i, _)) = self.within_reach() else {
            return false;
        };
        self.with_survival(|s, w| {
            let Some(g) = s
                .growths
                .get(&spot)
                .and_then(|p| p.growths.iter().find(|g| g.index == i))
            else {
                return false;
            };
            let at = g.frame.pos();
            let cue = if g.what == growths::GLOWCAP {
                "gather"
            } else {
                "pickup"
            };
            if !s.cut(w, spot, i, false) {
                return false;
            }
            s.magic.sounds.emit(cue, at);
            true
        })
    }

    /// Move a stack or part of it between pouch and hotbar cells.
    pub fn shift_pocket(&mut self, from: u16, to: u16, n: u64) {
        if self.in_tree && !self.is_dead() {
            if let (Some(a), Some(b)) = (goods::slot_of(from), goods::slot_of(to)) {
                let old = self.held();
                self.move_item(a, b, n);
                self.check_hand(old);
            }
        }
    }

    pub fn drop_pocket(&mut self, from: u16, n: u64) -> u64 {
        if !self.in_tree || self.is_dead() {
            return 0;
        }
        let Some(slot) = goods::slot_of(from) else {
            return 0;
        };
        let count = |w: &World| w.pocket(from as usize).map_or(0, |p| p.1);
        let before = count(self);
        let old = self.held();
        self.throw_item(slot, n);
        self.check_hand(old);
        before - count(self)
    }

    /// Run `f` on what survival remembers, and keep the notice it wants to give.
    pub(super) fn with_survival<T: Default>(
        &mut self,
        f: impl FnOnce(&mut Survival, &mut World) -> T,
    ) -> T {
        let Some(mut s) = self.survival.take() else {
            return T::default();
        };
        let res = f(&mut s, self);
        s.boons = self.boons();
        self.survival = Some(s);
        res
    }

    /// Make something: a station on the bark before you, or anything else at a station.
    pub fn craft(&mut self, makes: &str) -> bool {
        if self.is_dead() {
            return false;
        }
        let Some(r) = goods::recipe(makes) else {
            return false;
        };
        let near = self.station_near();
        self.with_survival(|s, w| {
            if r.at == goods::At::Grafting && near != Some(StationKind::Grafting) {
                s.notice(w, "You need a grafting station");
                return false;
            }
            if r.needs.iter().any(|&(id, n)| w.have(id) < n) {
                s.notice(w, "Something is missing");
                return false;
            }
            if let Some(kind) = StationKind::named(r.makes) {
                return s.build(w, kind, r);
            }
            if r.makes == "ash_wand" {
                s.number_wands(w);
                let twig = w.good_kind("twig_wand");
                let is_twig = |&cell: &u16| w.stack_at(cell).is_some_and(|item| item.kind == twig);
                let cell = s
                    .in_use(w)
                    .map(|p| p.0)
                    .filter(is_twig)
                    .or_else(|| (0..goods::POCKETS + items::PLACES as u16).find(is_twig));
                let Some(cell) = cell else {
                    s.notice(w, "You need a twig wand");
                    return false;
                };
                let mut stack = w.stack_at(cell).unwrap();
                stack.kind = w.good_kind("ash_wand");
                w.pay(r.needs);
                w.replace_stack(cell, stack);
                s.put_away(stack.own, w.now());
                s.wands.get_mut(&stack.own).unwrap().web.grow_into_ash();
                s.notice(w, "The wand grew into ash");
                return true;
            }
            // On failure, return ingredients to their exact cells, including the hotbar.
            let before = w.items.containers.clone();
            w.pay(r.needs);
            if !w.fits(r.makes, 1) {
                w.items.containers = before;
                s.notice(w, "The pouch is full");
                return false;
            }
            s.gain(w, r.makes, 1);
            s.notice(w, &format!("+1 {}", r.label));
            true
        })
    }

    fn check_hand(&mut self, old: Option<h3_game::items::Stack>) {
        if let Some(item) = old.filter(|_| old != self.held()) {
            if let Some(s) = &mut self.survival {
                s.put_away(item.own, self.engine.now)
            }
        }
    }

    pub fn set_weaving(&mut self, on: bool) {
        let now = self.now();
        let held = self.held();
        if let Some(s) = &mut self.survival {
            s.weaving = on;
            if let Some(item) = held.filter(|_| on) {
                s.put_away(item.own, now)
            }
        }
    }

    /// Edit a copy and commit both the web and the inventory together.
    fn edit_web(
        &mut self,
        station: StationKind,
        pocket: Option<u16>,
        edit: impl FnOnce(&mut Web, &WandKind, Option<Knot>) -> Result<Option<Knot>, No>,
    ) -> bool {
        if self.is_dead() || self.station_near() != Some(station) {
            return false;
        }
        self.with_survival(|s, w| {
            let Some((cell, own)) = s.in_use(w) else {
                s.notice(w, "Put a wand in the hotbar");
                return false;
            };
            let Some(kind) = w.pocket(cell as usize).and_then(|p| web::kind(p.0)) else {
                return false;
            };
            let mut web = s.wands[&own].web.clone();
            let mut bags = w.items.containers.clone();
            let knot = if let Some(i) = pocket {
                let Some(k) = w.pocket(i as usize).and_then(|p| Knot::of_graft(p.0)) else {
                    return false;
                };
                let (bag, slot) = goods::slot_of(i).unwrap();
                bags.get_mut(bag).unwrap().take_from(slot as usize, 1);
                Some(k)
            } else {
                None
            };
            let Ok(old) = edit(&mut web, kind, knot) else {
                return false;
            };
            if let Some(id) = old.and_then(|k| k.graft()) {
                let bag = bags.get_mut(items::SATCHEL).unwrap();
                if bag.add(&w.items.kinds, w.good_kind(id), 1) != 0 {
                    s.notice(w, "The pouch is full");
                    return false;
                }
            }
            w.items.containers = bags;
            s.put_away(own, w.now());
            let a = s.wands.get_mut(&own).unwrap();
            a.web = web;
            a.rests = 0.;
            true
        })
    }
    pub fn weave_put(&mut self, cell: u16, pocket: Option<u16>) -> bool {
        self.edit_web(StationKind::Loom, pocket, |web, kind, k| {
            web.put(kind, cell, k.unwrap_or(Knot::Empty))
        })
    }
    pub fn weave_move(&mut self, from: u16, to: u16) -> bool {
        self.edit_web(StationKind::Loom, None, |web, kind, _| {
            web.move_to(kind, from, to).map(|_| None)
        })
    }
    pub fn weave_take(&mut self, cell: u16) -> bool {
        self.edit_web(StationKind::Loom, None, |web, _, _| {
            web.take(cell).map(Some)
        })
    }
    pub fn weave_turn(&mut self, cell: u16, by: i8) -> bool {
        self.edit_web(StationKind::Loom, None, |web, _, _| {
            web.turn(cell, by).map(|_| None)
        })
    }
    pub fn graft(&mut self, cell: u16, pocket: Option<u16>) -> bool {
        self.edit_web(StationKind::Grafting, pocket, |web, _, k| {
            web.exchange(cell, k)
        })
    }
    pub fn eat_good(&mut self, id: &str) -> bool {
        self.consume(id, None)
    }

    pub fn eat_pocket(&mut self, cell: u16) -> bool {
        let Some(g) = self
            .pocket(cell as usize)
            .and_then(|(id, _)| goods::good(id))
        else {
            return false;
        };
        self.consume(g.id, goods::slot_of(cell))
    }

    fn consume(&mut self, id: &str, source: Option<(u32, u16)>) -> bool {
        let Some(g) = goods::good(id).filter(|g| g.feeds != (0.0, 0.0)) else {
            return false;
        };
        self.with_survival(|s, w| s.consume(w, g, source))
    }

    /// The lights of the living tree besides its fruits.
    pub(super) fn slice_sources(&self) -> impl Iterator<Item = lights::Source> + '_ {
        let r_m = self.params.r_meters;
        let all = self.survival.iter().flat_map(move |s| {
            let glow = s.effect_range(Spell::Light, self.now());
            let held = s.in_hand(self).is_some();
            let wand = ((!self.is_dead() && held && !s.weaving) || glow > 0.).then(|| {
                let far = if held && !s.weaving && !self.is_dead() {
                    glow.max(EMBERS_M)
                } else {
                    glow
                };
                lights::Source {
                    at: self.wand_tip(),
                    color: WAND_COLOR,
                    range: far * (1.0 + LENS * s.boons.shine),
                }
            });
            let caps = s
                .growths
                .standing()
                .filter(|(_, _, g)| g.what == growths::GLOWCAP)
                .map(move |(_, _, g)| lights::Source {
                    at: LocalFrame::new(g.frame, r_m).to_h([0.0, 0.75 * g.size as f64, 0.0]),
                    color: [0.26, 0.83, 0.76],
                    range: 6.5,
                });
            let stations = s.stations.iter().map(move |s| lights::Source {
                at: LocalFrame::new(s.frame, r_m).to_h([0.0, 1.5, 0.3]),
                color: [0.75, 0.42, 0.18],
                range: 7.0,
            });
            let lit = s.lit.iter().map(move |l| lights::Source {
                at: l.at,
                color: WAND_COLOR,
                range: l.range * l.strength(self.now()),
            });
            wand.into_iter().chain(caps).chain(stations).chain(lit)
        });
        all
    }

    pub(super) fn slice_glows(&self) -> impl Iterator<Item = Glow> + '_ {
        let all = self.survival.iter().flat_map(|s| s.lit.iter());
        all.map(move |l| Glow {
            id: LIT_ID | l.id,
            frame: LocalFrame::new(self.frame_at(&l.at), self.params.r_meters),
            radius: 0.14 * l.strength(self.now()),
            color: WAND_COLOR,
        })
    }

    /// Any frame there.
    fn frame_at(&self, at: &Position) -> Frame {
        let mut f = self.body_at();
        f.move_to(at);
        f
    }

    /// The creatures around you that Perception shows.
    pub fn perceived(&self, far: f64) -> Vec<(Position, u32)> {
        let you = self.body_pos();
        let all = self.creatures.walkers.iter().filter_map(|(&e, w)| {
            let kind = self.engine.store.kind(e)?;
            let middle = Kind::of(kind)?.middle;
            let at = w.frame.to_h([0.0, middle, 0.0]);
            (at.dist(&you) * self.params.r_meters < far).then_some((at, kind))
        });
        all.collect()
    }
}

/// Where the tip of the wand is in the body's metres.
const WAND_TIP: [f64; 3] = [0.62, 0.12, -0.55];
const WAND_COLOR: [f32; 3] = [0.95, 0.66, 0.34];
/// Lights that bolts left count from here, away from the bolts themselves.
const LIT_ID: u64 = 1 << 40;

impl Survival {
    fn consume(&mut self, w: &mut World, g: &goods::Good, source: Option<(u32, u16)>) -> bool {
        let now = w.engine.now;
        let (health, mana) = g.feeds;
        if w.is_dead() || g.feeds == (0.0, 0.0) || (self.ate > 0 && now < self.ate + EAT_EVERY) {
            return false;
        }
        let most = self.in_use(w).and_then(|(cell, _)| w.wand_kind(cell));
        let most = most.map_or(0., |k| self.most_mana(k));
        let hurt = w.body_health().is_some_and(|h| h < 99.5);
        let wand = self.in_use(w).and_then(|(_, n)| self.wands.get_mut(&n));
        let empty = wand.as_ref().is_some_and(|a| a.mana < most - 0.5);
        if !(health > 0.0 && hurt || mana > 0.0 && empty) {
            self.notice(w, "You don't need it now");
            return false;
        }
        let paid = match source {
            Some((container, slot)) => w
                .items
                .containers
                .get_mut(container)
                .is_some_and(|c| c.take_from(slot as usize, 1) == 1),
            None => w.pay(&[(g.id, 1)]),
        };
        if !paid {
            self.notice(w, &format!("No {} left", g.label.to_lowercase()));
            return false;
        }
        w.engine.store.heal(w.engine.body, health);
        if let Some(wand) = wand {
            wand.mana = (wand.mana + mana).min(most);
        }
        self.ate = now;
        true
    }

    fn build(&mut self, w: &mut World, kind: StationKind, r: &goods::Recipe) -> bool {
        let Some(f) = w.stand_ahead(2.0, 0.0).filter(|_| w.player.grounded) else {
            self.notice(w, "Face a clear stretch of bark");
            return false;
        };
        let at = f.anchor.pos();
        let r_m = w.params.r_meters;
        // it needs level ground and nothing else that stands there
        let up = f.dir_to_h([0.0, 1.0, 0.0]);
        let flat = w.normal_there(&at).is_none_or(|n| mdot(&n, &up) > 0.75);
        if !flat {
            self.notice(w, "Face a level stretch of bark");
            return false;
        }
        let close = |s: &Station| s.frame.pos().dist(&at) * r_m < 2.0;
        if self.stations.iter().any(close) {
            self.notice(w, "Too close to the other station");
            return false;
        }
        w.pay(r.needs);
        // it faces you
        let mut frame = f;
        frame.turn(std::f64::consts::PI);
        self.stations.push(Station {
            kind,
            frame: frame.anchor,
        });
        self.magic.sounds.emit("build", at);
        // what grew there makes room
        let under = self.growths.standing();
        let under = under.filter(|(_, _, g)| g.frame.pos().dist(&at) * r_m < 1.5);
        let under: Vec<_> = under.map(|(s, _, g)| (*s, g.index)).collect();
        for (spot, i) in under {
            self.growths.cut_down(spot, i, u64::MAX / 2);
        }
        if kind == StationKind::Grafting {
            // this is your camp now
            w.player.set_home();
        }
        self.notice(w, r.label);
        true
    }
}

impl World {
    /// The way out of the ground at `at`.
    fn normal_there(&self, at: &Position) -> Option<V4> {
        let n = self.normal_at(&at.in_chart(self.player.cell))?;
        Some(chart_map(self.player.cell, at.cell).apply(&n))
    }
}
