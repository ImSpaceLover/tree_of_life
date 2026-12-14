//! Debug view of collision: the surface physics feels around the player, meshed with
//! marching cubes from the same field queries the player's collision uses. Drawn as
//! a wireframe over the terrain, so wherever wire and drawn terrain part ways, what
//! you see is not what you hit.

use crate::lorentz::*;
use crate::mesh::{MeshData, MAT_GLOW};
use crate::player::FieldQuery;
use crate::tiling::Cell;
use crate::voxel::{case_table, EDGES};
use std::collections::HashMap;

pub const COLOR: [f32; 3] = [0.25, 1.0, 0.35];

/// Mesh the zero set of `f` in a cube `2 half_m` wide around `center` (chart of
/// `cell`), lined up with the tangent `axes`, sampled every `step_m` meters.
pub fn collision_mesh(
    f: &mut dyn FieldQuery,
    cell: Cell,
    center: &V4,
    axes: [V4; 3],
    half_m: f64,
    step_m: f64,
    r_m: f64,
) -> MeshData {
    let n = ((2.0 * half_m / step_m).round() as usize).max(2);
    let n1 = n + 1;
    let at = |i: usize, j: usize, k: usize| i + n1 * (j + n1 * k);
    let local = |g: [f64; 3]| {
        [
            g[0] * step_m - half_m,
            g[1] * step_m - half_m,
            g[2] * step_m - half_m,
        ]
    };
    let point = |g: [f64; 3]| -> V4 {
        let o = local(g);
        let w = add(
            &add(&scale(&axes[0], o[0]), &scale(&axes[1], o[1])),
            &scale(&axes[2], o[2]),
        );
        let l = mdot(&w, &w).max(0.0).sqrt();
        if l < 1e-12 {
            *center
        } else {
            exp_map(center, &scale(&w, 1.0 / l), l / r_m)
        }
    };
    let mut val = vec![0f64; n1 * n1 * n1];
    for k in 0..n1 {
        for j in 0..n1 {
            for i in 0..n1 {
                val[at(i, j, k)] = f.at(cell, &point([i as f64, j as f64, k as f64]));
            }
        }
    }
    let grad = |i: usize, j: usize, k: usize| -> [f64; 3] {
        let d = |a: usize, b: usize| val[a] - val[b];
        let gx = if i == 0 {
            d(at(1, j, k), at(0, j, k))
        } else if i == n {
            d(at(n, j, k), at(n - 1, j, k))
        } else {
            0.5 * d(at(i + 1, j, k), at(i - 1, j, k))
        };
        let gy = if j == 0 {
            d(at(i, 1, k), at(i, 0, k))
        } else if j == n {
            d(at(i, n, k), at(i, n - 1, k))
        } else {
            0.5 * d(at(i, j + 1, k), at(i, j - 1, k))
        };
        let gz = if k == 0 {
            d(at(i, j, 1), at(i, j, 0))
        } else if k == n {
            d(at(i, j, n), at(i, j, n - 1))
        } else {
            0.5 * d(at(i, j, k + 1), at(i, j, k - 1))
        };
        [gx, gy, gz]
    };
    let table = case_table();
    let mut m = MeshData::default();
    let mut vmap: HashMap<(usize, usize), i32> = HashMap::new();
    let corner = |c: usize, i: usize, j: usize, k: usize| {
        (i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1))
    };
    for k in 0..n {
        for j in 0..n {
            for i in 0..n {
                let mut case = 0usize;
                for c in 0..8 {
                    let (a, b, cc) = corner(c, i, j, k);
                    if val[at(a, b, cc)] < 0.0 {
                        case |= 1 << c;
                    }
                }
                if case == 0 || case == 255 {
                    continue;
                }
                for poly in &table[case] {
                    let mut vs = Vec::with_capacity(poly.len());
                    for &e in poly {
                        let (ca, cb) = EDGES[e];
                        let pa = corner(ca, i, j, k);
                        let pb = corner(cb, i, j, k);
                        let (ia, ib) = (at(pa.0, pa.1, pa.2), at(pb.0, pb.1, pb.2));
                        let vi = *vmap.entry((ia.min(ib), ia.max(ib))).or_insert_with(|| {
                            let t = (val[ia] / (val[ia] - val[ib])).clamp(0.0, 1.0);
                            let lerp = |x: usize, y: usize| x as f64 + (y as f64 - x as f64) * t;
                            let p = point([lerp(pa.0, pb.0), lerp(pa.1, pb.1), lerp(pa.2, pb.2)]);
                            let (ga, gb) = (grad(pa.0, pa.1, pa.2), grad(pb.0, pb.1, pb.2));
                            let g: Vec<f64> = (0..3).map(|q| ga[q] + (gb[q] - ga[q]) * t).collect();
                            let w = add(
                                &add(&scale(&axes[0], g[0]), &scale(&axes[1], g[1])),
                                &scale(&axes[2], g[2]),
                            );
                            let nrm = snorm(&tangent_at(&p, &w));
                            m.vert(&p, &nrm, COLOR, [0.0, 0.0, MAT_GLOW])
                        });
                        vs.push(vi);
                    }
                    for q in 1..vs.len() - 1 {
                        m.idx.extend_from_slice(&[vs[0], vs[q], vs[q + 1]]);
                    }
                }
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ball(V4, f64);
    impl FieldQuery for Ball {
        fn at(&mut self, _c: Cell, p: &V4) -> f64 {
            hdist(&self.0, p) - self.1
        }
    }

    #[test]
    fn meshes_a_ball_where_the_field_says() {
        let r_m = 1000.0;
        let c = ORIGIN;
        let axes = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        let m = collision_mesh(
            &mut Ball(c, 4.0 / r_m),
            Cell::new(0, 0, 0),
            &c,
            axes,
            6.0,
            0.5,
            r_m,
        );
        assert!(m.tris() > 50);
        for p in &m.pos {
            let q = [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64];
            assert!((hdist(&hnorm(&q), &c) * r_m - 4.0).abs() < 0.1);
        }
    }
}
