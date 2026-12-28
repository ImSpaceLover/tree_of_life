//! Positions and orientations that carry their own cell.
use crate::lorentz::*;
use crate::tiling::*;

/// A point in H³: a cell and a point in that cell's chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub cell: Cell,
    pub p: V4,
}

/// How far (R) from its start the world goes. A cell's indices grow by e with every R,
/// and 64 bits are used up at about 41 R; this leaves room for what is loaded around
/// you and for the small cells in it.
pub const EDGE: f64 = 32.0;

impl Position {
    /// Distance (R) from where the world starts; not a number for a point that isn't
    /// one.
    pub fn from_start(&self) -> f64 {
        (-mdot(&self.p, &start_in(self.cell))).acosh()
    }
    /// Whether the world goes this far.
    pub fn in_world(&self) -> bool {
        self.from_start() <= EDGE + 1e-6
    }
    pub fn new(cell: Cell, p: V4) -> Position {
        Position { cell, p }
    }
    /// The point with these half-space coordinates in the chart of `cell`, in the cell
    /// it falls in, however far away that is. None past the edge of the world.
    pub fn from_half(cell: Cell, at: [f64; 3]) -> Option<Position> {
        let start = half_in([0.0, 0.0, 1.0], Cell::new(0, 0, 0), cell);
        let near_enough = at[2] > 0.0 && half_dist(at, start) <= EDGE;
        if !near_enough {
            return None;
        }
        let (mut c, mut h) = (cell, at);
        for _ in 0..8 {
            if inside_cell(h) {
                break;
            }
            let next = cell_at(c, h);
            h = half_in(h, c, next);
            c = next;
        }
        Some(Position::new(c, to_h(h[0], h[1], h[2])))
    }
    /// This point in the chart of cell `c`.
    pub fn in_chart(&self, c: Cell) -> V4 {
        chart_map(self.cell, c).apply(&self.p)
    }
    /// The same for a point that may be very far away: only its direction and distance
    /// still mean something there, and those are right.
    pub fn far_in_chart(&self, c: Cell) -> V4 {
        let [x, y, z] = half_in(to_half(&self.p), self.cell, c);
        to_h(x, y, z)
    }
    /// Hyperbolic distance in units of the curvature radius, exact near and far.
    pub fn dist(&self, o: &Position) -> f64 {
        let a = to_half(&self.p);
        let b = half_in(to_half(&o.p), o.cell, self.cell);
        half_dist(a, b)
    }
    /// Move to the cell that contains the point, if it left its own.
    pub fn rechart(&mut self) {
        if self.p[3] > FAR {
            if let Some(there) = Position::from_half(self.cell, to_half(&self.p)) {
                *self = there;
                return;
            }
        }
        if let Some((c, m)) = rechart(self.cell, &self.p) {
            self.p = m.apply(&self.p);
            self.cell = c;
        }
    }
}

/// The cosh of the distance (some 7 R) from which a chart map would eat up what is left of
/// a point's height: from there on it goes by half-space coordinates.
const FAR: f64 = 500.0;

/// How far (R) axes are carried; past that they would be rounding noise.
const TRANSPORT_MAX: f64 = 10.0;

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
        let near = self.pos().dist(to) < TRANSPORT_MAX;
        self.cell = to.cell;
        self.m = if near {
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
    /// Back to the world's edge, if the frame has passed it. Returns the way in (a unit
    /// vector in the frame's own coordinates) if it had.
    pub fn hold_in_world(&mut self) -> Option<[f64; 3]> {
        let at = self.pos();
        let past = at.from_start() - EDGE;
        if past <= 0.0 {
            return None;
        }
        let way = toward(&at.p, &start_in(at.cell));
        let mut to = Position::new(at.cell, exp_map(&at.p, &way, past));
        to.rechart();
        self.move_to(&to);
        let at = self.pos();
        let way = toward(&at.p, &start_in(at.cell));
        let l = self.m.linv().apply(&way);
        Some([l[0], l[1], l[2]])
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
    /// However far from its cell a point is, it finds the one that it is in.
    #[test]
    fn a_far_point_finds_its_cell() {
        let from = Position::new(Cell::new(-4327, 22010, -14), to_h(0.4, 0.6, 1.3));
        let b = complete_basis(&from.p, &[]);
        for far in [0.5, 3.0, 6.0, 7.5, 9.0, 11.0] {
            for way in b.iter().flat_map(|b| [*b, scale(b, -1.0)]) {
                let mut at = Position::new(from.cell, exp_map(&from.p, &way, far));
                at.rechart();
                assert!(inside_cell(to_half(&at.p)), "{far} R: {at:?}");
                let off = (at.dist(&from) - far).abs();
                assert!(off < 1e-5, "{far} R: {off} off");
            }
        }
    }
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

    /// Distances from the start are right all the way out, and whoever goes too far
    /// ends up on the edge, still a whole frame, with the way in pointing home.
    #[test]
    fn the_world_has_an_edge() {
        for dir in [
            [1.0, 0.0, 0.0],
            [0.0, 0.6, -0.8],
            [0.0, 0.0, 1.0],
            [-0.36, 0.48, 0.8],
        ] {
            let mut f = Frame {
                cell: Cell::new(0, 0, 0),
                m: M4::IDENTITY,
            };
            for i in 1..=64 {
                f.m = f.m.mul(&boost(dir, 0.5));
                f.rechart();
                let want = 0.5 * i as f64;
                let got = f.pos().from_start();
                assert!((got - want).abs() < 1e-3, "{got} instead of {want}");
            }
            assert!(f.pos().in_world());
            for _ in 0..100 {
                f.m = f.m.mul(&boost(dir, 0.5));
                f.rechart();
                let way = f.hold_in_world().expect("past the edge");
                let square: f64 = way.iter().map(|x| x * x).sum();
                assert!((square - 1.0).abs() < 1e-6);
                let mut home = f;
                home.m = home.m.mul(&boost(way, 1.0));
                assert!((home.pos().from_start() - EDGE + 1.0).abs() < 1e-3);
                assert!(f.pos().in_world());
                assert!(
                    f.pos()
                        .cell
                        .i
                        .unsigned_abs()
                        .max(f.pos().cell.j.unsigned_abs())
                        < 1 << 47
                );
                check_lorentz(&f.m);
            }
        }
        // two points on opposite sides of the world, and two a hair apart far out
        let out = |v: [f64; 3], n: usize| {
            let mut f = Frame {
                cell: Cell::new(0, 0, 0),
                m: M4::IDENTITY,
            };
            for _ in 0..n {
                f.m = f.m.mul(&boost(v, 1.0));
                f.rechart();
            }
            f
        };
        let (a, b) = (out([1.0, 0.0, 0.0], 30), out([-1.0, 0.0, 0.0], 25));
        assert!((a.pos().dist(&b.pos()) - 55.0).abs() < 1e-3);
        assert!((b.pos().dist(&a.pos()) - 55.0).abs() < 1e-3);
        let near = a.exp([3e-9, 0.0, -4e-9]);
        assert!((a.pos().dist(&near) - 5e-9).abs() < 1e-14);
        // and home is straight behind
        let start = Position::new(Cell::new(0, 0, 0), ORIGIN);
        let seen = a.m.linv().apply(&start.far_in_chart(a.cell));
        assert!((seen[0] / seen[3] + 1.0).abs() < 1e-6, "{seen:?}");
        let nowhere = [to_h(0.0, 0.0, 1e-300), [f64::NAN; 4], to_h(1e200, 0.0, 1.0)];
        for p in nowhere {
            assert!(!Position::new(Cell::default(), p).in_world());
        }
    }

    /// A place given in half-space coordinates is found exactly, near and far.
    #[test]
    fn far_places_are_found() {
        let here = Cell::new(21, 13, 1);
        let mut far = 0.0f64;
        for u in [0.5, -3.0, 300.0, 2e4, -3e5, 1e6] {
            for w in [1e-6, 1e-3, 0.5, 1.5, 40.0, 1e4] {
                let half = [u, 0.3 * u, w];
                let Some(p) = Position::from_half(here, half) else {
                    continue;
                };
                assert!(inside_cell(to_half(&p.p)), "{p:?}");
                assert!((mdot(&p.p, &p.p) + 1.0).abs() < 1e-9);
                let start = Position::new(Cell::new(0, 0, 0), ORIGIN);
                let want = half_dist(half, half_in([0.0, 0.0, 1.0], start.cell, here));
                assert!((p.dist(&start) - want).abs() < 1e-9);
                let mut f = Frame {
                    cell: Cell::new(0, 0, 0),
                    m: M4::IDENTITY,
                };
                f.move_to(&p);
                assert!(f.pos().dist(&p) < 1e-6, "{} R off", f.pos().dist(&p));
                check_lorentz(&f.m);
                far = far.max(want);
            }
        }
        assert!(far > 28.0, "only tried {far} R");
        let nowhere = [
            [0.0, 0.0, 1e-300],
            [1e300, 0.0, 1.0],
            [f64::NAN, 0.0, 1.0],
            [0.5, 0.5, -1.0],
        ];
        for h in nowhere {
            assert!(Position::from_half(here, h).is_none());
        }
    }
}
