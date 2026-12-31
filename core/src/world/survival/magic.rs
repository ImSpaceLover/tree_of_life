//! A live volume has one centre. Steering changes that centre, never the time of application.
use super::*;
use wand::{Bridge, End, Source};
use web::Numbers;

#[derive(Default)]
pub struct Magic {
    pub fields: Vec<Area>,
    pub pulses: Vec<Area>,
    pub plans: Vec<Bridge>,
    pub lights: BTreeMap<u64, Motion>,
    pub cords: Vec<Cord>,
    pub blades: Vec<Blade>,
    /// Transient, drained once per audio frame. Never part of a save.
    pub sounds: SoundQueue,
    next: u64,
}

#[derive(Default)]
pub struct SoundQueue(std::collections::VecDeque<(String, Position)>);

impl SoundQueue {
    pub(in crate::world) fn emit(&mut self, cue: impl Into<String>, at: Position) {
        // Headless simulations need not consume events.
        if self.0.len() >= 64 {
            self.0.pop_front();
        }
        self.0.push_back((cue.into(), at));
    }

    pub fn drain(&mut self) -> impl Iterator<Item = (String, Position)> + '_ {
        self.0.drain(..)
    }
}

#[derive(Clone, Copy)]
pub struct Motion {
    remaining: f64,
    speed: f64,
}
impl Motion {
    pub fn new(n: &Numbers) -> Self {
        Self {
            remaining: if n.pursuit { 16. * n.reach } else { 0. },
            speed: if n.pursuit { 18. * n.speed } else { 0. },
        }
    }
    fn step(&mut self, w: &World, p: &mut Position) {
        if self.remaining <= 0. {
            return;
        }
        if let Some(target) = w.seek(*p, 32.) {
            let r = w.params.r_meters;
            let d = (p.dist(&target) * r)
                .min(self.remaining)
                .min(self.speed * TICK_S);
            if d > 1e-6 {
                let way = snorm(&toward(&p.p, &target.in_chart(p.cell)));
                p.p = exp_map(&p.p, &way, d / r);
                p.rechart();
                self.remaining -= d;
            }
        }
    }
}
impl World {
    pub(in crate::world) fn seek(&self, p: Position, far: f64) -> Option<Position> {
        self.creatures
            .walkers
            .iter()
            .filter_map(|(&e, b)| {
                let store = &self.engine.store;
                if !store.is_active(e) || !store.alive(e) {
                    return None;
                }
                let at = b
                    .frame
                    .to_h([0., store.kind(e).and_then(Kind::of)?.middle, 0.]);
                let d = at.dist(&p) * self.params.r_meters;
                (d < far).then_some((at, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|v| v.0)
    }
    /// Place a free spectral timber in the build menu. Its endpoints are fixed now.
    pub fn plan_span(&mut self, undo: bool) -> bool {
        if self.is_dead() {
            return false;
        }
        let f = self.body_frame();
        let [_, y, z] = self.player.cam_forward();
        let from = f.to_h([0., -0.9 - wand::BRIDGE_R_M + 0.12, 0.6]);
        let d = y.max(0.).hypot(z);
        if d < 1e-6 {
            return false;
        }
        let to = f.to_h([
            0.,
            -0.9 - wand::BRIDGE_R_M + 0.12 + y.max(0.) / d * wand::BRIDGE_M,
            0.6 + z / d * wand::BRIDGE_M,
        ]);
        let Some(s) = self.survival.as_mut() else {
            return false;
        };
        if undo {
            return s.magic.plans.pop().is_some();
        }
        if !self.player.grounded
            || s.magic.plans.len() >= 64
            || s.magic
                .plans
                .iter()
                .chain(&self.bridges)
                .any(|b| b.from.dist(&from) * f.r_meters < 0.1 && b.to.dist(&to) * f.r_meters < 0.1)
        {
            return false;
        }
        s.magic.plans.push(Bridge { from, to });
        true
    }
}
pub struct Area {
    pub id: u64,
    pub spell: Spell,
    pub at: Position,
    pub radius: f64,
    pub start: u64,
    pub until: u64,
    held: Option<Source>,
    life: u64,
    motion: Motion,
}
impl Magic {
    pub fn pulse(&mut self, spell: Spell, at: Position, radius: f64, now: u64) {
        self.sounds.emit(spell.about().graft, at);
        self.pulses.push(Area {
            id: 0,
            spell,
            at,
            radius,
            start: now,
            until: now + 20,
            held: None,
            life: 20,
            motion: Motion::new(&Numbers::default()),
        });
    }
    pub fn field(
        &mut self,
        spell: Spell,
        at: Position,
        by: &Numbers,
        source: Source,
        holds: bool,
        now: u64,
    ) -> u64 {
        let life = (240. * by.duration).round().max(1.) as u64;
        if holds {
            if let Some(a) = self
                .fields
                .iter_mut()
                .find(|f| f.held == Some(source) && f.spell == spell)
            {
                a.until = now + life;
                return a.id;
            }
        }
        self.sounds.emit(spell.about().graft, at);
        self.next += 1;
        self.fields.push(Area {
            id: self.next,
            spell,
            at,
            radius: 3. * by.cast,
            start: now,
            until: now + life,
            held: holds.then_some(source),
            life,
            motion: Motion::new(by),
        });
        self.next
    }
    pub fn release(&mut self, own: u32, now: u64) {
        for a in &mut self.fields {
            if a.held.is_some_and(|s| s.wand == own) {
                a.held = None;
                a.until = now + a.life
            }
        }
    }
    pub fn contains(&self, s: Spell, p: Position, r: f64) -> bool {
        self.fields
            .iter()
            .any(|a| a.spell == s && a.at.dist(&p) * r <= a.radius)
    }
}
#[derive(Clone, Copy)]
pub struct Anchor {
    pub at: Position,
    pub body: Option<Entity>,
}
impl Anchor {
    fn update(&mut self, w: &World) -> bool {
        if let Some(e) = self.body {
            if e == w.engine.body {
                self.at = w.wand_tip();
                return !w.is_dead();
            }
            if !w.engine.store.alive(e) {
                return false;
            }
            let Some(b) = w.creatures.walkers.get(&e) else {
                return false;
            };
            self.at = b.frame.to_h([
                0.,
                w.engine
                    .store
                    .kind(e)
                    .and_then(Kind::of)
                    .map_or(0., |k| k.middle),
                0.,
            ]);
        }
        true
    }
    fn inverse_mass(self, w: &World) -> f64 {
        self.body.map_or(0., |e| {
            w.engine
                .store
                .kind(e)
                .and_then(Kind::of)
                .map_or(1., |k| 1. / k.tough.max(0.1))
        })
    }
}
pub struct Cord {
    pub a: Anchor,
    pub b: Anchor,
    pub until: u64,
    pub length: f64,
}
pub struct Blade {
    pub id: u64,
    pub hit: Option<(Position, Option<Entity>)>,
    pub frame: LocalFrame,
    pub radius: f64,
    pub start: u64,
    pub duration: u64,
    pub arc: f64,
    motion: Motion,
    power: f64,
    quiet: bool,
    seen: std::collections::BTreeSet<Entity>,
    cut: std::collections::BTreeSet<(growths::Spot, u8)>,
}
impl Survival {
    pub fn marks(&self, w: &World) -> Vec<(Position, bool, bool)> {
        let now = w.now();
        let mut marks = vec![];
        if self.perceives(w) || self.sails(now) {
            marks.push((
                w.body_frame().to_h([0., 1.55, 0.]),
                self.perceives(w),
                self.sails(now),
            ))
        }
        for (&e, b) in &w.creatures.walkers {
            let eye = self.keen.get(&e).is_some_and(|&t| t > now);
            let sail = self.gliding.get(&e).is_some_and(|&t| t > now);
            if eye || sail {
                let y = w
                    .engine
                    .store
                    .kind(e)
                    .and_then(Kind::of)
                    .map_or(1., |k| k.middle + k.hit);
                marks.push((b.frame.to_h([0., y + 0.45, 0.]), eye, sail))
            }
        }
        marks
    }

    pub(super) fn advance_magic(&mut self, w: &mut World) {
        let now = w.now();
        self.magic.pulses.retain(|a| now < a.until);
        self.magic.fields.retain_mut(|a| {
            if a.held.is_none() && now >= a.until {
                self.magic.sounds.emit("field_end", a.at);
                return false;
            }
            if a.held.is_some() && a.motion.speed == 0. {
                a.at = w.wand_tip()
            }
            a.motion.step(w, &mut a.at);
            true
        });
        self.magic.lights.retain(|id, m| {
            if let Some(l) = self.lit.iter_mut().find(|l| l.id == *id && l.until > now) {
                m.step(w, &mut l.at);
                true
            } else {
                false
            }
        });
        for mut b in std::mem::take(&mut self.magic.blades) {
            if now < b.start + b.duration {
                let mut p = b.frame.anchor.pos();
                b.motion.step(w, &mut p);
                b.frame.anchor.move_to(&p);
                self.slice(w, &mut b);
                self.magic.blades.push(b);
            }
        }
    }
    pub(super) fn apply_fields(&mut self, w: &mut World) {
        let r = w.params.r_meters;
        let you = w.body_pos();
        let now = w.now();
        for mut link in std::mem::take(&mut self.magic.cords) {
            if now >= link.until || !link.a.update(w) || !link.b.update(w) {
                continue;
            }
            link.length = (link.length - 9. * TICK_S).max(1.);
            let slack = link.a.at.dist(&link.b.at) * r - link.length;
            if slack > 0. {
                let sum = link.a.inverse_mass(w) + link.b.inverse_mass(w);
                for (a, b) in [(link.a, link.b), (link.b, link.a)] {
                    let Some(e) = a.body else { continue };
                    let v = (slack * 6.).min(12.) * a.inverse_mass(w) / sum;
                    if e == w.engine.body {
                        let delta = w.body_frame().to_m(&b.at);
                        let norm = length(delta);
                        if norm > 1e-6 {
                            let along = delta
                                .iter()
                                .zip(w.player.vel)
                                .map(|(d, s)| d * s * r / norm)
                                .sum::<f64>();
                            for (i, x) in delta.iter().enumerate() {
                                w.player.vel[i] += x / norm * (v - along).max(0.) * 0.35 / r;
                            }
                        }
                    } else if let Some(body) = w.creatures.walkers.get(&e) {
                        self.push_body(e, body.frame.to_m(&b.at), v, now);
                        if let Some(sh) = self.shoved.get_mut(&e) {
                            sh.until = now + 1
                        }
                    }
                }
            }
            self.magic.cords.push(link);
        }
        w.moved.adhere = self.magic.contains(Spell::Bind, you, r);
        if self.magic.contains(Spell::Float, you, r) {
            w.moved.weight *= -1.;
        }
    }
    pub(super) fn push_body(&mut self, e: Entity, d: [f64; 3], speed: f64, now: u64) {
        let len = length(d);
        if len <= 1e-6 {
            return;
        }
        let by = d.map(|x| x * speed / len);
        self.shoved.insert(
            e,
            Shove {
                by,
                until: now + 24,
                hurts: 0.,
            },
        );
    }
    pub(super) fn sweep(
        &mut self,
        w: &mut World,
        at: Position,
        way: V4,
        by: &Numbers,
        quiet: bool,
    ) -> End {
        let mut eyes = w.eyes_now();
        eyes.anchor.move_to(&at);
        let up = eyes.anchor.m.col(1);
        let axis = if mdot(&way, &up).abs() > 0.999 {
            eyes.anchor.m.col(0)
        } else {
            up
        };
        let frame = LocalFrame::upright(at, &axis, &way, w.params.r_meters);
        self.magic.next += 1;
        let id = self.magic.next;
        let mut b = Blade {
            id,
            hit: None,
            frame,
            radius: wand::REACH_M * by.reach,
            start: w.now(),
            duration: (8. / by.speed).ceil().max(1.) as u64,
            arc: (150. * by.size).min(350.).to_radians(),
            motion: Motion::new(by),
            power: by.power,
            quiet,
            seen: Default::default(),
            cut: Default::default(),
        };
        self.slice(w, &mut b);
        self.magic.blades.push(b);
        End::Blade(id)
    }
    fn slice(&mut self, w: &mut World, b: &mut Blade) {
        let first = b.hit.is_none();
        let step = b.arc / b.duration as f64;
        let edge = 0.5 * b.arc - step * (w.now() - b.start) as f64;
        let frame = b.frame;
        let intersects = |at: Position, wide: f64| {
            let [x, y, z] = frame.to_m(&at);
            let d = x.hypot(z);
            let angle = x.atan2(-z);
            let half = (wide / d.max(0.01)).min(1.).asin();
            d <= b.radius + wide
                && y.abs() <= wide + 0.55
                && angle <= edge + half
                && angle >= edge - step - half
        };
        let mut hits = vec![];
        for (&e, body) in &w.creatures.walkers {
            let Some(k) = w.engine.store.kind(e).and_then(Kind::of) else {
                continue;
            };
            if body
                .body()
                .any(|p| intersects(p.to_h([0., k.middle, 0.]), k.hit))
                && b.seen.insert(e)
            {
                b.hit.get_or_insert((body.frame.anchor.pos(), Some(e)));
                hits.push(e)
            }
        }
        for e in hits {
            w.hurt(e, wand::SEVER_HURTS * b.power)
        }
        let mut cuts = vec![];
        for (spot, _, g) in self.growths.standing() {
            let k = g.prefab();
            let scale = g.size as f64;
            if k.gives.is_empty()
                || g.frame.pos().dist(&frame.anchor.pos()) * frame.r_meters > b.radius + 6.
            {
                continue;
            }
            let p = LocalFrame::new(g.frame, frame.r_meters).to_h([0., k.middle * scale, 0.]);
            if intersects(p, (k.wide * scale).max(0.32)) && b.cut.insert((*spot, g.index)) {
                b.hit.get_or_insert((p, None));
                cuts.push((*spot, g.index))
            }
        }
        if first {
            if let Some((at, _)) = b.hit {
                self.magic.sounds.emit("sever_hit", at);
            }
        }
        for (spot, i) in cuts {
            self.hit(w, spot, i, wand::SEVER_HURTS * b.power, b.quiet);
        }
    }
    pub(super) fn construct(&mut self, w: &mut World, p: Position, radius: f64, quiet: bool) {
        let r = w.params.r_meters;
        let frame = w.body_frame();
        let near = |b: &Bridge| {
            let mut f = frame;
            f.anchor.move_to(&b.from);
            let v = f.to_m(&b.to);
            let q = f.to_m(&p);
            let t = (v.iter().zip(q).map(|(x, y)| x * y).sum::<f64>()
                / length(v).powi(2).max(1e-8))
            .clamp(0., 1.);
            length([0, 1, 2].map(|i| q[i] - t * v[i])) <= radius + wand::BRIDGE_R_M
        };
        if !quiet && self.magic.plans.iter().any(near) && w.have("piece_wood") < wand::BUILD_WOOD {
            self.notice(w, "Construct takes 2 wood");
        }
        let mut jobs = vec![];
        self.magic.plans.retain(|b| {
            if near(b) && w.pay(&[("piece_wood", wand::BUILD_WOOD)]) {
                jobs.push(*b);
                false
            } else {
                true
            }
        });
        for b in &w.bridges {
            if !near(b) {
                continue;
            }
            let mut f = w.body_frame();
            f.anchor.move_to(&b.from);
            let v = f.to_m(&b.to);
            if (1..=5).any(|i| {
                Ground(w.field())
                    .sample(&f.to_h(v.map(|x| x * i as f64 / 6.)))
                    .is_some_and(|d| d > 0.)
            }) {
                jobs.push(*b)
            }
        }
        for b in jobs {
            let exists = w.bridges.iter().any(|other| {
                other.from.dist(&b.from) * r < 0.02 && other.to.dist(&b.to) * r < 0.02
            });
            if exists && !w.pay(&[("piece_wood", 1)]) {
                continue;
            }
            let mut f = w.body_frame();
            f.anchor.move_to(&b.from);
            let v = f.to_m(&b.to);
            w.grow_bridge(b.from, f, v, length(v));
            if exists {
                w.bridges.pop();
                w.place_bridges();
            }
            self.magic.pulse(Spell::Construct, b.from, radius, w.now());
        }
    }
}
fn length(v: [f64; 3]) -> f64 {
    v.into_iter().map(|x| x * x).sum::<f64>().sqrt()
}
