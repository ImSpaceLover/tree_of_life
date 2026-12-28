//! The general geometry of generated content: chains swept into tapered
//! capsules, the per-slot [`Solid`] they form, and the chunk pieces the field
//! index and the mesher work on. Content-agnostic: the tree rules (generator
//! A) live in [`crate::tree`] and build the solids defined here; test worlds
//! build them directly.

use crate::cuts::Gap;
use crate::features::Feature;
use crate::lorentz::*;
use crate::params::*;
use crate::rng::hash_n;
use crate::shine::Shine;
use crate::stream::FIELD_MARGIN;
use crate::tiling::*;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

/// What the wood of a tree is like, the same all over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grain {
    /// How light its bark is.
    pub tint: f64,
    /// Its bark is brown at 0 and golden at 1.
    pub gold: f64,
    /// Whether its bark runs along the branch in ridges, as it does since version 2, or
    /// lies in plates.
    pub ridges: bool,
    /// How much of it is heartwood and how much resin it holds, next to version 1.
    pub heart: f64,
    pub resin: f64,
}

impl Grain {
    /// That of version 1 and of the test worlds.
    pub const fn plates(tint: f64) -> Grain {
        Grain {
            tint,
            gold: 0.0,
            ridges: false,
            heart: 1.0,
            resin: 1.0,
        }
    }
}

/// A chain: a polyline with a radius per point, swept into a tapered tube.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    pub pts: Vec<V4>,
    pub rs: Vec<f64>,
    /// Parallel-transported frame at each point, so tubes do not twist.
    pub e1: Vec<V4>,
    pub e2: Vec<V4>,
    /// Which way it goes at each point: halfway between its straight parts there.
    pub along: Vec<V4>,
    /// Arc length at each point.
    pub s: Vec<f64>,
    /// The same, but each stretch measured in the radius that it has there.
    pub run: Vec<f64>,
    /// Its largest radius.
    pub widest: f64,
    /// Number of sides of the tube.
    pub sides: usize,
}

impl Chain {
    /// The radius that the pattern of its bark is scaled by. Version 1 takes the one at
    /// the chain's start, which is a thin end on a trunk.
    pub fn bark_scale(&self, grain: &Grain) -> f64 {
        let r = if grain.ridges {
            self.widest
        } else {
            self.rs[0]
        };
        r.max(0.02)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BallKind {
    Leaf,
    /// What glows in trees of version 1. It is drawn half as large.
    Spore,
    Fruit,
    /// What the lumps of a burl look like from afar. The hue is the radius of the limb
    /// they are on, which tells the color of its bark.
    Burl,
    /// The same for resin that ran.
    Resin,
    /// A ripe fruit since version 3, and one that isn't yet. Those of version 2 are round.
    Mango,
    Unripe,
    Flower,
}

#[derive(Clone, Debug)]
pub struct Ball {
    pub c: V4,
    pub r: f64,
    pub kind: BallKind,
    pub hue: f64,
    /// Which way what hangs in a tree points: from its stem to the other end. Nothing else
    /// has one.
    pub way: V4,
}

/// What a [`Capsule`] is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CapsuleKind {
    /// A tapered tube around a geodesic segment.
    #[default]
    Tube,
    /// A ball of radius `r0` around `a`.
    Ball,
    /// Everything on the far side of the geodesic plane with unit normal `n0`, the
    /// points `p` with `mdot(p, n0) < 0`.
    Plane,
}

/// How a capsule of a branch meets its neighbours: at a plane halfway between them, where
/// the branch bends a little instead of having an edge. The same in every chart.
#[derive(Clone, Copy, Debug)]
struct Joint {
    /// How the plane leans, along the capsule's two normals.
    lean: [f64; 2],
    /// How far from the plane the bend begins.
    round: f64,
    /// The branch ends here.
    open: bool,
}

const NO_JOINT: Joint = Joint {
    lean: [0.0; 2],
    round: 0.0,
    open: true,
};
/// A joint is rounded by this much of the radius at most: the tube, which has none of it,
/// must stay under the voxels.
const ROUNDED: f64 = 0.015;

/// What lies this close to a joint (R) is on both sides of it. Rounding would leave some
/// points out of both.
const ON_JOINT: f64 = 1e-6;

/// Where a branch gets thinner faster than this, the thick part next to a point can be
/// nearer than the thin one it belongs to.
const STEEP: f64 = 0.35;

/// This far (R) from a branch it doesn't matter which part of it a point belongs to, and a
/// cell may not even know that part: all of them answer for it. Bark and blending end
/// nearer than that, and what a cell knows ([`FIELD_MARGIN`]) farther.
const FAR_OFF: f64 = 0.11;

/// How the capsules of a branch share it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Share {
    /// Each is there everywhere, as in version 1.
    All,
    /// Each has what lies between its two joints.
    Between,
}

/// A tapered capsule around a geodesic segment, in some cell's chart. The test worlds
/// also use it for whole balls and half-spaces: see [`CapsuleKind`].
#[derive(Clone, Copy, Debug)]
pub struct Capsule {
    pub a: V4,
    pub b: V4,
    pub r0: f64,
    pub r1: f64,
    pub len: f64,
    /// Unit tangent at `a` toward `b`.
    pub t0: V4,
    /// Unit normals at `a`, orthogonal to the whole geodesic plane, so they stay
    /// valid normals all along the axis (frame for bark detail around the chain).
    pub n0: V4,
    pub m0: V4,
    /// Arc length of the chain at `a`, and the chain's first radius (bark pattern scale).
    pub s0: f64,
    pub rref: f64,
    /// `Chain::run` at `a` and `b`.
    pub run: (f64, f64),
    /// Cosh and sinh of `len`, and where the parts of the branch before and after it
    /// begin, for one of a branch that is one smooth shape.
    cosh: f64,
    sinh: f64,
    /// cosh of how far from its ends [`FAR_OFF`] begins.
    far_off: [f64; 2],
    /// How fast the radius changes at most, here and in the parts next to it.
    steep: f64,
    joints: [Joint; 2],
    share: Share,
    /// Which chain this capsule belongs to (unique across solids), for gravity.
    pub chain: u64,
    /// Dimensionless pull of the chain relative to this world's standard: 1.0 is
    /// the standard pull, and the chain's surface gravity is that times the world's
    /// (`g_main · g_rel · surface_scale(r, girth)`). Zero means the chain does not
    /// pull. The same for every capsule of the chain.
    pub g_rel: f64,
    /// What its wood is like, so voxel terrain takes the same colour as its tube.
    pub grain: Grain,
    pub kind: CapsuleKind,
    /// Whose light falls on it: which one of `CellField::shine`.
    pub shine: u32,
}

impl Capsule {
    pub fn new(a: V4, b: V4, r0: f64, r1: f64, n0: V4, s0: f64, rref: f64) -> Capsule {
        let a = hnorm(&a);
        let b = hnorm(&b);
        let len = hdist(&a, &b);
        let t0 = if len > 1e-12 {
            lin(&b, 1.0 / len.sinh(), &a, -len.cosh() / len.sinh())
        } else {
            complete_basis(&a, &[])[0]
        };
        let n0 = snorm(&orth_to(&tangent_at(&a, &n0), &t0));
        let m0 = complete_basis(&a, &[t0, n0])[2];
        Capsule {
            a,
            b,
            r0,
            r1,
            len,
            t0,
            n0,
            m0,
            s0,
            rref,
            run: (s0 / rref, (s0 + len) / rref),
            cosh: 1.0,
            sinh: 0.0,
            far_off: [f64::INFINITY; 2],
            steep: 0.0,
            joints: [NO_JOINT; 2],
            share: Share::All,
            chain: 0,
            g_rel: 0.0,
            grain: Grain::plates(1.0),
            kind: CapsuleKind::Tube,
            shine: 0,
        }
    }
    /// A ball of radius `r` around `c`.
    pub fn ball(c: V4, r: f64) -> Capsule {
        let c = hnorm(&c);
        let [t0, n0, m0] = complete_basis(&c, &[]);
        Capsule {
            a: c,
            b: c,
            r0: r,
            r1: r,
            len: 0.0,
            t0,
            n0,
            m0,
            s0: 0.0,
            rref: r,
            run: (0.0, 0.0),
            cosh: 1.0,
            sinh: 0.0,
            far_off: [f64::INFINITY; 2],
            steep: 0.0,
            joints: [NO_JOINT; 2],
            share: Share::All,
            chain: 0,
            g_rel: 0.0,
            grain: Grain::plates(1.0),
            kind: CapsuleKind::Ball,
            shine: 0,
        }
    }
    /// The half-space behind the plane with unit normal `n`.
    pub fn half_space(n: V4) -> Capsule {
        Capsule {
            n0: n,
            kind: CapsuleKind::Plane,
            ..Capsule::ball(ORIGIN, 0.0)
        }
    }
    pub fn transformed(&self, m: &M4) -> Capsule {
        match self.kind {
            CapsuleKind::Tube => {}
            CapsuleKind::Ball => {
                return Capsule {
                    chain: self.chain,
                    g_rel: self.g_rel,
                    grain: self.grain,
                    ..Capsule::ball(m.apply(&self.a), self.r0)
                }
            }
            CapsuleKind::Plane => {
                let mut c = *self;
                c.n0 = snorm(&m.apply(&self.n0));
                return c;
            }
        }
        let a = hnorm(&m.apply(&self.a));
        let b = hnorm(&m.apply(&self.b));
        let mut c = *self;
        c.a = a;
        c.b = b;
        c.t0 = snorm(&m.apply(&self.t0));
        c.n0 = snorm(&m.apply(&self.n0));
        c.m0 = snorm(&m.apply(&self.m0));
        c.len = hdist(&a, &b);
        c
    }
    /// The radius of the limb where it is thinnest within `d` of the place next to `p`.
    pub fn thinnest(&self, p: &V4, d: f64) -> f64 {
        let (_, s, _) = self.closest(p);
        let at = |s: f64| self.radius_at(s.clamp(0.0, self.len));
        at(s - d).min(at(s + d))
    }

    /// Closest point on the axis: (distance to axis, parameter t ∈ [0, len], closest
    /// point). For a half-space the plane stands in for the axis, and the distance is
    /// negative behind it.
    #[inline]
    pub fn closest(&self, p: &V4) -> (f64, f64, V4) {
        match self.kind {
            CapsuleKind::Tube => {}
            CapsuleKind::Ball => return (hdist(p, &self.a), 0.0, self.a),
            CapsuleKind::Plane => {
                let s = mdot(p, &self.n0);
                return (s.asinh(), 0.0, hnorm(&lin(p, 1.0, &self.n0, -s)));
            }
        }
        let al = -mdot(p, &self.a);
        let be = mdot(p, &self.t0);
        let t = (be / al)
            .clamp(-0.999_999_9, 0.999_999_9)
            .atanh()
            .clamp(0.0, self.len);
        let q = lin(&self.a, t.cosh(), &self.t0, t.sinh());
        (hdist(p, &q), t, q)
    }
    #[inline]
    pub fn radius_at(&self, t: f64) -> f64 {
        if self.len > 0.0 {
            self.r0 + (self.r1 - self.r0) * t / self.len
        } else {
            self.r0
        }
    }
    /// Take the frame and the joints of the part of `ch` that begins at point `k`, so that
    /// the parts of a branch make one smooth shape and its bark goes on over them.
    fn join(&mut self, ch: &Chain, k: usize) {
        let along = &ch.along;
        self.n0 = snorm(&orth_to(&turned(&ch.e1[k], &along[k], &self.t0), &self.t0));
        let m0 = turned(&ch.e2[k], &along[k], &self.t0);
        self.m0 = snorm(&orth_to(&orth_to(&m0, &self.t0), &self.n0));
        (self.sinh, self.cosh) = (self.len.sinh(), self.len.cosh());
        self.far_off = [self.r0, self.r1].map(|r| (r + FAR_OFF).cosh());
        let end = lin(&self.a, self.sinh, &self.t0, self.cosh);
        let joint = |k: usize, t: &V4| {
            let over = 1.0 / mdot(&along[k], t).max(0.1);
            let lean = [&self.n0, &self.m0].map(|n| mdot(&along[k], n) * over);
            let open = k == 0 || k == ch.pts.len() - 1;
            if open {
                return Joint { lean, ..NO_JOINT };
            }
            let room = 0.45 * (ch.s[k] - ch.s[k - 1]).min(ch.s[k + 1] - ch.s[k]);
            let bend = lean[0].hypot(lean[1]).max(1e-9);
            let round = room.min(2.0 * ROUNDED * ch.rs[k] / bend);
            Joint { lean, round, open }
        };
        self.joints = [joint(k, &self.t0), joint(k + 1, &end)];
        let next_to = k.saturating_sub(1)..(k + 2).min(ch.pts.len() - 1);
        self.steep = next_to
            .map(|i| ((ch.rs[i + 1] - ch.rs[i]) / (ch.s[i + 1] - ch.s[i])).abs())
            .fold(0.0, f64::max);
        // where a branch bends sharply, the planes meet inside its wood
        let [x, y] = [0, 1].map(|i| self.joints[1].lean[i] - self.joints[0].lean[i]);
        let wide = 1.3 * self.r0.max(self.r1) + 0.01;
        if x.hypot(y) * wide < 0.6 * self.len && self.steep < STEEP {
            self.share = Share::Between;
        }
    }
    /// Whether it is a part of a branch that makes one smooth shape with the others.
    pub fn joined(&self) -> bool {
        self.grain.ridges && self.kind == CapsuleKind::Tube
    }
    /// How far `p` lies after the first joint and before the second one, times how much
    /// wider space is there.
    #[inline]
    fn between(&self, p: &V4, n: f64, m: f64) -> (f64, f64) {
        let (a, b) = (mdot(p, &self.a), mdot(p, &self.t0));
        let [j, k] = &self.joints;
        let after = b + n * j.lean[0] + m * j.lean[1];
        let before = -(a * self.sinh + b * self.cosh + n * k.lean[0] + m * k.lean[1]);
        (after, before)
    }
    /// The distance of `p` to the axis and how far along it is, or None if `p` is the
    /// business of another part of the branch.
    #[inline]
    pub fn reach(&self, p: &V4) -> Option<(f64, f64)> {
        if self.share == Share::All {
            let (d, t, _) = self.closest(p);
            return Some((d, t));
        }
        let (n, m) = (mdot(p, &self.n0), mdot(p, &self.m0));
        let (after, before) = self.between(p, n, m);
        let [j, k] = &self.joints;
        if after < -ON_JOINT || (after < 0.0 && j.open) {
            let d = -mdot(p, &self.a);
            return (j.open || d > self.far_off[0]).then(|| (d.max(1.0).acosh(), 0.0));
        } else if before < -ON_JOINT || (before < 0.0 && k.open) {
            let d = -mdot(p, &self.b);
            return (k.open || d > self.far_off[1]).then(|| (d.max(1.0).acosh(), self.len));
        }
        let along = self.len * after / (after + before);
        let mut off = [n, m];
        let wide = (1.0 + n * n + m * m).sqrt();
        for (j, from, side) in [(j, along, 1.0), (k, self.len - along, -1.0)] {
            if from < j.round {
                let bent = side * wide * (j.round - from).powi(2) / (2.0 * j.round);
                off = [off[0] + bent * j.lean[0], off[1] + bent * j.lean[1]];
            }
        }
        Some((off[0].hypot(off[1]).asinh(), along))
    }
    /// How far from what `closest` says the distance to the branch may be, where that to the
    /// axis of this part is `d`, for one of radius `r`: past a joint, where that is
    /// rounded, and where the branch gets thinner.
    pub fn play(&self, d: f64, r: f64) -> f64 {
        if self.share == Share::All {
            return 0.0;
        }
        let lean = |j: &Joint| j.lean[0].hypot(j.lean[1]);
        let most = lean(&self.joints[0]).max(lean(&self.joints[1]));
        let past = 1.0 - 1.0 / (1.0 + most * most).sqrt();
        d * (past + 0.5 * self.steep * self.steep) + ROUNDED * r
    }
    /// Where `p` is on the bark, when it is `t` along the axis: how far along the branch,
    /// in radii of its thickest part, and which way around it.
    #[inline]
    pub fn on_bark(&self, p: &V4, t: f64) -> (f64, f64) {
        let (n, m) = (mdot(p, &self.n0), mdot(p, &self.m0));
        let mut along = t;
        if self.joined() && self.share == Share::All {
            // between the joints, which are those of its neighbours too: how far along the
            // nearest point of the axis is would jump there
            let (after, before) = self.between(p, n, m);
            let whole = (after + before).max(-0.3 * mdot(p, &self.a) * self.len);
            along = self.len * (after / whole).clamp(-1.0, 2.0);
        }
        ((self.s0 + along) / self.rref, m.atan2(n))
    }
    /// `Chain::run` at a place that is `along`, as `on_bark` gives it.
    pub fn run_at(&self, along: f64) -> f64 {
        let part = (along * self.rref - self.s0) / self.len.max(1e-9);
        self.run.0 + (self.run.1 - self.run.0) * part
    }
    /// Signed distance to the capsule surface (without bark detail).
    #[inline]
    pub fn sdf(&self, p: &V4) -> f64 {
        let (d, t, _) = self.closest(p);
        d - self.radius_at(t)
    }
    /// Bounding radius around the midpoint.
    pub fn bound(&self) -> (V4, f64) {
        let mid = hnorm(&add(&self.a, &self.b));
        (mid, self.len * 0.5 + self.r0.max(self.r1))
    }
}

/// A part of a solid that falls in one order-`CHUNK` block, kept in that block's chart.
#[derive(Clone, Debug)]
pub struct Piece {
    pub chunk: Cell,
    /// Map from the slot chart to the chunk chart.
    pub map: M4,
    /// (chain index, first point, last point).
    pub runs: Vec<(usize, usize, usize)>,
    pub balls: Vec<usize>,
    /// A ball around everything in it: middle (slot chart) and radius.
    pub around: (V4, f64),
}

impl Piece {
    /// Its runs without the stretches that have gaps.
    pub fn runs_but(&self, left_out: &[Gap]) -> Vec<(usize, usize, usize)> {
        let mut out = vec![];
        for &(ci, a, b) in &self.runs {
            let mut from = a;
            let here = left_out.iter().map(|g| g.stretch);
            for (_, k) in here.filter(|s| s.0 == ci && (a..b).contains(&s.1)) {
                if k > from {
                    out.push((ci, from, k));
                }
                from = k + 1;
            }
            if b > from {
                out.push((ci, from, b));
            }
        }
        out
    }
}

/// What of a solid matters in one cell: indices of its capsules and features.
#[derive(Clone, Debug, Default)]
pub struct Here {
    pub caps: Vec<u32>,
    pub features: Vec<u32>,
    /// Of its balls, those that hang there.
    pub fruits: Vec<u32>,
}

/// One slot's generated solid: the chains and balls its content is made of, the
/// capsules the distance field is built from, and the chunk pieces the mesher
/// and culling work on.
#[derive(Clone, Debug)]
pub struct Solid {
    pub slot: Cell,
    pub chains: Vec<Chain>,
    pub balls: Vec<Ball>,
    /// The light of its fruits.
    pub shine: Arc<Shine>,
    /// Lumps, holes and resin, in the slot chart.
    pub features: Vec<Feature>,
    /// The pieces of limb with holes in them, as rods: no leaves are drawn in there.
    pub halls: Vec<Feature>,
    /// Capsules in the slot chart (the input to the distance field).
    pub caps: Vec<Capsule>,
    pub pieces: Vec<Piece>,
    /// Which piece each capsule is in.
    pub piece_of: Vec<u32>,
    pub(crate) by_cell: OnceLock<HashMap<Cell, Here>>,
    pub grain: Grain,
    pub root: V4,
    /// Dimensionless pull of this solid's chains (1.0 = the world's standard
    /// pull), copied to every capsule for gravity. Rules take it from the world
    /// params; test worlds set their own.
    pub g_rel: f64,
}

impl Solid {
    /// Whether any of it is within `d` of `at` (slot chart).
    pub fn comes_within(&self, d: f64, at: &V4) -> bool {
        let near = |p: &V4, r: f64| -mdot(p, at) < (d + r).cosh();
        let limb = |c: &Chain| c.pts.iter().zip(&c.rs).any(|(p, r)| near(p, *r));
        self.chains.iter().any(limb) || self.balls.iter().any(|b| near(&b.c, b.r))
    }
}

/// The slot the player spawns in: the order-`SLOT` block around the origin.
pub fn spawn_slot() -> Cell {
    block_of(Cell::new(0, 0, 0), SLOT)
}

impl Solid {
    /// The one shape a sphere or plane world is made of. Every slot has the same one,
    /// in its own chart, and answers for it in its own cells only.
    pub fn whole(&self) -> Option<&Capsule> {
        self.caps.first().filter(|c| c.kind != CapsuleKind::Tube)
    }
    /// The chain a capsule belongs to, and the point of it where the capsule begins.
    pub fn stretch(&self, cap: usize) -> (usize, usize) {
        let mut k = cap;
        for (ci, ch) in self.chains.iter().enumerate() {
            let n = ch.pts.len() - 1;
            if k < n {
                return (ci, k);
            }
            k -= n;
        }
        unreachable!("capsule {cap} of {}", self.caps.len())
    }
    /// The cells it matters to, and what of it matters there. This is worked out
    /// when first asked for, and takes longer than growing the tree.
    pub fn by_cell(&self) -> &HashMap<Cell, Here> {
        self.by_cell.get_or_init(|| {
            let mut out: HashMap<Cell, Here> = HashMap::new();
            for (i, c) in self.caps.iter().enumerate() {
                let (mid, rb) = c.bound();
                for cell in crate::field::cells_near(self.slot, &mid, rb + FIELD_MARGIN) {
                    out.entry(cell).or_default().caps.push(i as u32);
                }
            }
            for (i, x) in self.features.iter().enumerate() {
                let (mid, rb) = x.bound();
                for cell in crate::field::cells_near(self.slot, &mid, rb + FIELD_MARGIN) {
                    out.entry(cell).or_default().features.push(i as u32);
                }
            }
            for (i, b) in self.balls.iter().enumerate() {
                if !crate::fruits::hangs(b.kind) {
                    continue;
                }
                for cell in crate::field::cells_near(self.slot, &b.c, b.r + FIELD_MARGIN) {
                    out.entry(cell).or_default().fruits.push(i as u32);
                }
            }
            out
        })
    }
}

/// Which order-`CHUNK` block contains `p` (given in the chart of `slot`).
pub(crate) fn chunk_of(slot: Cell, p: &V4) -> Cell {
    let (c, _) = locate(slot, p);
    block_of(c, CHUNK)
}

/// `v`, turned the shortest way that takes `from` to `to`. All are unit tangents at one
/// point.
fn turned(v: &V4, from: &V4, to: &V4) -> V4 {
    let k = 1.0 / (1.0 + mdot(from, to)).max(1e-3);
    let (f, t) = (mdot(v, from), mdot(v, to));
    // v goes to v - (v·from + v·to) k (from + to) + 2 (v·from) to
    lin(
        v,
        1.0,
        &lin(from, -(f + t) * k, to, 2.0 * f - (f + t) * k),
        1.0,
    )
}

/// Sweep a polyline into a chain: drop duplicates, transport a frame along it,
/// measure arc length, and pick the tube's side count from its widest radius.
pub(crate) fn make_chain(pts: Vec<V4>, rs: Vec<f64>, grain: &Grain) -> Option<Chain> {
    let mut p2 = vec![pts[0]];
    let mut r2 = vec![rs[0]];
    for k in 1..pts.len() {
        if hdist(&pts[k], p2.last().unwrap()) > 1e-6 {
            p2.push(pts[k]);
            r2.push(rs[k]);
        }
    }
    if p2.len() < 2 {
        return None;
    }
    let n = p2.len();
    let mut ch = Chain {
        pts: p2,
        rs: r2,
        ..Default::default()
    };
    for k in 0..n {
        let p = ch.pts[k];
        let t = if k == 0 {
            toward(&p, &ch.pts[1])
        } else if k == n - 1 {
            scale(&toward(&p, &ch.pts[k - 1]), -1.0)
        } else {
            snorm(&tangent_at(
                &p,
                &lin(
                    &toward(&p, &ch.pts[k + 1]),
                    1.0,
                    &toward(&p, &ch.pts[k - 1]),
                    -1.0,
                ),
            ))
        };
        let s = if k == 0 {
            0.0
        } else {
            ch.s[k - 1] + hdist(&ch.pts[k - 1], &p)
        };
        ch.s.push(s);
        ch.run.push(if k == 0 {
            0.0
        } else {
            let [a, b] = [ch.rs[k - 1], ch.rs[k]].map(|r| r.max(1e-4));
            // the mean of 1 / r where r goes evenly from a to b
            let per = if (b / a - 1.0).abs() < 1e-3 {
                2.0 / (a + b)
            } else {
                (b / a).ln() / (b - a)
            };
            ch.run[k - 1] + (s - ch.s[k - 1]) * per
        });
        let (e1, e2) = if k == 0 {
            let [_, a, b] = complete_basis(&p, &[t]);
            (a, b)
        } else if grain.ridges {
            // from the way it goes at the last point to the straight part between, and
            // from that to the way it goes here
            let last = ch.pts[k - 1];
            let (out, back) = (toward(&last, &p), toward(&p, &last));
            let turn = |e: &V4| {
                let e = tangent_at(&p, &turned(e, &ch.along[k - 1], &out));
                turned(&e, &scale(&back, -1.0), &t)
            };
            let e1 = snorm(&orth_to(&turn(&ch.e1[k - 1]), &t));
            let e2 = snorm(&orth_to(&orth_to(&turn(&ch.e2[k - 1]), &t), &e1));
            (e1, e2)
        } else {
            let e1 = snorm(&orth_to(&tangent_at(&p, &ch.e1[k - 1]), &t));
            let e2 = snorm(&orth_to(&orth_to(&tangent_at(&p, &ch.e2[k - 1]), &t), &e1));
            (e1, e2)
        };
        ch.e1.push(e1);
        ch.e2.push(e2);
        ch.along.push(t);
    }
    ch.widest = ch.rs.iter().cloned().fold(0.0, f64::max);
    ch.sides =
        ((6.0 + std::f64::consts::TAU * ch.widest.sinh() / 0.07).ceil() as usize).clamp(6, 36);
    Some(ch)
}

/// Sweep every chain of a solid into the capsules the distance field is built
/// from. Each chain's capsules share a per-solid, per-chain id for gravity.
pub(crate) fn build_caps(solid: &mut Solid) {
    let base = hash_n(0, &[solid.slot.i, solid.slot.j, solid.slot.k]) as u64;
    for (ci, ch) in solid.chains.iter().enumerate() {
        let rref = ch.bark_scale(&solid.grain);
        for k in 0..ch.pts.len() - 1 {
            let mut c = Capsule::new(
                ch.pts[k],
                ch.pts[k + 1],
                ch.rs[k],
                ch.rs[k + 1],
                ch.e1[k],
                ch.s[k],
                rref,
            );
            c.chain = (base << 20) ^ ci as u64;
            c.run = (ch.run[k], ch.run[k + 1]);
            c.g_rel = solid.g_rel;
            c.grain = solid.grain;
            if c.joined() {
                c.join(ch, k);
            }
            solid.caps.push(c);
        }
    }
}

/// Split a solid's chains and balls into the order-`CHUNK` pieces the mesher
/// and culling work on, each kept in its chunk's chart.
pub(crate) fn build_pieces(solid: &mut Solid) {
    let slot = solid.slot;
    let mut index: HashMap<Cell, usize> = HashMap::new();
    let mut pieces: Vec<Piece> = vec![];
    let mut piece_at = |p: &V4, pieces: &mut Vec<Piece>| -> usize {
        let c = chunk_of(slot, p);
        *index.entry(c).or_insert_with(|| {
            pieces.push(Piece {
                chunk: c,
                map: chart_map(slot, c),
                runs: vec![],
                balls: vec![],
                around: (ORIGIN, 0.0),
            });
            pieces.len() - 1
        })
    };
    let mut piece_of = Vec::with_capacity(solid.caps.len());
    for (ci, ch) in solid.chains.iter().enumerate() {
        let n = ch.pts.len();
        let mut cur = usize::MAX;
        let mut start = 0;
        for k in 0..n - 1 {
            let mid = hnorm(&add(&ch.pts[k], &ch.pts[k + 1]));
            let pi = piece_at(&mid, &mut pieces);
            piece_of.push(pi as u32);
            if pi != cur {
                if cur != usize::MAX {
                    pieces[cur].runs.push((ci, start, k));
                }
                cur = pi;
                start = k;
            }
        }
        pieces[cur].runs.push((ci, start, n - 1));
    }
    for (bi, b) in solid.balls.iter().enumerate() {
        let pi = piece_at(&b.c, &mut pieces);
        pieces[pi].balls.push(bi);
    }
    for piece in &mut pieces {
        let runs = piece.runs.iter();
        let limbs = runs.flat_map(|&(ci, a, b)| {
            let ch = &solid.chains[ci];
            (a..=b).map(|k| (ch.pts[k], ch.rs[k]))
        });
        // leaves have lumps
        let balls = piece.balls.iter().map(|&i| &solid.balls[i]);
        let all: Vec<(V4, f64)> = limbs.chain(balls.map(|b| (b.c, 1.3 * b.r))).collect();
        let sum = all.iter().fold([0.0; 4], |s, x| add(&s, &x.0));
        let mid = hnorm(&sum);
        let reach = all.iter().map(|x| hdist(&mid, &x.0) + x.1);
        piece.around = (mid, reach.fold(0.0, f64::max));
    }
    solid.pieces = pieces;
    solid.piece_of = piece_of;
}
