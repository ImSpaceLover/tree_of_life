//! Generator 1: the first tree rules (turtle growth, branching and foliage).
//!
//! **Frozen.** Saved worlds stand on what this makes, down to the millimetre, so nothing
//! in here may change, whatever other versions do. `tests/golden.rs` guards it. New rules
//! are a new version beside this one.

use super::Growth;
use crate::lorentz::*;
use crate::params::{Rules, SLOT_MARGIN, SOLID_REACH};
use crate::rng::{hash_n, Rng};
use crate::shine::MOON;
use crate::solid::{spawn_slot, Ball, BallKind, Grain};
use crate::tiling::*;

/// Mixed into every seed.
pub const VERSION: i64 = 1;

/// Step length of the turtle.
const STEP: f64 = 0.2;
/// Turning rate range (radians per R).
const CURVATURE: (f64, f64) = (0.2, 0.55);
/// Pull toward the light (the ideal point the sky glows from), per R.
const TROPISM: f64 = 0.1;
/// Fork spacing in R at branching 0 / 1 (randomized ±60%).
const FORK_SPACING: (f64, f64) = (2.2, 0.8);
/// Side-branch angle range (radians).
const FORK_ANGLE: (f64, f64) = (0.5, 0.95);
/// Fraction of the cross-section that goes to the side branch.
const SIDE_FRACTION: (f64, f64) = (0.2, 0.5);
/// Pipe-model exponent: r^e = Σ rᵢ^e.
const PIPE_EXPONENT: f64 = 2.5;
/// Length of each of the two main limbs (R).
const LIMB_LENGTH: (f64, f64) = (6.0, 10.0);
/// Radius multiplier over one limb length, excluding forks.
const TAPER: f64 = 0.5;
/// Smallest radius before a branch ends.
const MIN_RADIUS: f64 = 0.012;
/// Side branches of side branches of ... no deeper than this.
const MAX_DEPTH: u32 = 5;
/// Steps a whole tree may take.
const MAX_NODES: usize = 9000;
/// Distance from the reach/slot boundary where limbs start to turn back and taper out.
const BOUNDARY_SOFT: f64 = 1.2;
/// Leaf clump size at branch tips.
const TIP_CLUMP: (f64, f64) = (0.12, 0.22);
/// How far outside its slot, and how far from its root, a tree may grow; and the lowest
/// `w` inside a slot. Versions share the first two as limits (see [`crate::params`]), but
/// this one's trees must not follow if those ever move.
const MARGIN: f64 = 1.2;
const REACH: f64 = 4.0;
const SLOT_BOTTOM: f64 = 1.0 / 64.0;
const _: () = assert!(MARGIN <= SLOT_MARGIN && REACH <= SOLID_REACH);

/// The first throws of a slot's dice. Every later version uses these too.
pub struct Seed {
    pub slot: Cell,
    /// Decide where in the slot the tree is rooted.
    pub at: [f64; 3],
    /// Decides whether there is a tree.
    pub roll: f64,
}

impl Seed {
    pub fn of(seed: u32, slot: Cell) -> Seed {
        let mut r = Rng::new(hash_n(seed, &[slot.i, slot.j, slot.k, 991, VERSION]));
        let at = [r.next(), r.next(), r.next()];
        let roll = r.next();
        Seed { slot, at, roll }
    }

    /// Where the tree is rooted.
    pub fn root(&self) -> V4 {
        let [x, y, z] = self.at;
        to_h(0.25 + 0.5 * x, 0.25 + 0.5 * y, (1.0 / 32.0) * 6f64.powf(z))
    }

    /// Whether the slot has a tree.
    pub fn grows(&self, rules: &Rules) -> bool {
        self.slot == spawn_slot() || self.roll < rules.density
    }
}

/// The dice everything else about a slot's tree is thrown with, and its tint, which is
/// the first throw.
pub(crate) fn dice(seed: u32, slot: Cell) -> (Rng, f64) {
    let mut rng = Rng::new(hash_n(seed, &[slot.i, slot.j, slot.k, 65, VERSION]));
    let tint = rng.range(0.9, 1.1);
    (rng, tint)
}

fn rand_tan(p: &V4, r: &mut Rng) -> V4 {
    snorm(&tangent_at(
        p,
        &[r.next() - 0.5, r.next() - 0.5, r.next() - 0.5, 0.0],
    ))
}
/// Distance (R) a point may still go before leaving the tree's allowed region.
fn budget(root: &V4, p: &V4) -> f64 {
    let slot = MARGIN - box_dist(to_half(p), 0.0, 0.0, 1.0, SLOT_BOTTOM, 2.0);
    let reach = REACH - hdist(root, p);
    slot.min(reach)
}

struct Grow<'a> {
    rules: &'a Rules,
    rng: Rng,
    root: V4,
    chains: Vec<(Vec<V4>, Vec<f64>)>,
    balls: Vec<Ball>,
    nodes: usize,
    queue: std::collections::VecDeque<(V4, V4, f64, u32, f64)>,
}

impl<'a> Grow<'a> {
    fn clump(&mut self, p: &V4, size: f64) {
        let n = 2 + (2.0 * self.rules.foliage).round() as usize;
        for _ in 0..n {
            let dir = rand_tan(p, &mut self.rng);
            let c = exp_map(p, &dir, size * (0.3 + 0.9 * self.rng.next()));
            let kind = if self.rng.next() < 0.04 {
                BallKind::Spore
            } else {
                BallKind::Leaf
            };
            let r = size * (0.45 + 0.55 * self.rng.next());
            let hue = self.rng.next();
            self.balls.push(Ball {
                c,
                r,
                kind,
                hue,
                way: [0.0; 4],
            });
        }
    }

    /// Grow one branch from `p` along `t`. Side branches are queued.
    fn grow(
        &mut self,
        mut p: V4,
        mut t: V4,
        mut r: f64,
        depth: u32,
        len: f64,
        flare: f64,
    ) -> (Vec<V4>, Vec<f64>) {
        let ru = self.rules;
        let ds = STEP;
        let mut pts = vec![p];
        let mut rs = vec![r * flare];
        let [_, mut n1, mut n2] = complete_basis(&p, &[t]);
        let ph: Vec<f64> = (0..4)
            .map(|_| self.rng.next() * std::f64::consts::TAU)
            .collect();
        let f = [
            self.rng.range(0.5, 1.2),
            self.rng.range(1.6, 3.0),
            self.rng.range(0.5, 1.2),
            self.rng.range(1.6, 3.0),
        ];
        let curv = self.rng.range(CURVATURE.0, CURVATURE.1);
        let spacing = FORK_SPACING.0 + (FORK_SPACING.1 - FORK_SPACING.0) * ru.branching;
        let decay = TAPER.powf(ds / len);
        let mut s = 0.0;
        let mut next = spacing * self.rng.range(0.6, 1.6) * if depth > 0 { 0.5 } else { 0.8 };
        let mut az = self.rng.next() * std::f64::consts::TAU;
        let soft = BOUNDARY_SOFT;
        let mut ended_by_boundary = false;
        while s < len && self.nodes < MAX_NODES {
            let yaw = curv * ((s * f[0] + ph[0]).sin() + 0.6 * (s * f[1] + ph[1]).sin());
            let pit = curv * ((s * f[2] + ph[2]).sin() + 0.6 * (s * f[3] + ph[3]).sin());
            let mut nt = lin(&lin(&t, 1.0, &n1, yaw * ds), 1.0, &n2, pit * ds);
            nt = lin(&nt, 1.0, &toward(&p, &LIGHT), TROPISM * ds);
            // Fix for blunt ends: near the edge of the allowed region, turn back toward
            // the root and taper out quickly, so limbs end as thin tips.
            let b = budget(&self.root, &p);
            let edge = ((soft - b) / soft).clamp(0.0, 1.0);
            if edge > 0.0 {
                nt = lin(&nt, 1.0, &toward(&p, &self.root), 1.5 * edge * ds);
            }
            t = snorm(&tangent_at(&p, &nt));
            n1 = snorm(&orth_to(&tangent_at(&p, &n1), &t));
            n2 = snorm(&orth_to(&orth_to(&tangent_at(&p, &n2), &t), &n1));
            let (cs, sn) = (ds.cosh(), ds.sinh());
            let p2 = lin(&p, cs, &t, sn);
            t = lin(&p, sn, &t, cs);
            p = p2;
            r *= decay * (1.0 - 0.35 * edge);
            s += ds;
            self.nodes += 1;
            pts.push(p);
            rs.push(r);
            if b <= ds {
                ended_by_boundary = true;
                break;
            }
            if r < MIN_RADIUS {
                break;
            }
            if r < 0.05 && self.rng.next() < 0.1 * ru.foliage {
                let sz = self.rng.range(0.07, 0.12);
                self.clump(&p, sz);
            }
            if s >= next && depth < MAX_DEPTH && edge < 0.5 {
                next = s + spacing * self.rng.range(0.6, 1.6);
                let fs = self.rng.range(SIDE_FRACTION.0, SIDE_FRACTION.1);
                let inv = 1.0 / PIPE_EXPONENT;
                let r_side = r * fs.powf(inv);
                r *= (1.0 - fs).powf(inv);
                az += 2.4;
                let a = self.rng.range(FORK_ANGLE.0, FORK_ANGLE.1);
                let radial = lin(&n1, az.cos(), &n2, az.sin());
                let side = snorm(&lin(&t, a.cos(), &radial, a.sin()));
                let side_len = ((len - s) * 0.6
                    + self.rng.range(1.5, 3.5) * (r_side / ru.girth).sqrt())
                .max(1.0);
                self.queue.push_back((p, side, r_side, depth + 1, side_len));
                t = snorm(&tangent_at(&p, &lin(&t, 1.0, &radial, -0.18)));
                n1 = snorm(&orth_to(&tangent_at(&p, &n1), &t));
                n2 = snorm(&orth_to(&orth_to(&tangent_at(&p, &n2), &t), &n1));
            }
        }
        // If the boundary still cut a thick branch, close it with a short, fast taper.
        if ended_by_boundary && r > MIN_RADIUS * 2.0 {
            for _ in 0..3 {
                p = exp_map(&p, &snorm(&tangent_at(&p, &t)), ds * 0.3);
                r *= 0.4;
                pts.push(p);
                rs.push(r);
            }
        }
        if r < 0.07 || depth >= 2 {
            let sz = self.rng.range(TIP_CLUMP.0, TIP_CLUMP.1);
            self.clump(&p, sz);
        }
        (pts, rs)
    }
}

/// Grow the tree of a slot (nothing if the slot has none).
pub fn grow(seed: u32, rules: &Rules, slot: Cell) -> Growth {
    let first = Seed::of(seed, slot);
    let root = first.root();
    let (rng, tint) = dice(seed, slot);
    let mut tree = Growth {
        root,
        grain: Grain::plates(tint),
        pull: 1.0,
        moon: MOON,
        limbs: vec![],
        balls: vec![],
        features: vec![],
        taken: vec![],
        glow: vec![],
        halls: vec![],
    };
    if !first.grows(rules) {
        return tree;
    }
    let ru = rules;
    let mut g = Grow {
        rules: ru,
        rng,
        root,
        chains: vec![],
        balls: vec![],
        nodes: 0,
        queue: Default::default(),
    };
    let axis = rand_tan(&root, &mut g.rng);
    let l1 = g.rng.range(LIMB_LENGTH.0, LIMB_LENGTH.1);
    let l2 = g.rng.range(LIMB_LENGTH.0, LIMB_LENGTH.1);
    let (a_pts, a_rs) = g.grow(root, axis, ru.girth, 0, l1, 1.0);
    let (b_pts, b_rs) = g.grow(root, scale(&axis, -1.0), ru.girth * 0.95, 0, l2, 1.0);
    let mut pts: Vec<V4> = a_pts.iter().rev().cloned().collect();
    pts.extend(b_pts.iter().skip(1));
    let mut rs: Vec<f64> = a_rs.iter().rev().cloned().collect();
    rs.extend(b_rs.iter().skip(1));
    g.chains.push((pts, rs));
    while let Some((p, t, r, depth, len)) = g.queue.pop_front() {
        if g.nodes >= MAX_NODES {
            break;
        }
        let c = g.grow(p, t, r, depth, len, 1.3);
        g.chains.push(c);
    }
    (tree.limbs, tree.balls) = (g.chains, g.balls);
    tree
}
