//! A local tangent frame: metres in, H³ out, and back.
//!
//! Models, skeletons and inverse kinematics work in plain Euclidean metres. A
//! [`LocalFrame`] is where such a space touches H³: near its anchor the two agree
//! (at R = 1 km, to 0.04% within 50 m). The axes follow Godot: x right, y up, −z
//! forward.
use crate::frame::{Frame, Position};
use crate::lorentz::*;
use crate::tiling::*;

#[derive(Clone, Copy, Debug)]
pub struct LocalFrame {
    /// The x, y and z axes and the position of the origin.
    pub anchor: Frame,
    /// Metres in one R.
    pub r_meters: f64,
}

impl LocalFrame {
    pub fn new(anchor: Frame, r_meters: f64) -> LocalFrame {
        LocalFrame { anchor, r_meters }
    }

    /// The frame at `at` whose y axis is `up` and whose −z axis is as close to
    /// `forward` as possible (tangents at `at`, any length). A `forward` along `up`
    /// says nothing, so any direction is taken then.
    pub fn upright(at: Position, up: &V4, forward: &V4, r_meters: f64) -> LocalFrame {
        let p = hnorm(&at.p);
        let y = snorm(&tangent_at(&p, up));
        let f = orth_to(&tangent_at(&p, forward), &y);
        let len = mdot(&f, &f).max(0.0).sqrt();
        let whole = mdot(forward, forward).abs().sqrt();
        let z = if len > 1e-6 * whole && len > 0.0 {
            snorm(&scale(&f, -1.0))
        } else {
            complete_basis(&p, &[y])[1]
        };
        let x = complete_basis(&p, &[y, z])[2];
        let mut m = M4::from_cols([x, y, z, p]);
        if m.det() < 0.0 {
            m.set_col(0, &scale(&x, -1.0));
        }
        reorth(&mut m);
        let mut anchor = Frame { cell: at.cell, m };
        anchor.rechart();
        LocalFrame { anchor, r_meters }
    }

    /// The point `m` metres from the anchor, straight (along a geodesic) that way.
    pub fn to_h(&self, m: [f64; 3]) -> Position {
        self.anchor.exp(m.map(|x| x / self.r_meters))
    }
    /// A point in metres, the inverse of `to_h`.
    pub fn to_m(&self, q: &Position) -> [f64; 3] {
        self.anchor.log(q).map(|x| x * self.r_meters)
    }
    /// A direction of this frame as a tangent at the anchor (in the anchor's chart).
    pub fn dir_to_h(&self, d: [f64; 3]) -> V4 {
        self.anchor.m.apply(&[d[0], d[1], d[2], 0.0])
    }
    /// The tangent `v` at the point `at`, carried to the anchor and read in this
    /// frame's axes.
    pub fn dir_to_m(&self, at: &Position, v: &V4) -> [f64; 3] {
        let m = chart_map(at.cell, self.anchor.cell);
        let (o, q) = (self.anchor.m.col(3), m.apply(&at.p));
        let w = transport(&q, &o, &m.apply(v));
        let l = self.anchor.m.linv().apply(&w);
        [l[0], l[1], l[2]]
    }
    /// Move the anchor by `m` metres; the axes travel along.
    pub fn step(&mut self, m: [f64; 3]) {
        let to = self.to_h(m);
        self.anchor.move_to(&to);
    }
    /// Turn left (counterclockwise seen from above) by `a` radians.
    pub fn turn(&mut self, a: f64) {
        self.anchor.m = self.anchor.m.mul(&rot([0.0, 1.0, 0.0], a));
    }
    /// This frame in `cell`'s chart (its columns: the axes and the origin).
    pub fn matrix_in(&self, cell: Cell) -> M4 {
        chart_map(self.anchor.cell, cell).mul(&self.anchor.m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> Position {
        Position::new(Cell::new(5, -3, 2), to_h(0.3, 0.7, 1.4))
    }
    fn frame(r_meters: f64) -> LocalFrame {
        let p = at();
        let b = complete_basis(&p.p, &[]);
        LocalFrame::upright(p, &b[0], &add(&b[1], &scale(&b[0], 0.4)), r_meters)
    }
    fn norm(v: [f64; 3]) -> f64 {
        v.iter().map(|x| x * x).sum::<f64>().sqrt()
    }
    fn gap(a: [f64; 3], b: [f64; 3]) -> f64 {
        norm([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
    }

    #[test]
    fn metres_round_trip() {
        for r in [20.0, 1000.0] {
            let f = frame(r);
            for v in [
                [0.001, 0.0, 0.0],
                [1.0, -0.5, 0.2],
                [-30.0, 30.0, 20.0],
                [0.0, 0.0, 50.0],
            ] {
                let q = f.to_h(v);
                assert!(gap(f.to_m(&q), v) < 1e-6, "{v:?} at R = {r}");
                assert!((q.dist(&f.anchor.pos()) * r - norm(v)).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn upright_stands_up_and_looks_forward() {
        let p = at();
        let b = complete_basis(&p.p, &[]);
        let forward = add(&b[1], &scale(&b[0], 0.4));
        // also with a forward that is no help
        for fwd in [forward, b[0], scale(&b[0], -3.0), [0.0; 4]] {
            let f = LocalFrame::upright(p, &b[0], &fwd, 1000.0);
            check_lorentz(&f.anchor.m);
            assert!(f.anchor.m.det() > 0.0, "right-handed");
            let up = f.dir_to_m(&p, &b[0]);
            assert!(gap(up, [0.0, 1.0, 0.0]) < 1e-9, "{up:?}");
        }
        let f = LocalFrame::upright(p, &b[0], &forward, 1000.0);
        let ahead = f.dir_to_m(&p, &b[1]);
        assert!(gap(ahead, [0.0, 0.0, -1.0]) < 1e-9, "{ahead:?}");
    }

    #[test]
    fn directions_survive_the_trip() {
        let f = frame(20.0);
        let q = f.to_h([4.0, 1.0, -7.0]);
        // the tangent at q that continues the way there is the same direction
        let o = f.anchor.pos().in_chart(q.cell);
        let on = scale(&toward(&q.p, &o), -1.0);
        let d = f.dir_to_m(&q, &on);
        let n = norm([4.0, 1.0, -7.0]);
        assert!(gap(d, [4.0 / n, 1.0 / n, -7.0 / n]) < 1e-9, "{d:?}");
    }

    #[test]
    fn walking_crosses_cells_and_keeps_the_frame() {
        let mut f = frame(20.0);
        let start = f;
        for _ in 0..400 {
            f.step([0.0, 0.0, -0.25]);
        }
        assert_ne!(f.anchor.cell, start.anchor.cell);
        check_lorentz(&f.anchor.m);
        // straight ahead for 100 m, 5 R away
        let d = f.anchor.pos().dist(&start.anchor.pos()) * 20.0;
        assert!((d - 100.0).abs() < 1e-3, "{d}");
        let end = start.to_m(&f.anchor.pos());
        assert!(gap(end, [0.0, 0.0, -100.0]) < 1e-2, "{end:?}");
    }

    #[test]
    fn turning_left_looks_left() {
        let mut f = frame(1000.0);
        let g = f;
        f.turn(std::f64::consts::FRAC_PI_2);
        let ahead = g.dir_to_m(&f.anchor.pos(), &f.dir_to_h([0.0, 0.0, -1.0]));
        assert!(gap(ahead, [-1.0, 0.0, 0.0]) < 1e-9, "{ahead:?}");
    }

    #[test]
    fn matrix_puts_the_origin_at_the_anchor() {
        let f = frame(1000.0);
        let cell = Cell::new(2, -2, 3);
        let m = f.matrix_in(cell);
        let want = f.anchor.pos().in_chart(cell);
        assert!(hdist(&m.col(3), &want) < 1e-6);
        check_lorentz(&m);
    }
}
