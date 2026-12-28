//! The slice played by a machine with the same inputs you have: it walks, looks, presses
//! buttons and makes things. It knows where everything is, but gets nothing for free.

use super::growths::*;
use super::tests::*;
use super::wand::*;
use super::*;
use std::collections::BTreeSet;

struct Bot {
    w: World,
    /// Ticks played, and how often it died.
    ticks: u64,
    deaths: u32,
    /// Print what it does.
    tell: bool,
    /// Where it was heading, how near it has come and when, and until when it passes what
    /// is in its way on which side.
    way: Option<(Position, f64, u64)>,
    around: (u64, f64),
    /// Where it has been, a place every few steps.
    trail: Vec<Position>,
}

/// A step of a way along the limbs: a place on the axis of one, how thick it is there (R)
/// and where the axis leads. Some are across a gap.
struct Leg {
    at: Position,
    thick: f64,
    ahead: V4,
    falls: bool,
}

/// What it does in one tick.
#[derive(Default, Clone, Copy)]
struct Act {
    forward: f64,
    right: f64,
    sprint: bool,
    jump: bool,
    first: bool,
    second: bool,
}

impl Bot {
    fn new(seed: u32) -> Bot {
        Bot::within(tree(seed))
    }

    /// In a world somebody was in when trees were of version 2.
    fn among_old_trees(seed: u32) -> Bot {
        let mut w = World::new(WorldParams {
            seed,
            ..Default::default()
        });
        w.been.visit(crate::tree::anchor(seed, spawn_slot()), 2);
        w.params.older = w.been.older(GEN_VERSION);
        w.sent_params = w.params.clone();
        let _ = w.tx.send(Cmd::SetParams(w.params.clone()));
        let _ = w.tx.send(Cmd::Regenerate);
        w.forget_ground();
        w.start_survival();
        w.wait_for_ground(std::time::Duration::from_secs(60));
        let mut b = Bot::within(w);
        b.rest(60);
        know_all(&mut b.w);
        b
    }

    fn within(w: World) -> Bot {
        Bot {
            w,
            ticks: 0,
            deaths: 0,
            tell: std::env::var("TELL").is_ok(),
            way: None,
            around: (0, 1.0),
            trail: vec![],
        }
    }

    fn say(&self, what: &str) {
        if self.tell {
            let s = state(&self.w);
            println!(
                "{:6.1} s  {what}  (health {:.0}, mana {:.0}, deaths {})",
                self.ticks as f64 / 60.0,
                self.w.body_health().unwrap_or(0.0),
                s.mana,
                self.deaths
            );
        }
    }

    fn far(&self, to: &Position) -> f64 {
        self.w.body_pos().dist(to) * self.w.params.r_meters
    }

    fn step(&mut self, look: Option<&Position>, act: Act) {
        let mut input = FrameInput {
            dig: act.first,
            fill: act.second,
            ..Default::default()
        };
        input.player.forward = act.forward;
        input.player.right = act.right;
        input.player.sprint = act.sprint;
        input.player.jump = act.jump;
        if let Some(to) = look {
            // as fast as a hand turns a mouse
            let d = self.w.eyes_now().to_m(to);
            let turn = -d[0].atan2(-d[2]);
            input.player.yaw = turn.clamp(-0.2, 0.2);
            input.player.pitch = d[1].atan2(d[0].hypot(d[2])).clamp(-0.1, 0.1);
        }
        let dead = self.w.is_dead();
        self.w.update(TICK_S, &input);
        self.ticks += 1;
        if self.w.is_dead() && !dead {
            self.deaths += 1;
            self.trail.clear();
            self.say("died");
        }
        let far = self.trail.last().is_none_or(|p| self.far(p) > 3.0);
        if far && !self.w.is_dead() && self.w.player.grounded {
            self.trail.push(self.w.body_pos());
        }
    }

    /// Save, load, and go on from there.
    fn reload(&mut self) {
        let saved = self.w.save();
        let all = |w: &World| {
            let s = state(w);
            let bag: Vec<_> = (0..29).map(|i| w.pocket(i)).collect();
            format!("{:?} {} {} {bag:?}", s.sockets, s.stations.len(), s.ash)
        };
        let had = all(&self.w);
        self.w.load(&saved).unwrap();
        assert_eq!(all(&self.w), had);
        self.w.wait_for_ground(Duration::from_secs(60));
        self.rest(30);
    }

    fn rest(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.step(None, Act::default());
        }
    }

    /// Eat when it hurts, and drink when the wand is empty.
    fn care(&mut self) {
        if self.w.is_dead() {
            return;
        }
        if self.w.body_health().unwrap_or(0.0) < 60.0 && self.w.have("mushroom") > 0 {
            self.w.eat_good("mushroom");
        }
        if state(&self.w).mana < 25.0 && self.w.have("sap") > 2 {
            self.w.eat_good("sap");
        }
    }

    /// One step toward a place, round what is in the way.
    fn toward(&mut self, to: &Position) -> Act {
        let (d, now, r_m) = (self.far(to), self.ticks, self.w.params.r_meters);
        let (best, since) = match &self.way {
            Some((old, best, since)) if old.dist(to) * r_m < 6.0 => (*best, *since),
            _ => (f64::INFINITY, now),
        };
        let nearer = d < best - 0.4;
        let (best, since) = if nearer { (d, now) } else { (best, since) };
        self.way = Some((*to, best, since));
        let mut act = Act {
            forward: 1.0,
            sprint: true,
            ..Default::default()
        };
        if now > since + 90 && now > self.around.0 + 60 {
            // stuck: jump, and pass on the other side, each time a bit farther round
            let long = (70 + (now - since) / 6).min(400);
            self.around = (now + long, -self.around.1);
            act.jump = true;
        }
        if now < self.around.0 {
            act.right = 1.5 * self.around.1;
        }
        act
    }

    /// Who is about to hurt it.
    fn foe(&self) -> Option<Position> {
        let store = &self.w.engine.store;
        let from = self.w.eyes_now().anchor.pos();
        let all = self.w.creatures.walkers.keys();
        let all = all.filter(|&&e| store.kind(e) != Some(KIND_FEEDER) && store.is_active(e));
        let all = all.filter_map(|&e| store.pos(e));
        let all = all.filter(|p| self.far(p) < 9.0 && self.w.clear_between(&from, p));
        all.min_by(|a, b| self.far(a).total_cmp(&self.far(b)))
    }

    /// One tick of a fight: close in, and cut or shoot.
    fn fight(&mut self, at: &Position) {
        let d = self.far(at);
        let [first, second] = [FIRST, SECOND].map(|i| {
            let s = state(&self.w);
            s.sockets[i] == Some(Spell::Bolt)
        });
        let bolts = first || second;
        let mana = state(&self.w).mana;
        let from = self.w.eyes_now().anchor.pos();
        let clear = self.w.clear_between(&from, at);
        let range = if bolts && mana > 12.0 { 12.0 } else { 3.0 };
        let mut act = if d > range || !clear {
            self.toward(at)
        } else {
            // step aside from what flies at it
            Act {
                forward: if d > 0.8 * range { 1.0 } else { 0.0 },
                right: if (self.ticks / 90).is_multiple_of(2) {
                    1.0
                } else {
                    -1.0
                },
                ..Default::default()
            }
        };
        let shoot = clear && d < range && mana > 12.0;
        act.first = if first { shoot } else { d < 3.6 };
        act.second = second && shoot;
        self.step(Some(at), act);
        self.care();
    }

    /// Walk to a place. False if it does not get there.
    fn walk(&mut self, to: &Position, reach: f64, seconds: f64) -> bool {
        let end = self.ticks + (seconds * 60.0) as u64;
        while self.ticks < end {
            if self.w.is_dead() {
                return false;
            }
            if self.far(to) < reach {
                return true;
            }
            if let Some(foe) = self.foe() {
                self.fight(&foe);
                continue;
            }
            let act = self.toward(to);
            self.step(Some(to), act);
            self.care();
        }
        false
    }

    /// Something that gives `id`, nearest first, without what turned out to be too far.
    fn finds(&self, id: &str, not: &[(Spot, u8)]) -> Option<(Spot, u8, Position)> {
        let you = self.w.body_pos();
        let r_m = self.w.params.r_meters;
        let gives = |g: &Growth| g.prefab().gives.iter().any(|x| goods::id_of(x.0) == id);
        let all = state(&self.w).growths.standing();
        let all = all.filter(|(s, _, g)| gives(g) && !not.contains(&(**s, g.index)));
        let all = all.map(|(s, _, g)| {
            let f = LocalFrame::new(g.frame, r_m);
            let k = g.prefab();
            (*s, g.index, f.to_h([0.0, k.middle * g.size as f64, 0.0]))
        });
        all.min_by(|a, b| a.2.dist(&you).total_cmp(&b.2.dist(&you)))
    }

    /// Gather until the pouch has `n` of something.
    fn gather(&mut self, id: &str, n: u64) {
        let mut not = vec![];
        let end = self.ticks + 60 * 600;
        while self.w.have(id) < n {
            assert!(self.ticks < end, "no {id} within ten minutes");
            if self.w.is_dead() {
                self.rest(60);
                continue;
            }
            let Some((spot, index, at)) = self.finds(id, &not) else {
                not.clear();
                self.rest(30);
                continue;
            };
            if !self.walk(&at, 2.6, 60.0) {
                not.push((spot, index));
                continue;
            }
            let had = self.w.have(id);
            for _ in 0..240 {
                if self.w.have(id) > had || self.w.is_dead() {
                    break;
                }
                // it takes what lies in front as well, as you would
                let near = self.far(&at) > 2.0;
                let act = Act {
                    first: true,
                    forward: near as u8 as f64,
                    ..Default::default()
                };
                self.step(Some(&at), act);
            }
            if self.w.have(id) == had {
                not.push((spot, index));
            }
        }
        self.say(&format!("has {n} {id}"));
    }

    fn need(&mut self, makes: &str) {
        let r = goods::RECIPES.iter().find(|r| r.makes == makes).unwrap();
        for &(id, n) in r.needs {
            if !id.starts_with("organ") {
                self.gather(id, n);
            }
        }
    }

    fn make(&mut self, makes: &str) {
        self.need(makes);
        let r = goods::RECIPES.iter().find(|r| r.makes == makes).unwrap();
        if r.at == goods::At::Grafting {
            self.go_to_station(StationKind::Grafting);
        }
        for _ in 0..20 {
            if self.w.craft(makes) {
                self.say(&format!("made {makes}"));
                return;
            }
            // look for a level place
            for _ in 0..40 {
                let act = Act {
                    forward: 1.0,
                    ..Default::default()
                };
                self.w.player.look(&Input {
                    yaw: 0.03,
                    ..Default::default()
                });
                self.step(None, act);
            }
        }
        panic!("cannot make {makes}: {}", notice(&self.w));
    }

    /// Go back the way it came, to the place on it nearest to `to`.
    fn go_back(&mut self, to: &Position) {
        let r_m = self.w.params.r_meters;
        let trail = std::mem::take(&mut self.trail);
        let off = |i: &usize| trail[*i].dist(to) * r_m;
        let goal = (0..trail.len()).min_by(|a, b| off(a).total_cmp(&off(b)));
        let (Some(goal), mut i) = (goal, trail.len()) else {
            return;
        };
        while i > goal && !self.w.is_dead() {
            // cut off loops
            let near = (goal..i).find(|&k| self.far(&trail[k]) < 5.0);
            i = near.unwrap_or(i - 1);
            if i == goal {
                break;
            }
            self.walk(&trail[i - 1], 2.0, 6.0);
        }
        if !self.w.is_dead() {
            self.trail = trail[..=goal].to_vec();
        }
    }

    fn go_to_station(&mut self, kind: StationKind) {
        for _ in 0..12 {
            let at = state(&self.w).station(kind).next().unwrap().frame.pos();
            if self.w.is_dead() {
                self.rest(400);
            }
            if self.walk(&at, 2.0, 15.0) {
                self.rest(5);
                assert_eq!(self.w.station_near(), Some(kind));
                return;
            }
            self.go_back(&at);
            self.follow(&at, 8.0);
        }
        panic!("cannot reach the {kind:?}, {:.0} m away", {
            let at = state(&self.w).station(kind).next().unwrap().frame.pos();
            self.far(&at)
        });
    }

    /// Kill one of `kind` and take what it leaves.
    fn hunt(&mut self, kind: u32) {
        let organ = Kind::of(kind).unwrap().leaves;
        let end = self.ticks + 60 * 900;
        let mut seen = false;
        let (mut not, mut routed) = (vec![], 0);
        while self.w.have(organ) == 0 {
            assert!(self.ticks < end, "no {organ} within a quarter of an hour");
            if self.w.is_dead() {
                self.rest(60);
                continue;
            }
            let you = self.w.body_pos();
            let store = &self.w.engine.store;
            let all = self.w.creatures.walkers.keys();
            let all = all.filter(|&&e| store.kind(e) == Some(kind));
            let all = all.filter_map(|&e| store.pos(e));
            let near = all.min_by(|a, b| a.dist(&you).total_cmp(&b.dist(&you)));
            let Some(at) = near else {
                // to where one lives, or to what it left
                let kinds = self.w.item_kinds();
                let mut lying = self.w.items().filter(|i| kinds.get(i.kind).id == organ);
                let left = lying.next().map(|i| i.frame.anchor.pos());
                drop(lying);
                let home = self.w.homes_near(&you, 160.0).into_iter();
                let empty = |r: &homes::Region| state(&self.w).homes.contains_key(r);
                let home = home.filter(|h| h.0.kind == kind && !empty(&h.0.region));
                let home = home.filter(|h| !not.contains(&h.0.region));
                let off = |h: &(homes::Home, Position)| h.1.dist(&you);
                let home = home.min_by(|a, b| off(a).total_cmp(&off(b)));
                if let Some(to) = left {
                    self.walk(&to, 1.0, 3.0);
                } else if let Some((h, to)) = home {
                    // it comes out before you are there
                    self.follow(&to, 30.0);
                    self.walk(&to, 14.0, 20.0);
                    self.rest(40);
                    // nobody there, or no way
                    if !state(&self.w).homes.contains_key(&h.region) {
                        not.push(h.region);
                    }
                } else {
                    not.clear();
                    self.rest(30);
                }
                continue;
            };
            if !seen {
                seen = true;
                self.say(&format!("sees one that has {organ}"));
            }
            // round the limb, if that is where it is
            if self.foe().is_none() && self.far(&at) > 14.0 && self.ticks > routed + 1200 {
                routed = self.ticks;
                self.follow(&at, 12.0);
                continue;
            }
            self.fight(&self.foe().unwrap_or(at));
        }
        self.say(&format!("has {organ}"));
    }

    /// Put a spell into a socket, and what is there back into the pouch, at the loom.
    fn weave(&mut self, socket: usize, graft: &str) {
        self.go_to_station(StationKind::Loom);
        let pocket = (0..29).find(|&i| self.w.pocket(i).is_some_and(|p| p.0 == graft));
        assert!(self.w.graft(socket, pocket.unwrap()), "{}", notice(&self.w));
        self.say(&format!("weaves {graft}"));
    }

    /// The way along the limbs to `goal`, with falls across gaps for who has Gravity.
    /// Empty if there is none.
    fn route(&self, goal: &Position) -> Vec<Leg> {
        let gravity = state(&self.w).sockets[SECOND] == Some(Spell::Gravity);
        let most = if gravity { 34.0 } else { 0.0 };
        let snap = &self.w.snap;
        let r_m = self.w.params.r_meters;
        let here = self.w.body_pos().in_chart(snap.center);
        let there = goal.in_chart(snap.center);
        let caps: Vec<_> = snap.gravity.iter().collect();
        let nearest = |p: &V4| {
            let off = |i: &usize| {
                let (d, t, _) = caps[*i].closest(p);
                d - caps[*i].radius_at(t)
            };
            (0..caps.len())
                .min_by(|a, b| off(a).total_cmp(&off(b)))
                .unwrap()
        };
        let (first, last) = (nearest(&here), nearest(&there));
        // where one limb is nearest to another: how far between the bark, and the places
        // on both axes
        let gap = |i: usize, j: usize| {
            let (a, b) = (caps[i], caps[j]);
            let far = a.len + b.len + a.r0.max(a.r1) + b.r0.max(b.r1) + most / r_m;
            if -mdot(&a.a, &b.a) > far.cosh() {
                return None;
            }
            let mut best = (f64::MAX, a.a, b.a);
            for (on, of, turned) in [(a, b, false), (b, a, true)] {
                for k in 0..=8 {
                    let t = of.len * k as f64 / 8.0;
                    let p = exp_map(&of.a, &of.t0, t);
                    let (d, s, q) = on.closest(&p);
                    let d = d - on.radius_at(s) - of.radius_at(t);
                    if d < best.0 {
                        best = if turned { (d, p, q) } else { (d, q, p) };
                    }
                }
            }
            (best.0 * r_m < most).then_some(best)
        };
        // the shortest way: who was reached from where, through which places
        let mut from: BTreeMap<usize, (usize, V4, V4, bool)> = BTreeMap::new();
        let mut open = vec![(0.0f64, first, here)];
        let mut done = BTreeSet::new();
        while let Some(k) = (0..open.len()).min_by(|&a, &b| open[a].0.total_cmp(&open[b].0)) {
            let (far, i, at) = open.swap_remove(k);
            if !done.insert(i) {
                continue;
            }
            if i == last {
                break;
            }
            for j in 0..caps.len() {
                if done.contains(&j) {
                    continue;
                }
                let Some((off, p, q)) = gap(i, j) else {
                    continue;
                };
                let falls = off > 0.0;
                let far = far + hdist(&at, &p) + if falls { off + 40.0 / r_m } else { 0.0 };
                if !open.iter().any(|o| o.1 == j && o.0 <= far) {
                    from.insert(j, (i, p, q, falls));
                    open.push((far, j, q));
                }
            }
        }
        if first != last && !from.contains_key(&last) {
            return vec![];
        }
        // from the end back to here, a place every 12 m
        let (mut i, mut end, mut way) = (last, there, vec![]);
        loop {
            let start = from.get(&i).map_or(here, |f| f.2);
            let c = caps[i];
            let (t1, t0) = (c.closest(&end).1, c.closest(&start).1);
            let n = ((t1 - t0).abs() * r_m / 12.0).ceil().max(1.0);
            let falls = from.get(&i).is_some_and(|f| f.3);
            for k in 0..n as usize + falls as usize {
                let t = t1 + (t0 - t1) * k as f64 / n;
                let q = exp_map(&c.a, &c.t0, t);
                let ahead = snorm(&toward(&q, &exp_map(&c.a, &c.t0, t + 0.01)));
                let mut at = Position::new(snap.center, q);
                at.rechart();
                way.push(Leg {
                    ahead: chart_map(snap.center, at.cell).apply(&ahead),
                    at,
                    thick: c.radius_at(t),
                    falls: falls && k == n as usize,
                });
            }
            let Some(f) = from.get(&i) else { break };
            (i, end) = (f.0, f.1);
        }
        way.reverse();
        way
    }

    /// Go along the limbs until it is within `reach` of `goal`.
    fn follow(&mut self, goal: &Position, reach: f64) {
        let r_m = self.w.params.r_meters;
        let route = self.route(goal);
        let falls = route.iter().filter(|l| l.falls).count();
        self.say(&format!("{} steps, {falls} falls", route.len()));
        for l in route {
            if l.falls && !self.fall(&l) {
                return;
            }
            for _ in 0..8 {
                if self.w.is_dead() || self.far(goal) < reach {
                    return;
                }
                let you = self.w.body_pos().in_chart(l.at.cell);
                let to = toward(&l.at.p, &you);
                let on = self.far(&l.at) - l.thick * r_m < 6.0;
                if on && mdot(&to, &l.ahead).abs() * r_m < 5.0 {
                    break;
                }
                // on the side of the limb it is on
                let side = lin(&to, 1.0, &l.ahead, -mdot(&to, &l.ahead));
                let out = exp_map(&l.at.p, &snorm(&side), l.thick + 0.9 / r_m);
                let mut at = Position::new(l.at.cell, out);
                at.rechart();
                self.walk(&at, 3.0, 4.0);
            }
        }
    }

    /// Fall across a gap with Gravity. False if it does not get over.
    fn fall(&mut self, l: &Leg) -> bool {
        let r_m = self.w.params.r_meters;
        let end = self.ticks + 60 * 90;
        while self.ticks < end && !self.w.is_dead() {
            if self.far(&l.at) - l.thick * r_m < 6.0 && self.w.player.grounded {
                self.say("fell across a gap");
                return true;
            }
            let s = state(&self.w);
            if s.ride.is_some() || !self.w.player.grounded {
                self.rest(1);
                continue;
            }
            // up to the edge first, until the other limb is what it sees
            let sees = self.w.sight(42.0);
            let sees = sees.is_some_and(|p| p.dist(&l.at) * r_m - l.thick * r_m < 8.0);
            let cast = sees && s.mana > 31.0;
            let mut act = Act::default();
            if !sees {
                act = self.toward(&l.at);
            }
            act.second = cast;
            self.step(Some(&l.at), act);
        }
        false
    }

    /// Go to a fruit, get into the current there, and let it carry you to another tree.
    fn leave(&mut self) {
        let end = self.ticks + 60 * 1800;
        let home = self.w.nearest_tree().unwrap();
        let mut told = 0;
        while self.w.nearest_tree() == Some(home) || !self.w.player.grounded {
            assert!(self.ticks < end, "still on the first tree");
            if self.w.is_dead() {
                self.rest(60);
                continue;
            }
            let s = state(&self.w);
            if let Some(ride) = &s.ride {
                if self.tell && self.ticks > told + 300 {
                    told = self.ticks;
                    let (way, to) = (ride.way, self.far(&ride.to));
                    self.say(&format!("rides {way:?}, {to:.0} m to go"));
                }
                self.rest(1);
                continue;
            }
            let all = s.currents.iter();
            let near = all.min_by(|a, b| self.far(&a.from).total_cmp(&self.far(&b.from)));
            let Some(c) = near.copied() else {
                self.rest(30);
                continue;
            };
            let off = self.far(&c.from) - c.sizes[0] * self.w.params.r_meters;
            if off > 40.0 {
                self.say(&format!("a fruit is {off:.0} m off"));
                let big = c.sizes[0] * self.w.params.r_meters;
                self.follow(&c.from, big + 35.0);
                continue;
            }
            if self.tell && self.ticks > told + 600 {
                told = self.ticks;
                self.say(&format!("the fruit is {off:.0} m off"));
                let (s, long, side) = c.near(&self.w.body_pos());
                let r_m = self.w.params.r_meters;
                let f = self.w.body_frame().to_m(&c.from);
                let t = self.w.body_frame().to_m(&c.to);
                println!(
                    "   {:.0} of {:.0} m along, {:.1} m beside, big {:.0}; fruit at {f:.1?}, next {t:.0?}, on ground {}",
                    s * r_m, long * r_m, side * r_m, c.sizes[0] * r_m, self.w.player.grounded
                );
            }
            // fall onto it, then walk to where the current leaves it
            let on = off < 4.0;
            let fall = !on && self.w.player.grounded && s.mana > 31.0;
            let to = if on { c.to } else { c.from };
            let act = Act {
                forward: on as u8 as f64,
                sprint: true,
                second: fall,
                ..Default::default()
            };
            self.step(Some(&to), act);
        }
        self.say("is on another tree");
    }
}

/// Leave the tree from where you wake up, with Bolt and Gravity in the wand. The bot often
/// dies on the way, so no test counts on it.
fn leave(seed: u32) {
    let mut b = Bot::new(seed);
    hold(&mut b.w, FIRST, Spell::Bolt);
    hold(&mut b.w, SECOND, Spell::Gravity);
    b.leave();
    let minutes = b.ticks as f64 / 3600.0;
    println!(
        "seed {seed}: left in {minutes:.0} minutes, {} deaths",
        b.deaths
    );
}

#[test]
fn a_current_takes_you_to_another_tree() {
    let mut b = Bot::among_old_trees(2);
    let home = b.w.nearest_tree().unwrap();
    b.rest(120);
    // at the nearest fruit, on the side its current leaves it
    let s = state(&b.w);
    let near = s.currents.iter();
    let near = near.min_by(|x, y| b.far(&x.from).total_cmp(&b.far(&y.from)));
    let c = *near.expect("a current");
    let way = toward(&c.from.p, &c.to.in_chart(c.from.cell));
    let out = c.sizes[0] + 3.0 / b.w.params.r_meters;
    let mut at = Position::new(c.from.cell, exp_map(&c.from.p, &way, out));
    at.rechart();
    b.w.teleport_to(at);
    let mut rode = false;
    while b.w.nearest_tree() == Some(home) || state(&b.w).ride.is_some() {
        assert!(b.ticks < 60 * 900, "still on the first tree");
        rode |= state(&b.w).ride.is_some();
        b.rest(10);
    }
    assert!(rode);
}

#[test]
#[ignore = "more seeds: SEED=2 cargo test ... -- --ignored"]
fn another_current_takes_you() {
    leave(std::env::var("SEED").unwrap().parse().unwrap());
}

/// Everything from waking up to spells of movement and perception.
fn play(seed: u32) {
    let mut b = Bot::new(seed);
    b.say("wakes up");
    // 1 and 2: gather, and build the grafting station
    b.make("grafting");
    // 3: a wand that takes spells, Bind, and Bolt from a Threadling
    b.make("ash_wand");
    b.reload();
    b.make("graft_bind");
    b.hunt(KIND_THREADLING);
    b.make("graft_bolt");
    let pocket = (0..29).find(|&i| b.w.pocket(i).is_some_and(|p| p.0 == "graft_bolt"));
    assert!(b.w.graft(SECOND, pocket.unwrap()), "{}", notice(&b.w));
    b.say("casts bolts");
    // 4: a Weaver, and the loom
    b.gather("mushroom", 6);
    b.hunt(KIND_WEAVER);
    b.make("loom");
    b.reload();
    // 5: spells of perception and movement
    b.gather("mushroom", 8);
    b.gather("sap", 8);
    b.hunt(KIND_FEEDER);
    b.make("graft_perception");
    b.weave(STEADY, "graft_perception");
    b.hunt(KIND_BEETLE);
    b.make("graft_gravity");
    b.weave(SECOND, "graft_gravity");
    let minutes = b.ticks as f64 / 3600.0;
    println!(
        "seed {seed}: played in {minutes:.0} minutes, {} deaths",
        b.deaths
    );
}

#[test]
fn the_slice_can_be_played() {
    play(WorldParams::default().seed);
}

#[test]
#[ignore = "more seeds: SEED=2 cargo test ... -- --ignored"]
fn another_slice_can_be_played() {
    play(std::env::var("SEED").unwrap().parse().unwrap());
}
