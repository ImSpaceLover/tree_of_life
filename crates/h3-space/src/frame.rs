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

/// `1 + cosh d` past which transported axes are rounding noise (d ≈ 12 R).
const TRANSPORT_MAX: f64 = 1e5;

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
    /// Carry the frame to `to`, turning its axes as little as possible (parallel
    /// transport along the geodesic). Setting only the position column would leave
    /// axes that are not tangent there, and every distance seen through the frame
    /// would be skewed.
    pub fn move_to(&mut self, to: &Position) {
        let m = chart_map(self.cell, to.cell).mul(&self.m);
        let (p, q) = (m.col(3), hnorm(&to.p));
        self.cell = to.cell;
        let k = 1.0 - mdot(&p, &q); // 1 + cosh d
        self.m = if k.is_finite() && k < TRANSPORT_MAX {
            let e = |i: usize| transport(&p, &q, &m.col(i));
            M4::from_cols([e(0), e(1), e(2), q])
        } else {
            // so far that the axes have no digits left: any upright frame will do
            let b = complete_basis(&q, &[]);
            let mut f = M4::from_cols([b[0], b[1], b[2], q]);
            if f.det() < 0.0 {
                f.set_col(0, &scale(&b[0], -1.0));
            }
            f
        };
        reorth(&mut self.m);
        self.rechart();
    }
    /// How the axes of `to` are turned from this frame's, once carried there: a
    /// rotation in this frame's own coordinates.
    pub fn turn_to(&self, to: &Frame) -> M4 {
        let mut f = *self;
        f.move_to(&to.pos());
        chart_map(f.cell, to.cell).mul(&f.m).linv().mul(&to.m)
    }
    /// The frame a share `k` (0..1) of the way from this one to `to`: along the
    /// geodesic, turning evenly.
    pub fn between(&self, to: &Frame, k: f64) -> Frame {
        if k <= 0.0 {
            return *self;
        }
        if k >= 1.0 {
            return *to;
        }
        let (axis, angle) = rot_axis_angle(&self.turn_to(to));
        let at = self.exp(self.log(&to.pos()).map(|x| x * k));
        let mut f = *self;
        f.m = f.m.mul(&rot(axis, angle * k));
        f.move_to(&at);
        f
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
    /// A frame carried somewhere is still a frame, a short hop hardly turns it, and
    /// the way there and back gives the same frame.
    #[test]
    fn move_to_keeps_a_frame_orthonormal() {
        let cell = Cell::new(3, -2, 1);
        let p = to_h(0.4, 0.6, 1.3);
        let b = complete_basis(&p, &[]);
        let f = Frame {
            cell,
            m: M4::from_cols([b[0], b[1], b[2], p]),
        };
        for v in [[0.02, 0.0, 0.01], [0.3, 0.9, -0.4], [2.0, 1.0, 3.0]] {
            let to = f.exp(v);
            let mut g = f;
            g.move_to(&to);
            assert!(g.pos().dist(&to) < 1e-6, "{v:?}");
            for i in 0..4 {
                for j in 0..4 {
                    let want = if i != j {
                        0.0
                    } else {
                        [1.0, 1.0, 1.0, -1.0][i]
                    };
                    let got = mdot(&g.m.col(i), &g.m.col(j));
                    assert!((got - want).abs() < 1e-9, "{v:?}: <{i},{j}> = {got}");
                }
            }
            // the direction travelled keeps its coordinates: the way back is -v
            let back = g.log(&f.pos());
            for i in 0..3 {
                assert!((back[i] + v[i]).abs() < 1e-6, "{v:?} -> {back:?}");
            }
            g.move_to(&f.pos());
            for i in 0..4 {
                for r in 0..4 {
                    assert!((g.m.col(i)[r] - f.m.col(i)[r]).abs() < 1e-6, "{v:?}");
                }
            }
        }
        // absurdly far: still a frame
        let mut g = f;
        g.move_to(&Position::new(Cell::new(1 << 40, 7, -20), p));
        assert!((mdot(&g.m.col(0), &g.m.col(0)) - 1.0).abs() < 1e-9);
    }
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

    fn frame_at(p: V4) -> Frame {
        let b = complete_basis(&p, &[]);
        let m = M4::from_cols([b[0], b[1], b[2], p]);
        Frame {
            cell: Cell::new(3, -2, 1),
            m,
        }
    }

    /// A body at rest creeps by less than rounding can tell; the way there must be
    /// short, not NaN.
    #[test]
    fn log_is_exact_for_the_smallest_steps() {
        for p in [to_h(0.4, 0.6, 1.3), to_h(0.01, 0.99, 1.98)] {
            let f = frame_at(p);
            for k in 0..60 {
                let d = 10f64.powf(-(k as f64) / 3.0);
                let v = [0.6 * d, 0.0, -0.8 * d];
                let back = f.log(&f.exp(v));
                let off = (0..3).map(|i| (back[i] - v[i]).abs()).fold(0.0, f64::max);
                assert!(off < 1e-14 + 1e-9 * d, "{v:?} came back as {back:?}");
            }
        }
    }

    #[test]
    fn between_two_frames() {
        let f = frame_at(to_h(0.4, 0.6, 1.3));
        for (d, a) in [(0.3, 1.2), (1e-3, 0.01), (1e-10, 1e-10), (0.0, 0.0)] {
            let mut to = f;
            to.m = to.m.mul(&rot([0.6, 0.0, 0.8], a));
            to.move_to(&f.exp([d, 0.0, 0.0]));
            for k in [0.0, 0.25, 0.5, 1.0] {
                let g = f.between(&to, k);
                check_lorentz(&g.m);
                assert!((g.pos().dist(&f.pos()) - k * d).abs() < 1e-7, "{d} {k}");
                let turned = rot_axis_angle(&f.turn_to(&g)).1;
                assert!((turned - k * a).abs() < 1e-7, "{turned} of {a} at {k}");
            }
        }
    }
}
