//! Currents: the lines that trees stand on (see `tree/v3/lines.rs`). They come from the
//! pale side of the sky, lead straight from tree to tree and go right through the trunks.
//! Nobody sees them, and they move nothing by themselves. Only a sail catches them.

use super::super::*;
use super::{Ride, Survival, Way};
use crate::tree::v3::lines;
use h3_engine::query::{dir_of, Probe};

/// So far (m) from its middle a current can take you.
pub const WIDE_M: f64 = 8.0;
/// How fast it carries you (m/s): with the flow, and against it.
pub const DOWN_MS: f64 = 110.0;
pub const UP_MS: f64 = 55.0;
/// So far (m) off you know of them, and how often (ticks) they are looked for.
pub const KNOWN_M: f64 = 1000.0;
const LOOK_EVERY: u64 = 20;
/// You steer for a place so far (m) ahead on its middle.
const LEAD_M: f64 = 14.0;
/// You see wood ahead from so far (m): enough to slow down. This near you land on it.
const SIGHT_M: f64 = 220.0;
const LAND_M: f64 = 2.2;
/// Wood this near (m) ahead keeps you from setting out.
const ROOM_M: f64 = 6.0;
/// Whoever is slower than this (m/s) for so many ticks is stuck.
const STUCK_MS: f64 = 2.0;
const STUCK: u32 = 45;

/// So fast (m/s) you go on when nobody knows yet what is ahead.
const BLIND_MS: f64 = 10.0;

/// Where a current goes through bark, plants within this (m) lean with it.
pub(in crate::world) const LEANS_M: f64 = 60.0;
/// As much as they can within this (m).
pub(super) const FULL_M: f64 = 8.0;
/// And so much more moss grows there: see `bark_flow` in `hyper.gdshader`.
pub(super) const GREENER: f64 = 0.35;
/// Where the currents are is remembered around you: as far (m) as this, until you are so far
/// from there.
const LISTED_M: f64 = 1400.0;
const ANEW_M: f64 = 300.0;

/// The currents within `far` (m) of a place in a world, the nearest first.
pub(super) fn currents_in(p: &WorldParams, at: &Position, far: f64) -> Vec<Current> {
    if p.test != TestWorld::Default {
        return vec![];
    }
    let all = lines::stretches(p.seed, &p.rules, at, far / p.r_meters);
    let current = |(from, to): (Cell, Cell)| {
        Some(Current {
            slots: [from, to],
            from: lines::root_at(p.seed, from)?,
            to: lines::root_at(p.seed, to)?,
        })
    };
    let off = |c: Current| (c.near(at).2, c);
    let mut all: Vec<_> = all.into_iter().filter_map(current).map(off).collect();
    all.retain(|c| c.0 * p.r_meters < far);
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter().map(|c| c.1).collect()
}

/// What is ahead: wood so far (m) away, nothing, or ground that isn't loaded yet.
#[derive(Clone, Copy, PartialEq)]
enum Ahead {
    Wood(f64),
    Free,
    Unknown,
}

/// A stretch of one, from a tree to the next, the way it flows.
#[derive(Clone, Copy, Debug)]
pub struct Current {
    pub slots: [Cell; 2],
    pub from: Position,
    pub to: Position,
}

/// The currents around a place where you were.
#[derive(Default)]
pub(in crate::world) struct Listed {
    at: Option<(Position, u32)>,
    all: Vec<Current>,
}

/// The currents around you in one chart, to be asked often.
#[derive(Default)]
pub(in crate::world) struct Streams {
    /// Where each begins, its way there and how long it is (R).
    lines: Vec<(V4, V4, f64)>,
    r_m: f64,
}

/// The current nearest to a place.
pub(in crate::world) struct Flow {
    /// How far off (m) its middle is, and where.
    pub off: f64,
    pub mid: V4,
    /// Which way it flows, as seen from the place (a tangent there).
    way: V4,
}

impl Streams {
    pub fn new(all: &[Current], chart: Cell, r_m: f64) -> Streams {
        let lines = all.iter().map(|c| c.line(chart)).collect();
        Streams { lines, r_m }
    }

    pub fn near(&self, p: &V4) -> Option<Flow> {
        let one = |(a, way, long): &(V4, V4, f64)| {
            let s = (mdot(p, way) / -mdot(p, a)).clamp(-0.999_999_999, 0.999_999_999);
            let mid = exp_map(a, way, s.atanh().clamp(0.0, *long));
            let off = hdist(p, &mid) * self.r_m;
            Flow {
                off,
                mid,
                way: *way,
            }
        };
        let mut f = (self.lines.iter().map(one)).min_by(|a, b| a.off.total_cmp(&b.off))?;
        f.way = snorm(&tangent_at(p, &f.way));
        Some(f)
    }

    /// 1 in the middle of a current, 0 where nothing leans any more.
    pub fn strong(&self, p: &V4) -> f64 {
        self.near(p).map_or(0.0, |f| strong(f.off))
    }

    /// Which way what grows at `p`, where `up` is up, leans, and how much: with the flow
    /// along the bark, away from where it goes in, and toward where it comes out.
    pub fn lean(&self, p: &V4, up: &V4) -> V4 {
        let Some(f) = self.near(p).filter(|f| f.off < LEANS_M) else {
            return [0.0; 4];
        };
        let up = snorm(up);
        let along = |v: &V4| lin(v, 1.0, &up, -mdot(v, &up));
        let mut to = along(&toward(p, &f.mid));
        // right at its middle there is no way to it
        let edge = (f.off / 2.0).min(1.0);
        to = scale(&to, edge / mdot(&to, &to).max(1e-18).sqrt());
        let flow = lin(&along(&f.way), 1.0, &to, 0.9 * mdot(&f.way, &up));
        scale(&flow, strong(f.off))
    }
}

fn strong(off_m: f64) -> f64 {
    let t = ((LEANS_M - off_m) / (LEANS_M - FULL_M)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// You in a current.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rider {
    on: Current,
    /// With the flow.
    down: bool,
    slow: u32,
}

impl Current {
    /// The place on it nearest to `p`: how far along (R), out of how much, and how far off.
    pub fn near(&self, p: &Position) -> (f64, f64, f64) {
        let (a, way, long) = self.line(p.cell);
        let s = (mdot(&p.p, &way) / -mdot(&p.p, &a))
            .clamp(-0.999_999_999, 0.999_999_999)
            .atanh();
        let s = s.clamp(0.0, long);
        (s, long, hdist(&p.p, &exp_map(&a, &way, s)))
    }
    /// Where it begins, which way it goes from there and how far (R), in a chart.
    fn line(&self, chart: Cell) -> (V4, V4, f64) {
        let a = self.from.in_chart(chart);
        let b = self.to.in_chart(chart);
        (a, snorm(&toward(&a, &b)), hdist(&a, &b))
    }
    /// The place so far (R) along it, in a chart, and which way it flows there.
    pub fn at(&self, s: f64, chart: Cell) -> (V4, V4) {
        let (a, way, _) = self.line(chart);
        let p = exp_map(&a, &way, s);
        (p, snorm(&toward(&p, &exp_map(&a, &way, s + 0.05))))
    }
}

impl World {
    /// The currents within `far` (m) of a place, the nearest first.
    pub fn currents_near(&self, at: &Position, far: f64) -> Vec<Current> {
        currents_in(&self.params, at, far)
    }

    /// Those around you, without looking for them each time.
    fn listed(&self) -> std::cell::Ref<'_, Listed> {
        let you = self.body_pos();
        let seed = self.params.seed;
        let good =
            |(at, of): (Position, u32)| of == seed && at.dist(&you) * self.params.r_meters < ANEW_M;
        if !self.listed.borrow().at.is_some_and(good) {
            let all = self.currents_near(&you, LISTED_M);
            *self.listed.borrow_mut() = Listed {
                at: Some((you, seed)),
                all,
            };
        }
        self.listed.borrow()
    }

    /// The same, in the chart of `snap.center`.
    pub(in crate::world) fn streams(&self) -> Streams {
        let all = &self.listed().all;
        Streams::new(all, self.snap.center, self.params.r_meters)
    }

    /// Use the same falloff as the plants that lean into the current.
    pub fn current_strength(&self) -> f64 {
        let at = self.body_pos();
        self.listed()
            .all
            .iter()
            .map(|c| strong(c.near(&at).2 * self.params.r_meters))
            .fold(0., f64::max)
    }

    /// For the shader: the point of the nearest current that is nearest to your eyes, and
    /// its way there, as the camera has them.
    pub fn stream_camera(&self) -> Option<(V4, V4)> {
        let (view, eye) = (self.view(), self.camera.frame.pos());
        let all = &self.listed().all;
        let near = all.iter().map(|c| (c, c.near(&eye)));
        let (c, (s, _, _)) = near.min_by(|a, b| a.1 .2.total_cmp(&b.1 .2))?;
        let (p, way) = c.at(s, self.render_cell());
        Some((view.apply(&p), view.apply(&way)))
    }

    /// Where the current through the trunk of the tree in `slot` comes out of the bark, on
    /// the side it flows to, or where it goes in. None if nothing grows there, or it isn't
    /// known yet.
    pub fn mouth(&self, slot: Cell, out: bool) -> Option<Position> {
        let p = &self.params;
        let root = lines::root_at(p.seed, slot)?;
        let flow = scale(
            &snorm(&toward(&root.p, &LIGHT)),
            if out { -1.0 } else { 1.0 },
        );
        let q = Ground(self.field());
        let at = |s: f64| {
            let mut at = Position::new(root.cell, exp_map(&root.p, &flow, s));
            at.rechart();
            at
        };
        let (mut s, mut step) = (0.0, 0.5 / p.r_meters);
        if q.sample(&root)? > 0.0 {
            return None;
        }
        // out of the wood, then back to its face
        while s < 1.0 {
            let deep = q.sample(&at(s))?;
            if deep > 0.0 {
                break;
            }
            step = (-deep).max(0.5 / p.r_meters);
            s += step;
        }
        let (mut low, mut high) = (s - step, s);
        for _ in 0..24 {
            let mid = 0.5 * (low + high);
            if q.sample(&at(mid))? > 0.0 {
                high = mid;
            } else {
                low = mid;
            }
        }
        (s < 1.0).then(|| at(high))
    }

    /// On the current some 400 m from the middle of a trunk: nearly always outside of it.
    pub fn beside_root(&self, slot: Cell, out: bool) -> Option<Position> {
        let root = lines::root_at(self.params.seed, slot)?;
        let way = snorm(&toward(&root.p, &LIGHT));
        let far = if out { -400.0 } else { 400.0 } / self.params.r_meters;
        let mut at = Position::new(
            root.cell,
            exp_map(&root.p, &scale(&way, far.signum()), far.abs()),
        );
        at.rechart();
        Some(at)
    }

    /// What is ahead of your body in a direction, as far as `far` (m).
    fn ahead(&self, way: &V4, far: f64) -> Ahead {
        let you = self.body_pos();
        let r_m = self.params.r_meters;
        match Ground(self.field()).probe(you, dir_of(&you.p, way), far / r_m) {
            Probe::Hit { dist, .. } => Ahead::Wood(dist * r_m),
            Probe::Miss => Ahead::Free,
            Probe::NotLoaded => Ahead::Unknown,
        }
    }
}

/// A current as Perception shows it, in the render cell's chart.
pub struct Shown {
    /// The place on it nearest to you, which way it flows there, and what is square to it.
    pub at: V4,
    pub way: V4,
    pub aside: [V4; 2],
    /// How far along it that is (m), and how long it is.
    pub mid: f64,
    pub long: f64,
    /// How far it is seen each way from there (m), and how bright.
    pub far: f64,
    pub bright: f64,
}

impl World {
    /// The currents around you, for who perceives them.
    pub fn shown_currents(&self) -> Vec<Shown> {
        let r_m = self.params.r_meters;
        let you = self.body_pos();
        let far = self
            .survival
            .as_ref()
            .map_or(0., |s| s.current_range(self.now()));
        let all = self
            .survival
            .iter()
            .flat_map(|s| &s.currents)
            .filter(move |c| c.near(&you).2 * r_m < far);
        let show = |c: &Current| {
            let (mid, long, off) = c.near(&you);
            let (at, way) = c.at(mid, self.render_cell());
            let way = snorm(&tangent_at(&at, &way));
            // what is square to a straight line somewhere is so everywhere on it
            let [_, x, y] = complete_basis(&at, &[way]);
            let off = off * r_m / far;
            Shown {
                at,
                way,
                aside: [x, y],
                mid: mid * r_m,
                long: long * r_m,
                far: far * (1.0 - off * off).max(0.0).sqrt(),
                bright: 1.0 - 0.5 * off,
            }
        };
        all.map(show).collect()
    }
}

impl Survival {
    fn glide_until(&self) -> u64 {
        self.worn
            .iter()
            .filter(|a| a.spell == super::Spell::Sail)
            .map(|a| if a.held { u64::MAX } else { a.until })
            .max()
            .unwrap_or_default()
    }
    pub fn sails(&self, now: u64) -> bool {
        now < self.glide_until()
    }

    /// Know the currents around you, and let one take you if you have just spread your
    /// sail in it, or come into it with your sail spread.
    fn current_range(&self, now: u64) -> f64 {
        self.effect_range(super::Spell::Perception, now) * KNOWN_M / 60.
    }
    pub(super) fn currents(&mut self, w: &World) {
        let now = w.engine.now;
        let unfurled = std::mem::take(&mut self.unfurled);
        if unfurled || now.is_multiple_of(LOOK_EVERY) {
            self.currents = w.currents_near(&w.body_pos(), KNOWN_M.max(self.current_range(now)));
        }
        let you = w.body_pos();
        let near = self.currents.first().copied();
        let near = near.filter(|c| c.near(&you).2 * w.params.r_meters < WIDE_M);
        let came = !std::mem::replace(&mut self.in_stream, near.is_some());
        let Some(c) = near else { return };
        if self.sails(now) && self.ride.is_none() && (unfurled || came) {
            self.board(w, c);
        }
    }

    /// Set out, whichever way you look.
    fn board(&mut self, w: &World, c: Current) {
        let you = w.body_pos();
        let (_, flow) = c.at(c.near(&you).0, you.cell);
        let flow = snorm(&tangent_at(&you.p, &flow));
        let look = w.body_frame().dir_to_h(w.player.cam_forward());
        let along = mdot(&snorm(&look), &flow);
        let free = |down: bool| {
            let way = scale(&flow, if down { 1.0 } else { -1.0 });
            !matches!(w.ahead(&way, ROOM_M), Ahead::Wood(_))
        };
        let mut down = along >= 0.0;
        if !free(down) {
            // on the bark where it comes out you hardly look along it
            if along.abs() > 0.6 || !free(!down) {
                self.notice(w, "Wood is in the way. Walk around it");
                return;
            }
            down = !down;
        }
        self.riding = Some(Rider {
            on: c,
            down,
            slow: 0,
        });
        self.ride = Some(Ride {
            way: Way::Current,
            from: you,
            to: if down { c.to } else { c.from },
            until: self.glide_until(),
        });
        self.notice(w, "The current takes you. Jump to let go");
    }

    /// One tick in a current. False if it has let you go.
    pub(super) fn drift(&mut self, w: &mut World) -> bool {
        let (Some(mut r), Some(ride)) = (self.riding, self.ride) else {
            return false;
        };
        let r_m = w.params.r_meters;
        let you = w.body_pos();
        let (mut s, long, _) = r.on.near(&you);
        let left = if r.down { long - s } else { s };
        if left * r_m < LEAD_M {
            // past the middle of a tree the next stretch begins
            let here = r.on.slots[r.down as usize];
            let next = w.currents_near(&you, 4.0 * WIDE_M);
            let next = next.into_iter().find(|c| c.slots[!r.down as usize] == here);
            // it springs up here: there is nothing above
            let Some(next) = next else { return false };
            r.on = next;
            s = next.near(&you).0;
        }
        let way = if r.down { 1.0 } else { -1.0 };
        let (_, flow) = r.on.at(s, you.cell);
        let ahead = w.ahead(&scale(&flow, way), SIGHT_M);
        if matches!(ahead, Ahead::Wood(m) if m < LAND_M) {
            self.notice(w, "Wood is in the way. Walk around it");
            return false;
        }
        let set_out = ride.from.dist(&you) * r_m;
        let fast = w.player.speed_m_s(r_m);
        r.slow = if fast < STUCK_MS { r.slow + 1 } else { 0 };
        if r.slow > STUCK {
            return false;
        }
        // it gathers speed, and loses it again before wood
        let most = if r.down { DOWN_MS } else { UP_MS };
        let speed = most.min(12.0 + 0.5 * set_out).min(match ahead {
            Ahead::Wood(m) => 4.0 + 0.5 * m,
            Ahead::Free => most,
            Ahead::Unknown => BLIND_MS,
        });
        let (to, _) = r.on.at(s + way * LEAD_M / r_m, you.cell);
        let mut to = Position::new(you.cell, to);
        to.rechart();
        w.moved.bent = Some(field::Bent::Nothing);
        w.moved.drag = Some((to, speed));
        self.riding = Some(r);
        // as long as the sail is spread
        let until = self.glide_until();
        if let Some(ride) = &mut self.ride {
            ride.until = until;
        }
        true
    }

    pub(super) fn let_go_of_current(&mut self) {
        self.riding = None;
        // it takes you again when you come back or spread your sail anew
        self.in_stream = true;
    }
}
