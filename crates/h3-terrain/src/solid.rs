//! The general geometry of generated content: chains swept into tapered
//! capsules, the per-slot [`Solid`] they form, and the chunk pieces the field
//! index and the mesher work on. Content-agnostic: the tree rules (generator
//! A) live in [`crate::tree`] and build the solids defined here; test worlds
//! build them directly.

use crate::lorentz::*;
use crate::params::*;
use crate::rng::hash_n;
use crate::tiling::*;

/// A chain: a polyline with a radius per point, swept into a tapered tube.
#[derive(Clone, Debug, Default)]
pub struct Chain {
    pub pts: Vec<V4>,
    pub rs: Vec<f64>,
    /// Parallel-transported frame at each point, so tubes do not twist.
    pub e1: Vec<V4>,
    pub e2: Vec<V4>,
    /// Arc length at each point.
    pub s: Vec<f64>,
    /// Number of sides of the tube.
    pub sides: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BallKind {
    Leaf,
    Spore,
}

#[derive(Clone, Debug)]
pub struct Ball {
    pub c: V4,
    pub r: f64,
    pub kind: BallKind,
    pub hue: f64,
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
    /// Which chain this capsule belongs to (unique across solids), for gravity.
    pub chain: u64,
    /// Dimensionless pull of the chain relative to this world's standard: 1.0 is
    /// the standard pull, and the chain's surface gravity is that times the world's
    /// (`g_main · g_rel · surface_scale(r, girth)`). Zero means the chain does not
    /// pull. The same for every capsule of the chain.
    pub g_rel: f64,
    /// The solid's bark tint, so voxel terrain takes the same color as its tube.
    pub tint: f64,
    pub kind: CapsuleKind,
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
            chain: 0,
            g_rel: 0.0,
            tint: 1.0,
            kind: CapsuleKind::Tube,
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
            chain: 0,
            g_rel: 0.0,
            tint: 1.0,
            kind: CapsuleKind::Ball,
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
                    tint: self.tint,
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
    /// Largest radius in the piece (for culling).
    pub margin: f64,
}

/// One slot's generated solid: the chains and balls its content is made of, the
/// capsules the distance field is built from, and the chunk pieces the mesher
/// and culling work on.
#[derive(Clone, Debug)]
pub struct Solid {
    pub slot: Cell,
    pub chains: Vec<Chain>,
    pub balls: Vec<Ball>,
    /// Capsules in the slot chart (the input to the distance field).
    pub caps: Vec<Capsule>,
    pub pieces: Vec<Piece>,
    pub tint: f64,
    pub root: V4,
    /// Dimensionless pull of this solid's chains (1.0 = the world's standard
    /// pull), copied to every capsule for gravity. Rules take it from the world
    /// params; test worlds set their own.
    pub g_rel: f64,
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
}

/// Which order-`CHUNK` block contains `p` (given in the chart of `slot`).
pub(crate) fn chunk_of(slot: Cell, p: &V4) -> Cell {
    let (c, _) = locate(slot, p);
    block_of(c, CHUNK)
}

/// Sweep a polyline into a chain: drop duplicates, transport a frame along it,
/// measure arc length, and pick the tube's side count from its widest radius.
pub(crate) fn make_chain(pts: Vec<V4>, rs: Vec<f64>) -> Option<Chain> {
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
        let (e1, e2) = if k == 0 {
            let [_, a, b] = complete_basis(&p, &[t]);
            (a, b)
        } else {
            let e1 = snorm(&orth_to(&tangent_at(&p, &ch.e1[k - 1]), &t));
            let e2 = snorm(&orth_to(&orth_to(&tangent_at(&p, &ch.e2[k - 1]), &t), &e1));
            (e1, e2)
        };
        ch.e1.push(e1);
        ch.e2.push(e2);
    }
    let rmax = ch.rs.iter().cloned().fold(0.0, f64::max);
    ch.sides = ((6.0 + std::f64::consts::TAU * rmax.sinh() / 0.07).ceil() as usize).clamp(6, 36);
    Some(ch)
}

/// Sweep every chain of a solid into the capsules the distance field is built
/// from. Each chain's capsules share a per-solid, per-chain id for gravity.
pub(crate) fn build_caps(solid: &mut Solid) {
    let base = hash_n(0, &[solid.slot.i, solid.slot.j, solid.slot.k]) as u64;
    for (ci, ch) in solid.chains.iter().enumerate() {
        let rref = ch.rs[0].max(0.02);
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
            c.g_rel = solid.g_rel;
            c.tint = solid.tint;
            solid.caps.push(c);
        }
    }
}

/// Split a solid's chains and balls into the order-`CHUNK` pieces the mesher
/// and culling work on, each kept in its chunk's chart.
pub(crate) fn build_pieces(solid: &mut Solid) {
    use std::collections::HashMap;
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
                margin: 0.1,
            });
            pieces.len() - 1
        })
    };
    for (ci, ch) in solid.chains.iter().enumerate() {
        let n = ch.pts.len();
        let mut cur = usize::MAX;
        let mut start = 0;
        for k in 0..n - 1 {
            let mid = hnorm(&add(&ch.pts[k], &ch.pts[k + 1]));
            let pi = piece_at(&mid, &mut pieces);
            if pi != cur {
                if cur != usize::MAX {
                    pieces[cur].runs.push((ci, start, k));
                }
                cur = pi;
                start = k;
            }
            pieces[pi].margin = pieces[pi].margin.max(ch.rs[k] + 0.05);
        }
        pieces[cur].runs.push((ci, start, n - 1));
    }
    for (bi, b) in solid.balls.iter().enumerate() {
        let pi = piece_at(&b.c, &mut pieces);
        pieces[pi].balls.push(bi);
        pieces[pi].margin = pieces[pi].margin.max(b.r + 0.05);
    }
    solid.pieces = pieces;
}
