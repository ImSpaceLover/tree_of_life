//! Generator A: the tree rules — turtle growth, branching and foliage. The
//! general geometry those rules build on (chains, capsules, [`Solid`], chunk
//! pieces) lives in [`crate::solid`].

use crate::lorentz::*;
use crate::params::*;
use crate::rng::{hash_n, Rng};
use crate::solid::{build_caps, build_pieces, make_chain, spawn_slot, Ball, BallKind, Solid};
use crate::testworld::TestWorld;
use crate::tiling::*;

/// Where a slot's tree is rooted and whether it has one. Cheap: used to reject slots
/// before generating them.
pub fn seed_of(params: &WorldParams, slot: Cell) -> (V4, bool) {
    let mut r = Rng::new(hash_n(
        params.seed,
        &[slot.i, slot.j, slot.k, 991, GEN_VERSION],
    ));
    let root = root_point(&mut r);
    let spawn = slot == spawn_slot();
    // Test worlds put a solid in every slot: `candidate_slots` rejects slots
    // through this, so there they must all exist.
    (
        root,
        spawn || params.test != TestWorld::Default || r.next() < params.rules.density,
    )
}
/// Where in its slot a root can be: the range of both horizontal half-space
/// coordinates, and that of the height.
pub const ROOT_BOX: ([f64; 2], [f64; 2]) = ([0.25, 0.75], [1.0 / 32.0, 6.0 / 32.0]);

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
    let reach = SOLID_REACH - hdist(root, p);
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

/// A tree as it grows, before anything is built from it: enough to draw one that is far
/// away. In the slot's chart.
pub struct Growth {
    pub root: V4,
    pub tint: f64,
    /// The points and radii of each limb, the trunk first.
    pub limbs: Vec<(Vec<V4>, Vec<f64>)>,
    pub balls: Vec<Ball>,
}

/// Grow the tree of a slot (nothing if the slot has none). Deterministic. Test worlds
/// have no trees: see [`generate`].
pub fn grow(params: &WorldParams, slot: Cell) -> Growth {
    let (root, exists) = seed_of(params, slot);
    let mut rng = Rng::new(hash_n(
        params.seed,
        &[slot.i, slot.j, slot.k, 65, GEN_VERSION],
    ));
    let tint = rng.range(0.9, 1.1);
    let mut tree = Growth {
        root,
        tint,
        limbs: vec![],
        balls: vec![],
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
    (tree.limbs, tree.balls) = (g.chains, g.balls);
    tree
}

/// Generate the solid of a slot (empty if the slot has none). Deterministic.
pub fn generate(params: &WorldParams, slot: Cell) -> Solid {
    // Test worlds replace the tree rules entirely.
    if params.test != TestWorld::Default {
        let (root, _) = seed_of(params, slot);
        return crate::testworld::synthetic(params, slot, root);
    }
    let g = grow(params, slot);
    let mut tree = Solid {
        slot,
        chains: g
            .limbs
            .into_iter()
            .filter_map(|(pts, rs)| make_chain(pts, rs))
            .collect(),
        balls: g.balls,
        caps: vec![],
        pieces: vec![],
        tint: g.tint,
        root: g.root,
        g_rel: 1.0,
    };
    if !tree.chains.is_empty() {
        build_caps(&mut tree);
        build_pieces(&mut tree);
    }
    tree
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::Capsule;

    fn some_trees() -> Vec<Solid> {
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
                    assert!(hdist(&t.root, p) < SOLID_REACH + 0.3);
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
