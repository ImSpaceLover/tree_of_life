//! Twigs that stick out of the limbs, with fruits at their ends.
//!
//! A twig curves away from its limb; the fruits hang at its tip, alone or in a bunch, on
//! stalks that droop toward the limb, because that is where down is. A fruit touches
//! nothing of its tree: a twig that finds no free place isn't grown.

use super::STEP;
use crate::lorentz::*;
use crate::rng::Rng;
use crate::solid::{Ball, BallKind};
use crate::tree::Limb;
use h3_space::exact::{self, acos, cos, sin};
use std::f64::consts::TAU;

/// Tells these dice from those of the limbs.
pub const TAG: i64 = 0x7716;

/// Limbs carry twigs, except at their thinnest ends.
const CARRIES: f64 = 0.013;
/// Limbs thicker than this carry fewer: this share of the usual number.
const THICK: (f64, f64) = (0.15, 0.6);
/// How often a twig looks for a free place.
const TRIES: usize = 8;
/// Of what a twig and its stalks are made: points and radii (R).
const TWIG: usize = 6;
const STALK: usize = 3;
const TWIG_R: (f64, f64) = (0.013, 0.0042);
const STALK_R: f64 = 0.0028;
/// Nothing of a twig, fruits included, is farther than this from where it leaves the axis
/// of its limb, besides the radius of that limb.
pub const FAR: f64 = 0.27 + 0.085 + 0.13;

/// Radius of the largest fruit.
pub const LARGEST: f64 = 0.060 * UNLIKE.1;
/// How much smaller or larger than the others in its bunch a fruit is.
const UNLIKE: (f64, f64) = (0.85, 1.12);
/// The most fruits in a bunch.
const MOST: usize = 5;
/// How many fruits hang together: a bunch, how often it comes, and the size of its fruits.
/// The more there are, the smaller they are.
const BUNCHES: [(usize, f64, (f64, f64)); 4] = [
    (1, 0.36, (0.042, 0.060)),
    (2, 0.61, (0.032, 0.042)),
    (3, 0.81, (0.026, 0.032)),
    (MOST, 1.0, (0.022, 0.028)),
];

/// Turn the unit tangent `d` toward `b`, at right angles to it, by an angle.
fn turn(d: &V4, b: &V4, by: f64) -> (V4, V4) {
    let (s, c) = (sin(by), cos(by));
    (lin(d, c, b, s), lin(b, c, d, -s))
}

/// `N - 1` steps from `q` along `d`, bending toward `b` by `bend` in all, more and more.
/// Returns the points and the way it goes on.
pub(in crate::tree) fn arc<const N: usize>(
    q: V4,
    mut d: V4,
    mut b: V4,
    long: f64,
    bend: f64,
) -> ([V4; N], V4) {
    let n = N - 1;
    let mut pts = [q; N];
    for i in 0..n {
        (d, b) = turn(&d, &b, bend * (2 * i + 1) as f64 / (n * n) as f64);
        (pts[i + 1], d) = exact::step(&pts[i], &d, long / n as f64);
    }
    (pts, d)
}

/// A limb through `pts`, evenly from thick to thin.
pub(in crate::tree) fn thin(pts: &[V4], (from, to): (f64, f64)) -> Limb {
    let n = pts.len() - 1;
    let at = |i: usize| from + (to - from) * i as f64 / n as f64;
    (pts.to_vec(), (0..=n).map(at).collect())
}

/// cosh of a short distance, by plain arithmetic: this is asked thousands of times.
pub(in crate::tree) fn cosh(x: f64) -> f64 {
    let x = x * x;
    1.0 + 0.5 * x * (1.0 + x / 12.0 * (1.0 + x / 30.0))
}
/// Whether `c` is farther than `gap` from `p`.
pub(in crate::tree) fn clear(c: &V4, p: &V4, gap: f64) -> bool {
    -mdot(c, p) > cosh(gap)
}

/// Balls that fill a limb: its points and those between them.
pub(in crate::tree) fn filled(limb: &Limb, between: usize) -> impl Iterator<Item = (V4, f64)> + '_ {
    let (pts, rs) = limb;
    let end = pts.len() - 1;
    let inside = (0..end).flat_map(move |k| {
        (0..between).map(move |j| {
            let f = j as f64 / between as f64;
            let p = hnorm(&lin(&pts[k], 1.0 - f, &pts[k + 1], f));
            (p, rs[k] + (rs[k + 1] - rs[k]) * f)
        })
    });
    inside.chain([(pts[end], rs[end])])
}

/// A twig with its stalks, and its fruits as balls.
struct Bunch {
    twig: [V4; TWIG + 1],
    /// Its radius where it leaves the limb.
    base: f64,
    stalks: [[V4; STALK + 1]; MOST],
    fruits: [(V4, f64); MOST],
    /// Which way they hang.
    ways: [V4; MOST],
    /// How many there are.
    n: usize,
}

impl Bunch {
    fn fruits(&self) -> &[(V4, f64)] {
        &self.fruits[..self.n]
    }
    fn wood(&self) -> Vec<Limb> {
        let stalks = self.stalks[..self.n].iter();
        let twig = thin(&self.twig, (self.base, TWIG_R.1));
        let stalks = stalks.map(|s| thin(s, (TWIG_R.1, STALK_R)));
        std::iter::once(twig).chain(stalks).collect()
    }
}

/// A twig at `p` on a limb of radius `r` that goes along `t`. `nearest` finds the point of
/// the limb closest to another: that is where down is.
fn bunch(p: &V4, r: f64, t: &V4, nearest: impl Fn(&V4) -> V4, dice: &mut Rng) -> Bunch {
    let throw = dice.next();
    let (n, _, size) = *BUNCHES.iter().find(|b| throw < b.1).unwrap();
    let size = dice.range(size.0, size.1);
    let [_, n1, n2] = complete_basis(p, &[*t]);
    let az = TAU * dice.next();
    let out = lin(&n1, cos(az), &n2, sin(az));
    let a = dice.range(0.95, 1.35);
    let along = lin(t, cos(a), &out, sin(a));
    let bent = lin(t, sin(a), &out, -cos(a));
    let long = r + dice.range(0.15, 0.27);
    let (twig, end) = arc(*p, along, bent, long, dice.range(0.9, 1.7));
    let base = (0.4 * r).clamp(0.007, TWIG_R.0);
    let (tip, before) = (twig[TWIG], twig[TWIG - 1]);
    let mut made = Bunch {
        twig,
        base,
        stalks: [[*p; STALK + 1]; MOST],
        fruits: [(*p, 0.0); MOST],
        ways: [*p; MOST],
        n,
    };
    let whole = TAU * dice.next();
    for i in 0..n {
        // the first three at the tip, the others a little before it
        let (from, of, nth) = if i < 3 {
            (tip, n.min(3), i)
        } else {
            (before, n - 3, i - 3)
        };
        let down = toward(&from, &nearest(&from));
        let [_, s1, s2] = complete_basis(&from, &[down]);
        let around = whole + TAU * nth as f64 / of as f64 + if i < 3 { 0.0 } else { 0.8 };
        let side = lin(&s1, cos(around), &s2, sin(around));
        // a stalk leaves along the twig, spread out if there are others, and droops: half
        // as much in a bunch, or the fruits would meet
        let spread = match (n, i) {
            (1, _) => 0.1,
            (_, 0..3) => 0.85,
            _ => 1.25,
        };
        let ahead = snorm(&orth_to(&tangent_at(&from, &end), &side));
        let mix = snorm(&lin(&ahead, 0.65, &down, 0.6));
        let d = snorm(&lin(&mix, cos(spread), &side, sin(spread)));
        let b = snorm(&orth_to(&down, &d));
        let droop = if n < 3 { 0.7 } else { 0.35 };
        let bend = droop * acos(mdot(&down, &d).clamp(-1.0, 1.0));
        let long = if n == 1 {
            dice.range(0.03, 0.06)
        } else {
            dice.range(0.06, 0.085)
        };
        let (stalk, d): ([V4; STALK + 1], V4) = arc(from, d, b, long, bend);
        let r = size * dice.range(UNLIKE.0, UNLIKE.1);
        // it hangs from the end of the stalk, which goes in a little
        let c = exact::exp_map(&stalk[STALK], &d, 0.93 * r);
        made.stalks[i] = stalk;
        made.fruits[i] = (c, r);
        made.ways[i] = snorm(&tangent_at(&c, &d));
    }
    made
}

/// Wood or leaves of a tree as balls, a few at a time with a ball around them: most are too
/// far from any one twig to look at closely.
#[derive(Default)]
pub(in crate::tree) struct Balls {
    pub all: Vec<(V4, f64)>,
    /// Middle, cosh and sinh of the radius, and where its part of `all` ends.
    around: Vec<(V4, f64, f64, usize)>,
}

impl Balls {
    pub fn add(&mut self, balls: impl Iterator<Item = (V4, f64)>) {
        const FEW: usize = 12;
        let mut from = self.all.len();
        self.all.extend(balls);
        while from < self.all.len() {
            let to = (from + FEW).min(self.all.len());
            let some = &self.all[from..to];
            let mid = some[some.len() / 2].0;
            let far = some.iter().map(|b| -mdot(&b.0, &mid)).fold(1.0, f64::max);
            self.around.push((mid, far, (far * far - 1.0).sqrt(), to));
            from = to;
        }
    }
    /// Put those with their middle within `d` of `p` into `near`.
    pub fn within(&self, d: f64, p: &V4, near: &mut Vec<(V4, f64)>) {
        near.clear();
        let most = cosh(d);
        let s = (most * most - 1.0).sqrt();
        let mut from = 0;
        for &(mid, ch, sh, to) in &self.around {
            // a little more, so that rounding leaves nobody out
            if -mdot(&mid, p) < (most * ch + s * sh) * (1.0 + 1e-9) {
                let some = self.all[from..to].iter();
                near.extend(some.filter(|b| -mdot(&b.0, p) < most));
            }
            from = to;
        }
    }
}

/// Hang fruits on the limbs of a tree, on so many twigs for each R of limb. The first one
/// is the trunk, which stays bare. They keep out of the balls in `taken`.
pub fn hang(
    rate: f64,
    limbs: &mut Vec<Limb>,
    balls: &mut Vec<Ball>,
    taken: &[(V4, f64)],
    dice: &mut Rng,
) {
    let mut wood = Balls::default();
    limbs.iter().for_each(|l| wood.add(filled(l, 6)));
    let widest = wood.all.iter().fold(0.0, |m: f64, w| m.max(w.1));
    let (mut wood_here, mut leaves_here, mut others) = (vec![], vec![], vec![]);
    let leafy = balls.iter().fold(0.0, |m: f64, b| m.max(b.r));
    let mut leaves = Balls::default();
    leaves.add(balls.iter().map(|b| (b.c, b.r)));
    let mut fruits: Vec<(V4, f64)> = vec![];
    let mut ways: Vec<V4> = vec![];
    let mut twigs = vec![];
    let far_from: Vec<f64> = taken.iter().map(|x| cosh(widest + FAR + x.1)).collect();
    let mut taken_here: Vec<(V4, f64)> = vec![];
    for limb in limbs.iter().skip(1) {
        let (pts, rs) = limb;
        for k in 1..pts.len() - 1 {
            let (p, r) = (pts[k], rs[k]);
            let share = if r > THICK.0 { THICK.1 } else { 1.0 };
            if r < CARRIES || dice.next() > STEP * rate * share {
                continue;
            }
            // what could be in the way
            wood.within(r + FAR + widest, &p, &mut wood_here);
            leaves.within(r + FAR + leafy, &p, &mut leaves_here);
            others.clear();
            let reach = cosh(r + FAR);
            others.extend(fruits.iter().filter(|f| -mdot(&f.0, &p) < reach));
            taken_here.clear();
            let here = |x: &(&(V4, f64), &f64)| -mdot(&x.0 .0, &p) < *x.1;
            taken_here.extend(taken.iter().zip(&far_from).filter(here).map(|x| *x.0));
            let nearest = |q: &V4| {
                let far = |x: &&V4| -mdot(q, x);
                *pts.iter().min_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
            };
            let t = toward(&p, &pts[k + 1]);
            for _ in 0..TRIES {
                let b = bunch(&p, r, &t, nearest, dice);
                let free = b.fruits().iter().enumerate().all(|(i, (c, r))| {
                    wood_here.iter().all(|w| clear(c, &w.0, w.1 + 1.3 * r))
                        && leaves_here.iter().all(|b| clear(c, &b.0, 0.85 * b.1 + r))
                        && others
                            .iter()
                            .chain(&b.fruits()[..i])
                            .all(|f| clear(c, &f.0, f.1 + 1.02 * r))
                });
                if !free {
                    continue;
                }
                // nor may the new wood go through another's fruit, or through one of its own
                // that doesn't hang on it
                let limbs = b.wood();
                let new = || limbs.iter().flat_map(|l| filled(l, 4));
                let ripe = b.fruits().iter().map(|f| (f.0, 1.03 * f.1));
                let free = |w: (V4, f64)| taken_here.iter().all(|x| clear(&x.0, &w.0, x.1 + w.1));
                if !new().chain(ripe).all(free) {
                    continue;
                }
                let own = b.fruits().iter().enumerate().all(|(i, f)| {
                    let rest = limbs.iter().enumerate().filter(|l| l.0 != i + 1);
                    rest.flat_map(|l| filled(l.1, 4))
                        .all(|w| clear(&f.0, &w.0, w.1 + 1.03 * f.1))
                });
                if own && new().all(|w| others.iter().all(|f| clear(&f.0, &w.0, w.1 + 1.03 * f.1)))
                {
                    wood.add(new());
                    fruits.extend(b.fruits());
                    ways.extend(&b.ways[..b.n]);
                    twigs.extend(limbs);
                    break;
                }
            }
        }
    }
    limbs.append(&mut twigs);
    balls.extend(fruits.iter().zip(ways).map(|(&(c, r), way)| Ball {
        c,
        r,
        kind: BallKind::Fruit,
        hue: dice.next(),
        way,
    }));
}
