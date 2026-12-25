//! The 3D binary tiling of the upper half-space.
//!
//! Cell `(i, j, k)` is `x, y ∈ [i·2^k, (i+1)·2^k]`, `z ∈ [2^k, 2^(k+1)]`. All cells
//! are congruent. Each cell has a chart with local coordinates `u = x/2^k - i`,
//! `v = y/2^k - j`, `w = z/2^k`, in which the cell is `[0,1]² × [1,2]`. Addresses
//! are canonical by construction: every point has exactly one cell containing it
//! (faces belong to the cell on their low side). Positions are always stored as a
//! cell plus chart coordinates, never as global coordinates, which would lose float
//! precision within a few curvature radii.
//!
//! A block of order `m` is a cell at level `K ≡ m−1 (mod m)` plus its descendants
//! `m−1` levels down. Blocks of one order tile space.

use crate::lorentz::{sim_mat, to_h, to_half, M4, V4};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Cell {
    pub i: i64,
    pub j: i64,
    pub k: i64,
}

impl Cell {
    pub const fn new(i: i64, j: i64, k: i64) -> Cell {
        Cell { i, j, k }
    }
    pub fn parent(&self) -> Cell {
        Cell::new(self.i >> 1, self.j >> 1, self.k + 1)
    }
    pub fn offset(&self, di: i64, dj: i64) -> Cell {
        Cell::new(self.i + di, self.j + dj, self.k)
    }
}

/// Exact power of two as f64 for any reasonable exponent.
#[inline]
pub fn pow2(e: i64) -> f64 {
    (2.0f64).powi(e as i32)
}

/// `lam·a.i − b.i` for `lam = 2^(a.k − b.k)`, computed without losing integer precision.
fn chart_shift(ai: i64, bi: i64, d: i64) -> f64 {
    if d >= 0 {
        if d < 62 {
            if let Some(v) = ai.checked_shl(d as u32).filter(|v| (v >> d) == ai) {
                return (v - bi) as f64;
            }
        }
        ai as f64 * pow2(d) - bi as f64
    } else {
        let e = -d;
        if e < 62 {
            if let Some(bs) = bi.checked_shl(e as u32).filter(|v| (v >> e) == bi) {
                return (ai - bs) as f64 / pow2(e);
            }
        }
        ai as f64 / pow2(e) - bi as f64
    }
}

/// Half-space coordinates `ph` in the chart of `a`, in the chart of `b`. Unlike a matrix
/// from `chart_map` this keeps its digits however far apart the cells are.
pub fn half_in(ph: [f64; 3], a: Cell, b: Cell) -> [f64; 3] {
    let d = a.k - b.k;
    let lam = pow2(d);
    [
        ph[0] * lam + chart_shift(a.i, b.i, d),
        ph[1] * lam + chart_shift(a.j, b.j, d),
        ph[2] * lam,
    ]
}

/// Where the world starts (the point (0, 0, 1) of cell (0, 0, 0)) in the chart of `c`.
pub fn start_in(c: Cell) -> V4 {
    let lam = pow2(-c.k);
    to_h(chart_shift(0, c.i, -c.k), chart_shift(0, c.j, -c.k), lam)
}

/// Lorentz matrix taking coordinates in the chart of cell `a` to the chart of cell `b`.
pub fn chart_map(a: Cell, b: Cell) -> M4 {
    let d = a.k - b.k;
    sim_mat(pow2(d), chart_shift(a.i, b.i, d), chart_shift(a.j, b.j, d))
}

/// The block of order `m` containing cell `c`, identified by its top cell.
pub fn block_of(c: Cell, m: i64) -> Cell {
    let top = m * c.k.div_euclid(m) + m - 1;
    let s = top - c.k;
    Cell::new(c.i >> s, c.j >> s, top)
}

/// Exact hyperbolic distance from half-space point `ph` to the box
/// `[x0, x0+s] × [y0, y0+s] × [z0, z1]` (all in the same chart).
pub fn box_dist(ph: [f64; 3], x0: f64, y0: f64, s: f64, z0: f64, z1: f64) -> f64 {
    box_cosh(ph, x0, y0, s, z0, z1).acosh()
}
/// The cosh of that distance, from arithmetic alone.
pub fn box_cosh(ph: [f64; 3], x0: f64, y0: f64, s: f64, z0: f64, z1: f64) -> f64 {
    let dx = (x0 - ph[0]).max(0.0).max(ph[0] - (x0 + s));
    let dy = (y0 - ph[1]).max(0.0).max(ph[1] - (y0 + s));
    let h2 = dx * dx + dy * dy;
    let zs = (h2 + ph[2] * ph[2]).sqrt().clamp(z0, z1);
    1.0 + (h2 + (ph[2] - zs) * (ph[2] - zs)) / (2.0 * ph[2] * zs)
}

/// Distance from `ph` (in the chart of `from`) to cell `c`'s box.
pub fn cell_dist(ph: [f64; 3], from: Cell, c: Cell) -> f64 {
    let sig = pow2(c.k - from.k);
    let x0 = chart_shift(c.i, from.i, c.k - from.k);
    let y0 = chart_shift(c.j, from.j, c.k - from.k);
    box_dist(ph, x0, y0, sig, sig, 2.0 * sig)
}

/// Distance from `ph` (in the chart of `from`) to the region of the block of order
/// `m` whose top cell is `b`, restricted to the slab `w ∈ [z0f, z1f]` of the block's
/// top-cell chart (the full block is `[2^(1−m), 2]`).
pub fn block_dist(ph: [f64; 3], from: Cell, b: Cell, z0f: f64, z1f: f64) -> f64 {
    let sig = pow2(b.k - from.k);
    let x0 = chart_shift(b.i, from.i, b.k - from.k);
    let y0 = chart_shift(b.j, from.j, b.k - from.k);
    box_dist(ph, x0, y0, sig, sig * z0f, sig * z1f)
}

/// Hyperbolic distance between half-space points of one chart, exact near and far.
pub fn half_dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    let square: f64 = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum();
    2.0 * (square / (4.0 * a[2] * b[2])).sqrt().asinh()
}

/// The cell containing a point given in the chart of `cell`, with the point
/// re-expressed in that cell's chart. Exact dyadic arithmetic on the indices.
pub fn locate(cell: Cell, p: &V4) -> (Cell, M4) {
    let next = cell_at(cell, to_half(p));
    (next, chart_map(cell, next))
}

/// The cell containing a point given in half-space coordinates of `cell`'s chart.
pub fn cell_at(cell: Cell, [u, v, w]: [f64; 3]) -> Cell {
    let n = w.log2().floor() as i64;
    let shift = |i: i64, x: f64| -> i64 {
        if n >= 0 {
            let s = pow2(n);
            let base = i >> n;
            let rem = (i - (base << n)) as f64;
            base + ((rem + x) / s).floor() as i64
        } else {
            let e = -n;
            (i << e) + (x * pow2(e)).floor() as i64
        }
    };
    Cell::new(shift(cell.i, u), shift(cell.j, v), cell.k + n)
}

/// Whether half-space chart coordinates lie inside the cell `[0,1)² × [1,2)`.
#[inline]
pub fn inside_cell(ph: [f64; 3]) -> bool {
    ph[0] >= 0.0 && ph[0] < 1.0 && ph[1] >= 0.0 && ph[1] < 1.0 && ph[2] >= 1.0 && ph[2] < 2.0
}

/// Move a point (and anything expressed in the same chart, via the returned map)
/// into the chart of the cell that contains it. Returns `None` if it already is.
pub fn rechart(cell: Cell, p: &V4) -> Option<(Cell, M4)> {
    let mut c = cell;
    let mut total = M4::IDENTITY;
    let mut q = *p;
    for _ in 0..8 {
        if inside_cell(to_half(&q)) {
            return if c == cell { None } else { Some((c, total)) };
        }
        let (n, m) = locate(c, &q);
        q = m.apply(&q);
        total = m.mul(&total);
        c = n;
    }
    Some((c, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lorentz::*;

    #[test]
    fn chart_maps_compose_and_invert() {
        let a = Cell::new(5, -3, 2);
        let b = Cell::new(1, 0, 4);
        let c = Cell::new(-40, 17, -1);
        let ab = chart_map(a, b);
        let bc = chart_map(b, c);
        let ac = chart_map(a, c);
        let comp = bc.mul(&ab);
        for (c, a) in comp.0.iter().zip(ac.0.iter()) {
            assert!((c - a).abs() < 1e-9 * (1.0 + a.abs()));
        }
        let back = chart_map(b, a).mul(&ab);
        for (b, i) in back.0.iter().zip(M4::IDENTITY.0.iter()) {
            assert!((b - i).abs() < 1e-9);
        }
    }
    #[test]
    fn locate_finds_neighbors_parents_children() {
        let c = Cell::new(3, 5, 0);
        // point in the +x neighbor
        let (n, m) = locate(c, &to_h(1.25, 0.5, 1.5));
        assert_eq!(n, Cell::new(4, 5, 0));
        let ph = to_half(&m.apply(&to_h(1.25, 0.5, 1.5)));
        assert!((ph[0] - 0.25).abs() < 1e-12 && (ph[2] - 1.5).abs() < 1e-12);
        // point above: parent cell
        let (n, _) = locate(c, &to_h(0.5, 0.5, 2.5));
        assert_eq!(n, c.parent());
        // point below: a child
        let (n, _) = locate(c, &to_h(0.75, 0.25, 0.75));
        assert_eq!(n, Cell::new(7, 10, -1));
        assert_eq!(n.parent(), c);
    }
    #[test]
    fn blocks_contain_their_cells() {
        for &c in &[
            Cell::new(5, 9, 0),
            Cell::new(-3, 2, 6),
            Cell::new(100, -7, -9),
        ] {
            let b = block_of(c, 7);
            assert_eq!(b.k.rem_euclid(7), 6);
            assert!(b.k >= c.k && b.k - c.k < 7);
            assert_eq!(c.i >> (b.k - c.k), b.i);
            let ph = [0.5, 0.5, 1.5];
            assert!(block_dist(ph, c, b, pow2(-6), 2.0) < 1e-9);
        }
    }
    #[test]
    fn box_dist_is_exact() {
        // distance from (0,0,1) straight up to the box above starting at z = e
        let d = box_dist([0.0, 0.0, 1.0], -1.0, -1.0, 2.0, std::f64::consts::E, 10.0);
        assert!((d - 1.0).abs() < 1e-12);
    }
}
