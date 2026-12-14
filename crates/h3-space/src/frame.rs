//! Positions and orientations that carry their own cell.
use crate::lorentz::*;
use crate::tiling::*;

/// A point in H³: a cell and a point in that cell's chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub cell: Cell,
    pub p: V4,
}

impl Position {
    pub fn new(cell: Cell, p: V4) -> Position {
        Position { cell, p }
    }
    /// This point in the chart of cell `c`.
    pub fn in_chart(&self, c: Cell) -> V4 {
        chart_map(self.cell, c).apply(&self.p)
    }
    /// Hyperbolic distance in units of the curvature radius.
    pub fn dist(&self, o: &Position) -> f64 {
        hdist(&self.p, &o.in_chart(self.cell))
    }
    /// Move to the cell that contains the point, if it left its own.
    pub fn rechart(&mut self) {
        if let Some((c, m)) = rechart(self.cell, &self.p) {
            self.p = m.apply(&self.p);
            self.cell = c;
        }
    }
}

/// An orientation in H³: a cell and a Lorentz matrix whose last column is the origin's image.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub cell: Cell,
    pub m: M4,
}

impl Frame {
    pub fn pos(&self) -> Position {
        Position {
            cell: self.cell,
            p: self.m.col(3),
        }
    }
    /// A point given in this frame's local tangent coordinates (units of R).
    pub fn exp(&self, v: [f64; 3]) -> Position {
        let t = self.m.apply(&[v[0], v[1], v[2], 0.0]);
        let n = mdot(&t, &t).max(0.0).sqrt();
        let o = self.m.col(3);
        let p = if n < 1e-15 {
            o
        } else {
            exp_map(&o, &scale(&t, 1.0 / n), n)
        };
        let mut q = Position { cell: self.cell, p };
        q.rechart();
        q
    }
    /// Local tangent coordinates (units of R) of a point, the inverse of `exp`.
    pub fn log(&self, q: &Position) -> [f64; 3] {
        let o = self.m.col(3);
        let v = log_map(&o, &q.in_chart(self.cell));
        let l = self.m.linv().apply(&v);
        [l[0], l[1], l[2]]
    }
    pub fn rechart(&mut self) {
        if let Some((c, m)) = rechart(self.cell, &self.m.col(3)) {
            self.m = m.mul(&self.m);
            reorth(&mut self.m);
            self.cell = c;
        }
        check_lorentz(&self.m);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exp_then_log_round_trips_and_recharts() {
        let f = Frame {
            cell: Cell::new(0, 0, 0),
            m: M4::from_cols([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                ORIGIN,
            ]),
        };
        for v in [[0.1, 0.0, 0.0], [0.0, 0.7, -0.3], [1.5, 1.2, 0.4]] {
            let q = f.exp(v);
            let back = f.log(&q);
            for i in 0..3 {
                assert!((back[i] - v[i]).abs() < 1e-9, "{v:?} -> {back:?}");
            }
            let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((f.pos().dist(&q) - d).abs() < 1e-9);
        }
    }
}
