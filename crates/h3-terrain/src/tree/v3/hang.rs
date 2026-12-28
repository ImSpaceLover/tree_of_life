//! What hangs on the limbs: bunches of mangoes, and sprays of flowers.
//!
//! A twig curves away from its limb. At its tip hangs a bunch of fruits, large and small
//! ones, each on a short stalk by its thick end, so close that they almost touch. A quarter
//! of them aren't ripe yet: those are smaller. One branch in six blooms, with all its side
//! branches: it has flowers and hardly a fruit, and none that is ripe.
//!
//! What finds no free place isn't grown.

use super::SIZE;
use crate::fruits::Body;
use crate::lorentz::*;
use crate::rng::Rng;
use crate::solid::{Ball, BallKind};
use crate::tree::v2::twigs::{arc, clear, cosh, filled, thin, Balls};
use crate::tree::v2::STEP;
use crate::tree::Limb;
use h3_space::exact::{self, cos, sin};
use std::collections::HashMap;
use std::f64::consts::TAU;

/// Tells these dice from those of the limbs.
pub const TAG: i64 = 0x3a60;

/// Limbs carry twigs, except at their thinnest ends.
const CARRIES: f64 = 0.0065;
/// Limbs thicker than this carry fewer: this share of the usual number.
const THICK: (f64, f64) = (0.075, 0.6);
/// How often a twig looks for a free place.
const TRIES: usize = 6;
const TWIG: usize = 6;
/// How thick twigs and stalks are (R): from where they leave to where they end.
const TWIG_R: (f64, f64) = (0.0065, 0.0022);
const STALK_R: f64 = 0.0014;
const SPRAY_R: (f64, f64) = (0.0030, 0.0012);
const BLOSSOM_R: f64 = 0.0005;
/// How far a twig goes beyond the bark, and a spray.
const LONG: (f64, f64) = (0.085, 0.14);
const SPRAY: (f64, f64) = (0.02, 0.05);
const STALK: (f64, f64) = (0.003, 0.009);

/// Half as long as fruits are (R): from 15 to 135 m in all.
const FRUIT: (f64, f64) = (0.00375, 0.03375);
pub const LARGEST: f64 = FRUIT.1;
/// How large the largest of a bunch is.
const FIRST: (f64, f64) = (0.016, FRUIT.1);
/// How many hang together.
const BUNCH: (usize, usize) = (3, 9);
/// How far (R) those of a bunch are from each other at least.
const APART: f64 = 0.0008;
/// So many aren't ripe, and are that much smaller.
const UNRIPE: f64 = 0.25;
const SMALLER: (f64, f64) = (0.4, 0.7);
/// The radius of flowers: they are 5 to 20 m wide.
const FLOWER: (f64, f64) = (0.00125, 0.005);
/// One branch of the trunk in so many blooms.
const BLOOMS: usize = 6;
/// So many bunches there are for each of the twigs of version 2: these fruits are larger,
/// and the tree is to be as bright.
const BUNCHES: f64 = 0.2;
/// How many sprays there are for each of those twigs, and how many of them have a
/// fruit.
const SPRAYS: f64 = 1.4;
const LATE: f64 = 0.12;

/// Nothing hangs farther than this from the axis of its limb, besides its radius.
pub const FAR: f64 = LONG.1 + STALK.1 + 2.0 * LARGEST + 0.03;

/// A twig with all that hangs on it.
#[derive(Default)]
struct Hanging {
    wood: Vec<Limb>,
    balls: Vec<Ball>,
    /// The balls that fill them, and which of `wood` each hangs on.
    full: Vec<(V4, f64, usize)>,
}

/// A place on a limb: a point of its axis, its radius and which way it goes.
struct At<'a> {
    p: V4,
    r: f64,
    t: V4,
    limb: &'a [V4],
}

impl At<'_> {
    /// Which way is down at `q`: to the nearest point of the limb.
    fn down(&self, q: &V4) -> V4 {
        let far = |x: &&V4| -mdot(q, x);
        let near = self.limb.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        toward(q, near.unwrap())
    }
    /// A twig that goes so far beyond the bark, and which way its end points.
    fn twig(&self, long: f64, dice: &mut Rng) -> ([V4; TWIG + 1], V4) {
        let [_, n1, n2] = complete_basis(&self.p, &[self.t]);
        let az = TAU * dice.next();
        let out = lin(&n1, cos(az), &n2, sin(az));
        let a = dice.range(0.95, 1.35);
        let along = lin(&self.t, cos(a), &out, sin(a));
        let bent = lin(&self.t, sin(a), &out, -cos(a));
        arc(self.p, along, bent, self.r + long, dice.range(0.6, 1.3))
    }
}

/// The direction so far from `from`, on the side `around` it.
fn aside(p: &V4, from: &V4, spread: f64, around: f64) -> V4 {
    let [_, a, b] = complete_basis(p, &[*from]);
    let side = lin(&a, cos(around), &b, sin(around));
    lin(from, cos(spread), &side, sin(spread))
}

impl Hanging {
    /// Hang something on a stalk at `q`, that leaves in the direction `d`.
    fn add(&mut self, q: &V4, d: &V4, long: f64, thick: (f64, f64), b: Ball) {
        let end = exact::exp_map(q, d, long);
        self.wood.push(thin(&[*q, end], thick));
        let on = self.wood.len() - 1;
        let full = Body::of(&b);
        self.full.extend(full.balls().map(|(c, r)| (c, r, on)));
        self.balls.push(b);
    }
    /// A ball that hangs from `q` in the direction `d`, `long` below it.
    fn below(q: &V4, d: &V4, long: f64, half: f64, kind: BallKind, hue: f64) -> Ball {
        let (c, way) = exact::step(q, d, long + half);
        Ball {
            c,
            r: half,
            kind,
            hue,
            way,
        }
    }

    fn bunch(at: &At, dice: &mut Rng) -> Hanging {
        let mut made = Hanging::default();
        let long = dice.range(LONG.0, LONG.1);
        let (twig, end) = at.twig(long, dice);
        let base = (0.4 * at.r).clamp(0.0035, TWIG_R.0);
        made.wood.push(thin(&twig, (base, TWIG_R.1)));
        let many = BUNCH.0 + (dice.next() * (BUNCH.1 - BUNCH.0 + 1) as f64) as usize;
        // most bunches have one or two large ones, and small ones between them
        let first = dice.range(FIRST.0, FIRST.1);
        let q = twig[TWIG];
        // it hangs down, but goes on a little where the twig went
        let down = snorm(&lin(&at.down(&q), 1.0, &snorm(&tangent_at(&q, &end)), 0.35));
        let turn = TAU * dice.next();
        for i in 0..many {
            let share = 1.0 - dice.next() * i as f64 / many as f64 * 0.85;
            let ripe = dice.next() >= UNRIPE;
            let small = dice.range(SMALLER.0, SMALLER.1);
            let half = first * share * if ripe { 1.0 } else { small };
            let half = half.clamp(FRUIT.0, FRUIT.1);
            let kind = if ripe {
                BallKind::Mango
            } else {
                BallKind::Unripe
            };
            let (stalk, hue) = (dice.range(STALK.0, STALK.1), dice.next());
            // as near to the middle of the bunch as there is room, on this side or that
            let place = (0..72).find_map(|n| {
                let spread = 0.12 * (n / 6) as f64 + if i == 0 { 0.0 } else { 0.1 };
                let around = turn + 2.4 * i as f64 + TAU * (n % 6) as f64 / 6.0;
                let d = aside(&q, &down, spread, around);
                // the farther aside, the longer the stalk
                let long = stalk + 0.004 * spread;
                let b = Self::below(&q, &d, long, half, kind, hue);
                let body = Body::of(&b);
                let free = body.balls().all(|(c, r)| {
                    let twig = twig[..TWIG].windows(2).all(|w| {
                        let mid = hnorm(&add(&w[0], &w[1]));
                        clear(&c, &w[0], r + base) && clear(&c, &mid, r + base)
                    });
                    twig && made.full.iter().all(|x| clear(&c, &x.0, r + x.1 + APART))
                });
                free.then_some((d, long, b))
            });
            if let Some((d, long, b)) = place {
                made.add(&q, &d, long + 0.1 * half, (TWIG_R.1, STALK_R), b);
            }
        }
        made
    }

    fn spray(at: &At, dice: &mut Rng) -> Hanging {
        let mut made = Hanging::default();
        let (twig, end) = at.twig(dice.range(SPRAY.0, SPRAY.1), dice);
        made.wood.push(thin(&twig, SPRAY_R));
        let many = 5 + (dice.next() * 6.0) as usize;
        let turn = TAU * dice.next();
        for i in 0..many {
            // from the tip backward, but never in the limb
            let k = TWIG - (i / 4).min(1);
            let q = twig[k];
            let up = snorm(&tangent_at(&q, &lin(&end, 1.0, &at.down(&q), -0.4)));
            let spread = if i == 0 { 0.1 } else { dice.range(0.6, 1.4) };
            let d = aside(&q, &up, spread, turn + 2.4 * i as f64);
            let r = FLOWER.0 + (FLOWER.1 - FLOWER.0) * exact::pow(dice.next(), 1.4);
            let long = r + dice.range(STALK.0, STALK.1);
            let mut b = Self::below(&q, &d, long, 0.0, BallKind::Flower, dice.next());
            b.r = r;
            made.add(&q, &d, long, (SPRAY_R.1, BLOSSOM_R), b);
        }
        if dice.next() < LATE {
            let q = twig[TWIG - 2];
            let half = dice.range(FRUIT.0, 2.2 * FRUIT.0);
            let d = at.down(&q);
            let long = STALK.0;
            let b = Self::below(&q, &d, long, half, BallKind::Unripe, dice.next());
            made.add(&q, &d, long + 0.1 * half, (SPRAY_R.1, BLOSSOM_R), b);
        }
        made
    }
}

/// Which limbs bloom: one in six of those that grow on the trunk, with all that is on them.
fn blooming(limbs: &[Limb], dice: &mut Rng) -> Vec<bool> {
    let key = |p: &V4| p.map(f64::to_bits);
    // which limb a point belongs to: a branch begins at a point of the one it is on
    let mut on: HashMap<[u64; 4], usize> = HashMap::new();
    let mut blooms = vec![false; limbs.len()];
    let from = (dice.next() * BLOOMS as f64) as usize;
    let mut main = 0;
    for (i, (pts, _)) in limbs.iter().enumerate() {
        match on.get(&key(&pts[0])) {
            Some(0) => {
                blooms[i] = (main + from).is_multiple_of(BLOOMS);
                main += 1;
            }
            Some(&parent) => blooms[i] = blooms[parent],
            None => {}
        }
        for p in pts {
            on.entry(key(p)).or_insert(i);
        }
    }
    blooms
}

/// Hang fruits and flowers on the limbs of a tree, on so many twigs for each R of limb of a
/// tree of size 1. The first limb is the trunk, which stays bare. They keep out of the
/// balls in `taken`.
pub fn hang(
    rate: f64,
    limbs: &mut Vec<Limb>,
    balls: &mut Vec<Ball>,
    taken: &[(V4, f64)],
    dice: &mut Rng,
) {
    let blooms = blooming(limbs, dice);
    let mut wood = Balls::default();
    limbs.iter().for_each(|l| wood.add(filled(l, 6)));
    let widest = wood.all.iter().fold(0.0, |m: f64, w| m.max(w.1));
    let leafy = balls.iter().fold(0.0, |m: f64, b| m.max(b.r));
    let mut leaves = Balls::default();
    leaves.add(balls.iter().map(|b| (b.c, b.r)));
    let far_from: Vec<f64> = taken.iter().map(|x| cosh(widest + FAR + x.1)).collect();
    let (mut wood_here, mut leaves_here) = (vec![], vec![]);
    let (mut others, mut taken_here) = (vec![], vec![]);
    let mut hung = Balls::default();
    let (mut twigs, mut new_balls): (Vec<Limb>, Vec<Ball>) = (vec![], vec![]);
    for (n, (pts, rs)) in limbs.iter().enumerate().skip(1) {
        for k in 1..pts.len() - 1 {
            let (p, r) = (pts[k], rs[k]);
            if r < CARRIES {
                continue;
            }
            let share = if r > THICK.0 { THICK.1 } else { 1.0 };
            let more = if blooms[n] { SPRAYS } else { BUNCHES };
            let many = (STEP * rate * share * more + dice.next()) as usize;
            if many == 0 {
                continue;
            }
            let t = toward(&p, &pts[k + 1]);
            let long = hdist(&p, &pts[k + 1]);
            // what could be in the way
            let reach = r + FAR + STEP * SIZE;
            wood.within(reach + widest, &p, &mut wood_here);
            leaves.within(reach + leafy, &p, &mut leaves_here);
            taken_here.clear();
            let here = |x: &(&(V4, f64), &f64)| -mdot(&x.0 .0, &p) < *x.1;
            taken_here.extend(taken.iter().zip(&far_from).filter(here).map(|x| *x.0));
            for i in 0..many {
                hung.within(reach + LARGEST, &p, &mut others);
                let (q, t) = exact::step(&p, &t, long * i as f64 / many as f64);
                let at = At {
                    p: q,
                    r,
                    t,
                    limb: pts,
                };
                let made = (0..TRIES).find_map(|_| {
                    let h = if blooms[n] {
                        Hanging::spray(&at, dice)
                    } else {
                        Hanging::bunch(&at, dice)
                    };
                    let enough = if blooms[n] { 5 } else { BUNCH.0 };
                    let free = h.balls.len() >= enough
                        && h.free(&wood_here, &leaves_here, &taken_here, &others);
                    free.then_some(h)
                });
                if let Some(h) = made {
                    wood.add(h.wood.iter().flat_map(|l| filled(l, 4)));
                    hung.add(h.full.iter().map(|x| (x.0, x.1)));
                    twigs.extend(h.wood);
                    new_balls.extend(h.balls);
                }
            }
        }
    }
    limbs.append(&mut twigs);
    balls.append(&mut new_balls);
}

type Ballpark = [(V4, f64)];

impl Hanging {
    /// Whether nothing of it is in the way of anything else.
    fn free(
        &self,
        wood: &Ballpark,
        leaves: &Ballpark,
        taken: &Ballpark,
        others: &Ballpark,
    ) -> bool {
        let hangs = self.full.iter().all(|(c, r, _)| {
            wood.iter().all(|w| clear(c, &w.0, w.1 + 1.1 * r))
                && leaves.iter().all(|b| clear(c, &b.0, 0.85 * b.1 + r))
                && others.iter().all(|f| clear(c, &f.0, f.1 + r + APART))
        });
        if !hangs {
            return false;
        }
        let new = || self.wood.iter().flat_map(|l| filled(l, 4));
        let out = |w: (V4, f64)| {
            taken.iter().all(|x| clear(&x.0, &w.0, x.1 + w.1))
                && others.iter().all(|f| clear(&f.0, &w.0, w.1 + 1.03 * f.1))
        };
        // nor does a stalk go through what doesn't hang on it
        let own = |(c, r, on): &(V4, f64, usize)| {
            let rest = self.wood.iter().enumerate().filter(|l| l.0 != *on);
            rest.flat_map(|l| filled(l.1, 4))
                .all(|w| clear(c, &w.0, w.1 + 1.02 * r))
        };
        new().all(out) && self.full.iter().all(own)
    }
}
