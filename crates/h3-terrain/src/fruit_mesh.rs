//! Meshes of what hangs in a tree (see [`crate::fruits`]), up close and from afar.
//!
//! `ex` of a fruit is, like that of a clump of leaves, the direction from its middle in the
//! axes of its shape, as long as its radius. A flower has how far out on its petal a place
//! is and how far aside, in radii, then its radius and the number of the petal.

use crate::fruits::{hangs, is_fruit, skin, Body, HEART, PETAL, PETALS};
use crate::lorentz::*;
use crate::mesh::{MeshData, SPORE};
use crate::solid::{Ball, BallKind};
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

/// Materials: a petal, a fruit that isn't ripe, and one that is and shines.
pub const MAT_FLOWER: f32 = 0.63;
pub const MAT_UNRIPE: f32 = 0.7;
pub const MAT_FRUIT: f32 = 1.2;

/// A fruit's facets are at most so far (R) inside its shape, or you would float over them.
const FLAT: f64 = 1.25e-4;
/// Segments around a fruit up close.
const SIDES: (usize, usize) = (10, 24);

pub(crate) fn look(b: &Ball) -> ([f32; 3], f32) {
    // no two are quite the same
    let t = 0.92 + 0.16 * b.hue as f32;
    match b.kind {
        BallKind::Unripe => ([0.56 * t, 0.72, 0.30], MAT_UNRIPE),
        BallKind::Flower => ([1.0, 0.56 * t, 0.84 * t], MAT_FLOWER),
        _ => (SPORE, MAT_FRUIT),
    }
}

/// Segments around a fruit of radius `r` in full detail.
pub(crate) fn sides(r: f64) -> usize {
    let half = (1.0 - FLAT / (0.667 * r).max(FLAT)).acos();
    ((PI / half).ceil() as usize).clamp(SIDES.0, SIDES.1)
}

/// The skin of a mango where `n` segments go around it and half as many along it: the
/// direction, how far out, and which way it faces.
type Skin = Vec<([f64; 3], f64, [f64; 3])>;

fn rows(n: usize) -> usize {
    (n * 5 / 8).max(2)
}

fn mango(n: usize) -> &'static Skin {
    static ALL: [OnceLock<Skin>; SIDES.1 + 1] = [const { OnceLock::new() }; SIDES.1 + 1];
    ALL[n].get_or_init(|| grid(BallKind::Mango, n))
}

fn grid(kind: BallKind, n: usize) -> Skin {
    let mut all = vec![];
    for row in 0..=rows(n) {
        // closer together at both ends, where it bends most
        let f = row as f64 / rows(n) as f64;
        let ph = PI * (f - 0.5 * (TAU * f).sin() / TAU);
        for i in 0..=n {
            let th = TAU * i as f64 / n as f64;
            let u = [-ph.cos(), ph.sin() * th.cos(), ph.sin() * th.sin()];
            let (far, face) = skin(kind, u);
            all.push((u, far, face));
        }
    }
    all
}

impl MeshData {
    /// Something that hangs, with `n` segments around a fruit. `map` takes the chart of its
    /// solid to that of the mesh.
    pub(crate) fn hanging(&mut self, map: &M4, b: &Ball, n: usize) {
        debug_assert!(hangs(b.kind));
        let body = Body::of(b).transformed(map);
        let n = n.clamp(3, SIDES.1);
        match b.kind {
            BallKind::Flower => self.flower(&body, b, n >= SIDES.0),
            BallKind::Fruit => self.fruit(&body, b, n, &grid(b.kind, n)),
            _ => self.fruit(&body, b, n, mango(n)),
        }
    }

    fn fruit(&mut self, body: &Body, b: &Ball, n: usize, skin: &Skin) {
        let (col, mat) = look(b);
        let base = self.pos.len() as i32;
        for (u, far, face) in skin {
            let p = body.at(u.map(|x| x * far));
            self.vert(&p, &body.along(*face, &p), col, [0.0, 0.0, mat]);
            self.on_fruit(*u, b.r);
        }
        let at = |row: usize, i: usize| base + (row * (n + 1) + i) as i32;
        let rows = rows(n);
        for row in 0..rows {
            for i in 0..n {
                let (a, b) = (at(row, i), at(row + 1, i));
                // at each end all segments meet in a point
                if row + 1 < rows {
                    self.idx.extend([a, b, b + 1]);
                }
                if row > 0 {
                    self.idx.extend([a, b + 1, a + 1]);
                }
            }
        }
    }

    /// Say where on a fruit of radius `r` the last vertex is.
    fn on_fruit(&mut self, u: [f64; 3], r: f64) {
        let ex = self.ex.last_mut().unwrap();
        let [x, y, z] = u.map(|x| (x * r) as f32);
        (ex[0], ex[1], ex[3]) = (x, y, z);
    }

    fn petal_vert(&mut self, body: &Body, x: [f64; 3], face: [f64; 3], on: [f64; 2], b: &Ball) {
        let (col, mat) = look(b);
        let p = body.at(x);
        let ex = [on[0] as f32, on[1] as f32, mat];
        self.vert(&p, &body.along(face, &p), col, ex);
        self.ex.last_mut().unwrap()[3] = b.r as f32;
    }

    fn flower(&mut self, body: &Body, b: &Ball, all: bool) {
        // the middle of a petal lies a little deeper than its edges
        const DEEP: f64 = 0.35;
        let across: &[f64] = if all { &[-1.0, 0.0, 1.0] } else { &[-1.0, 1.0] };
        for k in 0..PETALS {
            let th = TAU * k as f64 / PETALS as f64;
            let (cos, sin) = (th.cos(), th.sin());
            let turned =
                |x: f64, out: f64, side: f64| [x, out * cos - side * sin, out * sin + side * cos];
            let base = self.pos.len() as i32;
            for (row, [x, out, wide]) in PETAL.iter().enumerate() {
                let two = &PETAL[row.max(1) - 1..=row.max(1)];
                let (dx, dy) = (two[1][0] - two[0][0], two[1][1] - two[0][1]);
                let long = dx.hypot(dy);
                for a in across {
                    let up = if *a == 0.0 { -DEEP * wide * 0.5 } else { 0.0 };
                    let at = turned(x + up, *out, a * wide);
                    let face = turned(dy / long, -dx / long, -DEEP * a);
                    self.petal_vert(body, at, face, [*out, a * wide], b);
                    self.ex.last_mut().unwrap()[4] = k as f32;
                }
            }
            self.grid(base, PETAL.len() - 1, across.len() - 1);
        }
        if !all {
            return;
        }
        // the heart: half of a low ball
        let base = self.pos.len() as i32;
        let [mid, r] = HEART;
        for (ph, n) in [(1.4f64, 6), (0.7, 6), (0.0, 1)] {
            for i in 0..n {
                let th = TAU * i as f64 / n as f64;
                let u = [ph.cos(), ph.sin() * th.cos(), ph.sin() * th.sin()];
                let at = [mid + r * u[0], r * u[1], r * u[2]];
                self.petal_vert(body, at, u, [0.0, 0.0], b);
                let ex = self.ex.last_mut().unwrap();
                (ex[0], ex[1], ex[4]) = (at[1] as f32, at[2] as f32, PETALS as f32);
            }
        }
        for i in 0..6 {
            let j = (i + 1) % 6;
            let [a, b, c, d] = [i, j, i + 6, j + 6].map(|x| base + x);
            self.idx.extend([a, c, b, b, c, d, c, base + 12, d]);
        }
    }

    /// The side of a fruit that faces `from`, for one that is far away: a fan of `sides`
    /// triangles, or a single one. It has the outline of the whole and is painted like it.
    pub(crate) fn hanging_far(&mut self, map: &M4, b: &Ball, from: &V4, sides: usize) {
        if b.kind == BallKind::Flower && sides > 3 {
            return self.hanging(map, b, 3);
        }
        let body = Body::of(b);
        let (col, mat) = look(b);
        let front = toward(&b.c, from);
        let [_, a1, a2] = complete_basis(&b.c, &[front]);
        // the middle bulges toward you, so the paint isn't that of a flat disc
        let own = |v: &V4| [0, 1, 2].map(|i| mdot(v, &body.axes[i]));
        let mut point = |out: &V4, far: f64, face: &V4| {
            let r = far * b.r;
            let p = lin(&b.c, r.cosh(), out, r.sinh());
            let face = transport(&b.c, &p, face);
            let i = self.vert(&map.apply(&p), &map.apply(&face), col, [0.0, 0.0, mat]);
            if is_fruit(b.kind) {
                self.on_fruit(own(out), b.r);
            } else {
                let ex = self.ex.last_mut().unwrap();
                (ex[0], ex[3]) = (0.62, b.r as f32);
            }
            i
        };
        // as large as the outline it stands for
        let step = TAU / sides as f64;
        let widen = (step / step.sin()).sqrt();
        let mut rim = vec![];
        for i in 0..sides {
            let th = step * i as f64;
            let out = lin(&a1, th.cos(), &a2, th.sin());
            let far = match b.kind {
                // its petals fill a third of the circle around it
                BallKind::Flower => 0.6,
                _ => skin(b.kind, own(&out)).0,
            };
            let face = if sides > 3 {
                out
            } else {
                snorm(&lin(&front, 1.0, &out, 0.7))
            };
            rim.push(point(&out, widen * far, &face));
        }
        if sides > 3 {
            let mid = point(&front, 0.6, &front);
            for i in 0..sides {
                self.idx.extend([mid, rim[i], rim[(i + 1) % sides]]);
            }
        } else {
            self.idx.extend(rim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::*;

    fn some(kind: BallKind) -> Ball {
        let c = to_h(0.4, 0.3, 1.2);
        let way = snorm(&toward(&c, &to_h(0.9, 0.1, 1.5)));
        let hue = 0.3;
        Ball {
            c,
            r: 0.03,
            kind,
            hue,
            way,
        }
    }

    /// What you see is what you bump into, and it faces outward.
    #[test]
    fn meshes_lie_on_their_shapes() {
        let map = chart_map(Cell::new(0, 0, 0), Cell::new(1, 0, 0));
        for kind in [
            BallKind::Fruit,
            BallKind::Mango,
            BallKind::Unripe,
            BallKind::Flower,
        ] {
            let b = some(kind);
            let body = Body::of(&b).transformed(&map);
            let mut m = MeshData::default();
            m.hanging(&map, &b, sides(b.r));
            assert!((50..800).contains(&m.tris()), "{kind:?}: {}", m.tris());
            let at = |i: usize| hnorm(&m.pos[i].map(|x| x as f64));
            assert_eq!(m.nor.len(), m.pos.len());
            for (i, nor) in m.nor.iter().enumerate() {
                let d = body.sdf(&at(i));
                let least = if is_fruit(kind) { -1e-5 } else { -0.2 * b.r };
                assert!(d < 0.02 * b.r && d > least, "{kind:?}: {d} at vertex {i}");
                let out = exp_map(
                    &at(i),
                    &snorm(&tangent_at(&at(i), &nor.map(|x| x as f64))),
                    1e-3,
                );
                assert!(!is_fruit(kind) || body.sdf(&out) > 0.0);
            }
            for t in m.idx.chunks(3) {
                let [p, q, r] = [0, 1, 2].map(|k| at(t[k] as usize));
                let mid = hnorm(&add(&add(&p, &q), &r));
                let deep = if is_fruit(kind) {
                    6.0 * FLAT
                } else {
                    0.1 * b.r
                };
                let d = body.sdf(&mid);
                assert!(
                    d < 0.03 * b.r && (d > -deep || !is_fruit(kind)),
                    "{kind:?}: {d}"
                );
            }
        }
    }

    /// From afar a fruit is about as large as up close.
    #[test]
    fn far_fruits_are_as_large() {
        let b = some(BallKind::Mango);
        let body = Body::of(&b);
        for (k, n) in [(0, 3), (1, 6), (2, 9), (1, 3)] {
            let from = exp_map(&b.c, &body.axes[k], 1.0);
            let mut m = MeshData::default();
            m.hanging_far(
                &chart_map(Cell::new(0, 0, 0), Cell::new(0, 0, 0)),
                &b,
                &from,
                n,
            );
            // the area it covers, seen from there
            let [_, a1, a2] = complete_basis(&b.c, &[toward(&b.c, &from)]);
            let flat = |i: i32| {
                let v = log_map(&b.c, &hnorm(&m.pos[i as usize].map(|x| x as f64)));
                [mdot(&v, &a1) / b.r, mdot(&v, &a2) / b.r]
            };
            let area: f64 = m
                .idx
                .chunks(3)
                .map(|t| {
                    let [p, q, r] = [0, 1, 2].map(|k| flat(t[k]));
                    0.5 * ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])).abs()
                })
                .sum();
            let want = if k == 0 { 1.40 } else { 2.05 };
            assert!(
                (0.7..1.35).contains(&(area / want)),
                "{area} for {want}, {n} sides"
            );
        }
    }
}
