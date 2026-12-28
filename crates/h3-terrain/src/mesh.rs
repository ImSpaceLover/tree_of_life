//! Engine-neutral mesh data and tube meshing of solid pieces.
//!
//! Vertices carry hyperboloid positions and 4D normals in some cell chart; the
//! renderer applies a per-mesh Lorentz matrix (chart → camera) and projects.

use crate::cuts::Gap;
use crate::fruit_mesh;
use crate::fruits::hangs;
use crate::lorentz::*;
use crate::solid::{Ball, BallKind, Chain, Grain, Piece, Solid};
use h3_space::cull::Ball as Around;
use std::f64::consts::TAU;

/// Material ids stored in `ex[2]`.
pub const MAT_BARK: f32 = 0.0;
/// Bark in ridges instead of plates.
pub const MAT_RIDGES: f32 = 0.05;
/// Resin that ran: plain, and left to the terrain where that is fine enough, like bark.
pub const MAT_RESIN: f32 = 0.08;
/// Voxel terrain.
pub const MAT_VOXEL: f32 = 0.25;
/// Voxel terrain that is bark in ridges. Between a vertex of this and one of `MAT_VOXEL`
/// the bark fades out.
pub const MAT_VOXEL_RIDGES: f32 = 0.35;
pub const MAT_LEAF: f32 = 0.5;
/// The cap of a glowing mushroom.
pub const MAT_CAP: f32 = 0.8;
pub const MAT_GLOW: f32 = 1.0;

#[derive(Clone, Debug, Default)]
pub struct MeshData {
    /// Hyperboloid position (chart coordinates).
    pub pos: Vec<[f32; 4]>,
    /// Unit tangent normal at the vertex.
    pub nor: Vec<[f32; 4]>,
    pub col: Vec<[f32; 4]>,
    /// For bark: how far along the branch, in radii of its thickest part times 1.5; how far
    /// around it, in turns; the material; its radius (R); how far along it, in the radius it
    /// has at each place on the way.
    pub ex: Vec<[f32; 5]>,
    /// For voxels: how deep they lie in the generated terrain (R), and which material they
    /// are. The shader draws the grain with it. Empty for all else.
    pub inner: Vec<[f32; 2]>,
    /// The light on it (see `shine`). Empty: what the mesh shows moves, and is lit as a
    /// whole, or glows.
    pub lit: Vec<[f32; 4]>,
    pub idx: Vec<i32>,
    /// The triangles you can see through.
    pub clear: Vec<i32>,
    /// Balls around parts of it that together hold it all, to tell whether any of it is
    /// in view. Empty: nobody has worked them out.
    pub parts: Vec<Around>,
}

/// Sides of a clump of leaves up close.
pub(crate) const LEAF_SIDES: usize = 24;
/// Segments around a spore up close.
pub(crate) const BALL_SIDES: usize = 24;

/// Segments around a ball of radius `r` (R) in full detail.
pub(crate) fn round_sides(r: f64, most: usize) -> usize {
    ((std::f64::consts::TAU * r.sinh() / 0.04).ceil() as usize).clamp(8, most)
}

impl MeshData {
    pub fn is_empty(&self) -> bool {
        self.idx.is_empty() && self.clear.is_empty()
    }
    pub fn tris(&self) -> usize {
        (self.idx.len() + self.clear.len()) / 3
    }
    /// What you can see through, as a mesh of its own.
    pub fn clear_part(&self) -> MeshData {
        let mut part = MeshData::default();
        let mut new = vec![-1; self.pos.len()];
        for i in self.clear.iter().map(|i| *i as usize) {
            if new[i] < 0 {
                new[i] = part.pos.len() as i32;
                part.pos.push(self.pos[i]);
                part.nor.push(self.nor[i]);
                part.col.push(self.col[i]);
                part.ex.push(self.ex[i]);
                part.inner.extend(self.inner.get(i));
                part.lit.extend(self.lit.get(i));
            }
            part.idx.push(new[i]);
        }
        part
    }
    #[inline]
    pub fn vert(&mut self, p: &V4, n: &V4, c: [f32; 3], ex: [f32; 3]) -> i32 {
        let f = |v: &V4| [v[0] as f32, v[1] as f32, v[2] as f32, v[3] as f32];
        self.pos.push(f(p));
        self.nor.push(f(n));
        self.col.push([c[0], c[1], c[2], 1.0]);
        self.ex.push([ex[0], ex[1], ex[2], 0.0, 0.0]);
        (self.pos.len() - 1) as i32
    }
    /// A new corner in the middle of the edge from `a` to `b`, where a picture of the whole
    /// triangle has it: with it nothing looks different.
    pub(crate) fn halfway(&mut self, a: i32, b: i32) -> i32 {
        let (a, b) = (a as usize, b as usize);
        for v in [&mut self.pos, &mut self.nor, &mut self.col] {
            v.push(std::array::from_fn(|i| 0.5 * (v[a][i] + v[b][i])));
        }
        let ex = std::array::from_fn(|i| 0.5 * (self.ex[a][i] + self.ex[b][i]));
        self.ex.push(ex);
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
    pub(crate) fn clump(&mut self, map: &M4, b: &Ball, grain: &Grain, n_lon: usize, n_lat: usize) {
        if hangs(b.kind) {
            return self.hanging(map, b, n_lon);
        }
        let (r, col, mat, lumps) = ball_look(b, grain);
        let frame = complete_basis(&b.c, &[]).map(|f| map.apply(&f));
        self.ball_in(frame, &map.apply(&b.c), r, col, mat, lumps, n_lon, n_lat);
    }
    /// The side of a clump or fruit that faces `from`, for one that is far away: a fan of
    /// `sides` triangles around its middle, or a single one. It is painted like the whole.
    pub(crate) fn puff(&mut self, map: &M4, b: &Ball, grain: &Grain, from: &V4, sides: usize) {
        /// The middle's directions are this much longer than the rim's. Mixed and made
        /// one long again they nearly are those of a ball, and with a little more width,
        /// so is where the paint ends.
        const BULGE: f64 = 2.2;
        const WIDEN: f64 = 1.06;
        /// The same for a single triangle, which is as large as four are.
        const LEAN: f64 = 0.7;
        const WIDE: f64 = 1.25;
        if hangs(b.kind) {
            return self.hanging_far(map, b, from, sides);
        }
        let (r, col, mat, lumps) = ball_look(b, grain);
        // a spore glows as brightly from afar, so it is as large as the round one
        let (widen, wide) = if mat == MAT_GLOW {
            let step = TAU / sides as f64;
            ((step / step.sin()).sqrt(), (step / step.sin()).sqrt())
        } else {
            (WIDEN, WIDE)
        };
        let (own, ball) = (complete_basis(&b.c, &[]), r);
        let front = toward(&b.c, from);
        let [_, a1, a2] = complete_basis(&b.c, &[front]);
        // `out` is where the point lies, `face` where the ball faces there
        let mut point = |out: &V4, r: f64, face: &V4| {
            let [x, y, z] = [0, 1, 2].map(|i| (ball * mdot(face, &own[i])) as f32);
            let ex = if mat == MAT_LEAF {
                [x, y, mat]
            } else {
                [0.0, 0.0, mat]
            };
            let (c, s) = (r.cosh(), r.sinh());
            let long = mdot(face, face).sqrt();
            let nor = lin(&b.c, s * long, face, c);
            let i = self.vert(&map.apply(&lin(&b.c, c, out, s)), &map.apply(&nor), col, ex);
            self.ex.last_mut().unwrap()[3] = match mat {
                MAT_LEAF => z,
                m if m < 0.1 => ball as f32,
                _ => 0.0,
            };
            i
        };
        let fan = sides > 3;
        let middle = fan.then(|| point(&front, r, &scale(&front, BULGE)));
        let mut rim = vec![];
        for i in 0..sides {
            let th = std::f64::consts::TAU * i as f64 / sides as f64;
            let out = lin(&a1, th.cos(), &a2, th.sin());
            if fan {
                let [x, y, z] = [0, 1, 2].map(|i| mdot(&out, &own[i]));
                let lump = lump(lumps, y.atan2(x), z.clamp(-1.0, 1.0).acos());
                rim.push(point(&out, widen * r * lump, &out));
            } else {
                rim.push(point(&out, wide * r, &snorm(&lin(&front, 1.0, &out, LEAN))));
            }
        }
        match middle {
            Some(m) => {
                for i in 0..sides {
                    self.idx
                        .extend_from_slice(&[m, rim[i], rim[(i + 1) % sides]]);
                }
            }
            None => self.idx.extend_from_slice(&rim),
        }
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
                let rr = r * lump(lumps, th, ph);
                let (cs, sn) = (rr.cosh(), rr.sinh());
                let (x, y) = (sp * th.cos(), sp * th.sin());
                let u = lin(&lin(&f1, x, &f2, y), 1.0, &f3, cp);
                let ex = if mat == MAT_LEAF {
                    // the direction from the middle, to paint on, as long as the ball's
                    // radius; the rest of it below
                    [(r * x) as f32, (r * y) as f32, mat]
                } else {
                    [(ph * 3.0) as f32, (lo as f64 / n_lon as f64) as f32, mat]
                };
                self.vert(&lin(cen, cs, &u, sn), &lin(cen, sn, &u, cs), c, ex);
                self.ex.last_mut().unwrap()[3] = match mat {
                    MAT_LEAF => (r * cp) as f32,
                    // the terrain takes its place like that of a limb
                    m if m < 0.1 => r as f32,
                    _ => 0.0,
                };
                self.ex.last_mut().unwrap()[4] = ph as f32;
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
pub const BARK_GOLD: [f32; 3] = [0.86, 0.62, 0.28];
/// Leaves between light and shade. The shader makes the other tones from it.
pub const LEAF: [f32; 3] = [0.32, 0.58, 0.41];
pub const SPORE: [f32; 3] = [1.0, 0.79, 0.53];

/// The colour of the bark on a branch of radius `r`.
/// What the shader draws the bark of a tube as.
pub fn bark_look(grain: &Grain) -> f32 {
    if grain.ridges {
        MAT_RIDGES
    } else {
        MAT_BARK
    }
}

pub fn bark_color(r: f64, grain: &Grain) -> [f32; 3] {
    let k = ((r - 0.02) / 0.12).clamp(0.0, 1.0) as f32;
    let (t, gold) = (grain.tint as f32, grain.gold as f32);
    [0, 1, 2].map(|i| {
        let brown = BARK_THIN[i] + (BARK[i] - BARK_THIN[i]) * k;
        (brown + (BARK_GOLD[i] - brown) * gold) * t
    })
}

/// How much farther than usual a lumpy ball's surface is out at longitude `th` and `ph`
/// from its pole.
fn lump(seed: Option<f64>, th: f64, ph: f64) -> f64 {
    let Some(seed) = seed else {
        return 1.0;
    };
    // no lumps at the poles, where all segments meet in a point
    let sp = ph.sin();
    1.0 + 0.22 * sp * (3.0 * th + seed).sin() * (2.0 * ph + seed * 1.7).sin()
        + 0.1 * sp * (5.0 * th + 2.0 * ph + seed * 3.1).sin()
}

/// How a leaf or spore is drawn: radius, color, material and the seed of its lumps.
pub(crate) fn ball_look(b: &Ball, grain: &Grain) -> (f64, [f32; 3], f32, Option<f64>) {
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
        BallKind::Fruit | BallKind::Mango | BallKind::Unripe | BallKind::Flower => {
            let (col, mat) = fruit_mesh::look(b);
            (b.r, col, mat, None)
        }
        // just inside the lump that the terrain has there, like a tube
        BallKind::Burl => (0.95 * b.r, bark_color(b.hue, grain), bark_look(grain), None),
        BallKind::Resin => {
            let col = crate::materials::ALL[crate::materials::RESIN].color;
            (0.95 * b.r, col, MAT_RESIN, None)
        }
    }
}

/// Round off the end of a limb.
fn add_end(m: &mut MeshData, map: &M4, ch: &Chain, grain: &Grain, rscale: f64) {
    let (p, r) = (ch.pts.last().unwrap(), *ch.rs.last().unwrap());
    let from = m.pos.len();
    let col = bark_color(r, grain);
    m.ball(
        &map.apply(p),
        r * rscale,
        col,
        bark_look(grain),
        false,
        0.0,
        16,
    );
    for e in &mut m.ex[from..] {
        e[3] = (r * rscale) as f32;
    }
}

/// Add a stretch of limb but for the faces near its holes.
pub fn add_open_stretch(
    m: &mut MeshData,
    map: &M4,
    ch: &Chain,
    gap: &Gap,
    grain: &Grain,
    rscale: f64,
) {
    /// It reaches a little into the tubes before and after it, which have other corners.
    const OVER: f64 = 0.05;
    let k = gap.stretch.1;
    let (long, wide) = (
        ch.s[k + 1] - ch.s[k],
        TAU * ch.rs[k].max(ch.rs[k + 1]).sinh(),
    );
    let face = gap.face();
    let rows = ((long / face).ceil() as usize).clamp(1, 40);
    let sides = ((wide / face).ceil() as usize).clamp(ch.sides, 200);
    let half = 0.5 * (long / rows as f64).hypot(wide / sides as f64);
    let last = k + 2 == ch.pts.len();
    let (from, to) = (
        if k == 0 { 0.0 } else { -OVER },
        if last { 1.0 } else { 1.0 + OVER },
    );
    let r0 = ch.bark_scale(grain);
    let f = |row: f64| from + (to - from) * row / rows as f64;
    let point = |row: f64, side: f64| {
        let f = f(row);
        let mix = |a: &V4, b: &V4| lin(a, 1.0 - f, b, f);
        let p = hnorm(&mix(&ch.pts[k], &ch.pts[k + 1]));
        let e1 = snorm(&tangent_at(&p, &mix(&ch.e1[k], &ch.e1[k + 1])));
        let e2 = snorm(&orth_to(
            &tangent_at(&p, &mix(&ch.e2[k], &ch.e2[k + 1])),
            &e1,
        ));
        let r = (ch.rs[k] + (ch.rs[k + 1] - ch.rs[k]) * f) * rscale;
        let th = TAU * side / sides as f64;
        let u = lin(&e1, th.cos(), &e2, th.sin());
        let s = ch.s[k] + long * f;
        (
            lin(&p, r.cosh(), &u, r.sinh()),
            lin(&p, r.sinh(), &u, r.cosh()),
            r,
            s,
        )
    };
    let base = m.pos.len() as i32;
    for row in 0..=rows {
        for side in 0..=sides {
            let (p, n, r, s) = point(row as f64, side as f64);
            let ex = [
                (s / r0 * 1.5) as f32,
                side as f32 / sides as f32,
                bark_look(grain),
            ];
            let v = m.vert(
                &map.apply(&p),
                &map.apply(&n),
                bark_color(r / rscale, grain),
                ex,
            );
            m.ex[v as usize][3] = r as f32;
            m.ex[v as usize][4] = (ch.run[k] + (ch.run[k + 1] - ch.run[k]) * f(row as f64)) as f32;
        }
    }
    if last
        && gap
            .holes
            .iter()
            .all(|h| hdist(&ch.pts[k + 1], &h.0) > h.1 + ch.rs[k + 1])
    {
        add_end(m, map, ch, grain, rscale);
    }
    for row in 0..rows {
        for side in 0..sides {
            let (mid, ..) = point(row as f64 + 0.5, side as f64 + 0.5);
            if gap
                .holes
                .iter()
                .all(|h| hdist(&mid, &h.0) > h.1 + 1.2 * half)
            {
                let a = base + (row * (sides + 1) + side) as i32;
                let b = a + sides as i32 + 1;
                m.idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
}

/// Mesh one piece of a solid in its chunk's chart. `bark` and `leaves` choose what to
/// include; `rscale` shrinks the tubes slightly so voxel terrain wins where both exist.
pub fn mesh_piece(
    solid: &Solid,
    piece: &Piece,
    bark: &[(usize, usize, usize)],
    leaves: bool,
    rscale: f64,
) -> MeshData {
    let mut m = MeshData::default();
    let map = &piece.map;
    for &(ci, i0, i1) in bark {
        let ch = &solid.chains[ci];
        let sides = ch.sides;
        let base = m.pos.len() as i32;
        let r0 = ch.bark_scale(&solid.grain);
        for k in i0..=i1 {
            let p = ch.pts[k];
            let r = ch.rs[k] * rscale;
            let (c, s) = (r.cosh(), r.sinh());
            let col = bark_color(ch.rs[k], &solid.grain);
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
                        bark_look(&solid.grain),
                    ],
                );
                m.ex[vi as usize][3] = r as f32;
                m.ex[vi as usize][4] = ch.run[k] as f32;
            }
        }
        m.grid(base, i1 - i0, sides);
        if i1 == ch.pts.len() - 1 {
            add_end(&mut m, map, ch, &solid.grain, rscale);
        }
    }
    if leaves {
        for &bi in &piece.balls {
            let b = &solid.balls[bi];
            let (r, _, _, lumps) = ball_look(b, &solid.grain);
            let n = match lumps {
                Some(_) => round_sides(r, LEAF_SIDES),
                None if hangs(b.kind) => fruit_mesh::sides(r),
                None => BALL_SIDES,
            };
            m.clump(map, b, &solid.grain, n, (n / 2).max(4));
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

    /// Bark is left out where a hole is and nowhere far from it, and the rest of the
    /// stretch lies where the whole tube has it.
    #[test]
    fn a_stretch_with_a_hole_lacks_only_that() {
        let t = generate(&WorldParams::default(), spawn_slot());
        let widest = t.chains.iter().max_by(|a, b| a.widest.total_cmp(&b.widest));
        let ch = widest.unwrap();
        for (k, hole) in [(ch.pts.len() / 2, 0.004), (ch.pts.len() / 2 + 3, 0.05)] {
            let at = exp_map(&ch.pts[k], &ch.e1[k], ch.rs[k]);
            let ci = t.chains.iter().position(|c| std::ptr::eq(c, ch)).unwrap();
            let mesh = |holes| {
                let gap = Gap {
                    stretch: (ci, k),
                    holes,
                };
                let mut m = MeshData::default();
                add_open_stretch(&mut m, &M4::IDENTITY, ch, &gap, &t.grain, 1.0);
                let at = |i: i32| m.pos[i as usize].map(|x| x as f64);
                let mids = m.idx.chunks(3).map(|t| {
                    let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
                    hnorm(&add(&add(&a, &b), &c))
                });
                mids.collect::<Vec<V4>>()
            };
            // the same faces, all of them, from a hole of that size somewhere else
            let away = exp_map(&ch.pts[k], &ch.along[k], 2.0);
            let (all, open) = (mesh(vec![(away, hole)]), mesh(vec![(at, hole)]));
            assert!(open.len() < all.len());
            for p in &all {
                let d = hdist(p, &at);
                let there = open.iter().any(|q| hdist(p, q) < 1e-6);
                assert!(
                    there || d < hole + 2.0 * 0.04,
                    "bark {d} R from the hole is gone"
                );
                assert!(!there || d > hole, "there is bark in the hole");
                let off = t.caps.iter().map(|c| c.sdf(p)).fold(f64::MAX, f64::min);
                assert!(off < 0.002, "{off} R off the limb");
            }
        }
    }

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
            m.clump(map, b, &Grain::plates(1.0), n, n / 2);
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
            let m = mesh_piece(&t, p, &p.runs, true, 1.0);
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
