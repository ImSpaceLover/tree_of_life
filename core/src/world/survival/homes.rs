//! Homes: where the creatures of the living tree live. Like the growths, they are worked
//! out from the branch and the seed; only who is out, and who was killed when, is
//! remembered.

use super::super::*;
use super::currents::Streams;
use super::growths::{Spot, PATCH_M, REGION, REGROWS};
use crate::rng::hash_n;
use crate::solid::{Capsule, CapsuleKind};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

/// A creature comes out when you are this near its home (m), and is forgotten this far
/// from you.
const WAKES_M: f64 = 42.0;
const GONE_M: f64 = 140.0;
/// None lives nearer than this to where you woke up (m).
const PEACE_M: f64 = 24.0;
/// So many that hurt you are out at the same time at most, and as many that don't. Whoever
/// is farther off than `LEFT_M` makes room for one nearer to you.
const MOST_OUT: usize = 4;
const LEFT_M: f64 = 55.0;
/// The size of a region (m).
const WIDE_M: f64 = PATCH_M * REGION as f64;

/// A region of a branch: which one along it, and which one around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Region {
    pub chain: u64,
    pub along: i32,
    pub side: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Home {
    pub kind: u32,
    pub region: Region,
    /// How far around the branch it is, in whole turns, and how far around the branch goes
    /// there (m).
    turn: f64,
    around: f64,
}

/// Who is out, and until when nobody lives there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tenant {
    pub out: Option<Entity>,
    pub back: u64,
}

impl Tenant {
    /// As a save keeps it: whoever was just killed is no longer out.
    pub(in crate::world) fn saved(self, engine: &Engine) -> Tenant {
        match self.out {
            Some(e) if !engine.store.alive(e) => Tenant {
                out: None,
                back: engine.now + REGROWS,
            },
            _ => self,
        }
    }
}

impl Home {
    /// Whether a patch is part of its surroundings.
    pub fn near(&self, s: &Spot) -> bool {
        let ring = self.region.along * REGION + REGION / 2;
        let n = (self.around / PATCH_M).round().max(3.0);
        let off = ((s.side as f64 + 0.5) / n - self.turn + 1.5).rem_euclid(1.0) - 0.5;
        ((s.ring - ring) as f64 * PATCH_M).hypot(off * self.around) < 15.0
    }
}

/// The branches of a place and the light on them, in one chart.
pub(super) struct Limbs<'a> {
    pub caps: &'a [Capsule],
    /// See `World::light_at`.
    pub light: &'a (dyn Fn(&V4) -> (V4, f64) + 'a),
    pub streams: &'a Streams,
    pub seed: u32,
    pub r_m: f64,
}

impl Limbs<'_> {
    /// How far along its branch (R) the middle of a region is.
    fn middle(&self, along: i32) -> f64 {
        (along as f64 + 0.5) * WIDE_M / self.r_m
    }

    /// The home in the region that a patch is in.
    fn of(&self, s: &Spot) -> Option<Home> {
        let along = s.ring.div_euclid(REGION);
        let mid = self.middle(along);
        let mut all = self.caps.iter().filter(|c| c.chain == s.chain);
        let cap = all.find(|c| (c.s0..c.s0 + c.len).contains(&mid))?;
        let round = |r: f64| (TAU * r * self.r_m / WIDE_M).round().max(1.0);
        let r = cap.radius_at(mid - cap.s0);
        let turns = (TAU * r * self.r_m / PATCH_M).round().max(3.0);
        let side = (((s.side as f64 + 0.5) / turns).rem_euclid(1.0) * round(r)) as i32;
        self.home(cap, along, side)
    }

    /// Where on the round shape of the branch it is, and the way out from there.
    fn at(&self, c: &Capsule, h: &Home) -> (V4, V4) {
        let t = self.middle(h.region.along) - c.s0;
        let q = exp_map(&c.a, &c.t0, t);
        let th = h.turn * TAU;
        let out = lin(&c.n0, th.cos(), &c.m0, th.sin());
        let p = exp_map(&q, &out, c.radius_at(t));
        (p, scale(&toward(&p, &q), -1.0))
    }

    fn home(&self, c: &Capsule, along: i32, side: i32) -> Option<Home> {
        let region = Region {
            chain: c.chain,
            along,
            side,
        };
        let dice = |n: i64| {
            let xs = [region.chain as i64, along as i64, side as i64, n];
            hash_n(self.seed ^ 0x401e_5000, &xs) as f64 / u32::MAX as f64
        };
        let r = c.radius_at(self.middle(along) - c.s0) * self.r_m;
        let around = TAU * r;
        let regions = (around / WIDE_M).round().max(1.0);
        let turn = (side as f64 + 0.2 + 0.6 * dice(1)) / regions;
        let mut home = Home {
            kind: KIND_THREADLING,
            region,
            turn,
            around,
        };
        let (p, up) = self.at(c, &home);
        let (from, light) = (self.light)(&p);
        let faces = mdot(&up, &from) / (light + 0.05);
        // the mayfly sits where a current comes out or goes in
        let flow = self.streams.near(&p).map_or(f64::MAX, |f| f.off);
        if flow < 75.0 && dice(20) < 0.5 {
            home.kind = KIND_MAYFLY;
            return Some(home);
        }
        // Preserve current outlets. Reuse the region seed for every query,
        // including growth generation, loading and the live spawn pass.
        if let Some(id) = crate::world::mods::active().and_then(|r| r.tenant(dice(21))) {
            home.kind = id;
            return Some(home);
        }
        // whoever fits here, one after the other
        let sifts = light > 0.3 || flow < 120.0;
        let kinds = [
            (KIND_FEEDER, if sifts { 0.45 } else { 0.06 }),
            (KIND_WEAVER, if r < 90.0 { 0.4 } else { 0.05 }),
            (KIND_CENTIPEDE, if faces < -0.2 { 0.4 } else { 0.08 }),
            (KIND_BEETLE, if faces.abs() < 0.45 { 0.22 } else { 0.05 }),
            (KIND_THREADLING, 0.6),
        ];
        let mut kinds = kinds.iter().enumerate();
        home.kind = kinds.find(|(i, k)| dice(10 + *i as i64) < k.1)?.1 .0;
        Some(home)
    }

    /// Every home within `far` (m) of `here`, and where it is, a little above the bark.
    pub fn near(&self, here: &V4, far: f64) -> Vec<(Home, V4)> {
        let r_m = self.r_m;
        let mut out = vec![];
        for c in self.caps.iter().filter(|c| c.kind == CapsuleKind::Tube) {
            let (d, _, _) = c.closest(here);
            if (d - c.r0.max(c.r1)) * r_m > far {
                continue;
            }
            let step = WIDE_M / r_m;
            let first = (c.s0 / step - 0.5).ceil() as i32;
            let end = ((c.s0 + c.len) / step - 0.5).ceil() as i32;
            for along in first..end {
                let r = c.radius_at(self.middle(along) - c.s0);
                let regions = (TAU * r * r_m / WIDE_M).round().max(1.0) as i32;
                let at = mdot(here, &c.m0).atan2(mdot(here, &c.n0)) / TAU;
                let wide = (far / (r * r_m) / TAU * 1.5).min(0.5);
                let from = ((at - wide) * regions as f64).floor() as i32;
                let most = ((2.0 * wide * regions as f64).ceil() as i32 + 1).min(regions);
                for k in from..from + most {
                    let Some(h) = self.home(c, along, k.rem_euclid(regions)) else {
                        continue;
                    };
                    let (p, up) = self.at(c, &h);
                    if hdist(&p, here) * r_m < far {
                        out.push((h, exp_map(&p, &up, 2.0 / r_m)));
                    }
                }
            }
        }
        out
    }
}

impl World {
    /// Do something with the branches around you, in the chart of `snap.center`.
    fn on_limbs<T>(&self, f: impl FnOnce(&Limbs<'_>) -> T) -> T {
        let light = |p: &V4| {
            // not a place to stand on: it may be in another cell
            let mut at = Position::new(self.snap.center, *p);
            at.rechart();
            let (v, all) = self.light_at(&at);
            (chart_map(at.cell, self.snap.center).apply(&v), all)
        };
        let streams = self.streams();
        f(&Limbs {
            streams: &streams,
            caps: &self.snap.gravity,
            light: &light,
            seed: self.params.seed,
            r_m: self.params.r_meters,
        })
    }

    pub(super) fn home_of(&self, s: &Spot) -> Option<Home> {
        self.on_limbs(|l| l.of(s))
    }

    /// Every home within `far` (m) of `you`, with where about it is.
    pub(super) fn homes_near(&self, you: &Position, far: f64) -> Vec<(Home, Position)> {
        let here = you.in_chart(self.snap.center);
        let all = self.on_limbs(|l| l.near(&here, far));
        let place = |p: V4| {
            let mut at = Position::new(self.snap.center, p);
            at.rechart();
            at
        };
        all.into_iter().map(|(h, p)| (h, place(p))).collect()
    }

    /// You are back from the dead: nobody waits for you there.
    pub(super) fn send_home(&mut self, homes: &mut BTreeMap<Region, Tenant>) {
        const CLEAR_M: f64 = 45.0;
        let you = self.body_pos();
        let r_m = self.params.r_meters;
        let store = &self.engine.store;
        let here = |t: &Tenant| {
            let at = t.out.and_then(|e| store.pos(e));
            at.is_some_and(|p| p.dist(&you) * r_m < CLEAR_M)
        };
        let all = homes.iter().filter(|h| here(h.1));
        let all: Vec<Region> = all.map(|h| *h.0).collect();
        for r in all {
            if let Some(e) = homes.remove(&r).and_then(|t| t.out) {
                self.remove_creature(e);
            }
        }
    }

    /// Whether one more may come out, harmless or not.
    fn make_room(&mut self, homes: &mut BTreeMap<Region, Tenant>, harmless: bool) -> bool {
        let you = self.body_pos();
        let r_m = self.params.r_meters;
        let store = &self.engine.store;
        let like = |t: &Tenant| {
            let e = t.out?;
            (Kind::of(store.kind(e)?)?.is_harmless() == harmless).then_some(())?;
            Some(store.pos(e)?.dist(&you) * r_m)
        };
        let out: Vec<(Region, f64)> = homes
            .iter()
            .filter_map(|(r, t)| Some((*r, like(t)?)))
            .collect();
        if out.len() < MOST_OUT {
            return true;
        }
        let far = out.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        let Some(&(r, _)) = far.filter(|f| f.1 > LEFT_M) else {
            return false;
        };
        if let Some(e) = homes.remove(&r).and_then(|t| t.out) {
            self.remove_creature(e);
        }
        true
    }

    /// Now and then: let out who lives near you, and take in who is far away.
    pub(super) fn tend_homes(&mut self, homes: &mut BTreeMap<Region, Tenant>) {
        let now = self.engine.now;
        let store = &self.engine.store;
        for t in homes.values_mut() {
            if t.out.is_some_and(|e| !store.alive(e)) {
                *t = Tenant {
                    out: None,
                    back: now + REGROWS,
                };
            }
        }
        homes.retain(|_, t| t.out.is_some() || t.back > now);
        if !now.is_multiple_of(30) || !self.snap.complete || self.is_dead() {
            return;
        }
        let r_m = self.params.r_meters;
        let you = self.body_pos();
        let mut home = vec![];
        for (r, t) in homes.iter() {
            let at = t.out.and_then(|e| self.engine.store.pos(e));
            if at.is_some_and(|p| p.dist(&you) * r_m > GONE_M) {
                home.push(*r);
            }
        }
        for r in home {
            if let Some(e) = homes.remove(&r).and_then(|t| t.out) {
                self.remove_creature(e);
            }
        }
        let woke = Position::new(self.player.home.0, self.player.home.1);
        for (h, at) in self.homes_near(&you, WAKES_M) {
            if homes.contains_key(&h.region) {
                continue;
            }
            // nobody appears before your eyes or where you woke up
            if at.dist(&woke) * r_m < PEACE_M || at.dist(&you) * r_m < 12.0 {
                continue;
            }
            let up = scale(&Ground(self.field()).gravity(&at), -1.0);
            if mdot(&up, &up) < 1e-24 {
                continue;
            }
            let ahead = complete_basis(&at.p, &[])[0];
            let f = LocalFrame::upright(at, &up, &ahead, r_m);
            let Some(f) = placing::stand_on(&Ground(self.field()), &f) else {
                continue;
            };
            let at = f.anchor.pos();
            let harmless = Kind::of(h.kind).is_some_and(|k| k.is_harmless());
            if self.heat(&at) > 0.0 || !self.make_room(homes, harmless) {
                continue;
            }
            let e = self.engine.store.spawn(h.kind, at);
            self.engine.spatial.insert(e, at);
            self.engine.bus.push(Event::Spawned { e });
            homes.insert(
                h.region,
                Tenant {
                    out: Some(e),
                    back: 0,
                },
            );
        }
    }
}
