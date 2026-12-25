//! Minkowski / Lorentz geometry of hyperbolic 3-space.
//!
//! Points of H³ live on the hyperboloid `<p,p> = -1` in Minkowski space R^{3,1},
//! stored as `[X, Y, Z, W]` with `W` timelike. The curvature radius is 1; the
//! world is built in units of R and only player-scale quantities use meters.
//! Isometries are 4×4 Lorentz matrices (column-major, `m[col*4 + row]`).

pub type V4 = [f64; 4];

/// The ideal point at z = ∞ of the upper half-space. It is the same null vector
/// (up to scale) in every cell chart, because chart maps fix ∞. The sky's light
/// source, and the direction branches grow toward.
pub const LIGHT: V4 = [0.0, 0.0, 1.0, 1.0];
pub const ORIGIN: V4 = [0.0, 0.0, 0.0, 1.0];

#[inline]
pub fn mdot(a: &V4, b: &V4) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] - a[3] * b[3]
}
#[inline]
pub fn lin(a: &V4, sa: f64, b: &V4, sb: f64) -> V4 {
    [
        a[0] * sa + b[0] * sb,
        a[1] * sa + b[1] * sb,
        a[2] * sa + b[2] * sb,
        a[3] * sa + b[3] * sb,
    ]
}
#[inline]
pub fn scale(a: &V4, s: f64) -> V4 {
    [a[0] * s, a[1] * s, a[2] * s, a[3] * s]
}
#[inline]
pub fn add(a: &V4, b: &V4) -> V4 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]]
}
/// Normalize a timelike vector onto the hyperboloid.
#[inline]
pub fn hnorm(p: &V4) -> V4 {
    let s = (-mdot(p, p)).max(1e-300).sqrt();
    scale(p, 1.0 / s)
}
/// Normalize a spacelike vector.
#[inline]
pub fn snorm(v: &V4) -> V4 {
    let s = mdot(v, v).max(1e-300).sqrt();
    scale(v, 1.0 / s)
}
#[inline]
pub fn hdist(a: &V4, b: &V4) -> f64 {
    (-mdot(a, b)).max(1.0).acosh()
}
/// Whether `p` can be a point of H³: finite and on the hyperboloid.
pub fn valid_point(p: &V4) -> bool {
    p.iter().all(|x| x.is_finite()) && p[3] > 0.0 && (mdot(p, p) + 1.0).abs() < 1e-3 * p[3] * p[3]
}
/// Project `v` onto the tangent space at the hyperboloid point `p`.
#[inline]
pub fn tangent_at(p: &V4, v: &V4) -> V4 {
    let k = mdot(v, p);
    lin(v, 1.0, p, k)
}
/// Unit tangent at `p` pointing toward `q` (q may also be an ideal/null point).
#[inline]
pub fn toward(p: &V4, q: &V4) -> V4 {
    snorm(&tangent_at(p, q))
}
/// Exponential map: follow the geodesic from `p` along unit tangent `u` for distance `s`.
#[inline]
pub fn exp_map(p: &V4, u: &V4, s: f64) -> V4 {
    lin(p, s.cosh(), u, s.sinh())
}
/// Carry the tangent `v` at `p` along the geodesic to `q` (parallel transport).
pub fn transport(p: &V4, q: &V4, v: &V4) -> V4 {
    let k = 1.0 - mdot(p, q); // 1 + cosh d
    lin(v, 1.0, &add(p, q), mdot(v, q) / k)
}
/// Remove the component along the spacelike unit vector `e`.
#[inline]
pub fn orth_to(v: &V4, e: &V4) -> V4 {
    lin(v, 1.0, e, -mdot(v, e))
}
/// Tangent at `p` pointing toward `q`, scaled to the geodesic distance (log map).
pub fn log_map(p: &V4, q: &V4) -> V4 {
    // from the difference, which stays exact however close the two are
    let w = lin(q, 1.0, p, -1.0);
    let k = (0.5 * mdot(&w, &w)).max(0.0); // cosh d − 1
    let sinh = (k * (k + 2.0)).sqrt();
    let v = lin(&w, 1.0, p, -k);
    if sinh < 1e-6 {
        return v;
    }
    scale(&v, sinh.asinh() / sinh)
}

/// Upper half-space (x, y, z>0) → hyperboloid. (0,0,1) maps to the origin.
#[inline]
pub fn to_h(x: f64, y: f64, z: f64) -> V4 {
    let s = x * x + y * y + z * z;
    [x / z, y / z, (s - 1.0) / (2.0 * z), (s + 1.0) / (2.0 * z)]
}
/// Hyperboloid → upper half-space.
#[inline]
pub fn to_half(p: &V4) -> [f64; 3] {
    let z = 1.0 / (p[3] - p[2]);
    [p[0] * z, p[1] * z, z]
}

/// Complete a Minkowski-orthonormal basis of the tangent space at `p`, starting
/// from the given orthonormal tangent vectors. Returns exactly three vectors.
pub fn complete_basis(p: &V4, given: &[V4]) -> [V4; 3] {
    let mut out = [[0.0; 4]; 3];
    out[..given.len()].copy_from_slice(given);
    let cands: [V4; 4] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for n in given.len()..3 {
        let mut best = [0.0; 4];
        let mut bn = 0.0;
        for c in cands.iter() {
            let mut v = tangent_at(p, c);
            for e in &out[..n] {
                v = orth_to(&v, e);
            }
            let n2 = mdot(&v, &v);
            if n2 > bn {
                bn = n2;
                best = v;
            }
        }
        out[n] = scale(&best, 1.0 / bn.sqrt());
    }
    out
}

/// 4×4 matrix, column-major.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M4(pub [f64; 16]);

impl M4 {
    pub const IDENTITY: M4 = M4([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]);

    pub fn from_rows(r: [[f64; 4]; 4]) -> M4 {
        let mut m = [0.0; 16];
        for (row, rr) in r.iter().enumerate() {
            for (c, v) in rr.iter().enumerate() {
                m[c * 4 + row] = *v;
            }
        }
        M4(m)
    }
    pub fn from_cols(c: [V4; 4]) -> M4 {
        let mut m = [0.0; 16];
        for (ci, v) in c.iter().enumerate() {
            m[ci * 4..ci * 4 + 4].copy_from_slice(v);
        }
        M4(m)
    }
    #[inline]
    pub fn col(&self, c: usize) -> V4 {
        [
            self.0[c * 4],
            self.0[c * 4 + 1],
            self.0[c * 4 + 2],
            self.0[c * 4 + 3],
        ]
    }
    #[inline]
    pub fn set_col(&mut self, c: usize, v: &V4) {
        self.0[c * 4..c * 4 + 4].copy_from_slice(v);
    }
    pub fn mul(&self, b: &M4) -> M4 {
        let a = &self.0;
        let b = &b.0;
        let mut c = [0.0; 16];
        for col in 0..4 {
            for r in 0..4 {
                c[col * 4 + r] = a[r] * b[col * 4]
                    + a[4 + r] * b[col * 4 + 1]
                    + a[8 + r] * b[col * 4 + 2]
                    + a[12 + r] * b[col * 4 + 3];
            }
        }
        M4(c)
    }
    #[inline]
    pub fn apply(&self, v: &V4) -> V4 {
        let m = &self.0;
        let mut o = [0.0; 4];
        for r in 0..4 {
            o[r] = m[r] * v[0] + m[4 + r] * v[1] + m[8 + r] * v[2] + m[12 + r] * v[3];
        }
        o
    }
    /// Inverse of a Lorentz matrix: η Mᵀ η.
    pub fn linv(&self) -> M4 {
        let mut r = [0.0; 16];
        for c in 0..4 {
            for row in 0..4 {
                let s = if (row == 3) != (c == 3) { -1.0 } else { 1.0 };
                r[c * 4 + row] = self.0[row * 4 + c] * s;
            }
        }
        M4(r)
    }
    pub fn det(&self) -> f64 {
        let m = |r: usize, c: usize| self.0[c * 4 + r];
        let sub = |rows: [usize; 3], cols: [usize; 3]| {
            let g = |i: usize, j: usize| m(rows[i], cols[j]);
            g(0, 0) * (g(1, 1) * g(2, 2) - g(1, 2) * g(2, 1))
                - g(0, 1) * (g(1, 0) * g(2, 2) - g(1, 2) * g(2, 0))
                + g(0, 2) * (g(1, 0) * g(2, 1) - g(1, 1) * g(2, 0))
        };
        let mut d = 0.0;
        for c in 0..4 {
            let cols: Vec<usize> = (0..4).filter(|&x| x != c).collect();
            let s = if c % 2 == 1 { -1.0 } else { 1.0 };
            d += s * m(0, c) * sub([1, 2, 3], [cols[0], cols[1], cols[2]]);
        }
        d
    }
    pub fn to_f32(&self) -> [f32; 16] {
        self.0.map(|x| x as f32)
    }
}

/// Half-space similarity `p ↦ lam·p + (tx, ty, 0)` written as a Lorentz matrix.
pub fn sim_mat(lam: f64, tx: f64, ty: f64) -> M4 {
    let ch = (lam + 1.0 / lam) / 2.0;
    let sh = (lam - 1.0 / lam) / 2.0;
    let h = (tx * tx + ty * ty) / 2.0;
    let t = M4::from_rows([
        [1.0, 0.0, -tx, tx],
        [0.0, 1.0, -ty, ty],
        [tx, ty, 1.0 - h, h],
        [tx, ty, -h, 1.0 + h],
    ]);
    let d = M4::from_rows([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, ch, sh],
        [0.0, 0.0, sh, ch],
    ]);
    t.mul(&d)
}

/// Boost by distance `s` along the unit direction `n`, in frame-local coordinates
/// (the frame's position is basis vector 3).
pub fn boost(n: [f64; 3], s: f64) -> M4 {
    let mut m = M4::IDENTITY.0;
    let (ch, sh) = (s.cosh(), s.sinh());
    for i in 0..3 {
        for j in 0..3 {
            m[j * 4 + i] += (ch - 1.0) * n[i] * n[j];
        }
        m[12 + i] = sh * n[i];
        m[i * 4 + 3] = sh * n[i];
    }
    m[15] = ch;
    M4(m)
}

/// Rotation of the frame-local spatial axes about `ax` (unit) by `ang`.
pub fn rot(ax: [f64; 3], ang: f64) -> M4 {
    let [x, y, z] = ax;
    let (c, s) = (ang.cos(), ang.sin());
    let t = 1.0 - c;
    let r = [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ];
    let mut m = M4::IDENTITY.0;
    for row in 0..3 {
        for col in 0..3 {
            m[col * 4 + row] = r[row][col];
        }
    }
    M4(m)
}
pub fn rot3(ax: [f64; 3], ang: f64, v: [f64; 3]) -> [f64; 3] {
    let m = rot(ax, ang).0;
    [
        m[0] * v[0] + m[4] * v[1] + m[8] * v[2],
        m[1] * v[0] + m[5] * v[1] + m[9] * v[2],
        m[2] * v[0] + m[6] * v[1] + m[10] * v[2],
    ]
}

/// Axis and angle of a rotation made by `rot` (or products of them).
pub fn rot_axis_angle(m: &M4) -> ([f64; 3], f64) {
    let r = |row: usize, col: usize| m.0[col * 4 + row];
    let c = ((r(0, 0) + r(1, 1) + r(2, 2) - 1.0) / 2.0).clamp(-1.0, 1.0);
    let ax = [r(2, 1) - r(1, 2), r(0, 2) - r(2, 0), r(1, 0) - r(0, 1)];
    let l = (ax[0] * ax[0] + ax[1] * ax[1] + ax[2] * ax[2]).sqrt();
    if l < 1e-12 {
        return (
            [0.0, 1.0, 0.0],
            if c > 0.0 { 0.0 } else { std::f64::consts::PI },
        );
    }
    ([ax[0] / l, ax[1] / l, ax[2] / l], l.atan2(2.0 * c))
}

/// Panics if `m` is not a Lorentz matrix (debug builds only).
#[inline]
pub fn check_lorentz(m: &M4) {
    #[cfg(any(debug_assertions, feature = "dev"))]
    {
        // columns: 3 spacelike units, 1 timelike unit, mutually orthogonal
        for i in 0..4 {
            for j in 0..4 {
                let want = if i != j {
                    0.0
                } else if i == 3 {
                    -1.0
                } else {
                    1.0
                };
                let got = mdot(&m.col(i), &m.col(j));
                assert!(
                    (got - want).abs() < 1e-6,
                    "not Lorentz: <c{i},c{j}> = {got}"
                );
            }
        }
    }
    let _ = m;
}

/// Lorentz Gram-Schmidt on a frame `[e0 e1 e2 p]`.
pub fn reorth(f: &mut M4) {
    let p = hnorm(&f.col(3));
    f.set_col(3, &p);
    let mut es: Vec<V4> = Vec::with_capacity(3);
    for i in 0..3 {
        let mut e = tangent_at(&p, &f.col(i));
        for g in es.iter() {
            e = orth_to(&e, g);
        }
        let e = snorm(&e);
        es.push(e);
        f.set_col(i, &e);
    }
    check_lorentz(f);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn close(a: &V4, b: &V4, eps: f64) -> bool {
        (0..4).all(|i| (a[i] - b[i]).abs() <= eps * (1.0 + b[i].abs()))
    }
    #[test]
    fn half_space_roundtrip() {
        for &(x, y, z) in &[(0.3, -0.2, 0.7), (5.0, 1.0, 0.01), (-3.0, 2.0, 40.0)] {
            let p = to_h(x, y, z);
            assert!((mdot(&p, &p) + 1.0).abs() < 1e-9);
            let h = to_half(&p);
            assert!(
                (h[0] - x).abs() < 1e-9
                    && (h[1] - y).abs() < 1e-9
                    && (h[2] - z).abs() < 1e-9 * z.max(1.0)
            );
        }
    }
    #[test]
    fn sim_mat_matches_half_space_map() {
        for &(lam, tx, ty) in &[(2.0, 0.5, -1.0), (0.125, 3.0, 2.0), (16.0, -7.0, 0.0)] {
            let m = sim_mat(lam, tx, ty);
            for &(x, y, z) in &[(0.2, 0.4, 1.3), (0.9, 0.1, 0.2)] {
                let a = m.apply(&to_h(x, y, z));
                let b = to_h(lam * x + tx, lam * y + ty, lam * z);
                assert!(close(&a, &b, 1e-12), "{a:?} vs {b:?}");
            }
            // Lorentz: inverse is η Mᵀ η
            let i = m.mul(&m.linv());
            assert!((0..16).all(|k| (i.0[k] - M4::IDENTITY.0[k]).abs() < 1e-9));
        }
    }
    #[test]
    fn boost_moves_along_geodesic() {
        let b = boost([1.0, 0.0, 0.0], 0.7);
        let p = b.apply(&ORIGIN);
        assert!((hdist(&p, &ORIGIN) - 0.7).abs() < 1e-12);
        assert!((b.det() - 1.0).abs() < 1e-12);
    }
    #[test]
    fn basis_is_orthonormal() {
        let p = to_h(0.4, 0.2, 0.3);
        let t = toward(&p, &to_h(1.0, 0.0, 0.5));
        let [a, b, c] = complete_basis(&p, &[t]);
        for (u, v) in [(a, b), (a, c), (b, c)] {
            assert!(mdot(&u, &v).abs() < 1e-9);
        }
        for u in [a, b, c] {
            assert!((mdot(&u, &u) - 1.0).abs() < 1e-9 && mdot(&u, &p).abs() < 1e-9);
        }
    }
}
