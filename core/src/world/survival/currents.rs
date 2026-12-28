//! Currents. In every tree they flow from fruit to fruit, toward the one from which the
//! way to another tree is shortest, and from there across to that tree. They are worked out
//! from the fruits, so every world has them.

use super::super::*;
use super::{Ride, Survival, Way};

/// So wide (m) is a current.
const WIDE_M: f64 = 8.0;
/// It takes you from anywhere this near (m) to the fruit it leaves.
const TOUCH_M: f64 = 5.0;
/// How fast it flows (m/s) in a tree and from one to the next.
const FLOW_MS: f64 = 45.0;
const AWAY_MS: f64 = 110.0;
/// It ends so far (m) from the fruit.
const OUT_M: f64 = 9.0;
/// After you let go, no current takes you for so many ticks.
const FREE: u64 = 300;
/// How often they are looked for (ticks), and how far (m) those are kept that you see.
const LOOK_EVERY: u64 = 60;
const NEAR_M: f64 = 700.0;

#[derive(Clone, Copy, Debug)]
pub struct Current {
    /// The middles of two fruits and how big they are (R).
    pub from: Position,
    pub to: Position,
    pub sizes: [f64; 2],
    /// To another tree.
    pub away: bool,
}

/// The currents of one tree. `known` says which trees were known then.
pub(super) struct Flow {
    known: usize,
    pub all: Vec<Current>,
}

/// A fruit: its middle and how big it is (R), in the chart of its tree.
type Fruit = (V4, f64);

impl Current {
    /// The place on it nearest to `p`: how far along (R), out of how much, and how far off.
    pub(super) fn near(&self, p: &Position) -> (f64, f64, f64) {
        let a = self.from.in_chart(p.cell);
        let b = self.to.in_chart(p.cell);
        let long = hdist(&a, &b);
        let way = snorm(&toward(&a, &b));
        let s = (mdot(&p.p, &way) / -mdot(&p.p, &a))
            .clamp(-0.999_999, 0.999_999)
            .atanh();
        let s = s.clamp(0.0, long);
        (s, long, hdist(&p.p, &exp_map(&a, &way, s)))
    }
}

impl World {
    /// The currents of the tree in `slot`.
    fn flow(&self, slot: Cell, fruits: &[Fruit]) -> Vec<Current> {
        let nearest = |of: &[Fruit], to: &V4| {
            let far = |f: &Fruit| -mdot(&f.0, to);
            let best = of.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
            best.copied()
        };
        // where it is shortest to another tree
        let mut out: Option<(f64, Fruit, Fruit, Cell)> = None;
        for (other, shine) in &self.snap.shine {
            let theirs: Vec<Fruit> = shine.fruits().collect();
            if *other == slot || theirs.is_empty() {
                continue;
            }
            let there = chart_map(*other, slot);
            let here = chart_map(slot, *other);
            let Some(mut p) = nearest(fruits, &there.apply(&ORIGIN)) else {
                continue;
            };
            let mut q = p;
            for _ in 0..3 {
                q = nearest(&theirs, &here.apply(&p.0)).unwrap_or(q);
                p = nearest(fruits, &there.apply(&q.0)).unwrap_or(p);
            }
            let d = hdist(&p.0, &there.apply(&q.0));
            if out.is_none_or(|o| d < o.0) {
                out = Some((d, p, q, *other));
            }
        }
        // none is known yet: toward the nearest place where one stands
        let exit = match &out {
            Some(o) => o.1,
            None => {
                let roots = self.roots_around(slot);
                let far = |r: &V4| nearest(fruits, r).map(|f| (hdist(&f.0, r), f));
                let all = roots.iter().filter_map(far);
                match all.min_by(|a, b| a.0.total_cmp(&b.0)) {
                    Some((_, f)) => f,
                    None => return vec![],
                }
            }
        };
        let mut all: Vec<(f64, Fruit)> =
            fruits.iter().map(|f| (-mdot(&f.0, &exit.0), *f)).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut currents: Vec<Current> = (1..all.len())
            .filter_map(|i| {
                let (_, f) = all[i];
                let closer = all[..i].iter().map(|a| (-mdot(&a.1 .0, &f.0), a.1));
                let (_, to) = closer.min_by(|a, b| a.0.total_cmp(&b.0))?;
                Some(Current {
                    from: Position::new(slot, f.0),
                    to: Position::new(slot, to.0),
                    sizes: [f.1, to.1],
                    away: false,
                })
            })
            .collect();
        if let Some((_, _, goal, other)) = out {
            currents.push(Current {
                from: Position::new(slot, exit.0),
                to: Position::new(other, goal.0),
                sizes: [exit.1, goal.1],
                away: true,
            });
        }
        for c in &mut currents {
            c.from.rechart();
            c.to.rechart();
        }
        currents
    }

    /// Where the trees around the one in `slot` stand, in its chart.
    fn roots_around(&self, slot: Cell) -> Vec<V4> {
        const SLOT: i64 = crate::params::SLOT;
        let mut above = slot;
        for _ in 0..SLOT {
            above = above.parent();
        }
        let above = block_of(above, SLOT);
        // all the slots right below it
        let (mid, n) = (1i64 << (SLOT - 1), 1i64 << SLOT);
        let below = Cell::new(slot.i * n + mid, slot.j * n + mid, slot.k - SLOT);
        let around = |c: Cell, wide: i64| {
            let all = (-wide..=wide).flat_map(move |i| (-wide..=wide).map(move |j| (i, j)));
            all.map(move |(i, j)| c.offset(i, j))
        };
        around(slot, 12)
            .chain(around(above, 4))
            .chain(around(below, mid))
            .filter(|c| *c != slot)
            .filter_map(|c| {
                let (root, grows) = crate::tree::seed_of(&self.params, c);
                grows.then(|| chart_map(c, slot).apply(&root))
            })
            .collect()
    }

    /// Where a current drags you, and how fast (m/s): along its middle, but around what is
    /// in the way. There it keeps its direction until the way is free: always turning back
    /// to the middle, it would stay in the first hollow.
    fn drift(&self, c: &Current) -> (Position, f64) {
        let r_m = self.params.r_meters;
        let you = self.body_pos();
        let (s, long, _) = c.near(&you);
        let lead = 14.0 / r_m;
        let way = snorm(&toward(&c.from.p, &c.to.in_chart(c.from.cell)));
        let ahead = Position::new(c.from.cell, exp_map(&c.from.p, &way, (s + lead).min(long)));
        let mut way = snorm(&toward(&you.p, &ahead.in_chart(you.cell)));
        let q = Ground(self.field());
        if let Some(room) = q.sample(&you).map(|f| f * r_m).filter(|f| *f < 9.0) {
            if let Some(n) = self.normal_at(&you.in_chart(self.player.cell)) {
                let n = chart_map(self.player.cell, you.cell).apply(&n);
                let least = 0.35 * (1.0 - room / 6.0);
                if mdot(&way, &n) < least {
                    let v = self.player.vel;
                    let v = self.player.frame.apply(&[v[0], v[1], v[2], 0.0]);
                    let v = chart_map(self.player.cell, you.cell).apply(&v);
                    let fast = mdot(&v, &v).max(0.0).sqrt() * r_m;
                    let on = if fast > 3.0 {
                        lin(&way, 0.12, &v, r_m / fast)
                    } else {
                        way
                    };
                    let along = lin(&on, 1.0, &n, -mdot(&on, &n));
                    let along = if mdot(&along, &along) > 1e-6 {
                        snorm(&along)
                    } else {
                        complete_basis(&you.p, &[n])[1]
                    };
                    way = snorm(&lin(&along, 1.0, &n, least));
                }
            }
        }
        let mut at = Position::new(you.cell, exp_map(&you.p, &way, lead));
        at.rechart();
        // it gathers speed, and loses it again where it ends for you
        let from = (s - c.sizes[0]).max(0.0) * r_m;
        let to = (long - s - c.sizes[1]).max(0.0) * r_m;
        let speed = if c.away {
            AWAY_MS.min(20.0 + 0.5 * from).min(12.0 + 0.5 * to)
        } else {
            FLOW_MS.min(16.0 + 0.8 * from)
        };
        (at, speed)
    }
}

impl Survival {
    /// Know the currents around you, and let one take you.
    pub(super) fn currents(&mut self, w: &World) {
        let now = w.engine.now;
        let r_m = w.params.r_meters;
        let you = w.body_pos();
        if w.snap.complete && (self.flows.is_empty() || now >= self.charted + LOOK_EVERY) {
            self.charted = now;
            let known = w.snap.shine.len();
            let near = (2.0 * NEAR_M / r_m).cosh();
            for (slot, shine) in &w.snap.shine {
                let here = you.in_chart(*slot);
                if self.flows.get(slot).is_some_and(|f| f.known == known)
                    || !shine.fruits().any(|f| -mdot(&f.0, &here) < near)
                {
                    continue;
                }
                let fruits: Vec<Fruit> = shine.fruits().collect();
                let all = w.flow(*slot, &fruits);
                self.flows.insert(*slot, Flow { known, all });
                // one tree at a time: it takes a few milliseconds
                break;
            }
            let there = |slot: &Cell| w.snap.shine.iter().any(|s| s.0 == *slot);
            self.flows.retain(|slot, _| there(slot));
            let near = |c: &&Current| c.near(&you).2 * r_m < NEAR_M;
            let all = self.flows.values().flat_map(|f| &f.all);
            self.currents = all.filter(near).copied().collect();
        }
        if self.ride.is_some() || now < self.free_until || !now.is_multiple_of(4) {
            return;
        }
        let taken = self.currents.iter().find(|c| {
            let (s, long, off) = c.near(&you);
            let ends = (long - s - c.sizes[1]) * r_m;
            let fruit = (c.from.dist(&you) - c.sizes[0]) * r_m;
            ends > 3.0 * OUT_M && (fruit < TOUCH_M || (off * r_m < WIDE_M && s > 0.0))
        });
        if let Some(c) = taken.copied() {
            self.carry_along(w, c);
            self.notice(w, "A current takes you. Jump to let go");
        }
    }

    fn carry_along(&mut self, w: &World, c: Current) {
        self.ride = Some(Ride {
            way: Way::Current,
            from: c.from,
            to: c.to,
            until: w.engine.now + 60 * 120,
        });
        self.riding = Some(c);
    }

    /// One tick in a current. False if it has let you go.
    pub(super) fn drift(&mut self, w: &mut World) -> bool {
        let Some(c) = self.riding else { return false };
        let r_m = w.params.r_meters;
        let left = c.to.dist(&w.body_pos()) - c.sizes[1];
        if left * r_m < OUT_M {
            let next = self.flows.values().flat_map(|f| &f.all);
            let next = next.copied().find(|n| n.from.dist(&c.to) * r_m < 1.0);
            // it leaves you at another tree, and where nothing leads on
            let Some(next) = next.filter(|_| !c.away) else {
                return false;
            };
            self.carry_along(w, next);
        }
        let c = self.riding.unwrap_or(c);
        w.moved.bent = Some(field::Bent::Nothing);
        w.moved.drag = Some(w.drift(&c));
        true
    }

    pub(super) fn let_go_of_current(&mut self, now: u64) {
        self.riding = None;
        self.free_until = now + FREE;
    }
}
