//! Live pulses. A shot shares its budget across branches, including branches
//! already away from the wand. Only the arms still in the wand delay recharge.
use super::{
    wand::{End, From, Source},
    web::{advance, Arm, Button, Shot, Step, WandKind, Web, SPELL_PAUSE},
    *,
};
use std::sync::Arc;

pub(super) struct Pulse {
    wand: u32,
    kind: &'static WandKind,
    web: Arc<Web>,
    shot: Shot,
    in_wand: u32,
    finish: u64,
    dry: bool,
}
struct Due {
    at: u64,
    pulse: u64,
    arm: Arm,
    from: From,
}
struct Wait {
    pulse: u64,
    arm: Arm,
    on: End,
    by: Option<u64>,
    last: From,
}
#[derive(Default)]
pub(super) struct Pulses {
    hand: Option<u32>,
    next: u64,
    live: BTreeMap<u64, Pulse>,
    due: Vec<Due>,
    waits: Vec<Wait>,
    notice_after: u64,
}

impl Survival {
    fn release(&mut self, own: u32, now: u64) {
        self.magic.release(own, now);
        for effect in &mut self.worn {
            if effect.source.wand == own {
                effect.release(now)
            }
        }
    }

    pub(super) fn put_away(&mut self, own: u32, now: u64) {
        self.release(own, now);
        let Some(wand) = self.wands.get_mut(&own) else {
            return;
        };
        for pulse in self
            .pulses
            .live
            .values_mut()
            .filter(|p| p.wand == own && p.in_wand > 0)
        {
            pulse.in_wand = 0;
            wand.ready[pulse.shot.button as usize] =
                pulse.finish.max(now) + pulse.shot.recharge(pulse.kind);
        }
        wand.ready[Button::Steady as usize] = 0;
        self.pulses
            .due
            .retain(|d| !matches!(d.from, From::Wand) || self.pulses.live[&d.pulse].wand != own);
    }

    pub(super) fn tick_pulses(&mut self, w: &mut World, left: bool, right: bool) {
        let now = w.now();
        let dead = w.is_dead();
        self.refill(w, dead);
        let hand = self.in_hand(w).filter(|_| !dead && !self.weaving);
        if let Some(old) = self.pulses.hand.filter(|old| Some(*old) != hand) {
            self.put_away(old, now)
        }
        self.pulses.hand = hand;
        let mut ps = std::mem::take(&mut self.pulses);
        if let Some(own) = hand {
            let kind = web::kind(
                w.pocket((goods::POCKETS + self.selected.unwrap() as u16) as usize)
                    .unwrap()
                    .0,
            )
            .unwrap();
            let most = self.most_mana(kind);
            let a = self.wands.get_mut(&own).unwrap();
            if a.mana + 1e-9 >= a.rests.min(most) {
                a.rests = 0.
            }
            for (button, down) in [
                (Button::Steady, a.rests == 0.),
                (Button::Left, left),
                (Button::Right, right),
            ] {
                if !down || now < a.ready[button as usize] {
                    continue;
                }
                let Some((shot, arm)) = Shot::start(&a.web, kind, button) else {
                    continue;
                };
                a.ready[button as usize] = u64::MAX;
                ps.next += 1;
                ps.live.insert(
                    ps.next,
                    Pulse {
                        wand: own,
                        kind,
                        web: Arc::new(a.web.clone()),
                        shot,
                        in_wand: 1,
                        finish: now,
                        dry: false,
                    },
                );
                ps.due.push(Due {
                    at: now,
                    pulse: ps.next,
                    arm,
                    from: From::Wand,
                });
            }
        }
        for d in std::mem::take(&mut ps.due) {
            if d.at > now {
                ps.due.push(d)
            } else {
                ps.run(self, w, d)
            }
        }
        // A hatch on an instantaneous spell can itself hatch this tick.
        let mut waits = std::mem::take(&mut ps.waits);
        while !waits.is_empty() {
            for mut wait in waits {
                if wait.ready(self, w) {
                    ps.run(
                        self,
                        w,
                        Due {
                            at: now,
                            pulse: wait.pulse,
                            arm: wait.arm,
                            from: wait.last,
                        },
                    );
                } else {
                    self.pulses.waits.push(wait)
                }
            }
            waits = std::mem::take(&mut ps.waits);
        }
        ps.waits = std::mem::take(&mut self.pulses.waits);
        w.fights.landed.clear();
        ps.live.retain(|&id, _| {
            ps.due.iter().any(|d| d.pulse == id) || ps.waits.iter().any(|d| d.pulse == id)
        });
        self.pulses = ps;
    }
}

impl Wait {
    fn ready(&mut self, s: &Survival, w: &World) -> bool {
        let now = w.now();
        match self.on {
            End::Field(id) => {
                let Some(f) = s.magic.fields.iter().find(|f| f.id == id) else {
                    return true;
                };
                self.track(f.at, None);
            }
            End::Bolt(id) => {
                if let Some(&(_, at, way, on)) = w.fights.landed.iter().find(|l| l.0 == id) {
                    self.last = From::Place { at, way, on };
                    return true;
                }
                if let Some(f) = w.bolt_frame(id) {
                    self.last = From::Place {
                        at: f.pos(),
                        way: scale(&f.m.col(2), -1.),
                        on: None,
                    };
                } else {
                    return true;
                }
            }
            End::Place { at, way } => {
                self.last = From::Place { at, way, on: None };
                return true;
            }
            End::On(e) => {
                let store = &w.engine.store;
                if !store.alive(e) || !store.is_active(e) {
                    return true;
                }
                let Some(at) = store.pos(e) else { return true };
                self.track(at, Some(e));
            }
            End::HeldLight => self.track(w.wand_tip(), Some(w.engine.body)),
            End::Light(id) => {
                let Some(l) = s.lit.iter().find(|l| l.id == id && l.until > now) else {
                    return true;
                };
                self.track(l.at, None);
            }
            End::Blade(id) => {
                let Some(b) = s.magic.blades.iter().find(|b| b.id == id) else {
                    return true;
                };
                if let Some((p, on)) = b.hit {
                    self.track(p, on);
                    return true;
                }
                self.track(b.frame.anchor.pos(), None)
            }
        }
        self.by.is_none_or(|t| t <= now)
            && (!matches!(self.on, End::Bolt(_) | End::Blade(_)) || self.by.is_some())
    }
    fn track(&mut self, at: Position, on: Option<Entity>) {
        if let From::Place { at: old, way, .. } = self.last {
            let way = snorm(&tangent_at(
                &at.p,
                &chart_map(old.cell, at.cell).apply(&way),
            ));
            self.last = From::Place { at, way, on };
        }
    }
}

impl Pulses {
    fn run(&mut self, s: &mut Survival, w: &mut World, d: Due) {
        let Due {
            pulse, from, arm, ..
        } = d;
        let p = self.live.get_mut(&pulse).unwrap();
        let now = w.now();
        let local = matches!(from, From::Wand);
        let button = p.shot.button;
        let steady = button == Button::Steady;
        let own = p.wand;
        let mut todo = vec![(arm, None)];
        while let Some((arm, last)) = todo.pop() {
            let step = advance(&p.web, p.kind, &mut p.shot, arm);
            match step {
                Step::Split(a, b) => {
                    if local {
                        p.in_wand += 1
                    }
                    todo.push((b, last));
                    todo.push((a, last));
                    continue;
                }
                Step::Cast {
                    cell,
                    spell,
                    by,
                    mana,
                    next,
                } => {
                    let carried = local
                        || (0..goods::POCKETS + items::PLACES as u16)
                            .any(|i| w.stack_at(i).is_some_and(|x| x.own == own));
                    let paid = carried && s.wands.get(&own).is_some_and(|a| a.mana + 1e-9 >= mana);
                    let mut end = None;
                    if paid {
                        let a = s.wands.get_mut(&own).unwrap();
                        a.mana = (a.mana - mana).max(0.);
                        let source = Source {
                            wand: own,
                            button,
                            cell,
                        };
                        if local && !steady {
                            s.swung = now
                        }
                        let on =
                            s.cast_spell(w, spell, &by, &from, source, local && steady && !p.dry);
                        let lasts = match spell {
                            Spell::Light | Spell::Perception => 300.,
                            Spell::Sail => 240.,
                            _ => 0.,
                        };
                        end = Some((on, (lasts * by.duration).round() as u64));
                    } else if steady {
                        p.dry = true;
                        s.release(own, now);
                        let rest = mana.max(10.).min(s.most_mana(p.kind));
                        if let Some(a) = s.wands.get_mut(&own) {
                            a.rests = a.rests.max(rest)
                        }
                    } else if carried && now >= self.notice_after {
                        self.notice_after = now + 60;
                        s.notice(w, "Not enough mana");
                    }
                    if local {
                        p.finish = now + SPELL_PAUSE
                    }
                    todo.push((next.cast(paid), end));
                    continue;
                }
                Step::Hatch { after, rest } => {
                    let (on, lasts) = last.expect("a hatch follows a paid cast");
                    let (at, way, owner) = match from {
                        From::Wand => (
                            w.wand_tip(),
                            w.eyes_now().dir_to_h([0., 0., -1.]),
                            Some(w.engine.body),
                        ),
                        From::Place { at, way, .. } => (at, way, None),
                    };
                    let by = after.map(|delay| {
                        now + if matches!(on, End::HeldLight | End::Light(_) | End::On(_)) {
                            delay.min(lasts)
                        } else {
                            delay
                        }
                    });
                    self.waits.push(Wait {
                        pulse,
                        arm: rest,
                        on,
                        by,
                        last: From::Place { at, way, on: owner },
                    });
                }
                Step::End(_) => {}
            }
            if local {
                p.in_wand -= 1;
                if p.in_wand == 0 {
                    s.wands.get_mut(&own).unwrap().ready[button as usize] =
                        p.finish.max(now) + p.shot.recharge(p.kind);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::super::super::creatures::tests::{creature, put};
    use super::super::{
        tests::{branch, clear_but, state, wand},
        wand::Spell::{self, *},
        web::*,
        *,
    };
    use Knot::{Fork, Hatch, LateBloom, Modifier as M, Spell as S};
    use Modifier::*;
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 0.00001, "{a} != {b}")
    }
    fn equip(w: &mut World, ash: bool, knots: &[(usize, Knot, u8)]) {
        let mut stack = w.held().unwrap();
        stack.kind = w.good_kind(web::KINDS[ash as usize].id);
        w.replace_stack(29, stack);
        let s = w.survival.as_mut().unwrap();
        s.worn.clear();
        s.pulses = Default::default();
        let a = s.wands.get_mut(&stack.own).unwrap();
        *a = Wand::new(100.);
        if ash {
            a.web.grow_into_ash()
        }
        for &(i, knot, side) in knots {
            a.web.cells[i] = Some(Placed { knot, side })
        }
    }
    fn fresh() -> World {
        let mut w = branch();
        clear_but(&mut w, None);
        w.drop_creatures();
        w.player.pitch = 1.2;
        w
    }
    fn step(w: &mut World, left: bool, right: bool) {
        let mut s = w.survival.take().unwrap();
        s.tick_pulses(w, left, right);
        w.survival = Some(s);
        w.tick_fights();
        w.engine.now += 1;
    }
    fn wait(w: &mut World, n: usize) {
        for _ in 0..n {
            step(w, false, false)
        }
    }
    fn mana(w: &mut World, n: f64) {
        let id = w.held().unwrap().own;
        w.survival
            .as_mut()
            .unwrap()
            .wands
            .get_mut(&id)
            .unwrap()
            .mana = n;
    }
    #[test]
    fn the_second_spell_is_not_cast() {
        let mut w = fresh();
        equip(&mut w, false, &[(2, S(Bolt), 6), (3, S(Impulse), 3)]);
        step(&mut w, true, false);
        near(wand(&w).mana, 88.);
        assert_eq!(w.fight_glows().count(), 1);
        for i in 1..=60 {
            wait(&mut w, 1);
            assert!(state(&w).bursts.is_empty());
            near(wand(&w).mana, 88. + i as f64 * 0.05);
        }
    }
    /// Wands from when spells could follow each other keep their knots.
    #[test]
    fn a_chain_from_before_stays() {
        let mut w = fresh();
        equip(
            &mut w,
            false,
            &[(2, S(Bolt), 6), (3, S(Light), 6), (4, S(Silk), 3)],
        );
        let web = wand(&w).web.clone();
        let saved = w.save();
        w.load(&saved).unwrap();
        assert_eq!(wand(&w).web, web);
        step(&mut w, true, false);
        near(wand(&w).mana, 88.);
        wait(&mut w, 60);
        near(wand(&w).mana, 91.);
        assert!(state(&w).lit.is_empty() && state(&w).worn.is_empty());
        assert!(state(&w).ride.is_none());
    }
    #[test]
    fn holding_casts_again() {
        for (ash, period) in [(false, 30), (true, 90)] {
            let mut w = fresh();
            equip(&mut w, ash, &[(if ash { 3 } else { 2 }, S(Sever), 3)]);
            let e = creature(&mut w, KIND_CENTIPEDE);
            put(&mut w, e, 60., 2., 0.);
            let at = w.engine.store.pos(e).unwrap();
            super::super::tests::look_at(&mut w, &at);
            let mut times = vec![];
            for t in 0..=period {
                let before = wand(&w).mana;
                step(&mut w, !ash, ash);
                if wand(&w).mana < before {
                    times.push(t)
                }
            }
            assert_eq!(times, [0, period]);
        }
    }
    fn hit(w: &mut World, swift: bool) {
        w.player.pitch = -0.18;
        let target = w.sight(20.).unwrap();
        let start = w.eyes_now().anchor.pos();
        let d = target.dist(&start) * w.params.r_meters;
        assert!((7.0..13.0).contains(&d), "{d}");
        step(w, true, false);
        for _ in 0..16 {
            if !w.fights.landed.is_empty() {
                break;
            }
            assert!(state(w).bursts.is_empty());
            wait(w, 1)
        }
        let landed = w.fights.landed[0].1;
        assert!(landed.dist(&target) * w.params.r_meters < 1.);
        wait(w, 1);
        assert_eq!(state(w).bursts.len(), 1);
        near(state(w).bursts[0].0.dist(&landed), 0.);
        if swift {
            assert!(
                state(w)
                    .magic
                    .cords
                    .iter()
                    .any(|c| c.a.at.dist(&landed) * w.params.r_meters < 0.01)
                    || w.fight_glows().any(|g| w.bolt_frame(g.id).is_some()
                        && g.frame.anchor.pos().dist(&landed) * w.params.r_meters < 2.1)
            )
        }
    }
    #[test]
    fn a_hatch_happens_where_it_ends() {
        let mut w = fresh();
        equip(
            &mut w,
            false,
            &[(2, S(Bolt), 6), (3, Hatch, 6), (4, S(Impulse), 3)],
        );
        hit(&mut w, false);
        wait(&mut w, 20);
        assert_eq!(state(&w).bursts.len(), 1);
    }
    /// How far left of the line of sight the bolts fly (radians).
    fn bolts_turn(w: &World) -> Vec<f64> {
        let mut all: Vec<_> = w.fight_glows().map(|g| (g.id, g.frame)).collect();
        all.sort_by_key(|b| b.0);
        let eyes = w.eyes_now();
        all.iter()
            .map(|(_, f)| {
                let at = eyes.to_m(&f.anchor.pos());
                let to = eyes.to_m(&f.to_h([0., 0., -1.]));
                let [x, _, z] = [0, 1, 2].map(|i| to[i] - at[i]);
                (-x).atan2(-z)
            })
            .collect()
    }
    #[test]
    fn a_branch_casts_in_an_arc() {
        for pitch in [0.3, -0.18, -1.2] {
            let mut w = fresh();
            let line = [
                (1, Knot::Cast(Button::Left), 0),
                (0, Fork, 3),
                (4, S(Bolt), 3),
                (7, S(Bolt), 3),
            ];
            equip(&mut w, true, &line);
            w.player.pitch = pitch;
            step(&mut w, true, false);
            let turns = bolts_turn(&w);
            assert_eq!(turns.len(), 2);
            // they leave the wand, which is beside your eyes, and close up both converge
            // on the bark under the crosshair: the arc is around that aim, not your sight
            let between = turns[0] - turns[1];
            assert!((between - 2. * ARC).abs() < 0.02, "{pitch}: {turns:?}");
            assert!(turns[0] > turns[1], "{pitch}: {turns:?}");
            if pitch > -1. {
                assert!(turns[0] > 0. && turns[1] < 0., "{pitch}: {turns:?}");
            }
        }
    }
    #[test]
    fn a_branch_fans_out_where_a_spell_lands() {
        let mut w = fresh();
        let line = [
            (1, Knot::Cast(Button::Left), 6),
            (2, S(Bolt), 6),
            (3, Hatch, 0),
            (0, Fork, 3),
            (4, S(Bolt), 3),
            (7, S(Bolt), 3),
        ];
        equip(&mut w, true, &line);
        w.player.pitch = -0.18;
        step(&mut w, true, false);
        for _ in 0..20 {
            if w.fights.landed.is_empty() {
                wait(&mut w, 1)
            }
        }
        let first: Vec<_> = w.fight_glows().map(|g| g.id).collect();
        wait(&mut w, 1);
        let new: Vec<_> = w.fight_glows().filter(|g| !first.contains(&g.id)).collect();
        assert_eq!(new.len(), 2, "both hatch");
        let eyes = w.eyes_now();
        let x = |i: usize| {
            let f = &new[i].frame;
            eyes.to_m(&f.to_h([0., 0., -1.]))[0] - eyes.to_m(&f.anchor.pos())[0]
        };
        assert!((x(0) - x(1)).abs() > ARC, "{} {}", x(0), x(1));
    }
    #[test]
    fn a_late_bloom_waits_or_not() {
        let mut w = fresh();
        let line = [(2, S(Bolt), 6), (3, LateBloom, 6), (4, S(Impulse), 3)];
        equip(&mut w, false, &line);
        let start = w.wand_tip();
        step(&mut w, true, false);
        wait(&mut w, 59);
        assert!(state(&w).bursts.is_empty());
        wait(&mut w, 1);
        near(start.dist(&state(&w).bursts[0].0) * w.params.r_meters, 60.);
        let mut w = fresh();
        equip(&mut w, false, &line);
        hit(&mut w, false);
    }
    #[test]
    fn the_wand_goes_on_with_a_fork() {
        let mut w = fresh();
        equip(
            &mut w,
            true,
            &[
                (1, Knot::Cast(Button::Left), 5),
                (11, M(Swift), 6),
                (2, S(Bolt), 6),
                (3, Hatch, 0),
                (0, Fork, 3),
                (4, S(Silk), 3),
                (7, S(Impulse), 3),
            ],
        );
        hit(&mut w, true);
    }
    #[test]
    fn too_little_mana_skips() {
        let mut w = fresh();
        equip(
            &mut w,
            false,
            &[(2, S(Bolt), 6), (3, Hatch, 6), (4, S(Light), 3)],
        );
        mana(&mut w, 10.);
        step(&mut w, true, false);
        assert_eq!(state(&w).notice_at(w.now()), "Not enough mana");
        wait(&mut w, 90);
        near(wand(&w).mana, 10. + 91. * 0.05);
        assert!(state(&w).lit.is_empty() && state(&w).worn.is_empty());
        // the other arm goes on
        equip(
            &mut w,
            true,
            &[
                (1, Knot::Cast(Button::Left), 0),
                (0, Fork, 3),
                (4, S(Bolt), 3),
                (7, S(Sever), 3),
            ],
        );
        mana(&mut w, 5.);
        step(&mut w, true, false);
        near(wand(&w).mana, 1.05);
        assert_eq!(w.fight_glows().count(), 0);
    }
    #[test]
    fn a_miss_costs() {
        let mut w = fresh();
        equip(&mut w, false, &[(2, S(Silk), 3)]);
        step(&mut w, true, false);
        near(wand(&w).mana, 85.);
        assert!(state(&w).ride.is_none());
        equip(&mut w, false, &[(2, M(Swift), 6), (3, S(Light), 3)]);
        step(&mut w, true, false);
        near(wand(&w).mana, 99.61);
    }
    fn loom(w: &mut World) {
        let frame = w.traveller_frame().anchor;
        w.survival.as_mut().unwrap().stations.push(Station {
            kind: StationKind::Loom,
            frame,
        });
    }
    #[test]
    fn continuous_never_flickers() {
        for stop in 0..6 {
            let mut w = fresh();
            // One Light, or two behind a Fork.
            let (line, cells): (&[_], &[u16]) = if stop == 0 {
                (
                    &[
                        (5, Knot::Cast(Button::Steady), 0),
                        (0, Fork, 3),
                        (4, S(Light), 3),
                        (7, S(Light), 3),
                    ],
                    &[4, 7],
                )
            } else {
                (&[(6, S(Light), 3)], &[6])
            };
            equip(&mut w, true, line);
            let of = |w: &World, cell| {
                let worn = state(w).worn.iter();
                worn.filter(|a| a.source.cell == cell)
                    .map(|a| a.strength(w.now()))
                    .fold(0., f64::max)
            };
            let strengths = |w: &World| cells.iter().map(|&c| of(w, c)).collect::<Vec<_>>();
            for _ in 0..3600 {
                wait(&mut w, 1);
                assert_eq!(strengths(&w), vec![1.; cells.len()])
            }
            match stop {
                0 | 1 => w.select_place(1),
                2 => {
                    loom(&mut w);
                    w.set_weaving(true)
                }
                3 => assert_eq!(w.drop_pocket(29, 1), 1),
                4 => {
                    loom(&mut w);
                    assert!(w.weave_take(6))
                }
                _ => w.hurt(w.engine.body, 10000.),
            }
            wait(&mut w, 1);
            assert!(strengths(&w).iter().all(|&x| x > 0.));
            wait(&mut w, 29);
            assert_eq!(strengths(&w), vec![0.; cells.len()]);
        }
    }
    #[test]
    fn a_late_bloom_on_a_held_light() {
        let mut w = fresh();
        equip(
            &mut w,
            false,
            &[(6, S(Light), 6), (7, LateBloom, 0), (0, S(Impulse), 2)],
        );
        wait(&mut w, 30);
        assert!(state(&w).bursts.is_empty());
        wait(&mut w, 1);
        assert_eq!(state(&w).bursts.len(), 1);
    }
    #[test]
    fn an_empty_wand_rests() {
        let mut w = fresh();
        for (spell, limit) in [(Perception, 10.), (Float, 12.)] {
            equip(&mut w, false, &[(6, S(spell), 3)]);
            mana(&mut w, 0.);
            wait(&mut w, 1);
            near(wand(&w).rests, limit);
            while wand(&w).mana + 0.05 < limit - 1e-8 {
                let before = wand(&w).mana;
                wait(&mut w, 1);
                near(wand(&w).mana, before + 0.05);
            }
            wait(&mut w, 1);
            near(wand(&w).mana, limit - spell.about().mana * 0.4);
            assert!(state(&w).notice_at(w.now()).is_empty());
        }
    }
    #[test]
    fn continuous_needs_the_hand() {
        let mut w = fresh();
        equip(&mut w, false, &[(6, S(Perception), 3)]);
        mana(&mut w, 40.);
        for other in [0, 1] {
            wait(&mut w, 1);
            assert!(state(&w).worn.iter().any(|a| a.held));
            w.select_place(other);
            let before = state(&w).wands[&1].mana;
            wait(&mut w, 300);
            near(state(&w).wands[&1].mana, before + 15.);
            w.select_place(0);
        }
        wait(&mut w, 1);
        assert!(state(&w).worn.iter().any(|a| a.held));
    }
    #[test]
    fn each_modifier_on_each_spell() {
        let mut w = fresh();
        for spell in Spell::ALL {
            for (m, factor) in [
                (Swift, 1.3),
                (Heavy, 1.8),
                (Wide, 1.6),
                (Lasting, 1.8),
                (Frugal, 0.4),
            ] {
                for path in [None, Some(Hatch), Some(LateBloom)] {
                    let mut line = vec![(2, M(m), 6), (3, S(spell), 3)];
                    if let Some(k) = path {
                        line.extend([
                            (1, Knot::Cast(Button::Left), 0),
                            (0, S(Light), 3),
                            (4, k, 1),
                            (3, M(m), 1),
                            (2, S(spell), 3),
                        ]);
                    }
                    equip(&mut w, true, &line);
                    step(&mut w, true, false);
                    let ticks = match path {
                        None => 0,
                        Some(Hatch) => 0,
                        _ => 60,
                    };
                    wait(&mut w, ticks);
                    near(
                        100. - wand(&w).mana,
                        spell.about().mana * factor
                            + if path.is_none() {
                                0.
                            } else {
                                (0.3 - 0.05 * ticks as f64).max(0.)
                            },
                    );
                    equip(&mut w, true, &[(3, M(m), 6), (4, S(spell), 3)]);
                    // Enough mana for the most expensive Right cast.
                    w.survival.as_mut().unwrap().boons.mana = 1.;
                    mana(&mut w, 140.);
                    step(&mut w, false, true);
                    near(140. - wand(&w).mana, spell.about().mana * factor * 2.5);
                    w.survival.as_mut().unwrap().boons.mana = 0.;
                }
            }
        }
    }
    #[test]
    fn it_goes_on_as_it_was_cast() {
        for change in 0..3 {
            let mut w = fresh();
            equip(
                &mut w,
                false,
                &[(2, S(Bolt), 6), (3, Hatch, 6), (4, S(Impulse), 3)],
            );
            loom(&mut w);
            step(&mut w, true, false);
            let id = w.held().unwrap().own;
            match change {
                0 => assert!(w.weave_take(4)),
                1 => w.shift_pocket(29, 0, 1),
                _ => assert_eq!(w.drop_pocket(29, 1), 1),
            }
            wait(&mut w, 96);
            assert_eq!(state(&w).bursts.len(), usize::from(change != 2));
            near(
                state(&w).wands[&id].mana,
                [68. + 96. * 0.05, 68., 88.][change],
            );
        }
    }
    #[test]
    fn the_worst_web_stays_quick() {
        let mut w = fresh();
        equip(
            &mut w,
            true,
            &[
                (0, LateBloom, 2),
                (2, S(Light), 6),
                (3, S(Light), 6),
                (4, LateBloom, 0),
                (6, M(Lasting), 6),
                (7, S(Light), 0),
                (8, Hatch, 5),
                (11, LateBloom, 4),
                (14, Hatch, 6),
                (20, LateBloom, 5),
                (23, Fork, 6),
                (26, Fork, 1),
            ],
        );
        for (id, _) in goods::CHARMS {
            assert_eq!(w.give(w.good_kind(id), 1), 0)
        }
        let mut s = w.survival.take().unwrap();
        s.boons = w.boons();
        let start = std::time::Instant::now();
        let mut peak = [0; 2];
        for i in 0..36000 {
            s.tick_pulses(&mut w, false, false);
            w.engine.now += 1;
            let n = s.pulses.due.len() + s.pulses.waits.len();
            peak[i / 18000] = peak[i / 18000].max(n);
            assert!(s.lit.len() <= 16);
        }
        let mean = start.elapsed().as_secs_f64() * 1000. / 36000.;
        eprintln!("peak {peak:?}, {mean} ms per tick");
        assert!(peak[0] > 0 && peak[1] <= peak[0]);
        assert!(cfg!(debug_assertions) || mean < 0.2);
    }
    #[test]
    fn the_last_sockets_become_a_web() {
        let mut w = fresh();
        w.load(include_bytes!("../../../tests/data/world-living11.sav"))
            .unwrap();
        let web = &wand(&w).web;
        for (i, knot, side) in [
            (2, S(Bolt), 0),
            (0, Hatch, 6),
            (7, S(Silk), 3),
            (3, S(Impulse), 3),
            (5, Knot::Cast(Button::Steady), 3),
            (6, S(Perception), 3),
        ] {
            assert_eq!(web.cells[i], Some(Placed { knot, side }));
        }
        near(wand(&w).mana, 61.);
        w.load(include_bytes!("../../../tests/data/world-living10.sav"))
            .unwrap();
    }
    #[test]
    fn a_web_is_saved() {
        let mut w = fresh();
        let mut knots = Spell::ALL.map(S).to_vec();
        knots.extend([
            M(Swift),
            M(Heavy),
            M(Wide),
            M(Lasting),
            M(Frugal),
            Fork,
            Hatch,
            LateBloom,
            Knot::Empty,
        ]);
        for knot in knots {
            for side in 0..7 {
                equip(&mut w, true, &[]);
                let mut web = wand(&w).web.clone();
                for &i in web::KINDS[1].open {
                    let cell = &mut web.cells[i as usize];
                    *cell = Some(Placed {
                        knot: cell
                            .map(|p| p.knot)
                            .filter(|k| matches!(k, Knot::Cast(_)))
                            .unwrap_or(knot),
                        side,
                    });
                }
                let id = w.held().unwrap().own;
                w.survival.as_mut().unwrap().wands.get_mut(&id).unwrap().web = web.clone();
                let saved = w.save();
                w.load(&saved).unwrap();
                assert_eq!(wand(&w).web, web);
            }
        }
    }
}
