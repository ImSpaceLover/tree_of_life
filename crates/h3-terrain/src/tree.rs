//! Trees: generator A (turtle growth), branch chains with transported frames,
//! the capsules the distance field is built from, and the split into chunk pieces.

use crate::lorentz::*;
use crate::params::*;
use crate::rng::{hash_n, Rng};
use crate::tiling::*;

/// A branch: a polyline with a radius per point, swept into a tapered tube.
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

/// A tapered capsule around a geodesic segment, in some cell's chart.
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
    /// valid normals all along the axis (frame for bark detail around the branch).
    pub n0: V4,
    pub m0: V4,
    /// Arc length of the chain at `a`, and the chain's first radius (bark pattern scale).
    pub s0: f64,
    pub rref: f64,
    /// Which branch this capsule belongs to (unique across trees), for gravity.
    pub chain: u64,
    /// The tree's bark tint, so voxel terrain takes the same color as its tube.
    pub tint: f64,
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
            tint: 1.0,
        }
    }
    pub fn transformed(&self, m: &M4) -> Capsule {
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
    /// Closest point on the axis: (distance to axis, parameter t ∈ [0, len], closest point).
    #[inline]
    pub fn closest(&self, p: &V4) -> (f64, f64, V4) {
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

/// A part of a tree that falls in one order-`CHUNK` block, kept in that block's chart.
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

#[derive(Clone, Debug)]
pub struct Tree {
    pub slot: Cell,
    pub chains: Vec<Chain>,
    pub balls: Vec<Ball>,
    /// Capsules in the slot chart (the input to the distance field).
    pub caps: Vec<Capsule>,
    pub pieces: Vec<Piece>,
    pub tint: f64,
    pub root: V4,
}

/// Where a slot's tree is rooted and whether it has one. Cheap: used to reject slots
/// before generating them.
pub fn seed_of(params: &WorldParams, slot: Cell) -> (V4, bool) {
    let mut r = Rng::new(hash_n(
        params.seed,
        &[slot.i, slot.j, slot.k, 991, GEN_VERSION],
    ));
    let root = root_point(&mut r);
    let spawn = slot == spawn_slot();
    (root, spawn || r.next() < params.rules.density)
}
pub fn spawn_slot() -> Cell {
    block_of(Cell::new(0, 0, 0), SLOT)
}
fn root_point(r: &mut Rng) -> V4 {
    to_h(
        0.25 + 0.5 * r.next(),
        0.25 + 0.5 * r.next(),
        (1.0 / 32.0) * 6f64.powf(r.next()),
    )
}
fn rand_tan(p: &V4, r: &mut Rng) -> V4 {
    snorm(&tangent_at(
        p,
        &[r.next() - 0.5, r.next() - 0.5, r.next() - 0.5, 0.0],
    ))
}
/// Distance (R) a point may still go before leaving the tree's allowed region.
fn budget(root: &V4, p: &V4) -> f64 {
    let slot = SLOT_MARGIN - box_dist(to_half(p), 0.0, 0.0, 1.0, slot_bottom(), 2.0);
    let reach = TREE_REACH - hdist(root, p);
    slot.min(reach)
}

struct Grow<'a> {
    rules: &'a RulesA,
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
            self.balls.push(Ball { c, r, kind, hue });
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
        let ds = ru.step;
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
        let curv = self.rng.range(ru.curvature.0, ru.curvature.1);
        let spacing = ru.fork_spacing.0 + (ru.fork_spacing.1 - ru.fork_spacing.0) * ru.branching;
        let decay = ru.taper.powf(ds / len);
        let mut s = 0.0;
        let mut next = spacing * self.rng.range(0.6, 1.6) * if depth > 0 { 0.5 } else { 0.8 };
        let mut az = self.rng.next() * std::f64::consts::TAU;
        let soft = ru.boundary_soft;
        let mut ended_by_boundary = false;
        while s < len && self.nodes < ru.max_nodes {
            let yaw = curv * ((s * f[0] + ph[0]).sin() + 0.6 * (s * f[1] + ph[1]).sin());
            let pit = curv * ((s * f[2] + ph[2]).sin() + 0.6 * (s * f[3] + ph[3]).sin());
            let mut nt = lin(&lin(&t, 1.0, &n1, yaw * ds), 1.0, &n2, pit * ds);
            nt = lin(&nt, 1.0, &toward(&p, &LIGHT), ru.tropism * ds);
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
            if r < ru.min_radius {
                break;
            }
            if r < 0.05 && self.rng.next() < 0.1 * ru.foliage {
                let sz = self.rng.range(0.07, 0.12);
                self.clump(&p, sz);
            }
            if s >= next && depth < ru.max_depth && edge < 0.5 {
                next = s + spacing * self.rng.range(0.6, 1.6);
                let fs = self.rng.range(ru.side_fraction.0, ru.side_fraction.1);
                let inv = 1.0 / ru.pipe_exponent;
                let r_side = r * fs.powf(inv);
                r *= (1.0 - fs).powf(inv);
                az += 2.4;
                let a = self.rng.range(ru.fork_angle.0, ru.fork_angle.1);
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
        if ended_by_boundary && r > ru.min_radius * 2.0 {
            for _ in 0..3 {
                p = exp_map(&p, &snorm(&tangent_at(&p, &t)), ds * 0.3);
                r *= 0.4;
                pts.push(p);
                rs.push(r);
            }
        }
        if r < 0.07 || depth >= 2 {
            let sz = self.rng.range(ru.tip_clump.0, ru.tip_clump.1);
            self.clump(&p, sz);
        }
        (pts, rs)
    }
}

/// Generate the tree of a slot (empty if the slot has none). Deterministic.
pub fn generate(params: &WorldParams, slot: Cell) -> Tree {
    let (root, exists) = seed_of(params, slot);
    let mut rng = Rng::new(hash_n(
        params.seed,
        &[slot.i, slot.j, slot.k, 65, GEN_VERSION],
    ));
    let tint = rng.range(0.9, 1.1);
    let mut tree = Tree {
        slot,
        chains: vec![],
        balls: vec![],
        caps: vec![],
        pieces: vec![],
        tint,
        root,
    };
    if !exists {
        return tree;
    }
    let ru = &params.rules;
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
    let l1 = g.rng.range(ru.limb_length.0, ru.limb_length.1);
    let l2 = g.rng.range(ru.limb_length.0, ru.limb_length.1);
    let (a_pts, a_rs) = g.grow(root, axis, ru.girth, 0, l1, 1.0);
    let (b_pts, b_rs) = g.grow(root, scale(&axis, -1.0), ru.girth * 0.95, 0, l2, 1.0);
    let mut pts: Vec<V4> = a_pts.iter().rev().cloned().collect();
    pts.extend(b_pts.iter().skip(1));
    let mut rs: Vec<f64> = a_rs.iter().rev().cloned().collect();
    rs.extend(b_rs.iter().skip(1));
    g.chains.push((pts, rs));
    while let Some((p, t, r, depth, len)) = g.queue.pop_front() {
        if g.nodes >= ru.max_nodes {
            break;
        }
        let c = g.grow(p, t, r, depth, len, 1.3);
        g.chains.push(c);
    }
    tree.balls = g.balls;
    for (pts, rs) in g.chains {
        if let Some(ch) = make_chain(pts, rs) {
            tree.chains.push(ch);
        }
    }
    build_caps(&mut tree);
    build_pieces(&mut tree);
    tree
}

fn make_chain(pts: Vec<V4>, rs: Vec<f64>) -> Option<Chain> {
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

fn build_caps(tree: &mut Tree) {
    let base = crate::rng::hash_n(0, &[tree.slot.i, tree.slot.j, tree.slot.k]) as u64;
    for (ci, ch) in tree.chains.iter().enumerate() {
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
            c.tint = tree.tint;
            tree.caps.push(c);
        }
    }
}

/// Which order-`CHUNK` block contains `p` (given in the chart of `slot`).
pub fn chunk_of(slot: Cell, p: &V4) -> Cell {
    let (c, _) = locate(slot, p);
    block_of(c, CHUNK)
}

fn build_pieces(tree: &mut Tree) {
    use std::collections::HashMap;
    let slot = tree.slot;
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
    for (ci, ch) in tree.chains.iter().enumerate() {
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
    for (bi, b) in tree.balls.iter().enumerate() {
        let pi = piece_at(&b.c, &mut pieces);
        pieces[pi].balls.push(bi);
        pieces[pi].margin = pieces[pi].margin.max(b.r + 0.05);
    }
    tree.pieces = pieces;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some_trees() -> Vec<Tree> {
        let p = WorldParams::default();
        let s = spawn_slot();
        let mut v = vec![];
        for a in -2..=2 {
            for b in -2..=2 {
                let t = generate(&p, s.offset(a, b));
                if !t.chains.is_empty() {
                    v.push(t);
                }
            }
        }
        v
    }

    #[test]
    fn spawn_tree_exists_and_is_deterministic() {
        let p = WorldParams::default();
        let a = generate(&p, spawn_slot());
        let b = generate(&p, spawn_slot());
        assert!(!a.chains.is_empty());
        assert_eq!(a.caps.len(), b.caps.len());
        assert_eq!(a.chains[0].pts[5], b.chains[0].pts[5]);
    }

    #[test]
    fn limbs_taper_out_instead_of_being_cut() {
        let trees = some_trees();
        assert!(trees.len() >= 5);
        for t in &trees {
            for ch in &t.chains {
                let r_end = *ch.rs.last().unwrap();
                assert!(r_end < 0.07, "chain ends with radius {r_end}");
                for p in &ch.pts {
                    assert!(hdist(&t.root, p) < TREE_REACH + 0.3);
                }
            }
        }
    }

    #[test]
    fn pieces_cover_every_chain_segment() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let total: usize = t
            .pieces
            .iter()
            .flat_map(|p| p.runs.iter())
            .map(|r| r.2 - r.1)
            .sum();
        let segs: usize = t.chains.iter().map(|c| c.pts.len() - 1).sum();
        assert_eq!(total, segs);
    }

    #[test]
    fn capsule_closest_point_matches_brute_force() {
        let c = Capsule::new(
            to_h(0.2, 0.3, 0.5),
            to_h(0.8, 0.6, 0.3),
            0.1,
            0.05,
            [1.0, 0.0, 0.0, 0.0],
            0.0,
            0.1,
        );
        let mut r = Rng::new(3);
        for _ in 0..30 {
            let q = to_h(r.next(), r.next(), 0.2 + r.next());
            let (d, _, _) = c.closest(&q);
            let mut m = f64::MAX;
            for i in 0..=4000 {
                let tt = c.len * i as f64 / 4000.0;
                m = m.min(hdist(&q, &lin(&c.a, tt.cosh(), &c.t0, tt.sinh())));
            }
            assert!((m - d).abs() < 1e-6);
        }
    }
}
