//! Where you wake up: a place on the first tree that has what the first hours need. It is
//! searched for, so every seed has one: bare bark, dense moss a few steps ahead, the light
//! of a fruit, and another branch across a gap that a bridge or two can cross. It is a short
//! way from where the current leaves the trunk.

use super::super::*;
use super::currents::{currents_in, Streams};
use super::growths::{
    Growth, OnBranch, Patch, AMBER, BAST, FERN, KNOWN_M, LEAF, PREFABS, RESIN, SHELL, SPLINTER,
    SPLINTERS, TWIG,
};
use super::homes::Limbs;
use super::Survival;
use crate::fruits::is_ripe;
use crate::rng::Rng;
use crate::solid::{Ball, Capsule, CapsuleKind, Solid};
use crate::tree::{generate, v3, version_of};
use rayon::prelude::*;
use std::f64::consts::TAU;

/// The branch you wake up on is so thick (m, the radius), and so is the one across.
const LIMB_M: (f64, f64) = (34.0, 260.0);
const OTHER_M: (f64, f64) = (12.0, 90.0);
/// The gap between them (m), and how far from it you wake up.
const GAP_M: (f64, f64) = (7.0, 24.0);
const FROM_GAP_M: (f64, f64) = (28.0, 75.0);
/// How far it is from the middle of the trunk (m), and at least from what burns.
const FROM_ROOT_M: (f64, f64) = (500.0, 1000.0);
const FROM_HEAT_M: f64 = 45.0;
/// And from a current: its place is for you to find.
const FROM_FLOW_M: f64 = 150.0;
/// So many gaps are looked at closely.
const GAPS: usize = 220;

/// A gap: from the bark of one branch straight to the bark of another.
struct Gap<'a> {
    cap: &'a Capsule,
    /// How far along the capsule, and how far around it.
    t: f64,
    th: f64,
    over: V4,
}

/// Where to wake up, in the chart of the tree's slot.
#[derive(Clone, Copy, Debug)]
struct Found {
    at: V4,
    up: V4,
    ahead: V4,
    score: f64,
}

fn gaps<'a>(s: &'a Solid, r_m: f64) -> Vec<Gap<'a>> {
    let within = |r: f64, m: (f64, f64)| (m.0..m.1).contains(&(r * r_m));
    let wide = |c: &&Capsule| c.kind == CapsuleKind::Tube;
    let near = s.caps.iter().filter(wide);
    let near = near.filter(|c| within(c.r0, LIMB_M) && within(c.r1, LIMB_M));
    let others: Vec<(&Capsule, V4)> = (s.caps.iter().filter(wide))
        .filter(|c| within(c.r0.max(c.r1), OTHER_M))
        .map(|c| (c, exp_map(&c.a, &c.t0, 0.5 * c.len)))
        .collect();
    let near: Vec<&Capsule> = near.collect();
    let from = |c: &&'a Capsule| {
        let c = *c;
        let mut out = vec![];
        let mid = exp_map(&c.a, &c.t0, 0.5 * c.len);
        for (o, there) in &others {
            if o.chain == c.chain {
                continue;
            }
            let most = 0.5 * (c.len + o.len) + c.r0.max(c.r1) + o.r0.max(o.r1) + GAP_M.1 / r_m;
            if -mdot(&mid, there) > most.cosh() {
                continue;
            }
            let most = 0.5 * o.len + o.r0.max(o.r1) + GAP_M.1 / r_m;
            let (d, t, _) = c.closest(there);
            if d - c.radius_at(t) > most {
                continue;
            }
            // the nearest points of the two, by turns
            let mut q = *there;
            let mut t = 0.0;
            for _ in 0..6 {
                let (_, s, p) = c.closest(&q);
                (t, q) = (s, o.closest(&p).2);
            }
            let (d, _, _) = c.closest(&q);
            let (_, u, _) = o.closest(&exp_map(&c.a, &c.t0, t));
            let gap = (d - c.radius_at(t) - o.radius_at(u)) * r_m;
            if within(gap / r_m, GAP_M) && t > 0.0 && t < c.len {
                let th = mdot(&q, &c.m0).atan2(mdot(&q, &c.n0));
                out.push(Gap {
                    cap: c,
                    t,
                    th,
                    over: q,
                });
            }
        }
        out
    };
    near.par_iter().map(from).flatten_iter().collect()
}

/// How good it is to wake up at a place, and which way you should look.
fn judge(s: &Solid, limbs: &Limbs<'_>, on: &OnBranch<'_>, gap: &Gap<'_>) -> Option<Found> {
    let r_m = limbs.r_m;
    let (q, out) = on.out();
    let at = exp_map(&q, &out, on.radius());
    if limbs.streams.near(&at).is_some_and(|f| f.off < FROM_FLOW_M) {
        return None;
    }
    let light = (limbs.light)(&at);
    let here = on.zone(r_m, &light, limbs.streams);
    if here.moss > -0.12 || !(0.12..1.2).contains(&here.light) || here.lichen > 0.25 {
        return None;
    }
    let burns = |b: &Ball| is_ripe(b.kind) && (hdist(&b.c, &at) - b.r) * r_m < FROM_HEAT_M;
    if s.balls.iter().any(burns) {
        return None;
    }
    let up = scale(&toward(&at, &q), -1.0);
    // nothing else grows out of the bark here, and it isn't a hollow or a lump
    let eye = exp_map(&at, &up, 2.0 / r_m);
    let crowded = |c: &Capsule| {
        let mid = exp_map(&c.a, &c.t0, 0.5 * c.len);
        let most = 0.5 * c.len + c.r0.max(c.r1) + 14.0 / r_m;
        c.chain != on.cap.chain && -mdot(&mid, &eye) < most.cosh() && {
            let (d, t, _) = c.closest(&eye);
            (d - c.radius_at(t)) * r_m < 12.0
        }
    };
    if s.caps.iter().any(crowded) || s.features.iter().any(|f| f.near(&eye, 16.0 / r_m)) {
        return None;
    }
    // where the moss is dense, 8 to 30 m from here
    let r = on.radius();
    let mut best: Option<(f64, V4)> = None;
    for k in 0..12 {
        let a = k as f64 * TAU / 12.0;
        let (mut moss, mut bare, mut path) = (0.0, 0.0f64, 99.0f64);
        for m in [4.0, 8.0, 12.0, 17.0, 22.0, 28.0] {
            let to = OnBranch {
                cap: on.cap,
                t: on.t + m * a.cos() / r_m,
                th: on.th + m * a.sin() / (r * r_m),
            };
            let (q, out) = to.out();
            let p = exp_map(&q, &out, to.radius());
            let z = to.zone(r_m, &(limbs.light)(&p), limbs.streams);
            if m < 8.0 {
                bare = z.moss;
            } else {
                moss += (z.moss * 4.0).clamp(-0.5, 1.0);
                if z.moss > 0.0 {
                    path = path.min(z.path);
                }
            }
        }
        let score = moss - (bare * 4.0).max(0.0) - 0.12 * (path - 3.0).max(0.0);
        if best.is_none_or(|b| score > b.0) {
            let to = OnBranch {
                cap: on.cap,
                t: on.t + 10.0 * a.cos() / r_m,
                th: on.th + 10.0 * a.sin() / (r * r_m),
            };
            let (q, out) = to.out();
            best = Some((score, exp_map(&q, &out, to.radius())));
        }
    }
    let (moss, to) = best?;
    if moss < 2.2 {
        return None;
    }
    let ahead = snorm(&orth_to(&toward(&at, &to), &up));
    // a fruit beyond the moss, above the horizon of the branch
    let fruit = |b: &Ball| {
        let d = hdist(&b.c, &at);
        if !is_ripe(b.kind) || d * r_m > 420.0 {
            return 0.0;
        }
        let way = toward(&at, &b.c);
        let (front, high) = (mdot(&way, &ahead), mdot(&way, &up));
        if high < 0.05 || front < 0.2 {
            return 0.0;
        }
        front * (1.0 - high * 0.5) * (1.0 - d * r_m / 420.0).max(0.2)
    };
    let shown = s.balls.iter().map(fruit).fold(0.0, f64::max);
    // and one near enough to get to
    let fruits = s.balls.iter().filter(|b| is_ripe(b.kind));
    let near = fruits.map(|b| -mdot(&b.c, &at)).fold(f64::MAX, f64::min);
    let near = near.max(1.0).acosh() * r_m;
    // dark, but not black
    let mut score = moss - 4.0 * (here.light - 0.5).max(0.0)
        + 3.0 * shown
        + 6.0 * (1.0 - near / 500.0).clamp(-1.0, 0.8);
    // who lives near: the weaver across the gap, and one of every kind
    let homes = limbs.near(&at, 130.0);
    for k in [
        KIND_THREADLING,
        KIND_CENTIPEDE,
        KIND_BEETLE,
        KIND_FEEDER,
        KIND_WEAVER,
    ] {
        score += 0.9 * homes.iter().any(|h| h.0.kind == k) as u8 as f64;
    }
    let across = |h: &(super::homes::Home, V4)| {
        h.0.kind == KIND_WEAVER
            && h.0.region.chain != on.cap.chain
            && hdist(&h.1, &gap.over) * r_m < 60.0
    };
    score += 2.5 * homes.iter().any(across) as u8 as f64;
    Some(Found {
        at,
        up,
        ahead,
        score,
    })
}

/// The best place of the tree in `slot`. None if nothing there is good enough.
fn search(params: &WorldParams, slot: Cell) -> Option<Found> {
    let r_m = params.r_meters;
    let s = generate(params, slot);
    let root = Position::new(slot, s.root);
    let streams = &Streams::new(&currents_in(params, &root, 2.0 * FROM_ROOT_M.1), slot, r_m);
    let mut gaps = gaps(&s, r_m);
    if version_of(params, slot) == v3::VERSION {
        let away = |g: &Gap<'_>| hdist(&g.over, &s.root) * r_m;
        gaps.retain(|g| (FROM_ROOT_M.0..FROM_ROOT_M.1).contains(&away(g)));
    }
    // not only those of the first branches
    let mut dice = Rng::new(params.seed ^ 0x57a2_70f0);
    let mut some = vec![];
    while some.len() < GAPS && !gaps.is_empty() {
        let i = (dice.next() * gaps.len() as f64) as usize % gaps.len();
        some.push((some.len(), gaps.swap_remove(i)));
    }
    let look = |(i, g): &(usize, Gap<'_>)| {
        let mut dice = Rng::new(params.seed ^ 0x57a2_70f1 ^ (*i as u32) << 8);
        let light = |p: &V4| s.shine.at(p);
        let limbs = Limbs {
            caps: &s.caps,
            light: &light,
            streams,
            seed: params.seed,
            r_m,
        };
        let mut best: Option<Found> = None;
        for _ in 0..14 {
            let (a, m) = (dice.range(0.0, TAU), dice.range(FROM_GAP_M.0, FROM_GAP_M.1));
            let on = OnBranch {
                cap: g.cap,
                t: g.t + m * a.cos() / r_m,
                th: g.th + m * a.sin() / (g.cap.radius_at(g.t) * r_m),
            };
            if !(0.0..g.cap.len).contains(&on.t) {
                continue;
            }
            if let Some(f) = judge(&s, &limbs, &on, g) {
                if best.is_none_or(|b| f.score > b.score) {
                    best = Some(f);
                }
            }
        }
        best.map(|f| (f, *i))
    };
    // the first of the best, whichever thread is faster
    let best = some.par_iter().filter_map(look).max_by(|a, b| {
        let by = a.0.score.total_cmp(&b.0.score);
        by.then(b.1.cmp(&a.1))
    });
    best.map(|b| b.0)
}

impl World {
    /// Where you wake up in a living tree.
    pub(in crate::world) fn wake_place(&self, params: &WorldParams) -> Option<(Cell, M4)> {
        let slot = spawn_slot();
        let f = search(params, slot)?;
        let high = 1.8 / params.r_meters;
        Some((slot, standing(&f.at, &f.up, &f.ahead, high)))
    }

    pub(super) fn settle_at_start(&mut self) {
        if self.params.test == TestWorld::Default {
            self.start_over();
            self.wait_for_ground(Duration::from_secs(30));
        }
    }

    /// Lay out what is at your feet when you wake up, as soon as you stand there.
    pub(super) fn set_out_start(&self, s: &mut Survival) {
        if s.woke.is_none() && self.player.grounded {
            s.woke = self.stand_ahead(0.0, 0.0).map(|f| f.anchor);
            s.growths.forget();
        }
        let Some(woke) = s.woke else { return };
        s.growths.kept_free = Some(woke.pos());
        let r_m = self.params.r_meters;
        let far = woke.pos().dist(&self.body_pos()) * r_m > KNOWN_M;
        if far || s.growths.arranged() || !self.snap.complete {
            return;
        }
        let f = LocalFrame::new(woke, r_m);
        let rest: Vec<_> = GROUP.iter().map(|g| [g.2, 0.0, -g.1]).collect();
        let mut growths = vec![];
        for (i, (g, at)) in GROUP.iter().zip(self.feet(&f, &rest, 3.0, 5.0)).enumerate() {
            let Some(at) = at else { continue };
            let mut spot = f;
            spot.step(at);
            let Some(mut spot) = self.stand(&spot) else {
                continue;
            };
            spot.turn(g.4);
            if g.0 == LEAF {
                // fallen over the shell
                spot.step([0.0, 0.42, 0.0]);
            }
            growths.push(Growth {
                what: g.0,
                model: PREFABS[g.0 as usize].models[0],
                index: i as u8,
                size: g.3,
                frame: spot.anchor,
            });
        }
        let at = woke.pos();
        s.growths.arrange(Patch {
            at,
            light: self.light_at(&at),
            open: self.openness(&at),
            growths,
        });
    }
}

/// What is at your feet when you wake up: metres ahead and to the right, size and turn.
const GROUP: &[(u8, f64, f64, f32, f64)] = &[
    // pale splinters out of a crack, a fern between them
    (SPLINTER, 2.9, -1.2, 1.15, 0.3),
    (SPLINTER, 3.35, -1.65, 0.85, 1.9),
    (SPLINTER, 3.6, -0.95, 0.7, 4.0),
    (FERN, 3.2, -1.3, 0.9, 0.8),
    (SPLINTERS, 2.6, -1.6, 1.1, 0.4),
    // amber in a groove
    (AMBER, 2.5, 1.35, 1.0, 0.0),
    (AMBER, 2.95, 1.6, 0.8, 2.0),
    (AMBER, 3.4, 1.5, 0.9, 4.1),
    (RESIN, 3.2, 2.2, 0.9, 1.0),
    (RESIN, 3.9, 2.1, 0.7, 3.0),
    // a shell under a leaf
    (SHELL, 5.0, 0.5, 1.0, 0.7),
    (LEAF, 5.0, 0.45, 2.6, 2.1),
    // enough for the first station
    (TWIG, 4.4, -2.6, 1.1, 1.2),
    (TWIG, 1.9, -2.5, 0.9, 5.0),
    (TWIG, 5.3, 2.6, 1.0, 2.6),
    (BAST, 4.2, 3.0, 1.0, 0.5),
    (BAST, 1.7, 2.8, 0.9, 3.3),
];
