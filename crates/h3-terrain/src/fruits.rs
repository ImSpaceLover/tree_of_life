//! The shape of what hangs in a tree: fruits and flowers. The ground's distance field knows
//! nothing of them, so they are never dug; physics, meshes and the generator all take their
//! shape from here.
//!
//! A shape is given in units of its own radius around its middle: `x` runs from the stem
//! to the far end, and `y` to the side it bends to.

use crate::lorentz::*;
use crate::solid::{Ball, BallKind};
use h3_space::exact;
use std::f64::consts::TAU;

/// A mango: balls along its bent axis, the first at the stem, and the hull of each two in a
/// row. One and a half times as long as it is wide, thickest near the stem, with a blunt tip.
pub const MANGO: [[f64; 3]; 4] = [
    [-0.42, 0.0, 0.58],
    [-0.10, 0.05, 0.667],
    [0.34, 0.02, 0.52],
    [0.73, -0.10, 0.27],
];
/// How large a ball shines as brightly as a mango.
pub const MANGO_AS_BALL: f64 = 0.76;

/// The petals of a flower: where along `x` and how far from it their middle line goes, and
/// half as wide as they are there.
pub const PETALS: usize = 5;
pub const PETAL: [[f64; 3]; 3] = [[0.05, 0.10, 0.09], [0.32, 0.56, 0.27], [0.36, 0.93, 0.07]];
/// The heart of a flower: where along `x`, and how large.
pub const HEART: [f64; 2] = [0.12, 0.17];
/// Half as thick as petals are.
const THICK: f64 = 0.03;

/// Everything of a tree that hangs on a stalk.
pub fn hangs(kind: BallKind) -> bool {
    use BallKind::*;
    matches!(kind, Fruit | Mango | Unripe | Flower)
}
/// Whether it is ripe: it shines, and burns whoever comes near.
pub fn is_ripe(kind: BallKind) -> bool {
    matches!(kind, BallKind::Fruit | BallKind::Mango)
}
pub fn is_fruit(kind: BallKind) -> bool {
    is_ripe(kind) || kind == BallKind::Unripe
}

/// A fruit or flower where it hangs.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub c: V4,
    pub r: f64,
    pub kind: BallKind,
    /// The directions of `x`, `y` and `z`.
    pub axes: [V4; 3],
}

impl Body {
    pub fn of(b: &Ball) -> Body {
        let [way, a, c] = complete_basis(&b.c, &[b.way]);
        let turn = TAU * b.hue;
        let (cos, sin) = (exact::cos(turn), exact::sin(turn));
        let axes = [way, lin(&a, cos, &c, sin), lin(&c, cos, &a, -sin)];
        let (c, r, kind) = (b.c, b.r, b.kind);
        Body { c, r, kind, axes }
    }
    pub fn transformed(&self, m: &M4) -> Body {
        Body {
            c: hnorm(&m.apply(&self.c)),
            axes: self.axes.map(|a| m.apply(&a)),
            ..*self
        }
    }
    /// The point at `x` of its shape.
    pub fn at(&self, x: [f64; 3]) -> V4 {
        let far = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
        if far < 1e-12 {
            return self.c;
        }
        let [a, b, c] = &self.axes;
        let u = lin(&lin(a, x[0] / far, b, x[1] / far), 1.0, c, x[2] / far);
        exact::exp_map(&self.c, &u, far * self.r)
    }
    /// The direction `n` of its shape, there.
    pub fn along(&self, n: [f64; 3], at: &V4) -> V4 {
        let [a, b, c] = &self.axes;
        let v = lin(&lin(a, n[0], b, n[1]), 1.0, c, n[2]);
        snorm(&transport(&self.c, at, &v))
    }
    /// Balls that fill a fruit.
    pub fn balls(&self) -> impl Iterator<Item = (V4, f64)> + '_ {
        let many = match self.kind {
            BallKind::Mango | BallKind::Unripe => MANGO.len(),
            _ => 0,
        };
        let part = |b: &[f64; 3]| (self.at([b[0], b[1], 0.0]), b[2] * self.r);
        let whole = (many == 0).then_some((self.c, self.r));
        MANGO[..many].iter().map(part).chain(whole)
    }
    /// How far (R) `p` is from it: negative inside.
    pub fn sdf(&self, p: &V4) -> f64 {
        let far = hdist(p, &self.c);
        if far > 2.0 * self.r {
            // near enough: nobody steps farther than that
            return far - self.r;
        }
        let v = log_map(&self.c, p);
        let x = [0, 1, 2].map(|i| mdot(&v, &self.axes[i]) / self.r);
        self.r * shape(self.kind, x)
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How far `x` is from a shape of radius 1.
pub fn shape(kind: BallKind, x: [f64; 3]) -> f64 {
    match kind {
        BallKind::Mango | BallKind::Unripe => mango(x),
        BallKind::Flower => flower(x),
        _ => dot(x, x).sqrt() - 1.0,
    }
}

fn mango(p: [f64; 3]) -> f64 {
    let mut least = f64::INFINITY;
    for two in MANGO.windows(2) {
        let ([ax, ay, r], [bx, by, s]) = (two[0], two[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let t = ((p[0] - ax) * dx + (p[1] - ay) * dy) / (dx * dx + dy * dy);
        let t = t.clamp(0.0, 1.0);
        let q = [p[0] - ax - t * dx, p[1] - ay - t * dy, p[2]];
        least = least.min(dot(q, q).sqrt() - r - (s - r) * t);
    }
    least
}

fn flower(p: [f64; 3]) -> f64 {
    let heart = [p[0] - HEART[0], p[1], p[2]];
    let mut least = dot(heart, heart).sqrt() - HEART[1];
    // all petals are alike: look at the one on this side
    let one = TAU / PETALS as f64;
    let turn = p[2].atan2(p[1]);
    let turn = turn - one * (turn / one).round();
    let far = p[1].hypot(p[2]);
    let (out, across) = (far * turn.cos(), far * turn.sin());
    for two in PETAL.windows(2) {
        let ([ax, ay, w], [bx, by, v]) = (two[0], two[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let t = ((p[0] - ax) * dx + (out - ay) * dy) / (dx * dx + dy * dy);
        let t = t.clamp(0.0, 1.0);
        let side = (across.abs() - w - (v - w) * t).max(0.0);
        let q = [p[0] - ax - t * dx, out - ay - t * dy, side];
        least = least.min(dot(q, q).sqrt() - THICK);
    }
    least
}

/// How far from its middle the skin of a fruit is in the direction `u`, and which way it
/// faces there.
pub fn skin(kind: BallKind, u: [f64; 3]) -> (f64, [f64; 3]) {
    if !matches!(kind, BallKind::Mango | BallKind::Unripe) {
        return (1.0, u);
    }
    // from outside inward: no step goes through it
    let mut far = 1.1;
    for _ in 0..24 {
        let left = mango(u.map(|x| x * far));
        far -= 0.95 * left;
        if left < 1e-5 {
            break;
        }
    }
    let at = u.map(|x| x * far);
    let n = [0, 1, 2].map(|i| {
        let mut a = at;
        a[i] += 0.02;
        let more = mango(a);
        a[i] -= 0.04;
        more - mango(a)
    });
    let long = dot(n, n).sqrt();
    (far, n.map(|x| x / long))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::*;

    fn some(kind: BallKind, r: f64) -> Ball {
        let c = to_h(0.4, 0.3, 1.2);
        let way = snorm(&toward(&c, &to_h(0.9, 0.1, 1.5)));
        Ball {
            c,
            r,
            kind,
            hue: 0.3,
            way,
        }
    }

    /// One and a half times as long as wide, thicker at the stem, a little bent, blunt.
    #[test]
    fn a_mango_has_its_shape() {
        let wide = |x: f64| {
            let far = |s: f64| {
                (0..2000)
                    .map(|i| s * i as f64 / 2000.0)
                    .take_while(|y| mango([x, *y, 0.0]) < 0.0)
                    .last()
                    .unwrap_or(0.0)
            };
            far(1.0) - far(-1.0)
        };
        let widest = (-99..100)
            .map(|i| wide(i as f64 / 100.0))
            .fold(0.0, f64::max);
        let long =
            skin(BallKind::Mango, [1.0, 0.0, 0.0]).0 + skin(BallKind::Mango, [-1.0, 0.0, 0.0]).0;
        assert!((1.4..1.6).contains(&(long / widest)), "{long} by {widest}");
        assert!(wide(-0.6) > 1.2 * wide(0.6));
    }

    /// Nothing sticks out of the ball around it, and how far away it is never sounds like
    /// more than it is, or something would step through.
    #[test]
    fn distances_can_be_trusted() {
        let mut dice = crate::rng::Rng::new(4);
        for kind in [
            BallKind::Fruit,
            BallKind::Mango,
            BallKind::Unripe,
            BallKind::Flower,
        ] {
            let mut throw = || [0; 3].map(|_| dice.range(-1.6, 1.6));
            for _ in 0..4000 {
                let (a, b) = (throw(), throw());
                let (x, y) = (shape(kind, a), shape(kind, b));
                let far = dot(
                    [0, 1, 2].map(|i| a[i] - b[i]),
                    [0, 1, 2].map(|i| a[i] - b[i]),
                )
                .sqrt();
                assert!((x - y).abs() < 1.08 * far + 1e-9, "{kind:?}: {x} {y} {far}");
                assert!(x > 0.0 || dot(a, a) < 1.02, "{kind:?} at {a:?}");
            }
        }
    }

    /// A body is where its ball is, whatever chart it is asked in, and its skin is its edge.
    #[test]
    fn bodies_are_the_same_in_every_chart() {
        for kind in [BallKind::Mango, BallKind::Flower] {
            let b = some(kind, 0.03);
            let from = Cell::new(3, -2, 1);
            let to = Cell::new(1, -1, 2);
            let m = chart_map(from, to);
            let (one, two) = (Body::of(&b), Body::of(&b).transformed(&m));
            let mut dice = crate::rng::Rng::new(9);
            for _ in 0..200 {
                let x = [0; 3].map(|_| dice.range(-1.2, 1.2));
                let p = one.at(x);
                let (d, e) = (one.sdf(&p), two.sdf(&m.apply(&p)));
                assert!((d - e).abs() < 1e-9, "{d} {e}");
                assert!(dot(x, x) > 3.9 || (d - 0.03 * shape(kind, x)).abs() < 1e-9);
            }
        }
        let u = [0.6, 0.0, 0.8];
        let (far, n) = skin(BallKind::Mango, u);
        assert!(mango(u.map(|x| x * far)).abs() < 1e-4 && dot(n, u) > 0.5);
    }
}
