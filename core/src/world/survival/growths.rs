//! What grows and lies on the bark: every patch of it, about 4 m wide, has growths of its
//! own, worked out from its branch and the seed. They need no memory. Only damage and cuts
//! are remembered until healing or regrowth.

use super::super::*;
use super::currents::{Streams, GREENER};
use crate::bark;
use crate::rng::{hash_n, Rng};
use crate::solid::{Capsule, CapsuleKind};
use h3_engine::query::{dir_of, tangent_of, Probe};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;

/// How long and wide a patch is (m).
pub const PATCH_M: f64 = 4.0;
/// Patches are known this far from you (m), and small things are drawn this near.
pub const KNOWN_M: f64 = 64.0;
pub const NEAR_M: f64 = 26.0;
/// So many patches are worked out in one tick at most.
const A_TICK: usize = 2;
/// What you cut grows back after so many ticks: 20 minutes.
pub const REGROWS: u64 = 20 * 60 * 60;
/// So many patches along a branch and around it share a home (see `homes.rs`).
pub const REGION: i32 = 12;

/// Where a patch is: its branch, and which one it is along that and around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Spot {
    pub chain: u64,
    pub ring: i32,
    pub side: i32,
}

/// What lies where you woke up is a patch of its own, on this chain, and nothing else
/// grows so near to it (m).
pub(super) const START: u64 = u64::MAX;
const FREE_M: f64 = 5.5;
/// How much there is of what lies or grows alone; moss and lichen have their own measure.
const LOOSE: f64 = 0.5;

/// A thing that grows, and what you get for it.
pub struct Prefab {
    pub id: &'static str,
    pub label: &'static str,
    /// Any of these, by chance: files in `godot/models/growths`.
    pub models: &'static [u8],
    pub gives: &'static [(&'static str, u64)],
    /// The middle of it above the ground and how wide it is, at size 1 (m).
    pub middle: f64,
    pub wide: f64,
    /// You can't walk through what is this wide (m). 0: you can.
    pub hard: f64,
    /// Too small to draw from afar.
    pub small: bool,
    /// What it takes to break it.
    pub health: f64,
}

/// The models, in the order that `Prefab::models` counts them in.
pub const MODELS: [&str; 36] = [
    "twig",
    "twig_long",
    "bark_flake",
    "bark_flake_b",
    "bast",
    "heartwood",
    "sapling",
    "resin_drop",
    "amber",
    "sap_blister",
    "mineral",
    "shelf_fungus",
    "moss_bed",
    "moss_bed_b",
    "moss_pad",
    "moss_tuft",
    "moss_stalk",
    "mushrooms",
    "glowcap",
    "fern",
    "lichen",
    "lichen_b",
    "cup_lichen",
    "shell",
    "silk_bundle",
    "d_splinters",
    "d_leaf",
    "d_dirt",
    "d_bark",
    "d_roots",
    "d_leg",
    "d_mushrooms",
    "moss_far",
    "seedling",
    "seedling_b",
    "stuck_seed",
];
/// What stands for a bank of moss far away.
pub const MOSS_FAR: u8 = 32;

macro_rules! prefabs {
    ($($name:ident: $id:literal, $label:literal, $models:expr, $gives:expr,
       $middle:literal, $wide:literal, $hard:literal, $small:literal, $health:literal;)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[repr(u8)]
        enum Index { $($name),* }
        $(pub const $name: u8 = Index::$name as u8;)*
        pub static PREFABS: &[Prefab] = &[$(Prefab {
            id: $id, label: $label, models: &$models, gives: &$gives,
            middle: $middle, wide: $wide, hard: $hard, small: $small, health: $health,
        }),*];
    };
}

prefabs! {
    TWIG: "twig", "Fallen twig", [0, 1], [("wood", 1)], 0.2, 0.9, 0.0, false, 40.0;
    FLAKE: "bark_flake", "Bark flake", [2, 3], [("bark", 1)], 0.2, 0.8, 0.0, false, 20.0;
    BAST: "bast", "Exposed bast", [4], [("fibre", 2)], 0.2, 0.9, 0.0, false, 40.0;
    SPLINTER: "heartwood", "Heartwood splinter", [5], [("heartwood", 1)], 0.7, 0.8, 0.35, false, 120.0;
    SAPLING: "sapling", "Small sapling", [6], [("wood", 3), ("seed", 1)], 0.8, 0.9, 0.2, false, 90.0;
    RESIN: "resin_drop", "Resin droplet", [7], [("resin", 1)], 0.3, 0.7, 0.0, false, 40.0;
    AMBER: "amber", "Amber piece", [8], [("amber", 1)], 0.18, 0.4, 0.0, true, 40.0;
    BLISTER: "sap_blister", "Sap blister", [9], [("sap", 1)], 0.25, 0.8, 0.0, false, 20.0;
    MINERAL: "mineral", "Mineral nodule", [10], [("minerals", 1)], 0.3, 0.7, 0.35, false, 90.0;
    SHELF: "shelf_fungus", "Shelf fungus", [11], [("mushroom", 1)], 0.6, 0.7, 0.25, false, 60.0;
    TUFT: "moss_tuft", "Moss tuft", [15], [("moss", 1)], 0.25, 0.8, 0.0, false, 20.0;
    STALK: "moss_stalk", "Moss stalk", [16], [("spores", 1)], 1.1, 0.9, 0.0, false, 20.0;
    MUSHROOMS: "mushrooms", "Mushroom cluster", [17], [("mushroom", 2)], 0.4, 0.9, 0.0, false, 20.0;
    GLOWCAP: "glowcap", "Glowing mushroom", [18], [("glowcap", 1)], 0.35, 0.8, 0.0, false, 20.0;
    FERN: "fern", "Small fern", [19], [("leaf", 1)], 0.3, 1.0, 0.0, false, 20.0;
    LICHEN: "lichen", "Lichen cluster", [20, 21, 22], [("lichen", 1)], 0.12, 1.5, 0.0, false, 20.0;
    SHELL: "shell", "Shed beetle shell", [23], [("chitin", 2)], 0.3, 1.3, 0.5, false, 60.0;
    COCOON: "silk_bundle", "Silk bundle", [24], [("silk", 2)], 0.5, 1.2, 0.4, false, 60.0;
    SEEDLING: "seedling", "Seedling", [33, 34], [("leaf", 1)], 0.3, 0.7, 0.0, false, 20.0;
    STUCK: "stuck_seed", "Stuck seed", [35], [("seed", 1)], 0.3, 0.6, 0.0, false, 40.0;
    BED: "moss_bed", "", [12, 13], [], 0.4, 3.0, 0.0, false, 0.0;
    PAD: "moss_pad", "", [14], [], 0.15, 1.6, 0.0, false, 0.0;
    SPLINTERS: "d_splinters", "", [25], [], 0.1, 0.6, 0.0, true, 0.0;
    LEAF: "d_leaf", "", [26], [], 0.1, 0.4, 0.0, true, 0.0;
    DIRT: "d_dirt", "", [27], [], 0.1, 0.4, 0.0, true, 0.0;
    CRUMBS: "d_bark", "", [28], [], 0.1, 0.5, 0.0, true, 0.0;
    ROOTS: "d_roots", "", [29], [], 0.1, 0.6, 0.0, true, 0.0;
    LEG: "d_leg", "", [30], [], 0.1, 0.5, 0.0, true, 0.0;
    CAPS: "d_mushrooms", "", [31], [], 0.1, 0.3, 0.0, true, 0.0;
}

/// One thing that grows.
#[derive(Clone, Copy, Debug)]
pub struct Growth {
    /// Which of `PREFABS`, and which of `MODELS`.
    pub what: u8,
    pub model: u8,
    /// Which one it is in its patch: this never changes.
    pub index: u8,
    pub size: f32,
    /// Its foot; y up.
    pub frame: Frame,
}

impl Growth {
    pub fn prefab(&self) -> &'static Prefab {
        &PREFABS[self.what as usize]
    }
}

/// What grows on one patch.
#[derive(Clone, Debug)]
pub struct Patch {
    pub at: Position,
    /// The light of the fruits there (see `World::light_at`), in the chart of `at`, and how
    /// open to the sky it is.
    pub light: (V4, f64),
    pub open: f64,
    pub growths: Vec<Growth>,
}

/// What the bark is like at a place.
#[derive(Clone, Copy, Debug, Default)]
pub struct Zone {
    /// Above 0 there is moss, as it is drawn, and above 0.3 a lot of it.
    pub moss: f64,
    /// The same for lichen.
    pub lichen: f64,
    /// How strong the light of the fruits is.
    pub light: f64,
    /// How far (m) it is from the middle of the path through the moss.
    pub path: f64,
    /// How far down in a crack: 0 on a ridge, 1 at the bottom.
    pub crack: f64,
}

/// Moss and lichen are drawn by the same sums, see `bark_patches` in `hyper.gdshader`: what
/// grows here has to stand in them. So many waves go around a branch. Those as wide as a
/// patch should be (m) make the patches, the narrower ones fray their edges.
const PATCHES: [f64; 8] = [2.0, 5.0, 13.0, 34.0, 89.0, 233.0, 610.0, 1597.0];
const WIDE_M: [f64; 4] = [26.0, 60.0, 170.0, 420.0];
const FRAY_M: [f64; 4] = [1.5, 3.0, 16.0, 30.0];
const FRAY: f64 = 0.07;
/// The thinner a branch, the less grows on it: as much as can on one as thick (radius in m)
/// as the second, next to nothing on one as the first. See `bark_thin` in the shader.
const THIN_M: [f64; 2] = [2.5, 80.0];
const THIN: f64 = 1.3;

/// What a branch of radius `r_m` (m) takes off its moss and lichen.
fn thin(r_m: f64) -> f64 {
    let [least, most] = THIN_M;
    THIN * (1.0 - ((r_m / least).ln() / (most / least).ln()).clamp(0.0, 1.0))
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// High where there is moss, low where there is lichen, `r_m` (m) from the middle.
fn patches(run: f64, th: f64, r_m: f64) -> f64 {
    let wide = |n: f64| TAU * r_m / n;
    let [mut x, mut y] = [run, th];
    for (i, n) in PATCHES.into_iter().enumerate().skip(1) {
        let w = wide(n);
        let [a, b, c, d] = FRAY_M;
        let push = FRAY * smoothstep(a, b, w) * (1.0 - smoothstep(c, d, w)) * TAU / n;
        if push > 0.0 {
            let l = n * x;
            x += push * (n * y + 0.9 * (0.7 * l).sin() + i as f64).sin();
            y += push * (0.9 * l + 0.9 * (0.31 * l).sin()).sin();
        }
    }
    let (mut sum, mut all) = (0.0, 0.0);
    for (i, n) in PATCHES.into_iter().enumerate() {
        let w = wide(n);
        let [a, b, c, d] = WIDE_M;
        let some = if i == 0 { 1.0 } else { smoothstep(a, b, w) };
        let high = some * (1.0 - 0.75 * smoothstep(c, d, w));
        if high <= 0.0 {
            break;
        }
        let i = i as f64;
        let l = n * x;
        let one = (n * y + 1.9 * (0.35 * l + i).sin()).sin();
        let two = (0.6 * l + 1.7 * ((0.5 * n).floor() * y + 2.0 * i).sin()).sin();
        sum += high * one * two;
        all += high * high;
    }
    sum / all.sqrt()
}

/// How far (m) a place `x` along a branch and `turn` around it is from the nearest path.
/// Paths wind along the branch, about 30 m from each other.
fn off_path(x: f64, turn: f64, around: f64) -> f64 {
    let n = (around / 30.0).round().max(1.0);
    let wide = around / n;
    let lane = (turn * n).floor();
    let sway = 5.0 * (x / 13.0 + 2.4 * lane).sin() + 2.0 * (x / 5.1 + lane).sin();
    let off = (turn * n - lane - 0.5) * wide - sway * (wide / 30.0).min(1.0);
    off.abs()
}

/// A place on a branch, before anybody has looked how the ground is there.
pub(super) struct OnBranch<'a> {
    pub(super) cap: &'a Capsule,
    /// How far along the capsule (R).
    pub(super) t: f64,
    /// How far around the branch (radians).
    pub(super) th: f64,
}

impl OnBranch<'_> {
    pub(super) fn radius(&self) -> f64 {
        self.cap.radius_at(self.t)
    }
    /// The point on the axis and the way out from there.
    pub(super) fn out(&self) -> (V4, V4) {
        let c = self.cap;
        let q = exp_map(&c.a, &c.t0, self.t);
        (q, lin(&c.n0, self.th.cos(), &c.m0, self.th.sin()))
    }
    /// The moss, lichen and path there, in the light `light` that comes from `from`, among
    /// these currents.
    pub(super) fn zone(&self, r_m: f64, (from, light): &(V4, f64), flow: &Streams) -> Zone {
        let c = self.cap;
        let (q, out) = self.out();
        let r = self.radius();
        let run = c.run_at((c.s0 + self.t) / c.rref);
        // which way its side of the branch faces
        let there = exp_map(&q, &out, r);
        let p = patches(run, self.th, r * r_m) + GREENER * flow.strong(&there);
        let up = scale(&toward(&there, &q), -1.0);
        let dark = 0.5 - 0.5 * (mdot(&up, from) / (light + 0.05)).clamp(-1.0, 1.0);
        let x = (c.s0 + self.t) * r_m;
        let less = thin(r * r_m);
        Zone {
            moss: p + 1.1 * (dark - 0.5) - 0.08 - less,
            lichen: 1.1 * (0.5 - dark) - p - 0.55 - less + (light - 0.1).min(0.0) * 9.0,
            light: *light,
            path: off_path(x, self.th / TAU, TAU * c.rref * r_m),
            crack: 0.0,
        }
    }
}

/// It begins to heal so many ticks after the last hit, by so much a second.
const HEALS_AFTER: u64 = 300;
const HEALS_S: f64 = 2.0;
/// Hits are remembered for so many ticks, to be shown, and so many at most.
const SHOWN: u64 = 60;
const MOST_SHOWN: usize = 48;

/// What a growth has lost, and when it was last hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hurt {
    pub taken: f64,
    pub at: u64,
}

impl Hurt {
    /// What is still missing at `now`.
    pub fn left(&self, now: u64) -> f64 {
        let alone = now.saturating_sub(self.at + HEALS_AFTER) as f64 * TICK_S;
        (self.taken - HEALS_S * alone).max(0.0)
    }
}

/// Damage to show on a loaded growth, with the time since impact in seconds.
pub struct Wound {
    pub spot: Spot,
    pub index: u8,
    pub model: u8,
    pub share: f32,
    pub since: f32,
}

/// A growth was hit.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub spot: Spot,
    pub index: u8,
    pub at: u64,
    pub broke: bool,
}

/// Everything that grows around you.
#[derive(Default)]
pub struct Growths {
    patches: HashMap<Spot, Option<Patch>>,
    /// What was cut, and the tick when it is there again.
    pub(in crate::world) cut: BTreeMap<(Spot, u8), u64>,
    /// What is damaged, and what was hit a moment ago. Neither is saved.
    pub hurt: BTreeMap<(Spot, u8), Hurt>,
    pub hits: Vec<Hit>,
    /// Counts the changes to what is to be drawn.
    pub version: u64,
    /// Where you were when `near` was listed, and the list, farthest first.
    listed: Option<(Position, usize)>,
    /// Where you woke up: nothing grows there by chance.
    pub(super) kept_free: Option<Position>,
    todo: Vec<Spot>,
}

impl Growths {
    pub fn patches(&self) -> impl Iterator<Item = (&Spot, &Patch)> {
        self.patches
            .iter()
            .filter_map(|(k, p)| Some((k, p.as_ref()?)))
    }
    pub fn get(&self, spot: &Spot) -> Option<&Patch> {
        self.patches.get(spot)?.as_ref()
    }
    pub fn is_cut(&self, spot: &Spot, index: u8) -> bool {
        self.cut.contains_key(&(*spot, index))
    }
    /// What there is of it, patch by patch.
    pub fn standing(&self) -> impl Iterator<Item = (&Spot, &Patch, &Growth)> {
        self.patches().flat_map(move |(s, p)| {
            let there = move |g: &&Growth| !self.is_cut(s, g.index);
            p.growths.iter().filter(there).map(move |g| (s, p, g))
        })
    }
    /// Whether everything near you is known.
    pub fn settled(&self) -> bool {
        self.listed.is_some() && self.todo.is_empty()
    }
    /// What a growth has lost.
    pub fn lost(&self, spot: Spot, index: u8, now: u64) -> f64 {
        self.hurt.get(&(spot, index)).map_or(0.0, |h| h.left(now))
    }
    /// Newest first so each model can keep its most recent hits.
    pub fn wounds(&self, now: u64) -> Vec<Wound> {
        let mut wounds: Vec<_> = self
            .hurt
            .iter()
            .filter_map(|(&(spot, index), hurt)| {
                let lost = hurt.left(now);
                if lost <= 0. && now >= hurt.at + SHOWN {
                    return None;
                }
                let g = self.get(&spot)?.growths.iter().find(|g| g.index == index)?;
                Some(Wound {
                    spot,
                    index,
                    model: g.model,
                    share: (lost / g.prefab().health) as f32,
                    since: (now.saturating_sub(hurt.at) as f64 * TICK_S) as f32,
                })
            })
            .collect();
        wounds.sort_by(|a, b| a.since.total_cmp(&b.since));
        wounds
    }

    /// Remember what it has lost now, and show the hit.
    pub(super) fn wound(&mut self, spot: Spot, index: u8, taken: f64, now: u64) {
        self.hurt.insert((spot, index), Hurt { taken, at: now });
        self.show(spot, index, now, false);
    }
    pub(super) fn show(&mut self, spot: Spot, index: u8, at: u64, broke: bool) {
        if self.hits.len() >= MOST_SHOWN {
            self.hits.remove(0);
        }
        self.hits.push(Hit {
            spot,
            index,
            at,
            broke,
        });
    }
    /// What nobody walks or shoots through near `at`: its foot, how wide and how high it is (m).
    pub(in crate::world) fn hard_near(
        &self,
        at: &Position,
        r_m: f64,
        far: f64,
    ) -> Vec<(LocalFrame, f64, f64)> {
        let near = |p: &Position, far: f64| p.dist(at) * r_m < far;
        let mut out = vec![];
        for (spot, p) in self.patches().filter(|(_, p)| near(&p.at, far + PATCH_M)) {
            for g in &p.growths {
                let k = g.prefab();
                let size = g.size as f64;
                if k.hard > 0.0 && !self.is_cut(spot, g.index) && near(&g.frame.pos(), far) {
                    let foot = LocalFrame::new(g.frame, r_m);
                    out.push((foot, k.hard * size, 2.0 * k.middle * size));
                }
            }
        }
        out
    }
    pub(super) fn cut_down(&mut self, spot: Spot, index: u8, now: u64) {
        self.hurt.remove(&(spot, index));
        self.cut.insert((spot, index), now + REGROWS);
        self.version += 1;
    }
    /// Put a patch there that was not worked out by chance.
    pub(super) fn arrange(&mut self, patch: Patch) {
        let ring = 0;
        let spot = Spot {
            chain: START,
            ring,
            side: 0,
        };
        self.patches.insert(spot, Some(patch));
        self.version += 1;
    }
    pub(super) fn arranged(&self) -> bool {
        self.patches.keys().any(|s| s.chain == START)
    }
    /// The ground is another one: look at all of it again.
    pub(in crate::world) fn forget(&mut self) {
        self.patches.clear();
        self.listed = None;
        self.version += 1;
    }
}

/// Everything about the branch at one ring of patches.
struct Ring<'a> {
    cap: &'a Capsule,
    ring: i32,
    /// Halfway along it (R from the capsule's start).
    t: f64,
    /// So many patches go round.
    round: i32,
}

/// So many patches fit around a branch of radius `r` (m).
fn around(r: f64) -> i32 {
    ((TAU * r / PATCH_M).round() as i32).max(3)
}

fn rings(cap: &Capsule, r_m: f64) -> impl Iterator<Item = Ring<'_>> {
    let step = PATCH_M / r_m;
    let from = (cap.s0 / step - 0.5).ceil() as i32;
    let to = ((cap.s0 + cap.len) / step - 0.5).ceil() as i32;
    (from..to).map(move |ring| {
        let t = (ring as f64 + 0.5) * step - cap.s0;
        let round = around(cap.radius_at(t) * r_m);
        Ring {
            cap,
            ring,
            t,
            round,
        }
    })
}

impl World {
    /// One tick: forget what is far, look at a few patches more, let things grow back.
    pub(super) fn tend_growths(&mut self, g: &mut Growths, all: bool) {
        let now = self.engine.now;
        let before = g.cut.len();
        g.cut.retain(|_, back| *back > now);
        g.hurt
            .retain(|_, h| h.at + SHOWN > now || h.left(now) > 0.0);
        g.hits.retain(|h| h.at + SHOWN > now);
        if g.cut.len() != before {
            g.version += 1;
        }
        if !self.snap.complete {
            return;
        }
        let r_m = self.params.r_meters;
        let you = self.body_pos();
        let key = Arc::as_ptr(&self.snap) as usize;
        let moved = g
            .listed
            .as_ref()
            .is_none_or(|(at, _)| at.dist(&you) * r_m > 3.0);
        // new ground may have come where there was none
        let news = g.listed.as_ref().is_some_and(|l| l.1 != key) && now.is_multiple_of(30);
        if moved || news || (all && !g.settled()) {
            self.list_patches(g, &you);
            g.listed = Some((you, key));
        }
        let many = match g.todo.len() {
            _ if all => usize::MAX,
            // enough to keep up with you when you run
            0..300 => 1,
            // you have just come here
            600.. => 3 * A_TICK,
            _ => A_TICK,
        };
        for _ in 0..many {
            let Some(spot) = g.todo.pop() else { break };
            let patch = self.patch(&spot);
            if let Some(mut p) = patch {
                if let Some(woke) = &g.kept_free {
                    let far = |x: &Growth| x.frame.pos().dist(woke) * r_m > FREE_M;
                    p.growths.retain(far);
                }
                g.version += !p.growths.is_empty() as u64;
                g.patches.insert(spot, Some(p));
            }
        }
    }

    fn list_patches(&self, g: &mut Growths, you: &Position) {
        let r_m = self.params.r_meters;
        let far = KNOWN_M / r_m;
        let here = you.in_chart(self.snap.center);
        let mut found = HashMap::new();
        for c in &self.snap.gravity {
            if c.kind != CapsuleKind::Tube {
                continue;
            }
            let (d, t, _) = c.closest(&here);
            if d - c.radius_at(t).max(c.r0).max(c.r1) > far {
                continue;
            }
            for ring in rings(c, r_m) {
                let mid = OnBranch {
                    cap: c,
                    t: ring.t,
                    th: 0.0,
                };
                let (q, _) = mid.out();
                let r = mid.radius();
                if hdist(&q, &here) - r > far {
                    continue;
                }
                // only the sides that can be near
                let th = mdot(&here, &c.m0).atan2(mdot(&here, &c.n0));
                let wide = (far / r.max(1e-6)).min(3.2) * 1.3;
                let one = TAU / ring.round as f64;
                let first = ((th - wide) / one).floor() as i32;
                let most = ((2.0 * wide / one).ceil() as i32 + 1).min(ring.round);
                for k in first..first + most {
                    let side = k.rem_euclid(ring.round);
                    let at = OnBranch {
                        th: (side as f64 + 0.5) * one,
                        ..mid_of(&ring)
                    };
                    let (q, out) = at.out();
                    let d = hdist(&exp_map(&q, &out, r), &here);
                    if d < far {
                        let spot = Spot {
                            chain: c.chain,
                            ring: ring.ring,
                            side,
                        };
                        found.insert(spot, d);
                    }
                }
            }
        }
        let before = g.patches.len();
        g.patches
            .retain(|s, _| found.contains_key(s) || s.chain == START);
        g.version += (g.patches.len() != before) as u64;
        let mut todo: Vec<_> = found
            .into_iter()
            .filter(|(s, _)| !g.patches.contains_key(s))
            .collect();
        todo.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        g.todo = todo.into_iter().map(|x| x.0).collect();
    }

    fn ring_of(&self, spot: &Spot) -> Option<Ring<'_>> {
        let r_m = self.params.r_meters;
        let mut caps = self.snap.gravity.iter().filter(|c| c.chain == spot.chain);
        caps.find_map(|c| rings(c, r_m).find(|r| r.ring == spot.ring))
    }

    /// What grows on a patch. None where the ground isn't known yet.
    fn patch(&self, spot: &Spot) -> Option<Patch> {
        let r_m = self.params.r_meters;
        let ring = self.ring_of(spot)?;
        let one = TAU / ring.round as f64;
        let mid = OnBranch {
            th: (spot.side as f64 + 0.5) * one,
            ..mid_of(&ring)
        };
        let ground = Ground(self.field());
        let (at, _) = match self.touch(&ground, &mid) {
            Touch::Ground(at, up) => (at, up),
            Touch::Unknown => return None,
            // another branch is in the way, or it was cut
            Touch::Nothing => {
                let (q, out) = mid.out();
                let at = Position::new(self.snap.center, exp_map(&q, &out, mid.radius()));
                return Some(Patch {
                    at,
                    light: ([0.0; 4], 0.0),
                    open: 1.0,
                    growths: vec![],
                });
            }
        };
        let light = self.light_at(&at);
        let to = chart_map(at.cell, self.snap.center);
        let shines = (to.apply(&light.0), light.1);
        let flow = self.streams();
        let mut maker = Maker {
            world: self,
            flow: &flow,
            ground: &ground,
            ring: &ring,
            side: spot.side,
            one,
            shines,
            dice: Rng::new(hash_n(
                self.params.seed ^ 0x6d05_5a11,
                &[spot.chain as i64, spot.ring as i64, spot.side as i64],
            )),
            next: 0,
            out: vec![],
        };
        maker.grow(self.home_of(spot), &mid.zone(r_m, &shines, &flow), spot);
        Some(Patch {
            at,
            light,
            open: self.openness(&at),
            growths: maker.out,
        })
    }

    /// The ground at a place on a branch, and the way up from it (a tangent there).
    fn touch(&self, ground: &Ground<'_>, on: &OnBranch<'_>) -> Touch {
        let r_m = self.params.r_meters;
        let (q, out) = on.out();
        let r = on.radius();
        if let Some((at, up)) = self.touch_near(ground, &q, &out, r) {
            return Touch::Ground(at, up);
        }
        let (above, below) = bark::most(&on.cap.grain);
        let high = r * (1.0 + above) + 1.2 / r_m;
        let mut from = Position::new(self.snap.center, exp_map(&q, &out, high));
        let into = toward(&from.p, &q);
        let map = chart_map(from.cell, {
            from.rechart();
            from.cell
        });
        match ground.sample(&from) {
            None => return Touch::Unknown,
            Some(f) if f <= 0.0 => return Touch::Nothing,
            _ => {}
        }
        let deep = high - r * (1.0 - below) + 1.0 / r_m;
        match ground.probe(from, dir_of(&from.p, &map.apply(&into)), deep) {
            Probe::Hit { point, normal, .. } => Touch::Ground(point, tangent_of(&point.p, normal)),
            Probe::NotLoaded => Touch::Unknown,
            Probe::Miss => Touch::Nothing,
        }
    }
}

impl World {
    /// The same, quickly: straight to where the ground is from the round shape of the
    /// branch. None where it isn't that simple.
    fn touch_near(&self, ground: &Ground<'_>, q: &V4, out: &V4, r: f64) -> Option<(Position, V4)> {
        let r_m = self.params.r_meters;
        let mut at = Position::new(self.snap.center, exp_map(q, out, r));
        let map = chart_map(at.cell, {
            at.rechart();
            at.cell
        });
        // away from the middle of the branch
        let out = scale(&toward(&at.p, &map.apply(q)), -1.0);
        let here = |s: f64| Position::new(at.cell, exp_map(&at.p, &out, s));
        let (mut a, mut fa) = (0.0, ground.sample(&at)?);
        let mut b = -fa;
        for _ in 0..4 {
            if (b * r_m).abs() > 3.0 {
                return None;
            }
            let fb = ground.sample(&here(b))?;
            if (fb * r_m).abs() < 0.02 {
                // nothing may be over it
                if ground.sample(&here(b + 1.0 / r_m))? * r_m < 0.4 {
                    return None;
                }
                let p = here(b);
                let step = 0.12 / r_m;
                let basis = complete_basis(&p.p, &[]);
                let mut n = [0.0; 4];
                for e in &basis {
                    let q = Position::new(p.cell, exp_map(&p.p, e, step));
                    n = lin(&n, 1.0, e, (ground.sample(&q)? - fb) / step);
                }
                return Some((p, snorm(&n)));
            }
            let slope = (fb - fa) / (b - a);
            if !(0.25..4.0).contains(&slope) {
                return None;
            }
            (a, fa, b) = (b, fb, b - fb / slope);
        }
        None
    }
}

enum Touch {
    Ground(Position, V4),
    Unknown,
    Nothing,
}

fn mid_of<'a>(ring: &Ring<'a>) -> OnBranch<'a> {
    OnBranch {
        cap: ring.cap,
        t: ring.t,
        th: 0.0,
    }
}

/// Puts things on one patch.
struct Maker<'a> {
    world: &'a World,
    flow: &'a Streams,
    ground: &'a Ground<'a>,
    ring: &'a Ring<'a>,
    side: i32,
    /// How far around a patch goes (radians).
    one: f64,
    shines: (V4, f64),
    dice: Rng,
    next: u8,
    out: Vec<Growth>,
}

/// Which way a thing stands up.
#[derive(Clone, Copy, PartialEq)]
enum Lean {
    /// Flat on the ground.
    Flat,
    /// Halfway to where gravity says, and with the current.
    Up,
}

impl Maker<'_> {
    /// By chance, `p` on average: 2.3 is two, and a third one in three patches of ten.
    fn some(&mut self, p: f64) -> usize {
        (p + self.dice.next()).floor().max(0.0) as usize
    }

    /// A place in this patch, from 0 to 1 along it and around it.
    fn place(&self, x: f64, y: f64) -> OnBranch<'_> {
        OnBranch {
            cap: self.ring.cap,
            t: self.ring.t + (x - 0.5) * PATCH_M / self.world.params.r_meters,
            th: (self.side as f64 + y) * self.one,
        }
    }

    fn anywhere(&mut self) -> [f64; 2] {
        [self.dice.next(), self.dice.next()]
    }

    /// Near `at`, `far` (m) at most.
    fn beside(&mut self, at: [f64; 2], far: f64) -> [f64; 2] {
        let (a, d) = (self.dice.range(0.0, TAU), far * self.dice.next().sqrt());
        [at[0] + d * a.cos() / PATCH_M, at[1] + d * a.sin() / PATCH_M]
    }

    /// Put one there, if there is ground and `fits` likes it.
    fn put(&mut self, what: u8, [x, y]: [f64; 2], size: (f64, f64), lean: Lean) -> Option<Zone> {
        // these are drawn whether there is a place or not: what comes after doesn't change
        let size = self.dice.range(size.0, size.1) as f32;
        let yaw = self.dice.range(0.0, TAU);
        let models = PREFABS[what as usize].models;
        let model = models[(self.dice.next() * models.len() as f64) as usize % models.len()];
        let index = self.next;
        self.next = self.next.checked_add(1)?;
        let r_m = self.world.params.r_meters;
        let on = self.place(x, y);
        let Touch::Ground(at, up) = self.world.touch(self.ground, &on) else {
            return None;
        };
        let mut zone = on.zone(r_m, &self.shines, self.flow);
        let g = snorm(&scale(&self.ground.gravity(&at), -1.0));
        let level = mdot(&up, &g);
        // a wall belongs to the shelf fungus
        if level < 0.45 && what != SHELF {
            return None;
        }
        let up = match lean {
            Lean::Flat => up,
            Lean::Up => {
                let up = lin(&up, 0.35, &g, 0.65);
                let center = self.world.snap.center;
                let to = chart_map(at.cell, center);
                let flow = self.flow.lean(&to.apply(&at.p), &to.apply(&up));
                lin(&up, 1.0, &chart_map(center, at.cell).apply(&flow), 0.8)
            }
        };
        let r = on.radius();
        let low = r - hdist(&at.in_chart(self.world.snap.center), &on.out().0);
        zone.crack = (low / (r * bark::most(&on.cap.grain).1).max(1.0 / r_m)).clamp(0.0, 1.0);
        let b = complete_basis(&at.p, &[snorm(&up)]);
        let ahead = lin(&b[1], yaw.cos(), &b[2], yaw.sin());
        let frame = LocalFrame::upright(at, &up, &ahead, r_m).anchor;
        self.out.push(Growth {
            what,
            model,
            index,
            size,
            frame,
        });
        Some(zone)
    }

    fn zone_at(&self, [x, y]: [f64; 2]) -> Zone {
        self.place(x, y)
            .zone(self.world.params.r_meters, &self.shines, self.flow)
    }

    fn grow(&mut self, home: Option<super::homes::Home>, mid: &Zone, spot: &Spot) {
        use Lean::*;
        let weaver = home.is_some_and(|h| h.kind == KIND_WEAVER && h.near(spot));
        // some patches are full, some nearly empty: neighbours are alike
        let busy = {
            let at = |k: i32| {
                let xs = [
                    spot.chain as i64,
                    (spot.ring.div_euclid(k)) as i64,
                    (spot.side.div_euclid(k)) as i64,
                    k as i64,
                ];
                hash_n(self.world.params.seed ^ 0x0b5e_55ed, &xs) as f64 / u32::MAX as f64
            };
            (0.6 * at(3) + 0.4 * at(1) - 0.12).max(0.0) * 2.4 * LOOSE
        };
        self.moss();
        let mossy = mid.moss > 0.05;
        let bare = mid.moss < -0.1;
        // resin ran here
        let resin = hash_n(
            self.world.params.seed ^ 0x4e51,
            &[
                spot.chain as i64,
                spot.ring.div_euclid(2) as i64,
                spot.side.div_euclid(2) as i64,
            ],
        )
        .is_multiple_of(22);
        let lit = ((mid.light - 0.12) / 0.6).clamp(0.0, 1.0);
        if mossy {
            for _ in 0..self.some(0.5 * busy) {
                let at = self.anywhere();
                self.put(MUSHROOMS, at, (0.7, 1.1), Up);
            }
            for _ in 0..self.some(0.25 * LOOSE) {
                let at = self.anywhere();
                self.put(SHELF, at, (0.8, 1.2), Up);
            }
        } else if mid.lichen > 0.0 {
            for _ in 0..self.some(0.25 * LOOSE) {
                let at = self.anywhere();
                self.put(MINERAL, at, (0.8, 1.3), Flat);
            }
        }
        if bare {
            // flakes lie in groups under the ridge they fell from
            if self.dice.next() < 0.22 * busy {
                let at = self.anywhere();
                for _ in 0..2 + self.some(0.8) {
                    let at = self.beside(at, 1.3);
                    self.put(FLAKE, at, (0.7, 1.2), Flat);
                }
            }
            for (what, p, size, lean) in [
                (TWIG, 0.32, (0.8, 1.25), Flat),
                (BAST, 0.2, (0.8, 1.15), Flat),
                (SAPLING, 0.08, (0.8, 1.3), Up),
                (SPLINTER, 0.1, (0.7, 1.15), Up),
                (SHELL, if weaver { 0.12 } else { 0.03 }, (0.8, 1.1), Flat),
            ] {
                for _ in 0..self.some(p * busy) {
                    let at = self.anywhere();
                    self.put(what, at, size, lean);
                }
            }
        }
        // the edge of the moss
        if (-0.25..0.12).contains(&mid.moss) {
            for _ in 0..self.some(0.55 * LOOSE) {
                let at = self.anywhere();
                self.put(FERN, at, (0.8, 1.5), Up);
            }
        }
        if resin {
            let at = self.anywhere();
            for (what, p) in [(RESIN, 1.6), (AMBER, 0.8), (SPLINTER, 0.25), (MINERAL, 0.2)] {
                for _ in 0..self.some(p) {
                    let at = self.beside(at, 1.6);
                    self.put(what, at, (0.75, 1.25), Flat);
                }
            }
        }
        for _ in 0..self.some(LOOSE * (0.04 + 0.12 * lit)) {
            let at = self.anywhere();
            self.put(BLISTER, at, (0.8, 1.2), Flat);
        }
        for _ in 0..self.some(LOOSE * if weaver { 0.4 } else { 0.008 }) {
            let at = self.anywhere();
            self.put(COCOON, at, (0.8, 1.2), Flat);
        }
        self.litter(busy, mossy, weaver);
        self.nursery();
    }

    /// Where a current goes through the bark seeds get stuck, and some of them sprout.
    fn nursery(&mut self) {
        let mid = self.place(0.5, 0.5);
        let (q, out) = mid.out();
        let there = exp_map(&q, &out, mid.radius());
        let Some(off) = self.flow.near(&there).map(|f| f.off) else {
            return;
        };
        let full = (1.0 - off / 34.0).max(0.0);
        if full == 0.0 {
            return;
        }
        for (what, p, size, lean) in [
            (SEEDLING, 3.5 * full, (0.7, 1.4), Lean::Up),
            (STUCK, 1.8 * full * full, (0.8, 1.3), Lean::Up),
            (SAPLING, 0.5 * full, (0.6, 1.1), Lean::Up),
            (FERN, 0.6 * full, (0.8, 1.4), Lean::Up),
        ] {
            let mut at = self.anywhere();
            for i in 0..self.some(p) {
                at = if i % 3 == 0 {
                    self.anywhere()
                } else {
                    self.beside(at, 1.1)
                };
                self.put(what, at, size, lean);
            }
        }
    }

    /// The moss itself: banks that run into each other, stalks above your head, tufts at
    /// their feet, and glowing mushrooms along a path that nothing covers. And the lichen.
    fn moss(&mut self) {
        for i in 0..4 {
            let jitter = self.anywhere();
            let at = [
                0.25 + 0.5 * (i % 2) as f64 + 0.22 * (jitter[0] - 0.5),
                0.25 + 0.5 * (i / 2) as f64 + 0.22 * (jitter[1] - 0.5),
            ];
            let z = self.zone_at(at);
            let skip = self.next.saturating_add(5);
            if z.moss > 0.0 && z.path > 2.0 {
                let deep = (0.7 + 1.1 * z.moss).min(1.35);
                if z.moss > 0.12 && z.path > 2.6 {
                    self.put(BED, at, (0.92 * deep, 1.1 * deep), Lean::Flat);
                } else {
                    self.put(PAD, at, (0.8, 1.2), Lean::Flat);
                }
                let tall = z.moss > 0.2 && z.path > 2.4;
                if self.dice.next() < if tall { 0.5 } else { 0.12 } {
                    let at = self.beside(at, 1.0);
                    self.put(STALK, at, (0.75, 1.35), Lean::Up);
                }
                if self.dice.next() < 0.16 {
                    let at = self.beside(at, 1.2);
                    self.put(TUFT, at, (0.8, 1.2), Lean::Up);
                }
            }
            if z.moss > 0.0 && (1.2..3.4).contains(&z.path) && self.dice.next() < 0.5 {
                let at = self.beside(at, 0.5);
                self.put(GLOWCAP, at, (0.7, 1.15), Lean::Up);
            }
            // fans that overlap, right up to where the lichen ends
            if z.lichen > 0.0 && self.dice.next() < 0.85 {
                let wide = if z.lichen > 0.15 {
                    (0.9, 1.3)
                } else {
                    (0.6, 0.9)
                };
                self.put(LICHEN, at, wide, Lean::Flat);
            }
            self.next = self.next.max(skip);
        }
    }

    /// What nobody picks up.
    fn litter(&mut self, busy: f64, mossy: bool, weaver: bool) {
        let kinds: &[(u8, f64)] = if mossy {
            &[(CAPS, 0.5), (LEAF, 0.3), (DIRT, 0.2)]
        } else {
            &[
                (SPLINTERS, 0.24),
                (CRUMBS, 0.26),
                (DIRT, 0.2),
                (LEAF, 0.14),
                (ROOTS, 0.12),
                (LEG, 0.04),
            ]
        };
        let many = if mossy {
            1.6 * LOOSE
        } else {
            2.2 * LOOSE + 4.0 * busy
        };
        let mut at = self.anywhere();
        for i in 0..self.some(many) {
            // two or three together, then somewhere else
            at = if i % 3 == 0 {
                self.anywhere()
            } else {
                self.beside(at, 0.9)
            };
            let mut roll = self.dice.next();
            let kind = kinds.iter().find(|k| {
                roll -= k.1;
                roll < 0.0
            });
            let kind = if weaver && i == 0 {
                LEG
            } else {
                kind.map_or(kinds[0].0, |k| k.0)
            };
            self.put(kind, at, (0.7, 1.3), Lean::Flat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::currents::{FULL_M, LEANS_M};
    use super::*;

    /// The numbers in the brackets after `name`.
    fn in_shader(name: &str) -> Vec<f64> {
        let all = include_str!("../../../../godot/shaders/hyper.gdshader");
        let from = all.find(&format!("{name} = ")).expect(name);
        let line = all[from..].lines().next().unwrap();
        let line = &line[line.rfind('(').unwrap_or(line.find('=').unwrap()) + 1..];
        let one = |x: &str| x.trim_matches([' ', ')', ';']).parse().ok();
        line.split(',').filter_map(one).collect()
    }

    #[test]
    fn the_shader_draws_the_same_patches() {
        assert_eq!(in_shader("PATCHES[8]"), PATCHES);
        assert_eq!(in_shader("vec4 PATCH_M"), WIDE_M);
        assert_eq!(in_shader("vec4 FRAY_M"), FRAY_M);
        assert_eq!(in_shader("float FRAY"), [FRAY]);
        assert_eq!(in_shader("vec2 THIN_M"), THIN_M);
        assert_eq!(in_shader("float THIN"), [THIN]);
        assert_eq!(in_shader("vec2 FLOW_M"), [LEANS_M, FULL_M]);
        assert_eq!(in_shader("float GREENER"), [GREENER]);
    }

    /// The thinner a branch, the less moss and lichen it has.
    #[test]
    fn thin_branches_are_barer() {
        let cover = |r_m: f64| {
            let (mut moss, mut lichen, mut all) = (0, 0, 0);
            for i in 0..3000 {
                for k in 0..48 {
                    let th = TAU * k as f64 / 48.0;
                    let p = patches(i as f64 * 0.37, th, r_m);
                    // the light comes from one side
                    let dark = 0.5 - 0.5 * th.cos();
                    moss += (p + 1.1 * (dark - 0.5) - 0.08 - thin(r_m) > 0.0) as u32;
                    lichen += (1.1 * (0.5 - dark) - p - 0.55 - thin(r_m) > 0.0) as u32;
                    all += 1;
                }
            }
            [moss, lichen].map(|n| n as f64 / all as f64)
        };
        let covers = [286.0, 80.0, 40.0, 20.0, 10.0, 5.0, 2.5].map(cover);
        println!("{covers:.2?}");
        for two in covers[1..].windows(2) {
            assert!(
                two[1][0] <= two[0][0] && two[1][1] <= two[0][1],
                "{covers:.2?}"
            );
        }
        assert!(
            covers[1][0] > 0.35 && covers[3][0] < 0.6 * covers[1][0],
            "{covers:.2?}"
        );
        assert!(covers[6][0] < 0.03 && covers[6][1] < 0.01, "{covers:.2?}");
    }

    /// Patches are some ten metres wide, on limbs of any size, and there are no specks.
    #[test]
    fn patches_are_large() {
        for r_m in [40.0, 110.0, 286.0] {
            let (step, n) = (1.0, 260usize);
            let dark = [1.0, 0.5, 0.0];
            let mut moss = 0.0;
            for d in dark {
                let on = |i: usize, k: usize| {
                    let (x, y) = (i as f64 * step / r_m, k as f64 * step / r_m);
                    patches(x, y, r_m) + 1.1 * (d - 0.5) - 0.08 > 0.0
                };
                let grid: Vec<bool> = (0..n * n).map(|i| on(i % n, i / n)).collect();
                moss += grid.iter().filter(|x| **x).count() as f64 / (n * n * 3) as f64;
                // a place with moss has it on both sides, or it is an edge: count the runs
                let mut runs = vec![];
                for row in grid.chunks(n) {
                    let same = row.chunk_by(|a, b| a == b).filter(|r| r[0]);
                    runs.extend(same.map(|r| r.len()));
                }
                let all: usize = runs.iter().sum();
                let small: usize = runs.iter().filter(|r| **r < 5).sum();
                assert!(small * 20 < all, "{small} of {all} at {r_m} m");
            }
            assert!((0.35..0.58).contains(&moss), "{moss} at {r_m} m");
        }
    }
}
