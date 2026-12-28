//! A walker: a body on legs that stay where they are put.
//!
//! The body moves; its feet are points of the world and don't. When a foot has fallen
//! too far behind, its leg steps to a new foothold, together with the other legs of
//! its group and never at the same time as another group. If the legs can't keep up,
//! the body waits for them. What kind of creature it is, is data: a [`Gait`].

use h3_engine::query::{dir_of, Probe, TerrainQuery};
use h3_space::frame::Position;
use h3_space::local::LocalFrame;
use h3_space::lorentz::*;

mod flight;
mod gaits;
mod trail;

pub use flight::Wings;
use trail::Trail;

type V3 = [f64; 3];

/// One leg, in metres in its segment's frame: y up, −z ahead, the origin on the ground.
#[derive(Clone, Debug)]
pub struct Leg {
    pub hip: V3,
    /// Where the foot is when the body stands at ease on flat ground.
    pub rest: V3,
    /// How far the foot can get from the hip.
    pub length: f64,
    /// Legs of one group step together.
    pub group: usize,
    /// Which part of the body it is on; 0 is the first.
    pub segment: usize,
}

/// How a kind of creature walks: metres and seconds.
#[derive(Clone, Debug)]
pub struct Gait {
    pub legs: Vec<Leg>,
    pub groups: usize,
    /// How many parts the body has, how far (m) apart, and how tight a bend (its radius
    /// in m) it can take. The first part leads; with more than one it can't turn on the
    /// spot, nor go backwards.
    pub segments: usize,
    pub apart: f64,
    pub tightest: f64,
    /// A leg steps before its foot is further than this from where it is at ease ...
    pub drift: f64,
    /// ... and the body waits rather than let it get further than this.
    pub reach: f64,
    /// The shortest and longest time a step takes.
    pub step_time: (f64, f64),
    /// How high a stepping foot is lifted.
    pub lift: f64,
    /// How fast speed (m/s²) and turning (rad/s²) change.
    pub accel: f64,
    pub turn_accel: f64,
    /// How fast (1/s) the body settles to its height and tilt.
    pub settle: f64,
    pub wings: Option<Wings>,
}

/// How far (m) above and below itself a creature looks for ground.
const LOOK_UP: f64 = 0.6;
const LOOK_DOWN: f64 = 8.0;
/// A foot this far (m) from the surface has lost its hold: the ground was dug away or
/// filled in.
const HOLD: f64 = 0.08;
/// Ticks between two looks for a foothold where there was none.
const LOOK_AGAIN: u32 = 12;
/// The body turns towards "up" before it goes on: past this angle (rad) it waits.
const MAX_TILT: f64 = 0.7;
/// The ground this far (m) around a body decides which way is up for it.
const FOOTING: f64 = 0.7;
/// So many ticks without getting anywhere are too many, and it goes on without waiting for
/// its feet for so many.
const NOWHERE: u32 = 60;
const SCRAMBLE: u32 = 30;
/// Ticks a body that wants to go on waits for its feet before it makes do with how they
/// stand.
const PATIENCE: u32 = 20;
/// The share of its length at which a leg is stretched too far to stand on for long.
const STRETCHED: f64 = 0.9;
/// How fast (m/s) legs let the body down.
const LOWER: f64 = 12.0;
/// How a body falls that nothing holds: m/s², and m/s at most.
const FALL: (f64, f64) = (9.8, 25.0);

/// A creature with wings that is put down higher (m) than this above the ground flies.
const IN_THE_AIR: f64 = 1.5;

impl Gait {
    /// From the first part of the body to the last (m).
    pub fn length(&self) -> f64 {
        self.apart * (self.segments - 1) as f64
    }
}

/// Where a creature is told to go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Order {
    /// Speed ahead (m/s).
    pub ahead: f64,
    /// Turning left (rad/s).
    pub turn: f64,
    /// Climbing (m/s), in the air. None: on foot; what is in the air lands. Only for
    /// creatures with wings.
    pub climb: Option<f64>,
}

impl Order {
    /// On foot.
    pub fn walk(ahead: f64, turn: f64) -> Order {
        Order {
            ahead,
            turn,
            climb: None,
        }
    }
}

/// A step under way.
#[derive(Clone, Copy, Debug)]
struct Swing {
    from: Position,
    to: Position,
    /// How much of the step is done (0..1), and how long all of it takes (s).
    done: f64,
    time: f64,
}

#[derive(Clone, Copy, Debug)]
struct Foot {
    at: Position,
    last: Position,
    /// Where the foot is at ease on this ground, in its segment's frame.
    home: V3,
    /// Whether it stands on something. If not, it hangs from the body.
    holds: bool,
    swing: Option<Swing>,
    wait: u32,
}

/// What a foot is doing, for front ends and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootState {
    Planted,
    Stepping,
    Hanging,
}

#[derive(Clone, Debug)]
pub struct Walker {
    /// The body's frame: on the ground, y up, −z ahead. Of a long body, its first part.
    pub frame: LocalFrame,
    last: LocalFrame,
    /// The frames of the other parts, and the way they follow.
    tail: Vec<LocalFrame>,
    last_tail: Vec<LocalFrame>,
    trail: Trail,
    feet: Vec<Foot>,
    /// Speeds it is getting up to (m/s, rad/s), and the share of them (0..1) that its
    /// feet allow right now.
    ahead: f64,
    turn: f64,
    pace: f64,
    /// How fast it falls (m/s), and whether there is no ground within reach at all.
    fall: f64,
    aloft: bool,
    /// In the air: how fast it climbs, and how far it has got clear of the ground.
    flying: bool,
    climb: f64,
    lift: f64,
    /// Whether the feet hold the body back from where it is told to go, and for how many
    /// ticks they have with none of them on its way.
    pub held_back: bool,
    stuck: u32,
    /// Where it was when somebody last looked whether it gets anywhere, and how many ticks
    /// ago that is.
    since: (Position, u32),
    /// For so many more ticks it doesn't wait for its feet.
    scramble: u32,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    a.map(|x| x * k)
}
fn len(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn toward_by(x: f64, to: f64, most: f64) -> f64 {
    x + (to - x).clamp(-most, most)
}

/// Look from `from` to `to` (metres in `f`) and on, `reach` metres at most.
fn look(q: &(impl TerrainQuery + ?Sized), f: &LocalFrame, from: V3, to: V3, reach: f64) -> Probe {
    let (a, b) = (f.to_h(from), f.to_h(to));
    let dir = toward(&a.p, &b.in_chart(a.cell));
    q.probe(a, dir_of(&a.p, &dir), reach / f.r_meters)
}

impl Walker {
    /// A creature standing at `frame`. None while the ground there isn't loaded.
    pub fn stand(
        gait: &Gait,
        q: &(impl TerrainQuery + ?Sized),
        frame: LocalFrame,
    ) -> Option<Walker> {
        Walker::stand_as(gait, q, &[frame])
    }

    /// One standing with the parts of its body at `body`, the first one first. Parts that
    /// are missing are in line behind it.
    pub fn stand_as(
        gait: &Gait,
        q: &(impl TerrainQuery + ?Sized),
        body: &[LocalFrame],
    ) -> Option<Walker> {
        let (&frame, rest) = body.split_first()?;
        let off = q.sample(&frame.anchor.pos())? * frame.r_meters;
        let length = gait.length();
        let trail = if gait.segments < 2 {
            Trail::default()
        } else if rest.len() == gait.segments - 1 {
            Trail::through(&frame, rest.iter().copied())
        } else {
            Trail::straight(q, &frame, length)
        };
        let tail = trail.behind(&[frame], gait.apart, gait.segments - 1);
        let mut w = Walker {
            frame,
            last: frame,
            last_tail: tail.clone(),
            tail,
            trail,
            feet: vec![],
            ahead: 0.0,
            turn: 0.0,
            pace: 1.0,
            fall: 0.0,
            aloft: false,
            flying: false,
            climb: 0.0,
            lift: 0.0,
            held_back: false,
            stuck: 0,
            since: (frame.anchor.pos(), 0),
            scramble: 0,
        };
        for leg in &gait.legs {
            let f = *w.part(leg);
            let hold = foothold(q, leg, &f, [0.0; 3]);
            let at = hold.unwrap_or_else(|| f.to_h(hanging(leg)));
            w.feet.push(Foot {
                at,
                last: at,
                home: hold.map_or(leg.rest, |p| f.to_m(&p)),
                holds: hold.is_some(),
                swing: None,
                wait: 0,
            });
        }
        if gait.wings.is_some() && off > IN_THE_AIR {
            w.take_off();
        }
        Some(w)
    }

    /// The part of the body that `leg` is on.
    fn part(&self, leg: &Leg) -> &LocalFrame {
        part_of(&self.frame, &self.tail, leg)
    }

    /// All parts of the body, the first one first.
    pub fn body(&self) -> impl Iterator<Item = &LocalFrame> + '_ {
        std::iter::once(&self.frame).chain(&self.tail)
    }

    /// One tick of `dt` seconds.
    pub fn tick(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized), order: Order, dt: f64) {
        self.hold_still();
        if let Some(wings) = &gait.wings {
            if order.climb.is_some() && !self.flying {
                self.take_off();
            }
            if self.flying {
                let ahead = match order.climb {
                    Some(_) => order.ahead,
                    None => order.ahead.clamp(-flight::GLIDE_IN, flight::GLIDE_IN),
                };
                self.ahead = toward_by(self.ahead, ahead, wings.accel * dt);
                self.turn = toward_by(self.turn, order.turn, gait.turn_accel * dt);
                if self.fly(wings, q, order, dt).is_none() {
                    (self.ahead, self.turn, self.climb) = (0.0, 0.0, 0.0);
                }
                self.swing_feet(gait, dt);
                return;
            }
        }
        let long = gait.segments > 1;
        let ahead = if long {
            order.ahead.max(0.0)
        } else {
            order.ahead
        };
        self.ahead = toward_by(self.ahead, ahead, gait.accel * dt);
        let turn = if long {
            let most = self.ahead / gait.tightest;
            order.turn.clamp(-most, most)
        } else {
            order.turn
        };
        self.turn = toward_by(self.turn, turn, gait.turn_accel * dt);
        if self.move_body(gait, q, dt).is_none() {
            // nothing is known about the ground here: wait for it
            (self.ahead, self.turn) = (0.0, 0.0);
            self.held_back = order != Order::default();
            return;
        }
        self.held_back = self.pace < 0.1 && order != Order::default();
        self.get_on(ahead, dt);
        self.swing_feet(gait, dt);
        self.check_holds(gait, q);
        self.start_steps(gait, q, ahead);
        self.make_do(gait);
    }

    /// In a narrow pit the ground turns so fast that the body keeps waiting for its feet,
    /// now this way and now that. One that is told to go `ahead` (m/s) and gets nowhere
    /// goes on without them for a moment; they follow.
    fn get_on(&mut self, ahead: f64, dt: f64) {
        self.scramble = self.scramble.saturating_sub(1);
        let here = self.frame.anchor.pos();
        self.since.1 += 1;
        if self.since.1 < NOWHERE {
            return;
        }
        let went = self.since.0.dist(&here) * self.frame.r_meters;
        let meant = ahead.abs() * dt * NOWHERE as f64;
        if meant > 0.0 && went < 0.1 * meant {
            self.scramble = SCRAMBLE;
        }
        self.since = (here, 0);
    }

    /// The feet have been holding the body back and none can find a better place: what
    /// they stand on is odd, so this is how they stand at ease from now on. Only a leg
    /// at its full length is never at ease: it lets go, or it would hold the body for good.
    fn make_do(&mut self, gait: &Gait) {
        self.stuck = if self.held_back { self.stuck + 1 } else { 0 };
        // steps on their way may help, unless they have been going nowhere for long
        let steps = self.feet.iter().any(|f| f.swing.is_some());
        if self.stuck < if steps { 4 * PATIENCE } else { PATIENCE } {
            return;
        }
        self.stuck = 0;
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            if foot.holds && foot.swing.is_none() {
                foot.home = part_of(&self.frame, &self.tail, leg).to_m(&foot.at);
                foot.holds = len(sub(foot.home, leg.hip)) < STRETCHED * leg.length;
            }
            foot.wait = 0;
        }
    }

    /// A tick in which it doesn't move.
    pub fn hold_still(&mut self) {
        self.last = self.frame;
        self.last_tail.clone_from(&self.tail);
        for f in &mut self.feet {
            f.last = f.at;
        }
    }

    /// Something moves it by `by` (m, in its own axes), with its legs in the air.
    pub fn carry(&mut self, gait: &Gait, by: V3) {
        self.hold_still();
        let from = self.frame.anchor.pos();
        let way = self.frame.dir_to_h(by);
        self.frame.step(by);
        for f in &mut self.tail {
            let there = f.anchor.pos();
            let mut carried = self.last.anchor;
            carried.move_to(&there);
            let by = LocalFrame::new(carried, f.r_meters).dir_to_h(self.last.dir_to_m(&from, &way));
            f.step(f.dir_to_m(&f.anchor.pos(), &by));
        }
        if gait.segments > 1 {
            self.trail = Trail::through(&self.frame, self.tail.iter().copied());
        }
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            foot.at = part_of(&self.frame, &self.tail, leg).to_h(hanging(leg));
            (foot.holds, foot.swing, foot.wait) = (false, None, 0);
        }
        (self.ahead, self.turn, self.fall) = (0.0, 0.0, 0.0);
    }

    /// The world's scale: metres in one R.
    pub fn set_scale(&mut self, r_meters: f64) {
        self.frame.r_meters = r_meters;
        self.last.r_meters = r_meters;
        for f in self.tail.iter_mut().chain(&mut self.last_tail) {
            f.r_meters = r_meters;
        }
        self.trail.set_scale(r_meters);
    }

    /// How fast it goes (m/s).
    pub fn speed(&self) -> f64 {
        self.ahead * self.pace
    }

    /// The frame, and the feet in its metres, a share `k` of the way from the last tick
    /// to this one.
    pub fn shown(&self, k: f64) -> (LocalFrame, Vec<V3>) {
        let mut f = self.frame;
        f.anchor = self.last.anchor.between(&self.frame.anchor, k);
        let feet = self
            .feet
            .iter()
            .map(|foot| {
                let (a, b) = (f.to_m(&foot.last), f.to_m(&foot.at));
                add3(a, mul(sub(b, a), k))
            })
            .collect();
        (f, feet)
    }

    /// The parts of the body behind the first, a share `k` of the way from the last tick
    /// to this one.
    pub fn shown_tail(&self, k: f64) -> impl Iterator<Item = LocalFrame> + '_ {
        let all = self.last_tail.iter().zip(&self.tail);
        all.map(move |(a, b)| LocalFrame::new(a.anchor.between(&b.anchor, k), b.r_meters))
    }

    /// Each foot: where it is and what it does.
    pub fn feet(&self) -> impl Iterator<Item = (Position, FootState)> + '_ {
        self.feet.iter().map(|f| {
            let state = match (f.swing, f.holds) {
                (Some(_), _) => FootState::Stepping,
                (None, true) => FootState::Planted,
                (None, false) => FootState::Hanging,
            };
            (f.at, state)
        })
    }

    /// How far (m) the worst standing foot is from where it would be at ease.
    pub fn worst_drift(&self, gait: &Gait) -> f64 {
        let feet = self.feet.iter().zip(&gait.legs);
        feet.filter(|(f, _)| f.holds && f.swing.is_none())
            .map(|(f, leg)| len(sub(self.part(leg).to_m(&f.at), f.home)))
            .fold(0.0, f64::max)
    }

    /// How hard the standing legs are pulled with the body at `frame`, and what follows
    /// it `on` metres further: 1 is as far as they go.
    fn strain(&self, gait: &Gait, frame: &LocalFrame, on: f64) -> f64 {
        let mut worst: f64 = 0.0;
        for (foot, leg) in self.feet.iter().zip(&gait.legs) {
            if foot.holds && foot.swing.is_none() {
                let p = match leg.segment {
                    0 => frame.to_m(&foot.at),
                    n => add3(self.tail[n - 1].to_m(&foot.at), [0.0, 0.0, on]),
                };
                let bent = len(sub(p, leg.hip)) / leg.length;
                worst = worst
                    .max(len(sub(p, foot.home)) / gait.reach)
                    .max((bent - 0.75) / 0.22);
            }
        }
        worst
    }

    fn standing(&self) -> impl Iterator<Item = &Foot> {
        self.feet.iter().filter(|f| f.holds && f.swing.is_none())
    }

    /// Where the body goes in `time` at a share `pace` of its speeds.
    fn ahead_by(&self, time: f64, pace: f64) -> LocalFrame {
        let mut f = self.frame;
        let half = 0.5 * self.turn * pace * time;
        f.turn(half);
        f.step([0.0, 0.0, -self.ahead * pace * time]);
        f.turn(half);
        f
    }

    /// Where all parts of the body will be in `time`: the first like `ahead_by`, but round
    /// the branch, the others on the way there.
    fn walked_by(
        &self,
        gait: &Gait,
        q: &(impl TerrainQuery + ?Sized),
        time: f64,
    ) -> Vec<LocalFrame> {
        // in pieces short enough for a twig
        const PIECE: f64 = 0.15;
        // at the pace it really has: a foot put down for a faster body is out of place
        let (ahead, turn) = (self.ahead * self.pace * time, self.turn * self.pace * time);
        let n = (ahead.abs() / PIECE).ceil().clamp(1.0, 8.0);
        let mut w = self.frame;
        let mut way = vec![w];
        for _ in 0..n as usize {
            let half = 0.5 * turn / n;
            w.turn(half);
            w.step([0.0, 0.0, -ahead / n]);
            w.turn(half);
            w = on_ground(q, &w).unwrap_or(w);
            way.push(w);
        }
        way.reverse();
        let mut body = vec![w];
        if gait.segments > 1 {
            body.extend(self.trail.behind(&way, gait.apart, gait.segments - 1));
        }
        body
    }

    /// Move the body and settle it on the ground. None if the ground is unknown.
    fn move_body(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized), dt: f64) -> Option<()> {
        let before = self.strain(gait, &self.frame, 0.0);
        // a body still turning to "up" doesn't run on ahead of its feet
        let tilt = up_at(q, &self.frame)?[1].clamp(-1.0, 1.0).acos();
        self.pace = (1.0 - tilt / MAX_TILT).clamp(0.05, 1.0);
        let on = self.ahead * self.pace * dt;
        if self.strain(gait, &self.ahead_by(dt, self.pace), on) > before {
            // the feet are being left behind: slow down before they are
            let free = (1.0 - before) / (1.0 - gait.drift / gait.reach);
            self.pace *= free.clamp(0.0, 1.0);
        }
        if self.scramble > 0 {
            self.pace = self.pace.max(0.5);
        }
        self.fall = if self.standing().next().is_some() {
            0.0
        } else {
            (self.fall + FALL.0 * dt).min(FALL.1)
        };
        if self.aloft && self.fall > 0.0 {
            self.pace = 0.0; // nothing to push off from
        }
        let (f, near) = self.settled(gait, q, self.ahead_by(dt, self.pace), dt)?;
        (self.frame, self.aloft) = (f, !near);
        if gait.segments > 1 {
            self.trail.settle(q);
            self.trail.follow(&self.frame, gait.length());
            self.trail.reach(q, gait.length());
            let n = gait.segments - 1;
            self.tail = self.trail.behind(&[self.frame], gait.apart, n);
        }
        Some(())
    }

    /// `f`, eased to the ground's height and to "up", no faster than its legs or a fall
    /// let it down, and whether that ground is within a leg's reach. None if it is
    /// unknown.
    fn settled(
        &self,
        gait: &Gait,
        q: &(impl TerrainQuery + ?Sized),
        f: LocalFrame,
        dt: f64,
    ) -> Option<(LocalFrame, bool)> {
        let ease = 1.0 - (-gait.settle * dt).exp();
        let up = up_at(q, &f)?;
        let eased = add3([0.0, 1.0, 0.0], mul(sub(up, [0.0, 1.0, 0.0]), ease));
        let mut f = LocalFrame::upright(
            f.anchor.pos(),
            &f.dir_to_h(eased),
            &f.dir_to_h([0.0, 0.0, -1.0]),
            f.r_meters,
        );
        let top = [0.0, LOOK_UP, 0.0];
        let above = match look(q, &f, top, [0.0; 3], LOOK_UP + LOOK_DOWN) {
            Probe::Hit { dist, .. } => dist * f.r_meters - LOOK_UP,
            Probe::Miss => LOOK_DOWN,
            Probe::NotLoaded => return None,
        };
        // its "down" is not where it falls to until it is upright: faster than it can
        // turn, it would circle a thin branch or shoot off along it
        let turning = up[1] < MAX_TILT.cos();
        let most = if self.fall > 0.0 && (turning || gait.wings.is_some()) {
            flight::GLIDE
        } else {
            LOWER + self.fall
        } * dt;
        f.step([0.0, -(above * ease).min(most), 0.0]);
        Some((f, above < LOOK_UP))
    }

    fn swing_feet(&mut self, gait: &Gait, dt: f64) {
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            let f = part_of(&self.frame, &self.tail, leg);
            if let Some(s) = &mut foot.swing {
                s.done += dt / s.time;
                if s.done >= 1.0 {
                    foot.at = s.to;
                    // the body may not have come as far as the step counted on
                    let far = len(sub(f.to_m(&foot.at), leg.hip));
                    foot.holds = far < 0.97 * leg.length;
                    foot.swing = None;
                    continue;
                }
                let t = s.done * s.done * (3.0 - 2.0 * s.done);
                let (a, b) = (f.to_m(&s.from), f.to_m(&s.to));
                let mut p = add3(a, mul(sub(b, a), t));
                p[1] += gait.lift * 4.0 * s.done * (1.0 - s.done);
                foot.at = f.to_h(p);
            } else if !foot.holds {
                let ease = 1.0 - (-gait.settle * dt).exp();
                let p = f.to_m(&foot.at);
                let free = if self.flying {
                    flight::tucked(leg)
                } else {
                    hanging(leg)
                };
                let p = add3(p, mul(sub(free, p), ease));
                foot.at = f.to_h(p);
            }
        }
    }

    /// Let go of ground that is no longer there, or that the body has dropped away from.
    fn check_holds(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized)) {
        let hold = HOLD / self.frame.r_meters;
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            if foot.holds && foot.swing.is_none() {
                if let Some(d) = q.sample(&foot.at) {
                    let f = part_of(&self.frame, &self.tail, leg);
                    let far = len(sub(f.to_m(&foot.at), leg.hip));
                    foot.holds = d.abs() < hold && far < leg.length;
                }
            }
        }
    }

    /// Start the next group's steps, if it is time and nobody else is in the air. The body
    /// is on its way to a speed of `wanted` (m/s).
    fn start_steps(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized), wanted: f64) {
        for foot in &mut self.feet {
            foot.wait = foot.wait.saturating_sub(1);
        }
        if self.feet.iter().any(|f| f.swing.is_some()) {
            return;
        }
        let widest = gait.legs.iter().map(|l| len(l.rest)).fold(0.0, f64::max);
        // planned for the speed it wants: slow steps would keep a slow body slow, and one
        // that sets off would leave its feet behind
        let speed = self.ahead.abs().max(wanted.abs()) + self.turn.abs() * widest;
        let (short, long) = gait.step_time;
        let time = 2.4 / gait.groups as f64 * gait.drift / speed.max(1e-6);
        let time = time.clamp(short, long);
        // where every foot would be by the time the next group could be done
        let then = self.walked_by(gait, q, time);
        let moving = speed > 0.02;
        let limit = if moving { gait.drift } else { 0.4 * gait.drift };
        let mut worst = (limit, None);
        for (foot, leg) in self.feet.iter().zip(&gait.legs) {
            if foot.wait > 0 {
                continue;
            }
            let drift = if foot.holds {
                len(sub(then[leg.segment].to_m(&foot.at), foot.home))
            } else {
                f64::INFINITY
            };
            if drift > worst.0 {
                worst = (drift, Some(leg.group));
            }
        }
        let Some(group) = worst.1 else { return };
        // half a stance ahead, so the foot is at ease in the middle of it
        let half = 0.5 * (gait.groups + 1) as f64;
        let lead = self.walked_by(gait, q, half * time);
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            if leg.group != group || foot.wait > 0 {
                continue;
            }
            let (then, lead) = (&then[leg.segment], &lead[leg.segment]);
            // nothing to gain from lifting a foot that is where it should be
            if foot.holds && len(sub(then.to_m(&foot.at), foot.home)) < 0.2 * gait.drift {
                continue;
            }
            let ahead = then.to_m(&lead.to_h(leg.rest));
            let ahead = sub(ahead, leg.rest);
            let ahead = mul(ahead, (0.8 * gait.drift / len(ahead).max(1e-9)).min(1.0));
            match foothold(q, leg, then, ahead) {
                Some(to) => {
                    let mut home = sub(then.to_m(&to), ahead);
                    // the ground may bend away: ease is where the foot can hold on
                    let far = len(sub(home, leg.hip));
                    if far > leg.length {
                        home = add3(leg.hip, mul(sub(home, leg.hip), leg.length / far));
                    }
                    foot.home = home;
                    foot.swing = Some(Swing {
                        from: foot.at,
                        to,
                        done: 0.0,
                        time,
                    });
                }
                None => foot.wait = LOOK_AGAIN,
            }
        }
    }
}

/// The part of a body, whose first is `head`, that `leg` is on.
fn part_of<'a>(head: &'a LocalFrame, tail: &'a [LocalFrame], leg: &Leg) -> &'a LocalFrame {
    match leg.segment {
        0 => head,
        n => &tail[n - 1],
    }
}

/// Which way is up for a body at `f`, in its axes: away from the ground around it, however
/// that lies. So it walks up walls and round branches alike. Against gravity where the
/// ground says nothing; None if it is unknown.
fn up_at(q: &(impl TerrainQuery + ?Sized), f: &LocalFrame) -> Option<V3> {
    let slope = |a: V3| Some(q.sample(&f.to_h(a))? - q.sample(&f.to_h(mul(a, -1.0)))?);
    let up = [
        slope([FOOTING, 0.0, 0.0])?,
        slope([0.0, FOOTING, 0.0])?,
        slope([0.0, 0.0, FOOTING])?,
    ];
    let l = len(up);
    if l * f.r_meters > 0.2 * FOOTING {
        return Some(mul(up, 1.0 / l));
    }
    let here = f.anchor.pos();
    let g = f.dir_to_m(&here, &q.gravity(&here));
    let l = len(g);
    Some(if l > 1e-9 {
        mul(g, -1.0 / l)
    } else {
        [0.0, 1.0, 0.0]
    })
}

/// `f` put on the ground at once: its origin on the surface, upright there. None if there
/// is no ground near.
fn on_ground(q: &(impl TerrainQuery + ?Sized), f: &LocalFrame) -> Option<LocalFrame> {
    let up = f.dir_to_h(up_at(q, f)?);
    let ahead = f.dir_to_h([0.0, 0.0, -1.0]);
    let mut f = LocalFrame::upright(f.anchor.pos(), &up, &ahead, f.r_meters);
    let reach = 2.0 * LOOK_UP;
    let Probe::Hit { dist, .. } = look(q, &f, [0.0, LOOK_UP, 0.0], [0.0; 3], reach) else {
        return None;
    };
    f.step([0.0, LOOK_UP - dist * f.r_meters, 0.0]);
    Some(f)
}

/// Where a foot without a hold hangs, in the body's frame.
fn hanging(leg: &Leg) -> V3 {
    [0.7 * leg.rest[0], -0.1, 0.7 * leg.rest[2]]
}

/// The best place for a leg's foot when the body is at `f`: near its rest point moved
/// by `ahead`, within reach of the hip. Looks straight down, then inwards, so feet hold
/// on to a twig thinner than the creature, and outwards from the body, for a wall.
fn foothold(
    q: &(impl TerrainQuery + ?Sized),
    leg: &Leg,
    f: &LocalFrame,
    ahead: V3,
) -> Option<Position> {
    let want = add3(leg.rest, ahead);
    let (below, middle) = (-0.6 * leg.length, -0.1 * leg.length);
    let over = [want[0], want[1] + LOOK_UP, want[2]];
    let crown = [0.0, LOOK_UP, 0.0];
    let looks = [
        (over, [want[0], below, want[2]]),
        (over, [0.0, below, want[2]]),
        (over, [want[0], below, 0.0]),
        (over, [0.0, middle, 0.0]),
        (over, [want[0], middle, 0.0]),
        (crown, want),
        (crown, over),
    ];
    let mut best: Option<(f64, Position)> = None;
    for (from, to) in looks {
        // from inside the ground there is nothing to be seen of its surface
        if q.sample(&f.to_h(from)).is_none_or(|d| d <= 0.0) {
            continue;
        }
        let Probe::Hit { point, .. } = look(q, f, from, to, 2.0 * leg.length) else {
            continue;
        };
        let p = f.to_m(&point);
        let off = len(sub(p, want));
        if len(sub(p, leg.hip)) < 0.95 * leg.length && best.is_none_or(|(b, _)| off < b) {
            best = Some((off, point));
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use h3_engine::tick::TICK_S;
    use h3_space::tiling::{chart_map, Cell};

    const R: f64 = 1000.0;

    /// A straight branch of radius `r` metres (0: flat ground instead) through `mid`,
    /// known only within `known` metres of it.
    struct Ground {
        cell: Cell,
        mid: V4,
        /// Along the branch, and straight up from it.
        along: V4,
        up: V4,
        r: f64,
        known: f64,
        /// Balls (centre in `cell`, radius in R) dug out or filled in, in this order.
        scoops: Vec<(V4, f64, bool)>,
    }

    impl Ground {
        fn new(r: f64) -> Ground {
            let mid = to_h(0.4, 0.6, 1.4);
            let b = complete_basis(&mid, &[]);
            Ground {
                cell: Cell::new(3, -2, 1),
                mid,
                along: b[0],
                up: b[1],
                r,
                known: f64::INFINITY,
                scoops: vec![],
            }
        }
        fn point(&self, p: V4) -> Position {
            let mut at = Position::new(self.cell, p);
            at.rechart();
            at
        }
        /// Standing on top, facing `angle` left of along the branch.
        fn start(&self, angle: f64) -> LocalFrame {
            let top = exp_map(&self.mid, &self.up, self.r / R);
            let at = self.point(top);
            let c = chart_map(self.cell, at.cell);
            let carry = |v: &V4| c.apply(&transport(&self.mid, &top, v));
            let mut f = LocalFrame::upright(at, &carry(&self.up), &carry(&self.along), R);
            f.turn(angle);
            f
        }
        /// The nearest point of the axis, and the distance (R) to it.
        fn axis(&self, p: &V4) -> (V4, f64) {
            let a = lin(
                &self.mid,
                -mdot(p, &self.mid),
                &self.along,
                mdot(p, &self.along),
            );
            let a = hnorm(&a);
            (a, len4(&log_map(p, &a)))
        }
    }
    fn len4(v: &V4) -> f64 {
        mdot(v, v).max(0.0).sqrt()
    }

    impl TerrainQuery for Ground {
        fn sample(&self, at: &Position) -> Option<f64> {
            let p = at.in_chart(self.cell);
            if len4(&log_map(&self.mid, &p)) * R > self.known {
                return None;
            }
            let mut d = if self.r == 0.0 {
                mdot(&p, &self.up).asinh()
            } else {
                self.axis(&p).1 - self.r / R
            };
            for (c, r, dig) in &self.scoops {
                let ball = len4(&log_map(&p, c)) - r;
                d = if *dig { d.max(-ball) } else { d.min(ball) };
            }
            Some(d)
        }
        fn gravity(&self, at: &Position) -> V4 {
            let p = at.in_chart(self.cell);
            let down = if self.r == 0.0 {
                scale(&tangent_at(&p, &self.up), -1.0)
            } else {
                tangent_at(&p, &self.axis(&p).0)
            };
            let g = scale(&snorm(&down), 9.8 / R);
            chart_map(self.cell, at.cell).apply(&g)
        }
        fn max_step(&self) -> f64 {
            0.05
        }
    }

    /// Walk for `secs`, checking after every tick what must always hold.
    fn walk(gait: &Gait, g: &Ground, w: &mut Walker, order: Order, secs: f64) -> f64 {
        let mut went = 0.0;
        let mut was: Vec<_> = w.feet().collect();
        for tick in 0..(secs / TICK_S) as usize {
            let from = w.frame.anchor.pos();
            w.tick(gait, g, order, TICK_S);
            check_lorentz(&w.frame.anchor.m);
            went += len4(&log_map(
                &from.in_chart(w.frame.anchor.cell),
                &w.frame.anchor.pos().p,
            )) * R;
            let mut up = vec![];
            for (i, (at, state)) in w.feet().enumerate() {
                match state {
                    FootState::Planted => {
                        if was[i].1 == FootState::Planted {
                            assert_eq!(at, was[i].0, "foot {i} slid in tick {tick}");
                        }
                        let off = g.sample(&at).unwrap() * R;
                        assert!(off.abs() < 1e-3, "foot {i} is {off} m off the ground");
                        let leg = &gait.legs[i];
                        let hip = len(sub(w.part(leg).to_m(&at), leg.hip));
                        assert!(hip < leg.length, "leg {i} is {hip} m long");
                    }
                    FootState::Stepping => up.push(gait.legs[i].group),
                    FootState::Hanging => {}
                }
            }
            assert!(up.windows(2).all(|g| g[0] == g[1]), "two groups in the air");
            assert!(
                // a body that slowed down after a step began lands a foot further out
                w.worst_drift(gait) < gait.reach + gait.drift,
                "stretched {} m",
                w.worst_drift(gait)
            );
            for f in w.body() {
                let above = g.sample(&f.anchor.pos()).unwrap() * R;
                assert!(above.abs() < 0.35, "the body is {above} m off the ground");
            }
            was = w.feet().collect();
        }
        went
    }

    #[test]
    fn it_walks_on_flat_ground() {
        let (gait, g) = (Gait::spider(), Ground::new(0.0));
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        let start = w.frame;
        for (ahead, turn, least) in [(1.2, 0.0, 6.0), (3.0, 0.0, 14.0), (1.5, 1.0, 6.0)] {
            let went = walk(&gait, &g, &mut w, Order::walk(ahead, turn), 6.0);
            assert!(went > least, "{ahead} m/s: went {went} m in 6 s");
        }
        assert!(start.to_m(&w.frame.anchor.pos())[2] < -15.0);
        // told to stop, it stops, and stands at ease
        walk(&gait, &g, &mut w, Order::default(), 2.0);
        let at = w.frame.anchor.pos();
        // ground is found to 0.1 µm, and a second has 60 ticks
        assert!(walk(&gait, &g, &mut w, Order::default(), 1.0) < 1e-5);
        assert!(at.dist(&w.frame.anchor.pos()) * R < 1e-4);
        assert!(
            w.worst_drift(&gait) < 0.5 * gait.drift,
            "{}",
            w.worst_drift(&gait)
        );
        assert!(w.feet().all(|f| f.1 == FootState::Planted));
    }

    #[test]
    fn it_turns_on_the_spot() {
        let (gait, g) = (Gait::spider(), Ground::new(0.0));
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        let from = w.frame;
        let order = Order::walk(0.0, 1.0);
        walk(&gait, &g, &mut w, order, 3.0);
        let angle = rot_axis_angle(&from.anchor.turn_to(&w.frame.anchor)).1;
        assert!(angle > 2.0, "turned {angle}");
        assert!(from.anchor.pos().dist(&w.frame.anchor.pos()) * R < 0.2);
    }

    /// Round and round a branch, over the top and under it, also when the branch is
    /// thinner than the spider: the feet hold on, and it comes past its start.
    #[test]
    fn it_walks_round_and_under_a_branch() {
        for r in [0.3, 1.0, 3.0, 220.0] {
            let (gait, g) = (Gait::spider(), Ground::new(r));
            let side = std::f64::consts::FRAC_PI_2;
            let mut w = Walker::stand(&gait, &g, g.start(side)).unwrap();
            let start = w.frame;
            let order = Order::walk(1.5, 0.0);
            let (mut under, mut back) = (false, f64::INFINITY);
            for _ in 0..240 {
                walk(&gait, &g, &mut w, order, 0.1);
                let p = start.to_m(&w.frame.anchor.pos());
                under |= p[1] < -1.8 * r;
                if under {
                    back = back.min(len(p));
                }
                let holding = w.feet().filter(|f| f.1 != FootState::Hanging).count();
                assert!(holding >= 6, "r = {r}: only {holding} feet hold");
            }
            if r < 100.0 {
                assert!(under, "r = {r}: never got under");
                assert!(back < 0.4, "r = {r}: came back only to {back} m");
            }
        }
    }

    /// Every direction and speed, turning too, on twigs and branches: nothing slips, no
    /// leg is stretched, and it doesn't get stuck.
    #[test]
    fn it_walks_every_way() {
        for r in [0.2, 0.3, 0.6, 1.5] {
            for n in 0..12 {
                let (gait, g) = (Gait::spider(), Ground::new(r));
                let mut w = Walker::stand(&gait, &g, g.start(n as f64 * 0.5)).unwrap();
                let order = Order::walk([1.0, 2.0, 4.0][n % 3], [0.0, 1.0, -0.5, 0.2][n % 4]);
                let went = walk(&gait, &g, &mut w, order, 10.0);
                let least = 0.28 * order.ahead * 10.0;
                assert!(went > least, "r = {r}, walk {n}: went {went} m in 10 s");
                assert!(
                    w.feet().all(|f| f.1 != FootState::Hanging),
                    "r = {r}, walk {n}: a leg hangs"
                );
            }
        }
    }

    #[test]
    fn it_walks_along_a_twig() {
        for r in [0.3, 1.0] {
            let (gait, g) = (Gait::spider(), Ground::new(r));
            let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
            let order = Order::walk(1.5, 0.0);
            let went = walk(&gait, &g, &mut w, order, 8.0);
            assert!(went > 9.0, "r = {r}: went {went} m in 8 s");
        }
    }

    #[test]
    fn unknown_ground_stops_it_until_it_is_known() {
        let (gait, mut g) = (Gait::spider(), Ground::new(0.0));
        g.known = 6.0;
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        let order = Order::walk(2.0, 0.0);
        for _ in 0..600 {
            w.tick(&gait, &g, order, TICK_S);
        }
        let from_mid = |w: &Walker| len4(&log_map(&g.mid, &w.frame.anchor.pos().in_chart(g.cell)));
        let stopped = from_mid(&w) * R;
        assert!(stopped > 3.0 && stopped < 6.0, "stopped at {stopped} m");
        assert!(w.held_back);
        g.known = f64::INFINITY;
        walk(&gait, &g, &mut w, order, 5.0);
        let from_mid = len4(&log_map(&g.mid, &w.frame.anchor.pos().in_chart(g.cell))) * R;
        assert!(from_mid > 10.0, "went on to {from_mid} m");
        g.known = 0.0;
        assert!(Walker::stand(&gait, &g, w.frame).is_none());
    }

    /// Ground dug away under it: it comes down to what is left and stands again.
    #[test]
    fn it_follows_ground_that_goes_away() {
        let (gait, mut g) = (Gait::spider(), Ground::new(3.0));
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        g.r = 2.0;
        for _ in 0..180 {
            w.tick(&gait, &g, Order::default(), TICK_S);
        }
        let above = g.sample(&w.frame.anchor.pos()).unwrap() * R;
        assert!(above.abs() < 0.02, "{above} m above the new ground");
        assert!(w.feet().all(|f| f.1 == FootState::Planted));
        // too little for the body to notice, but the feet let go and find the bark again
        g.r = 1.91;
        for _ in 0..180 {
            w.tick(&gait, &g, Order::default(), TICK_S);
        }
        for (at, state) in w.feet() {
            assert_eq!(state, FootState::Planted);
            assert!((g.sample(&at).unwrap() * R).abs() < 1e-3);
        }
    }

    /// Pits and mounds all over each other: nowhere does it stop for good, nor jump.
    #[test]
    fn it_never_freezes_on_ground_dug_all_over() {
        // one in 200 used to spend most of its time in the same pit: walk 72 did
        dug_all_over(&Gait::spider(), 2.6, 60, (80, 0.5));
    }

    /// So many walks, and each goes at least this share of the way it would on flat ground.
    fn dug_all_over(gait: &Gait, speed: f64, secs: usize, (walks, least): (u64, f64)) {
        let one = |n: u64| {
            let mut x = n.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut dice = move || {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 11) as f64 / (1u64 << 53) as f64
            };
            let mut g = Ground::new([0.0, 40.0, 3.0][n as usize % 3]);
            for i in 0..60 {
                let mut f = g.start(dice() * std::f64::consts::TAU);
                f.step([0.0, 0.0, -15.0 * dice().sqrt()]);
                // on the surface again: down to it, or up
                let off = g.sample(&f.anchor.pos()).unwrap() * R;
                f.step([0.0, 2.0 * dice() - 1.0 - off, 0.0]);
                let at = f.anchor.pos().in_chart(g.cell);
                g.scoops.push((at, (1.5 + 2.5 * dice()) / R, i % 3 != 2));
            }
            let mut start = g.start(dice() * 6.0);
            for _ in 0..20 {
                let off = g.sample(&start.anchor.pos()).unwrap() * R;
                start.step([0.0, -off, 0.0]);
            }
            let start = on_ground(&g, &start)?;
            let mut w = Walker::stand(gait, &g, start)?;
            // round in wide circles, so it stays where the ground is odd
            let order = Order::walk(speed, [0.4, -0.4][n as usize % 2]);
            let (mut from, mut still, mut went) = (w.frame.anchor.pos(), 0, 0.0);
            for tick in 0..60 * secs {
                w.tick(gait, &g, order, TICK_S);
                let at = w.frame.anchor.pos();
                let step = w.last.anchor.pos().dist(&at) * R;
                assert!(step < 0.3, "walk {n} jumps {step} m in tick {tick}");
                let body: Vec<_> = w.body().map(|f| f.anchor.pos()).collect();
                for (k, two) in body.windows(2).enumerate() {
                    let gap = two[0].dist(&two[1]) * R / gait.apart;
                    assert!(
                        gap < 1.25,
                        "walk {n}, tick {tick}: part {k} is {gap} parts off"
                    );
                }
                went += step;
                still += 1;
                if at.dist(&from) * R > 0.05 {
                    (from, still) = (at, 0);
                }
                if still == 300 {
                    let legs = w.feet.iter().zip(&gait.legs);
                    let bent = legs.map(|(f, l)| len(sub(w.part(l).to_m(&f.at), l.hip)) / l.length);
                    let bent: Vec<_> = bent.map(|b| (b * 100.0).round()).collect();
                    let states: Vec<_> = w.feet().map(|f| f.1).collect();
                    return Some(format!(
                        "walk {n} froze in tick {tick}, pace {}: legs {bent:?} % {states:?}",
                        w.pace
                    ));
                }
            }
            assert!(
                went > least * speed * secs as f64,
                "walk {n}: {went} m in {secs} s"
            );
            Some(String::new())
        };
        let all: Vec<_> = std::thread::scope(|s| {
            let part = |k: u64| s.spawn(move || (0..walks / 4).map(|n| one(4 * n + k)).collect());
            let parts: Vec<_> = (0..4).map(part).collect();
            let done = parts.into_iter().map(|p| p.join().unwrap());
            done.collect::<Vec<Vec<_>>>().concat()
        });
        let ran = all.iter().flatten().count();
        let froze: Vec<_> = all.iter().flatten().filter(|s| !s.is_empty()).collect();
        assert!(froze.is_empty(), "{} of {ran}: {}", froze.len(), froze[0]);
        assert!(ran > 40, "only {ran} of them had a place to stand");
    }

    /// The ground is gone altogether: it falls, and doesn't walk on through the air.
    #[test]
    fn it_falls_where_there_is_nothing_under_it() {
        let (gait, g) = (Gait::spider(), Ground::new(3.0));
        let mut high = g.start(0.0);
        high.step([0.0, 30.0, 0.0]);
        let mut w = Walker::stand(&gait, &g, high).unwrap();
        let order = Order::walk(2.0, 0.0);
        let (mut last, mut ticks) = (30.0, 0);
        while w.feet().all(|f| f.1 != FootState::Planted) {
            w.tick(&gait, &g, order, TICK_S);
            let above = g.sample(&w.frame.anchor.pos()).unwrap() * R;
            assert!(above < last + 1e-6, "up from {last} to {above} m");
            assert!(last - above < 0.5, "{} m in a tick", last - above);
            (last, ticks) = (above, ticks + 1);
            assert!(ticks < 300, "still {above} m up");
        }
        assert!(ticks > 60, "fell 30 m in {ticks} ticks");
        assert!(
            high.to_m(&w.frame.anchor.pos())[2] > -3.0,
            "it walked on air"
        );
        let went = walk(&gait, &g, &mut w, Order::default(), 1.0);
        assert!(went < 1.5);
        assert!(walk(&gait, &g, &mut w, order, 4.0) > 5.0, "it walks on");
    }

    /// Six legs in two tripods: another creature, the same code.
    #[test]
    fn a_six_legged_gait_is_only_data() {
        let mut gait = Gait::spider();
        gait.legs = [35.0f64, 90.0, 145.0, -35.0, -90.0, -145.0]
            .iter()
            .enumerate()
            .map(|(n, a)| {
                let (x, z) = (a.to_radians().sin(), -a.to_radians().cos());
                Leg {
                    hip: [0.1 * x, 0.2, 0.1 * z],
                    rest: [0.5 * x, 0.0, 0.5 * z],
                    length: 0.8,
                    group: (n + n / 3) % 2,
                    segment: 0,
                }
            })
            .collect();
        (gait.drift, gait.reach, gait.lift) = (0.12, 0.2, 0.1);
        let g = Ground::new(0.5);
        let mut w = Walker::stand(&gait, &g, g.start(0.7)).unwrap();
        let order = Order::walk(1.0, 0.2);
        let went = walk(&gait, &g, &mut w, order, 8.0);
        assert!(went > 5.0, "went {went} m");
    }

    #[test]
    fn it_is_shown_between_ticks() {
        let (gait, g) = (Gait::spider(), Ground::new(3.0));
        let mut w = Walker::stand(&gait, &g, g.start(1.0)).unwrap();
        let order = Order::walk(2.0, 0.5);
        walk(&gait, &g, &mut w, order, 1.0);
        let (from, _) = w.shown(0.0);
        for k in [0.0, 0.3, 1.0] {
            let (f, feet) = w.shown(k);
            let moved = from.anchor.pos().dist(&f.anchor.pos()) * R;
            assert!((moved - k * 2.0 * TICK_S).abs() < 0.01, "{moved} at {k}");
            for ((at, state), shown) in w.feet().zip(&feet) {
                if state == FootState::Planted {
                    assert!(len(sub(f.to_m(&at), *shown)) < 1e-9);
                }
            }
        }
    }

    /// How far apart (m) the parts of a body are: the least and the most.
    fn gaps(w: &Walker) -> (f64, f64) {
        let at: Vec<_> = w.body().map(|f| f.anchor.pos()).collect();
        let gaps = at.windows(2).map(|p| p[0].dist(&p[1]) * R);
        gaps.fold((f64::INFINITY, 0.0), |(a, b), g| (a.min(g), b.max(g)))
    }

    /// A long body goes along, round and under branches, every part of it on the bark.
    #[test]
    fn a_long_body_follows_its_head() {
        let gait = Gait::centipede();
        for r in [0.0, 0.5, 1.0, 3.0, 40.0] {
            for n in 0..6 {
                let g = Ground::new(r);
                let mut w = Walker::stand(&gait, &g, g.start(n as f64 * 0.6)).unwrap();
                assert_eq!(w.body().count(), 12);
                let order = Order::walk([1.0, 2.0, 3.2][n % 3], [0.0, 1.0, -0.5][n % 3]);
                for _ in 0..20 {
                    walk(&gait, &g, &mut w, order, 0.5);
                    let (a, b) = gaps(&w);
                    assert!(
                        a > 0.7 * gait.apart && b < 1.01 * gait.apart,
                        "r = {r}, walk {n}: parts {a} to {b} m apart"
                    );
                }
                let went = walk(&gait, &g, &mut w, order, 5.0);
                // it is wider than the thinnest of them
                let share = if r == 0.5 { 0.15 } else { 0.55 };
                assert!(
                    went > share * 5.0 * order.ahead,
                    "r = {r}, walk {n}: {went} m"
                );
                let hang = w.feet().filter(|f| f.1 == FootState::Hanging).count();
                assert!(hang <= 4, "r = {r}, walk {n}: {hang} legs hang");
            }
        }
    }

    #[test]
    fn a_long_body_never_freezes_on_ground_dug_all_over() {
        dug_all_over(&Gait::centipede(), 3.2, 15, (48, 0.25));
    }

    /// It can't turn on the spot nor go backwards, and it can be put down as it was.
    #[test]
    fn a_long_body_keeps_its_shape() {
        let (gait, g) = (Gait::centipede(), Ground::new(0.0));
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        for order in [Order::walk(0.0, 2.0), Order::walk(-2.0, 0.0)] {
            assert!(walk(&gait, &g, &mut w, order, 2.0) < 0.01);
        }
        walk(&gait, &g, &mut w, Order::walk(2.0, 2.0), 2.0);
        let body: Vec<_> = w.body().copied().collect();
        // bent, or this shows nothing
        assert!(body[0].anchor.pos().dist(&body[11].anchor.pos()) * R < 0.8 * gait.length());
        let again = Walker::stand_as(&gait, &g, &body).unwrap();
        for (a, b) in body.iter().zip(again.body()) {
            assert!(a.anchor.pos().dist(&b.anchor.pos()) * R < 0.05);
        }
        let (_, tail) = (again.shown(0.5), again.shown_tail(0.5).count());
        assert_eq!(tail, 11);
    }

    /// Like a scoop of the player's: a ball of `brush` metres, 0.35 m into (or out of) the
    /// ground that is there now, `back` metres behind `f`.
    fn scoop(g: &mut Ground, f: &LocalFrame, back: f64, brush: f64, dig: bool) {
        let mut at = *f;
        at.step([0.0, 5.0, back]);
        let from = at.anchor.pos();
        let down = at.dir_to_h([0.0, -1.0, 0.0]);
        let Probe::Hit { point, .. } = g.probe(from, dir_of(&from.p, &down), 60.0 / R) else {
            return; // all the way through
        };
        at.step([0.0, -at.to_m(&point)[1].abs(), 0.0]);
        let up = at.dir_to_h(up_at(g, &at).unwrap());
        let out = (brush - 0.35) / R * if dig { 1.0 } else { -1.0 };
        let centre = exp_map(&at.anchor.pos().p, &up, out);
        let centre = Position::new(at.anchor.cell, centre).in_chart(g.cell);
        g.scoops.push((centre, brush / R, dig));
    }

    /// How far (m) each part is off the ground, at most, and how many legs hang.
    fn off_the_ground(g: &Ground, w: &Walker) -> (f64, usize) {
        let off = |f: &LocalFrame| (g.sample(&f.anchor.pos()).unwrap() * w.frame.r_meters).abs();
        let hang = w.feet().filter(|f| f.1 == FootState::Hanging).count();
        (w.body().map(off).fold(0.0, f64::max), hang)
    }

    /// Dug under its middle while it stands, it sinks to the floor of the hole, narrow or
    /// wide, and no part of it jumps, not even where nobody digs.
    #[test]
    fn a_long_body_sinks_into_a_hole() {
        let gait = Gait::centipede();
        for (r, brush, dig) in [
            (0.0, 1.0, true),
            (0.0, 1.5, true),
            (0.0, 3.0, true),
            (0.0, 3.0, false),
            (40.0, 1.0, true),
            (3.0, 3.0, true),
            (1.0, 3.0, false),
        ] {
            let mut g = Ground::new(r);
            let f = g.start(0.0);
            let mut w = Walker::stand(&gait, &g, f).unwrap();
            let mut most = 0.0f64;
            for tick in 0..400 {
                if tick % 5 == 0 && tick < 40 {
                    scoop(&mut g, &f, 2.2, brush, dig);
                }
                let was: Vec<_> = w.body().map(|f| f.anchor.pos()).collect();
                w.tick(&gait, &g, Order::default(), TICK_S);
                for (a, b) in was.iter().zip(w.body()) {
                    most = most.max(a.dist(&b.anchor.pos()) * R);
                }
            }
            let what = format!("r = {r}, {brush} m, dig {dig}");
            assert!(most < 0.25, "{what}: a part jumps {most} m in a tick");
            let (off, hang) = off_the_ground(&g, &w);
            assert!(off < 0.1, "{what}: {off} m off the ground");
            assert!(hang <= 2, "{what}: {hang} legs hang");
            assert!(w.trail.is_still(), "{what}: the way never comes to rest");
        }
    }

    /// The ground gone from under all of it at once: it falls in one piece.
    #[test]
    fn a_long_body_falls_in_one_piece() {
        let (gait, mut g) = (Gait::centipede(), Ground::new(0.0));
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        let low = exp_map(&g.mid, &g.up, -10.0 / R);
        (g.up, g.along) = (
            transport(&g.mid, &low, &g.up),
            transport(&g.mid, &low, &g.along),
        );
        g.mid = low;
        for tick in 0..400 {
            let was: Vec<_> = w.body().map(|f| f.anchor.pos()).collect();
            w.tick(&gait, &g, Order::default(), TICK_S);
            for (k, (a, b)) in was.iter().zip(w.body()).enumerate() {
                let step = a.dist(&b.anchor.pos()) * R;
                assert!(step < 0.6, "part {k} jumps {step} m in tick {tick}");
            }
        }
        assert!(off_the_ground(&g, &w).0 < 0.1);
    }

    /// Falling fast with its feet to nothing, "down" along a thin branch or past it: it
    /// finds back to the bark and is not carried off.
    #[test]
    fn a_fall_ends_on_a_thin_branch() {
        for gait in [Gait::centipede(), Gait::spider()] {
            for r in [0.3, 0.5, 1.0] {
                for axis in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.7, 0.0, 0.7]] {
                    let g = Ground::new(r);
                    let mut f = g.start(0.0);
                    f.step([0.0, 0.6, 0.0]);
                    let mut w = Walker::stand(&gait, &g, f).unwrap();
                    let turned = w.frame.anchor.m.mul(&rot(axis, 1.6));
                    w.frame.anchor.m = turned;
                    (w.fall, w.aloft) = (FALL.1, true);
                    for foot in &mut w.feet {
                        (foot.holds, foot.swing) = (false, None);
                    }
                    let from = w.frame.anchor.pos();
                    for _ in 0..300 {
                        w.tick(&gait, &g, Order::default(), TICK_S);
                    }
                    let far = from.dist(&w.frame.anchor.pos()) * R;
                    assert!(far < 3.0, "r = {r}, about {axis:?}: {far} m away");
                    let stands = w.standing().count();
                    assert!(stands > 3, "r = {r}, about {axis:?}: {stands} feet stand");
                }
            }
        }
    }

    /// Lying across a branch that gets thinner, its way gets shorter than it is.
    #[test]
    fn a_long_body_lies_on_a_branch_that_shrinks() {
        let gait = Gait::centipede();
        for (from, to) in [(3.0, 2.0), (2.0, 1.0), (30.0, 25.0)] {
            for angle in [0.8, std::f64::consts::FRAC_PI_2] {
                let mut g = Ground::new(from);
                let mut w = Walker::stand(&gait, &g, g.start(angle)).unwrap();
                g.r = to;
                for _ in 0..600 {
                    w.tick(&gait, &g, Order::default(), TICK_S);
                }
                let (off, _) = off_the_ground(&g, &w);
                assert!(off < 0.1, "{from} to {to} m, {angle}: {off} m off");
            }
        }
        // or the world changes its size
        for scale in [0.5, 0.25, 2.0] {
            let g = Ground::new(3.0);
            let mut w = Walker::stand(&gait, &g, g.start(0.8)).unwrap();
            for _ in 0..300 {
                w.set_scale(scale * R);
                w.tick(&gait, &g, Order::default(), TICK_S);
            }
            let (off, _) = off_the_ground(&g, &w);
            assert!(off < 0.1, "scale {scale}: {off} m off");
        }
    }

    /// Fly for `secs`; returns the lowest it was over the ground (m).
    fn fly(gait: &Gait, g: &Ground, w: &mut Walker, order: Order, secs: f64) -> f64 {
        let mut least = f64::INFINITY;
        for tick in 0..(secs / TICK_S) as usize {
            let from = w.frame.anchor.pos();
            w.tick(gait, g, order, TICK_S);
            check_lorentz(&w.frame.anchor.m);
            let at = w.frame.anchor.pos();
            let step = from.dist(&at) * R;
            assert!(step < 0.25, "{step} m in tick {tick}");
            let off = g.sample(&at).unwrap() * R;
            assert!(off > -0.05, "{off} m deep in the wood");
            least = least.min(off);
        }
        least
    }

    fn up_in_the_air(ahead: f64, turn: f64, climb: f64) -> Order {
        Order {
            ahead,
            turn,
            climb: Some(climb),
        }
    }

    #[test]
    fn it_walks_on_six_legs_too() {
        let gait = Gait::beetle();
        for r in [0.0, 0.5, 1.0, 3.0, 40.0] {
            for n in 0..6 {
                let g = Ground::new(r);
                let mut w = Walker::stand(&gait, &g, g.start(n as f64 * 0.6)).unwrap();
                let order = Order::walk([0.8, 1.6][n % 2], [0.0, 0.6, -0.4][n % 3]);
                let went = walk(&gait, &g, &mut w, order, 8.0);
                assert!(
                    went > 0.4 * 8.0 * order.ahead,
                    "r = {r}, walk {n}: {went} m"
                );
            }
        }
        dug_all_over(&gait, 1.6, 30, (48, 0.25));
    }

    /// Off the top of a branch, away, and down again on whatever side it is told to.
    #[test]
    fn it_flies_and_lands_on_any_side() {
        let gait = Gait::beetle();
        for r in [0.0, 0.6, 2.0, 40.0] {
            let g = Ground::new(r);
            let mut w = Walker::stand(&gait, &g, g.start(0.4)).unwrap();
            fly(&gait, &g, &mut w, up_in_the_air(0.0, 0.0, 3.0), 1.5);
            assert!(w.flies());
            let off = g.sample(&w.frame.anchor.pos()).unwrap() * R;
            assert!(off > 3.0, "r = {r}: only {off} m up");
            assert!(w.feet().all(|f| f.1 == FootState::Hanging));
            let went = w.frame;
            fly(&gait, &g, &mut w, up_in_the_air(6.0, 0.0, 0.0), 1.0);
            let ahead = went.to_m(&w.frame.anchor.pos());
            assert!(ahead[2] < -3.0, "r = {r}: went {ahead:?}");
            land(&gait, &g, &mut w);
        }
        // round the branch: it comes down on the side it is over
        let g = Ground::new(2.0);
        for angle in [0.0, 1.0, 2.0, 3.0] {
            let mut f = g.start(std::f64::consts::FRAC_PI_2);
            f.step([0.0, -2.0, 0.0]);
            f.anchor.m = f.anchor.m.mul(&rot([1.0, 0.0, 0.0], -angle));
            f.step([0.0, 9.0, 0.0]);
            let mut w = Walker::stand(&gait, &g, f).unwrap();
            assert!(w.flies(), "put down in the air, it flies");
            let down = f.to_m(&land(&gait, &g, &mut w));
            assert!(len(sub(down, [0.0, -7.0, 0.0])) < 0.6, "{angle}: {down:?}");
        }
    }

    /// Told to walk while it is over a branch, it comes down first, however fast it is to
    /// go and however thin the branch.
    #[test]
    fn it_lands_to_walk() {
        let gait = Gait::beetle();
        for r in [0.1, 0.5, 2.0, 24.0] {
            for ahead in [0.7, 1.6, 6.0] {
                let g = Ground::new(r);
                let mut f = g.start(std::f64::consts::FRAC_PI_2);
                f.step([0.0, 3.5, 0.0]);
                let mut w = Walker::stand(&gait, &g, f).unwrap();
                let order = Order::walk(ahead, 0.0);
                let landed = (0..600).any(|_| {
                    w.tick(&gait, &g, order, TICK_S);
                    !w.flies()
                });
                assert!(landed, "r = {r}, {ahead} m/s: still flying after 10 s");
            }
        }
    }

    /// The room between two flat walls, so many metres to either side of the middle.
    struct Slot(Ground, f64);
    impl TerrainQuery for Slot {
        fn sample(&self, at: &Position) -> Option<f64> {
            Some(self.1 / R - self.0.sample(at)?.abs())
        }
        fn gravity(&self, at: &Position) -> V4 {
            self.0.gravity(at)
        }
        fn max_step(&self) -> f64 {
            0.05
        }
    }

    /// Where there is no room to keep clear of both walls it keeps to the middle.
    #[test]
    fn it_flies_steadily_in_a_narrow_tunnel() {
        let gait = Gait::beetle();
        for half in [0.4, 0.6, 0.7, 0.8, 1.0] {
            for order in [up_in_the_air(0.0, 0.0, 0.0), up_in_the_air(6.0, 0.0, 2.0)] {
                let slot = Slot(Ground::new(0.0), half);
                let mut f = slot.0.start(0.0);
                f.step([0.0, -half, 0.0]);
                let mut w = Walker::stand(&gait, &slot, f).unwrap();
                for tick in 0..300 {
                    let from = w.frame.anchor.pos();
                    w.tick(&gait, &slot, order, TICK_S);
                    let at = w.frame.anchor.pos();
                    let step = from.dist(&at) * R;
                    assert!(step < 0.15, "half {half}: {step} m in tick {tick}");
                    assert!(slot.sample(&at).unwrap() * R > -0.05);
                }
            }
        }
    }

    /// It comes down, stands and walks on. Returns where it landed.
    fn land(gait: &Gait, g: &Ground, w: &mut Walker) -> Position {
        fly(gait, g, w, Order::default(), 6.0);
        assert!(!w.flies());
        assert!(w.feet().all(|f| f.1 == FootState::Planted));
        let at = w.frame.anchor.pos();
        let went = walk(gait, g, w, Order::walk(1.5, 0.0), 3.0);
        assert!(went > 2.0, "after landing it went {went} m");
        at
    }

    /// Flown straight at wood it doesn't get in; upside down over a branch it rolls over.
    #[test]
    fn it_flies_into_nothing() {
        let gait = Gait::beetle();
        for r in [0.0, 0.4, 2.0, 40.0] {
            let g = Ground::new(r);
            for (ahead, climb) in [(9.0, -9.0), (0.0, -9.0), (9.0, 0.0)] {
                let mut f = g.start(0.7);
                f.step([0.3, 6.0, 0.0]);
                let mut w = Walker::stand(&gait, &g, f).unwrap();
                let order = up_in_the_air(ahead, 0.3, climb);
                fly(&gait, &g, &mut w, order, 0.8);
                let least = fly(&gait, &g, &mut w, order, 4.0);
                assert!(least > 0.7, "r = {r}: {least} m from the ground");
            }
            let mut f = g.start(0.0);
            f.step([0.0, 4.0, 0.0]);
            f.anchor.m = f.anchor.m.mul(&rot([0.0, 0.0, 1.0], 3.1));
            let mut w = Walker::stand(&gait, &g, f).unwrap();
            fly(&gait, &g, &mut w, up_in_the_air(0.0, 0.0, 0.0), 4.0);
            assert!(
                up_at(&g, &w.frame).unwrap()[1] > 0.95,
                "r = {r}: not upright"
            );
        }
    }
}
