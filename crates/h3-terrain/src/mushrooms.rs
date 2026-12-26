//! Glowing mushrooms in hollow limbs and knotholes.
//!
//! They aren't part of the ground: nothing collides with them, and the shape of a tree
//! knows nothing of them. The seed says where they stand. They are drawn in the chunk of
//! ground they stand on, and their light is in its vertices like that of fruits (see
//! `shine`). One whose ground was dug away or buried is gone for good. Nobody has to
//! remember that: the ground does.

use crate::features::{self, Feature};
use crate::lorentz::*;
use crate::mesh::{MeshData, MAT_CAP, MAT_VOXEL};
use crate::rng::Rng;
use std::f64::consts::TAU;

/// Tells these dice from those of the rest of the tree.
pub const TAG: i64 = 0x6107;
/// So many of the halls and of the knotholes have any.
const HALLS: f64 = 0.7;
const KNOTHOLES: f64 = 0.4;

/// A place in a tree that no light reaches: a line through the middle of it, how wide it is
/// there, and which way is out of the limb.
#[derive(Clone, Debug)]
pub struct Room(pub Vec<(V4, f64, V4)>);

/// A few mushrooms together.
#[derive(Clone, Copy, Debug)]
pub struct Cluster {
    /// Where the ground is, and which way is away from it.
    pub at: V4,
    pub up: V4,
    /// The radius of the largest cap (R).
    pub r: f64,
    seed: u32,
}

impl Cluster {
    pub fn transformed(&self, m: &M4) -> Cluster {
        Cluster {
            at: hnorm(&m.apply(&self.at)),
            up: snorm(&m.apply(&self.up)),
            ..*self
        }
    }

    /// Add it to a mesh in the same chart. Whoever calls this lights what is new.
    pub fn draw(&self, m: &mut MeshData) {
        const SIDES: usize = 10;
        const CAP: [f32; 3] = [0.40, 0.86, 0.95];
        const STEM: [f32; 3] = [0.62, 0.66, 0.60];
        let mut dice = Rng::new(self.seed);
        let [_, x, y] = complete_basis(&self.at, &[self.up]);
        let turn = TAU * dice.next();
        let n = 4 + (dice.next() * 4.0) as usize;
        for i in 0..n {
            let s = self.r * if i == 0 { 1.0 } else { dice.range(0.35, 0.75) };
            let off = self.r * if i == 0 { 0.0 } else { dice.range(1.1, 2.1) };
            let th = turn + TAU * (i as f64 + dice.range(-0.3, 0.3)) / (n - 1) as f64;
            let high = s * dice.range(1.2, 2.2);
            // the ground isn't flat: they begin in it
            let foot = -0.5 * self.r;
            let lean = 0.25 * off;
            // a ring around it so high, `tilt` says how much it faces up
            let ring = |m: &mut MeshData, h: f64, r: f64, tilt: f64, c: [f32; 3], mat: f32| {
                let base = m.pos.len() as i32;
                let away = off + lean * (h / high).max(0.0);
                for k in 0..=SIDES {
                    let a = TAU * k as f64 / SIDES as f64;
                    let across = lin(
                        &x,
                        away * th.cos() + r * a.cos(),
                        &y,
                        away * th.sin() + r * a.sin(),
                    );
                    let v = lin(&self.up, h, &across, 1.0);
                    let far = mdot(&v, &v).max(0.0).sqrt();
                    let p = if far < 1e-12 {
                        self.at
                    } else {
                        exp_map(&self.at, &scale(&v, 1.0 / far), far)
                    };
                    let out = lin(&x, a.cos(), &y, a.sin());
                    let nrm = lin(&out, tilt.cos(), &self.up, tilt.sin());
                    m.vert(&p, &snorm(&tangent_at(&p, &nrm)), c, [0.0, 0.0, mat]);
                }
                base
            };
            let stem = ring(m, foot, 0.22 * s, 0.0, STEM, MAT_VOXEL);
            ring(m, high, 0.15 * s, 0.0, STEM, MAT_VOXEL);
            m.grid(stem, 1, SIDES);
            // from under it round the rim to the top
            let cap = ring(m, high + 0.05 * s, 0.1 * s, -1.3, CAP, MAT_CAP);
            ring(m, high - 0.12 * s, s, -0.2, CAP, MAT_CAP);
            ring(m, high + 0.28 * s, 0.72 * s, 0.9, CAP, MAT_CAP);
            ring(m, high + 0.45 * s, 0.0, 1.57, CAP, MAT_CAP);
            m.grid(cap, 3, SIDES);
        }
    }
}

/// What grows in `rooms`, which `holes` cut out of the wood.
pub fn grow(seed: u32, rooms: &[Room], holes: &[Feature]) -> Vec<Cluster> {
    let mut dice = Rng::new(seed);
    let mut all = vec![];
    for Room(path) in rooms {
        let hall = path.len() > 1;
        let some = dice.next() < if hall { HALLS } else { KNOTHOLES };
        let many = match (some, hall) {
            (false, _) => 0,
            (_, true) => 5 + (dice.next() * 5.0) as usize,
            _ => 1,
        };
        for i in 0..many {
            let f = (i as f64 + dice.next()) / many as f64 * (path.len() - 1) as f64;
            let (k, wide) = (f as usize, path[f as usize].1);
            let next = &path[(k + 1).min(path.len() - 1)];
            let g = f - k as f64;
            let from = hnorm(&lin(&path[k].0, 1.0 - g, &next.0, g));
            let out = lin(&path[k].2, 1.0 - g, &next.2, g);
            let [out, side, _] = complete_basis(&from, &[snorm(&tangent_at(&from, &out))]);
            // down is toward the axis: on the floor, and some way up the walls
            let a = dice.range(-1.0, 1.0) * if hall { 1.7 } else { 0.4 };
            let to = lin(&out, -a.cos(), &side, a.sin());
            let r = if hall {
                dice.range(0.0008, 0.0018)
            } else {
                (0.25 * wide).clamp(0.0004, 0.0012)
            };
            let seed = (dice.next() * u32::MAX as f64) as u32;
            let near = features::near(holes, &from, 4.0 * wide);
            all.extend(wall(&near, &from, &to, 2.0 * wide).map(|(at, up)| Cluster {
                at,
                up,
                r,
                seed,
            }));
        }
    }
    all
}

/// Where you meet the wall of the hole `from` is in, going `to`, and which way is away
/// from it. All around the hole is wood. No farther than `most`: there another begins.
fn wall(holes: &[Feature], from: &V4, to: &V4, most: f64) -> Option<(V4, V4)> {
    let air = |p: &V4| features::shape(holes, p, -1.0).f;
    let mut far = 0.0;
    for _ in 0..60 {
        let p = exp_map(from, to, far);
        let left = air(&p);
        // a step may lead a little too far, where holes melt together
        if left.abs() < 1e-6 {
            let b = complete_basis(&p, &[]);
            let slope = |u: &V4| air(&exp_map(&p, u, 1e-5)) - air(&exp_map(&p, u, -1e-5));
            let up = b.iter().fold([0.0; 4], |s, u| lin(&s, 1.0, u, slope(u)));
            return (far > 0.0 && mdot(&up, &up) > 0.0).then(|| (p, snorm(&up)));
        }
        far += left;
        if far > most {
            break;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::Stuff;
    use crate::field::FieldIndex;
    use crate::params::WorldParams;
    use crate::solid::{spawn_slot, Solid};
    use crate::tiling::*;
    use crate::tree::generate;
    use std::collections::HashMap;
    use std::sync::Arc;

    fn tree() -> Solid {
        generate(&WorldParams::default(), spawn_slot())
    }

    /// Each stands on wood, with air above it, where the tree has a hole. The numbers are
    /// those of a tree with some of each.
    #[test]
    fn they_stand_on_the_walls_of_hollows() {
        let t = tree();
        let holes: Vec<Feature> = (t.features.iter())
            .filter(|f| f.stuff == Stuff::Hole)
            .copied()
            .collect();
        let glow = &t.shine.glow;
        assert!((50..1000).contains(&glow.len()), "{} of them", glow.len());
        let mut index = FieldIndex::new();
        index.add_solid(&t);
        let solids = HashMap::from([(t.slot, Arc::new(t.clone()))]);
        let mut firm = 0;
        for c in glow {
            assert!((0.0003..0.002).contains(&c.r));
            // farther from the middle of a chart, numbers are larger and so are errors
            let near = 1e-12 * c.at[3] * c.at[3];
            assert!(mdot(&c.at, &c.up).abs() < near);
            assert!((mdot(&c.up, &c.up) - 1.0).abs() < near);
            let near = features::near(&holes, &c.at, 0.05);
            let air = |h: f64| features::shape(&near, &exp_map(&c.at, &c.up, h), -1.0).f;
            assert!(air(-0.0005) < 0.0 && air(0.0).abs() < 1e-5 && air(0.0005) > 0.0);
            let (cell, m) = locate(t.slot, &c.at);
            let field = index.cell_field(&solids, cell);
            let at = |h: f64| field.eval(&m.apply(&exp_map(&c.at, &c.up, h)));
            firm += (at(-0.0008) < 0.0 && at(0.0008) > 0.0) as usize;
        }
        // a few stand where a hole leads out of the wood
        assert!(firm * 100 > glow.len() * 97, "{firm} of {}", glow.len());
    }

    #[test]
    fn a_seed_grows_the_same_ones() {
        let (a, b) = (tree(), tree());
        assert_eq!(a.shine.glow.len(), b.shine.glow.len());
        for (a, b) in a.shine.glow.iter().zip(&b.shine.glow) {
            assert_eq!((a.at, a.up, a.r, a.seed), (b.at, b.up, b.r, b.seed));
        }
    }

    /// Their light fills a hollow and never comes out through the bark.
    #[test]
    fn they_shine_only_where_the_sky_does_not() {
        let t = tree();
        let c = t.shine.glow[0];
        let p = exp_map(&c.at, &c.up, 0.004);
        let (sky, all) = t.shine.at(&p);
        assert_eq!(t.shine.in_the_open(&p, 1.0), (sky, all));
        let (from, inside) = t.shine.in_the_open(&p, 0.0);
        assert!(inside > 0.5, "{inside}");
        assert!(mdot(&from, &c.up) < 0.0, "it comes from the ground up");
        let half = t.shine.in_the_open(&p, 0.5).1;
        assert!((half - 0.5 * (all + inside)).abs() < 1e-9);
    }

    #[test]
    fn a_cluster_is_well_made() {
        let mut m = MeshData::default();
        tree().shine.glow[0].draw(&mut m);
        assert!((400..1500).contains(&m.tris()), "{}", m.tris());
        assert!(m.idx.iter().all(|i| (*i as usize) < m.pos.len()));
        for p in &m.pos {
            let p = p.map(|x| x as f64);
            assert!((mdot(&p, &p) + 1.0).abs() < 1e-6 * p[3] * p[3]);
        }
        assert!(m.ex.iter().any(|e| e[2] == MAT_CAP));
    }
}
