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

type V3 = [f64; 3];

/// One leg, in metres in the body's frame: y up, −z ahead, the origin on the ground.
#[derive(Clone, Debug)]
pub struct Leg {
    pub hip: V3,
    /// Where the foot is when the body stands at ease on flat ground.
    pub rest: V3,
    /// How far the foot can get from the hip.
    pub length: f64,
    /// Legs of one group step together.
    pub group: usize,
}

/// How a kind of creature walks: metres and seconds.
#[derive(Clone, Debug)]
pub struct Gait {
    pub legs: Vec<Leg>,
    pub groups: usize,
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
/// Ticks a body that wants to go on waits for its feet before it makes do with how they
/// stand.
const PATIENCE: u32 = 20;
/// The share of its length at which a leg is stretched too far to stand on for long.
const STRETCHED: f64 = 0.9;
/// How fast (m/s) legs let the body down.
const LOWER: f64 = 12.0;
/// How a body falls that nothing holds: m/s², and m/s at most.
const FALL: (f64, f64) = (9.8, 25.0);

impl Gait {
    /// The spider of `tools/make_spider.py`.
    pub fn spider() -> Gait {
        let legs = (0..8)
            .map(|n| {
                let azimuth = [38.0f64, 72.0, 108.0, 146.0][n % 4].to_radians();
                let side = if n < 4 { -1.0 } else { 1.0 };
                let (x, z) = (side * azimuth.sin(), -azimuth.cos());
                Leg {
                    hip: [0.17 * x, 0.42, 0.17 * z],
                    rest: [0.98 * x, 0.0, 0.98 * z],
                    length: 1.38,
                    // every other leg, and the opposite ones across the body
                    group: (n + n / 4) % 2,
                }
            })
            .collect();
        Gait {
            legs,
            groups: 2,
            drift: 0.25,
            reach: 0.42,
            step_time: (0.1, 0.3),
            lift: 0.22,
            accel: 6.0,
            turn_accel: 12.0,
            settle: 12.0,
        }
    }
}

/// Where a creature is told to go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Order {
    /// Speed ahead (m/s).
    pub ahead: f64,
    /// Turning left (rad/s).
    pub turn: f64,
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
    /// Where the foot is at ease on this ground, in the body's frame.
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
    /// The body's frame: on the ground, y up, −z ahead.
    pub frame: LocalFrame,
    last: LocalFrame,
    feet: Vec<Foot>,
    /// Speeds it is getting up to (m/s, rad/s), and the share of them (0..1) that its
    /// feet allow right now.
    ahead: f64,
    turn: f64,
    pace: f64,
    /// How fast it falls (m/s), and whether there is no ground within reach at all.
    fall: f64,
    aloft: bool,
    /// Whether the feet hold the body back from where it is told to go, and for how many
    /// ticks they have with none of them on its way.
    pub held_back: bool,
    stuck: u32,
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
        q.sample(&frame.anchor.pos())?;
        let mut w = Walker {
            frame,
            last: frame,
            feet: vec![],
            ahead: 0.0,
            turn: 0.0,
            pace: 1.0,
            fall: 0.0,
            aloft: false,
            held_back: false,
            stuck: 0,
        };
        for leg in &gait.legs {
            let hold = foothold(q, leg, &w.frame, [0.0; 3]);
            let at = hold.unwrap_or_else(|| w.frame.to_h(hanging(leg)));
            w.feet.push(Foot {
                at,
                last: at,
                home: hold.map_or(leg.rest, |p| w.frame.to_m(&p)),
                holds: hold.is_some(),
                swing: None,
                wait: 0,
            });
        }
        Some(w)
    }

    /// One tick of `dt` seconds.
    pub fn tick(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized), order: Order, dt: f64) {
        self.hold_still();
        self.ahead = toward_by(self.ahead, order.ahead, gait.accel * dt);
        self.turn = toward_by(self.turn, order.turn, gait.turn_accel * dt);
        if self.move_body(gait, q, dt).is_none() {
            // nothing is known about the ground here: wait for it
            (self.ahead, self.turn) = (0.0, 0.0);
            self.held_back = order != Order::default();
            return;
        }
        self.held_back = self.pace < 0.1 && order != Order::default();
        self.swing_feet(gait, dt);
        self.check_holds(gait, q);
        self.start_steps(gait, q);
        self.make_do(gait);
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
                foot.home = self.frame.to_m(&foot.at);
                foot.holds = len(sub(foot.home, leg.hip)) < STRETCHED * leg.length;
            }
            foot.wait = 0;
        }
    }

    /// A tick in which it doesn't move.
    pub fn hold_still(&mut self) {
        self.last = self.frame;
        for f in &mut self.feet {
            f.last = f.at;
        }
    }

    /// The world's scale: metres in one R.
    pub fn set_scale(&mut self, r_meters: f64) {
        self.frame.r_meters = r_meters;
        self.last.r_meters = r_meters;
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
    pub fn worst_drift(&self) -> f64 {
        self.standing()
            .map(|f| len(sub(self.frame.to_m(&f.at), f.home)))
            .fold(0.0, f64::max)
    }

    /// How hard the standing legs are pulled with the body at `frame`: 1 is as far as
    /// they go.
    fn strain(&self, gait: &Gait, frame: &LocalFrame) -> f64 {
        let mut worst: f64 = 0.0;
        for (foot, leg) in self.feet.iter().zip(&gait.legs) {
            if foot.holds && foot.swing.is_none() {
                let p = frame.to_m(&foot.at);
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

    /// Where the body will be in `time`: like `ahead_by`, but round the branch. In
    /// pieces short enough for a twig.
    fn walked_by(&self, q: &(impl TerrainQuery + ?Sized), time: f64) -> LocalFrame {
        const PIECE: f64 = 0.15;
        // at the pace it really has: a foot put down for a faster body is out of place
        let (ahead, turn) = (self.ahead * self.pace * time, self.turn * self.pace * time);
        let n = (ahead.abs() / PIECE).ceil().clamp(1.0, 8.0);
        let mut w = self.frame;
        for _ in 0..n as usize {
            let half = 0.5 * turn / n;
            w.turn(half);
            w.step([0.0, 0.0, -ahead / n]);
            w.turn(half);
            w = on_ground(q, &w).unwrap_or(w);
        }
        w
    }

    /// Move the body and settle it on the ground. None if the ground is unknown.
    fn move_body(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized), dt: f64) -> Option<()> {
        let before = self.strain(gait, &self.frame);
        // a body still turning to "up" doesn't run on ahead of its feet
        let tilt = up_at(q, &self.frame)?[1].clamp(-1.0, 1.0).acos();
        self.pace = (1.0 - tilt / MAX_TILT).clamp(0.05, 1.0);
        if self.strain(gait, &self.ahead_by(dt, self.pace)) > before {
            // the feet are being left behind: slow down before they are
            let free = (1.0 - before) / (1.0 - gait.drift / gait.reach);
            self.pace *= free.clamp(0.0, 1.0);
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
        let up = add3([0.0, 1.0, 0.0], mul(sub(up, [0.0, 1.0, 0.0]), ease));
        let mut f = LocalFrame::upright(
            f.anchor.pos(),
            &f.dir_to_h(up),
            &f.dir_to_h([0.0, 0.0, -1.0]),
            f.r_meters,
        );
        let top = [0.0, LOOK_UP, 0.0];
        let above = match look(q, &f, top, [0.0; 3], LOOK_UP + LOOK_DOWN) {
            Probe::Hit { dist, .. } => dist * f.r_meters - LOOK_UP,
            Probe::Miss => LOOK_DOWN,
            Probe::NotLoaded => return None,
        };
        let most = (LOWER + self.fall) * dt;
        f.step([0.0, -(above * ease).min(most), 0.0]);
        Some((f, above < LOOK_UP))
    }

    fn swing_feet(&mut self, gait: &Gait, dt: f64) {
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            if let Some(s) = &mut foot.swing {
                s.done += dt / s.time;
                if s.done >= 1.0 {
                    foot.at = s.to;
                    // the body may not have come as far as the step counted on
                    let far = len(sub(self.frame.to_m(&foot.at), leg.hip));
                    foot.holds = far < 0.97 * leg.length;
                    foot.swing = None;
                    continue;
                }
                let t = s.done * s.done * (3.0 - 2.0 * s.done);
                let (a, b) = (self.frame.to_m(&s.from), self.frame.to_m(&s.to));
                let mut p = add3(a, mul(sub(b, a), t));
                p[1] += gait.lift * 4.0 * s.done * (1.0 - s.done);
                foot.at = self.frame.to_h(p);
            } else if !foot.holds {
                let ease = 1.0 - (-gait.settle * dt).exp();
                let p = self.frame.to_m(&foot.at);
                let p = add3(p, mul(sub(hanging(leg), p), ease));
                foot.at = self.frame.to_h(p);
            }
        }
    }

    /// Let go of ground that is no longer there, or that the body has dropped away from.
    fn check_holds(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized)) {
        let hold = HOLD / self.frame.r_meters;
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            if foot.holds && foot.swing.is_none() {
                if let Some(d) = q.sample(&foot.at) {
                    let far = len(sub(self.frame.to_m(&foot.at), leg.hip));
                    foot.holds = d.abs() < hold && far < leg.length;
                }
            }
        }
    }

    /// Start the next group's steps, if it is time and nobody else is in the air.
    fn start_steps(&mut self, gait: &Gait, q: &(impl TerrainQuery + ?Sized)) {
        for foot in &mut self.feet {
            foot.wait = foot.wait.saturating_sub(1);
        }
        if self.feet.iter().any(|f| f.swing.is_some()) {
            return;
        }
        let widest = gait.legs.iter().map(|l| len(l.rest)).fold(0.0, f64::max);
        // planned for the speed it wants: slow steps would keep a slow body slow
        let speed = self.ahead.abs() + self.turn.abs() * widest;
        let (short, long) = gait.step_time;
        let time = (1.2 * gait.drift / speed.max(1e-6)).clamp(short, long);
        // where every foot would be by the time the next group could be done
        let then = self.walked_by(q, time);
        let moving = speed > 0.02;
        let limit = if moving { gait.drift } else { 0.4 * gait.drift };
        let mut worst = (limit, None);
        for (foot, leg) in self.feet.iter().zip(&gait.legs) {
            if foot.wait > 0 {
                continue;
            }
            let drift = if foot.holds {
                len(sub(then.to_m(&foot.at), foot.home))
            } else {
                f64::INFINITY
            };
            if drift > worst.0 {
                worst = (drift, Some(leg.group));
            }
        }
        let Some(group) = worst.1 else { return };
        // half a stance ahead, so the foot is at ease in the middle of it
        let lead = self.walked_by(q, 1.5 * time);
        for (foot, leg) in self.feet.iter_mut().zip(&gait.legs) {
            if leg.group != group || foot.wait > 0 {
                continue;
            }
            // nothing to gain from lifting a foot that is where it should be
            if foot.holds && len(sub(then.to_m(&foot.at), foot.home)) < 0.2 * gait.drift {
                continue;
            }
            let ahead = then.to_m(&lead.to_h(leg.rest));
            let ahead = sub(ahead, leg.rest);
            let ahead = mul(ahead, (0.8 * gait.drift / len(ahead).max(1e-9)).min(1.0));
            match foothold(q, leg, &then, ahead) {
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
                        let hip = len(sub(w.frame.to_m(&at), gait.legs[i].hip));
                        assert!(hip < gait.legs[i].length, "leg {i} is {hip} m long");
                    }
                    FootState::Stepping => up.push(gait.legs[i].group),
                    FootState::Hanging => {}
                }
            }
            assert!(up.windows(2).all(|g| g[0] == g[1]), "two groups in the air");
            assert!(
                // a body that slowed down after a step began lands a foot further out
                w.worst_drift() < gait.reach + gait.drift,
                "stretched {} m",
                w.worst_drift()
            );
            let above = g.sample(&w.frame.anchor.pos()).unwrap() * R;
            assert!(above.abs() < 0.35, "the body is {above} m off the ground");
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
            let went = walk(&gait, &g, &mut w, Order { ahead, turn }, 6.0);
            assert!(went > least, "{ahead} m/s: went {went} m in 6 s");
        }
        assert!(start.to_m(&w.frame.anchor.pos())[2] < -15.0);
        // told to stop, it stops, and stands at ease
        walk(&gait, &g, &mut w, Order::default(), 2.0);
        let at = w.frame.anchor.pos();
        // ground is found to 0.1 µm, and a second has 60 ticks
        assert!(walk(&gait, &g, &mut w, Order::default(), 1.0) < 1e-5);
        assert!(at.dist(&w.frame.anchor.pos()) * R < 1e-4);
        assert!(w.worst_drift() < 0.5 * gait.drift, "{}", w.worst_drift());
        assert!(w.feet().all(|f| f.1 == FootState::Planted));
    }

    #[test]
    fn it_turns_on_the_spot() {
        let (gait, g) = (Gait::spider(), Ground::new(0.0));
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        let from = w.frame;
        let order = Order {
            ahead: 0.0,
            turn: 1.0,
        };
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
            let order = Order {
                ahead: 1.5,
                turn: 0.0,
            };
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
                let order = Order {
                    ahead: [1.0, 2.0, 4.0][n % 3],
                    turn: [0.0, 1.0, -0.5, 0.2][n % 4],
                };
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
            let order = Order {
                ahead: 1.5,
                turn: 0.0,
            };
            let went = walk(&gait, &g, &mut w, order, 8.0);
            assert!(went > 9.0, "r = {r}: went {went} m in 8 s");
        }
    }

    #[test]
    fn unknown_ground_stops_it_until_it_is_known() {
        let (gait, mut g) = (Gait::spider(), Ground::new(0.0));
        g.known = 6.0;
        let mut w = Walker::stand(&gait, &g, g.start(0.0)).unwrap();
        let order = Order {
            ahead: 2.0,
            turn: 0.0,
        };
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
        let gait = Gait::spider();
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
            let mut w = Walker::stand(&gait, &g, start)?;
            // round in wide circles, so it stays where the ground is odd
            let order = Order {
                ahead: 2.6,
                turn: [0.4, -0.4][n as usize % 2],
            };
            let (mut from, mut still, mut went) = (w.frame.anchor.pos(), 0, 0.0);
            for tick in 0..60 * 60 {
                w.tick(&gait, &g, order, TICK_S);
                let at = w.frame.anchor.pos();
                let step = w.last.anchor.pos().dist(&at) * R;
                assert!(step < 0.3, "walk {n} jumps {step} m in tick {tick}");
                went += step;
                still += 1;
                if at.dist(&from) * R > 0.05 {
                    (from, still) = (at, 0);
                }
                if still == 300 {
                    let legs = w.feet.iter().zip(&gait.legs);
                    let bent = legs.map(|(f, l)| len(sub(w.frame.to_m(&f.at), l.hip)) / l.length);
                    let bent: Vec<_> = bent.map(|b| (b * 100.0).round()).collect();
                    let states: Vec<_> = w.feet().map(|f| f.1).collect();
                    return Some(format!(
                        "walk {n} froze in tick {tick}, pace {}: legs {bent:?} % {states:?}",
                        w.pace
                    ));
                }
            }
            assert!(went > 90.0, "walk {n}: {went} m in a minute");
            Some(String::new())
        };
        let all: Vec<_> = std::thread::scope(|s| {
            let part = |k: u64| s.spawn(move || (0..12).map(|n| one(4 * n + k)).collect());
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
        let order = Order {
            ahead: 2.0,
            turn: 0.0,
        };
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
                }
            })
            .collect();
        (gait.drift, gait.reach, gait.lift) = (0.12, 0.2, 0.1);
        let g = Ground::new(0.5);
        let mut w = Walker::stand(&gait, &g, g.start(0.7)).unwrap();
        let order = Order {
            ahead: 1.0,
            turn: 0.2,
        };
        let went = walk(&gait, &g, &mut w, order, 8.0);
        assert!(went > 5.0, "went {went} m");
    }

    #[test]
    fn it_is_shown_between_ticks() {
        let (gait, g) = (Gait::spider(), Ground::new(3.0));
        let mut w = Walker::stand(&gait, &g, g.start(1.0)).unwrap();
        let order = Order {
            ahead: 2.0,
            turn: 0.5,
        };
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
}
