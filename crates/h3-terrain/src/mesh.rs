//! Engine-neutral mesh data and tube meshing of solid pieces.
//!
//! Vertices carry hyperboloid positions and 4D normals in some cell chart; the
//! renderer applies a per-mesh Lorentz matrix (chart → camera) and projects.

use crate::lorentz::*;
use h3_space::cull::Ball as Around;

use crate::solid::{Ball, BallKind, Piece, Solid};

/// Material ids stored in `ex[2]`.
pub const MAT_BARK: f32 = 0.0;
pub const MAT_LEAF: f32 = 0.5;
pub const MAT_GLOW: f32 = 1.0;

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    /// Hyperboloid position (chart coordinates).
    pub pos: Vec<[f32; 4]>,
    /// Unit tangent normal at the vertex.
    pub nor: Vec<[f32; 4]>,
    pub col: Vec<[f32; 4]>,
    /// (pattern along, pattern around, material, chain radius in R for tube bark)
    pub ex: Vec<[f32; 4]>,
    pub idx: Vec<i32>,
    /// Balls around parts of it that together hold it all, to tell whether any of it is
    /// in view. Empty: nobody has worked them out.
    pub parts: Vec<Around>,
}

/// Sides of a clump of leaves up close.
const LEAF_SIDES: usize = 24;

/// Segments around a ball of radius `r` (R) in full detail.
pub(crate) fn round_sides(r: f64, most: usize) -> usize {
    ((std::f64::consts::TAU * r.sinh() / 0.04).ceil() as usize).clamp(8, most)
}

impl MeshData {
    pub fn is_empty(&self) -> bool {
        self.idx.is_empty()
    }
    pub fn tris(&self) -> usize {
        self.idx.len() / 3
    }
    #[inline]
    pub fn vert(&mut self, p: &V4, n: &V4, c: [f32; 3], ex: [f32; 3]) -> i32 {
        let f = |v: &V4| [v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32];
        self.pos.push(f(p));
        self.nor.push(f(n));
        self.col.push([c[0], c[1], c[2], 1.0]);
        self.ex.push([ex[0], ex[1], ex[2], 0.0]);
        (self.pos.len() - 1) as i32
    }
    pub(crate) fn grid(&mut self, base: i32, rows: usize, cols: usize) {
        for r in 0..rows {
            for c in 0..cols {
                let a = base + (r * (cols + 1) + c) as i32;
                let b = a + cols as i32 + 1;
                self.idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    /// A sphere of geodesic radius `r` around `cen`, optionally lumpy (foliage).
    #[allow(clippy::too_many_arguments)]
    pub fn ball(
        &mut self,
        cen: &V4,
        r: f64,
        c: [f32; 3],
        mat: f32,
        lumpy: bool,
        seed: f64,
        max_lon: usize,
    ) {
        let n_lon = round_sides(r, max_lon);
        self.ball_n(cen, r, c, mat, lumpy, seed, n_lon);
    }
    /// A sphere with `n_lon` segments around (for small things seen up close).
    #[allow(clippy::too_many_arguments)]
    pub fn ball_n(
        &mut self,
        cen: &V4,
        r: f64,
        c: [f32; 3],
        mat: f32,
        lumpy: bool,
        seed: f64,
        n_lon: usize,
    ) {
        let lumps = lumpy.then_some(seed);
        self.ball_rings(cen, r, c, mat, lumps, n_lon, (n_lon / 2).max(4));
    }
    /// A straight rod from `a` to `b`, open at both ends.
    pub fn rod(&mut self, a: &V4, b: &V4, r: f64, c: [f32; 3], mat: f32, sides: usize) {
        const ROWS: usize = 8;
        let len = (-mdot(a, b)).max(1.0).acosh();
        let along = toward(a, b);
        let [_, f1, f2] = complete_basis(a, &[along]);
        let base = self.pos.len() as i32;
        for row in 0..=ROWS {
            let p = exp_map(a, &along, len * row as f64 / ROWS as f64);
            for s in 0..=sides {
                let th = std::f64::consts::TAU * s as f64 / sides as f64;
                // square to the rod, so the same all along it
                let u = lin(&f1, th.cos(), &f2, th.sin());
                let ex = [row as f32, s as f32 / sides as f32, mat];
                self.vert(
                    &lin(&p, r.cosh(), &u, r.sinh()),
                    &lin(&p, r.sinh(), &u, r.cosh()),
                    c,
                    ex,
                );
            }
        }
        self.grid(base, ROWS, sides);
    }
    /// A sphere of as few triangles as `n_lon` segments around allow: eight for four.
    /// `lumps` is the seed of a lumpy one.
    pub(crate) fn ball_low(
        &mut self,
        cen: &V4,
        r: f64,
        c: [f32; 3],
        mat: f32,
        lumps: Option<f64>,
        n_lon: usize,
    ) {
        self.ball_rings(cen, r, c, mat, lumps, n_lon, (n_lon / 2).max(2));
    }
    #[allow(clippy::too_many_arguments)]
    fn ball_rings(
        &mut self,
        cen: &V4,
        r: f64,
        c: [f32; 3],
        mat: f32,
        lumps: Option<f64>,
        n_lon: usize,
        n_lat: usize,
    ) {
        let frame = complete_basis(cen, &[]);
        self.ball_in(frame, cen, r, c, mat, lumps, n_lon, n_lat);
    }
    /// A clump of leaves or a spore, with `n_lon` segments around. `map` takes the chart
    /// of its solid to that of the mesh. It is turned the same way in every mesh, or its
    /// lumps and the paint on it would jump as you come closer.
    pub(crate) fn clump(&mut self, map: &M4, b: &Ball, n_lon: usize, n_lat: usize) {
        let (r, col, mat, lumps) = ball_look(b);
        let frame = complete_basis(&b.c, &[]).map(|f| map.apply(&f));
        self.ball_in(frame, &map.apply(&b.c), r, col, mat, lumps, n_lon, n_lat);
    }
    #[allow(clippy::too_many_arguments)]
    fn ball_in(
        &mut self,
        [f1, f2, f3]: [V4; 3],
        cen: &V4,
        r: f64,
        c: [f32; 3],
        mat: f32,
        lumps: Option<f64>,
        n_lon: usize,
        n_lat: usize,
    ) {
        let base = self.pos.len() as i32;
        for la in 0..=n_lat {
            let ph = std::f64::consts::PI * la as f64 / n_lat as f64;
            let (sp, cp) = (ph.sin(), ph.cos());
            for lo in 0..=n_lon {
                let th = std::f64::consts::TAU * lo as f64 / n_lon as f64;
                let rr = if let Some(seed) = lumps {
                    r * (1.0
                        // no lumps at the poles, where all segments meet in a point
                        + 0.22 * sp * (3.0 * th + seed).sin() * (2.0 * ph + seed * 1.7).sin()
                        + 0.1 * sp * (5.0 * th + 2.0 * ph + seed * 3.1).sin())
                } else {
                    r
                };
                let (cs, sn) = (rr.cosh(), rr.sinh());
                let (x, y) = (sp * th.cos(), sp * th.sin());
                let u = lin(&lin(&f1, x, &f2, y), 1.0, &f3, cp);
                let ex = if mat == MAT_LEAF {
                    // the direction from the middle, to paint on; the rest of it below
                    [x as f32, y as f32, mat]
                } else {
                    [(ph * 3.0) as f32, (lo as f64 / n_lon as f64) as f32, mat]
                };
                self.vert(&lin(cen, cs, &u, sn), &lin(cen, sn, &u, cs), c, ex);
                if mat == MAT_LEAF {
                    self.ex.last_mut().unwrap()[3] = cp as f32;
                }
            }
        }
        // a row at a pole has one triangle per segment, the rest two
        let at = |la: usize, lo: usize| base + (la * (n_lon + 1) + lo) as i32;
        for la in 0..n_lat {
            for lo in 0..n_lon {
                let (a, b) = (at(la, lo), at(la + 1, lo));
                if la + 1 < n_lat {
                    self.idx.extend_from_slice(&[a, b, b + 1]);
                }
                if la > 0 {
                    self.idx.extend_from_slice(&[a, b + 1, a + 1]);
                }
            }
        }
    }
}

/// The explorer seen in third person, in body coordinates (x right, y up, -z ahead)
/// around the origin: a suit, a helmet with a glowing visor facing forward, a jetpack.
pub fn avatar_mesh(r_m: f64) -> MeshData {
    let mut m = MeshData::default();
    let at = |x: f64, y: f64, z: f64| hnorm(&[x / r_m, y / r_m, z / r_m, 1.0]);
    let suit = [0.86, 0.84, 0.78];
    m.ball_n(&at(0.0, -0.25, 0.0), 0.5 / r_m, suit, 0.3, false, 0.0, 20);
    m.ball_n(&at(0.0, 0.45, 0.0), 0.3 / r_m, suit, 0.3, false, 0.0, 18);
    m.ball_n(
        &at(0.0, 0.47, -0.2),
        0.14 / r_m,
        [0.45, 0.9, 1.0],
        MAT_GLOW,
        false,
        0.0,
        12,
    );
    m.ball_n(
        &at(0.0, -0.05, 0.42),
        0.26 / r_m,
        [0.5, 0.42, 0.36],
        0.3,
        false,
        0.0,
        14,
    );
    m
}

pub const BARK: [f32; 3] = [0.68, 0.49, 0.42];
pub const BARK_THIN: [f32; 3] = [0.55, 0.45, 0.36];
/// Leaves between light and shade. The shader makes the other tones from it.
pub const LEAF: [f32; 3] = [0.32, 0.58, 0.41];
pub const SPORE: [f32; 3] = [1.0, 0.8, 0.45];

pub fn bark_color(r: f64, tint: f64) -> [f32; 3] {
    let k = ((r - 0.02) / 0.12).clamp(0.0, 1.0) as f32;
    let t = tint as f32;
    [0, 1, 2].map(|i| (BARK_THIN[i] + (BARK[i] - BARK_THIN[i]) * k) * t)
}

/// How a leaf or spore is drawn: radius, color, material and the seed of its lumps.
pub(crate) fn ball_look(b: &Ball) -> (f64, [f32; 3], f32, Option<f64>) {
    match b.kind {
        BallKind::Leaf => {
            let h = b.hue as f32;
            let col = [
                LEAF[0] * (0.85 + 0.3 * h) * (0.95 + 0.1 * h),
                LEAF[1] * (0.85 + 0.3 * h),
                LEAF[2] * (0.85 + 0.3 * h) * (0.95 + 0.1 * h),
            ];
            (b.r, col, MAT_LEAF, Some(b.hue * 20.0))
        }
        BallKind::Spore => (b.r * 0.5, SPORE, MAT_GLOW, None),
    }
}

/// Mesh one piece of a solid in its chunk's chart. `bark` and `leaves` choose what to
/// include; `rscale` shrinks the tubes slightly so voxel terrain wins where both exist.
pub fn mesh_piece(solid: &Solid, piece: &Piece, bark: bool, leaves: bool, rscale: f64) -> MeshData {
    let mut m = MeshData::default();
    let map = &piece.map;
    if bark {
        for &(ci, i0, i1) in &piece.runs {
            let ch = &solid.chains[ci];
            let sides = ch.sides;
            let base = m.pos.len() as i32;
            let r0 = ch.rs[0].max(0.02);
            for k in i0..=i1 {
                let p = ch.pts[k];
                let r = ch.rs[k] * rscale;
                let (c, s) = (r.cosh(), r.sinh());
                let col = bark_color(ch.rs[k], solid.tint);
                for ai in 0..=sides {
                    let th = std::f64::consts::TAU * ai as f64 / sides as f64;
                    let u = lin(&ch.e1[k], th.cos(), &ch.e2[k], th.sin());
                    let pos = map.apply(&lin(&p, c, &u, s));
                    let nor = map.apply(&lin(&p, s, &u, c));
                    let vi = m.vert(
                        &pos,
                        &nor,
                        col,
                        [
                            (ch.s[k] / r0 * 1.5) as f32,
                            (ai as f64 / sides as f64) as f32,
                            MAT_BARK,
                        ],
                    );
                    m.ex[vi as usize][3] = r as f32;
                }
            }
            m.grid(base, i1 - i0, sides);
            // round off the ends of the chain
            if i1 == ch.pts.len() - 1 {
                let v0 = m.pos.len();
                m.ball(
                    &map.apply(&ch.pts[i1]),
                    ch.rs[i1] * rscale,
                    bark_color(ch.rs[i1], solid.tint),
                    MAT_BARK,
                    false,
                    0.0,
                    16,
                );
                for e in &mut m.ex[v0..] {
                    e[3] = (ch.rs[i1] * rscale) as f32;
                }
            }
        }
    }
    if leaves {
        for &bi in &piece.balls {
            let b = &solid.balls[bi];
            let (r, _, _, lumps) = ball_look(b);
            let n = round_sides(r, if lumps.is_some() { LEAF_SIDES } else { 10 });
            m.clump(map, b, n, (n / 2).max(4));
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::solid::spawn_slot;
    use crate::tree::generate;

    /// Lumpy or not, coarse or fine, a ball is closed: every edge has two triangles.
    #[test]
    fn balls_have_no_gaps() {
        for (n, lumps) in [(4, Some(3.0)), (6, None), (8, Some(1.0)), (14, Some(11.0))] {
            let mut m = MeshData::default();
            m.ball_low(&ORIGIN, 0.1, LEAF, MAT_LEAF, lumps, n);
            let at = |i: i32| m.pos[i as usize].map(|x| (x * 1e5).round() as i32);
            let mut edges = std::collections::HashMap::new();
            for t in m.idx.chunks(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let (a, b) = (at(a), at(b));
                    assert_ne!(a, b, "a triangle without an area, {n} sides");
                    *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                }
            }
            assert!(edges.values().all(|n| *n == 2), "{n} sides: open");
        }
    }

    /// A clump of leaves has the same shape and the same paint in every chart and in
    /// every detail, or it would jump when you come closer.
    #[test]
    fn clumps_keep_their_paint() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let leaf = |b: &&Ball| matches!(b.kind, BallKind::Leaf);
        let b = t
            .balls
            .iter()
            .filter(leaf)
            .max_by(|a, b| a.r.total_cmp(&b.r));
        let b = b.unwrap();
        let turned = boost([0.6, 0.0, 0.8], 0.7);
        let make = |map: &M4, n: usize| {
            let mut m = MeshData::default();
            m.clump(map, b, n, n / 2);
            m
        };
        let (near, far) = (make(&M4::IDENTITY, 24), make(&turned, 8));
        for (i, e) in far.ex.iter().enumerate() {
            assert_eq!(e[2], MAT_LEAF);
            let (la, lo) = (i / 9, i % 9);
            let j = la * 3 * 25 + lo * 3;
            for k in [0, 1, 3] {
                assert!((e[k] - near.ex[j][k]).abs() < 1e-5, "vertex {i}");
            }
            let want = turned.apply(&near.pos[j].map(|x| x as f64));
            let got = far.pos[i].map(|x| x as f64);
            assert!(
                (0..4).all(|k| (want[k] - got[k]).abs() < 1e-5),
                "vertex {i}"
            );
        }
    }

    #[test]
    fn pieces_mesh_to_valid_hyperboloid_points() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let mut tris = 0;
        for p in &t.pieces {
            let m = mesh_piece(&t, p, true, true, 1.0);
            tris += m.tris();
            for v in m.pos.iter().step_by(97) {
                let q = [v[0] as f64, v[1] as f64, v[2] as f64, v[3] as f64];
                assert!((mdot(&q, &q) + 1.0).abs() < 1e-3 * q[3].abs().max(1.0).powi(2));
            }
            assert!(m.idx.iter().all(|&i| (i as usize) < m.pos.len()));
        }
        assert!(tris > 1000);
    }
}
