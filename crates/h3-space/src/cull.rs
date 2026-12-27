//! What the camera can't see: balls against the view, in any chart.
//!
//! The view's side planes pass through the camera, so each is a plane of H³ with a
//! unit normal `n` that is orthogonal to the camera's point. A point `c` is
//! `asinh ⟨n, c⟩` from it, so a ball of radius r is outside when `⟨n, c⟩ < −sinh r`.
use crate::lorentz::*;

/// A ball around something that is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub center: V4,
    sinh_r: f64,
    cosh_r: f64,
}

impl Ball {
    pub fn new(center: V4, radius: f64) -> Ball {
        Ball {
            center,
            sinh_r: radius.sinh(),
            cosh_r: radius.cosh(),
        }
    }
    pub fn radius(&self) -> f64 {
        self.sinh_r.asinh()
    }
    /// A small ball around all `points`: around their mean, then moved toward the
    /// farthest one a few times. Triangles between the points lie in it too, because
    /// balls are convex.
    pub fn around(points: &[[f32; 4]]) -> Option<Ball> {
        // back on the hyperboloid in doubles: f32 loses metres in ⟨a, b⟩ far out
        let up = |p: &[f32; 4]| to_hyperboloid([p[0] as f64, p[1] as f64, p[2] as f64]);
        let farthest = |c: &V4| {
            let mut best = (1.0, *c);
            for p in points {
                let q = up(p);
                let k = -mdot(c, &q);
                if k > best.0 {
                    best = (k, q);
                }
            }
            best
        };
        let sum = points.iter().fold([0.0; 4], |s, p| add(&s, &up(p)));
        if points.is_empty() {
            return None;
        }
        let mut c = hnorm(&sum);
        let (mut k, mut far) = farthest(&c);
        let (mut best_c, mut best_k) = (c, k);
        for i in 0..6 {
            let d = k.max(1.0).acosh();
            // so near that there is no telling which way
            if d < 1e-7 {
                break;
            }
            c = hnorm(&exp_map(&c, &toward(&c, &far), d / (i as f64 + 3.0)));
            (k, far) = farthest(&c);
            if k < best_k {
                (best_c, best_k) = (c, k);
            }
        }
        // a little more, for what f32 positions round away
        Some(Ball::new(best_c, best_k.max(1.0).acosh() * 1.0001 + 1e-6))
    }
}

fn to_hyperboloid(v: [f64; 3]) -> V4 {
    [
        v[0],
        v[1],
        v[2],
        (1.0 + v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
    ]
}

/// The part of space a camera shows.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    /// Unit normals, pointing inward: left, right, bottom, top, ahead.
    planes: [V4; 5],
    camera: V4,
    sinh_far: f64,
    cosh_far: f64,
}

impl Frustum {
    /// `view` takes a chart to camera space (x right, y up, looking along −z).
    /// `tan_x` and `tan_y` are the tangents of half the view's width and height,
    /// widened by the fraction `margin`; `far` is the view distance in R.
    pub fn new(view: &M4, tan_x: f64, tan_y: f64, margin: f64, far: f64) -> Frustum {
        let (tx, ty) = (tan_x * (1.0 + margin), tan_y * (1.0 + margin));
        Frustum {
            planes: [
                snorm(&[1.0, 0.0, -tx, 0.0]),
                snorm(&[-1.0, 0.0, -tx, 0.0]),
                snorm(&[0.0, 1.0, -ty, 0.0]),
                snorm(&[0.0, -1.0, -ty, 0.0]),
                [0.0, 0.0, -1.0, 0.0],
            ],
            camera: ORIGIN,
            sinh_far: far.sinh(),
            cosh_far: far.cosh(),
        }
        .in_chart(view)
    }

    /// The same view in another chart; `chart` takes that one to this one.
    pub fn in_chart(&self, chart: &M4) -> Frustum {
        let back = chart.linv();
        Frustum {
            planes: self.planes.map(|n| back.apply(&n)),
            camera: back.apply(&self.camera),
            ..*self
        }
    }

    /// Whether any of the ball may be on screen. Never false for one that is; near
    /// the view's corners it can be true for one that isn't.
    pub fn visible(&self, b: &Ball) -> bool {
        // d − r < far  ⇔  cosh d < cosh(far + r)
        -mdot(&self.camera, &b.center) <= self.cosh_far * b.cosh_r + self.sinh_far * b.sinh_r
            && self.planes.iter().all(|n| mdot(n, &b.center) >= -b.sinh_r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;
    use crate::tiling::{chart_map, locate, Cell};

    const TX: f64 = 1.2;
    const TY: f64 = 0.7;

    fn at(v: [f64; 3]) -> V4 {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        exp_map(&ORIGIN, &[v[0] / l, v[1] / l, v[2] / l, 0.0], l)
    }
    fn view() -> Frustum {
        Frustum::new(&M4::IDENTITY, TX, TY, 0.0, 3.0)
    }

    #[test]
    fn plain_cases() {
        let f = view();
        let see = |v, r| f.visible(&Ball::new(at(v), r));
        assert!(see([0.0, 0.0, -1.0], 0.1), "ahead");
        assert!(!see([0.0, 0.0, 1.0], 0.1), "behind");
        assert!(see([0.0, 0.0, -3.05], 0.1), "half beyond the view distance");
        assert!(!see([0.0, 0.0, -3.2], 0.1), "too far");
        assert!(see([0.0, 0.0, 1.0], 1.2), "around the camera");
        // straight across the right plane: 0.1 outside it
        let n = snorm(&[1.0, 0.0, TX, 0.0]);
        let on_edge = exp_map(&ORIGIN, &snorm(&[TX, 0.0, -1.0, 0.0]), 1.0);
        let out = exp_map(&on_edge, &n, 0.1);
        assert!(f.visible(&Ball::new(out, 0.1001)), "touches the side");
        assert!(!f.visible(&Ball::new(out, 0.0999)), "just past the side");
    }

    /// The ball around a speck, wherever it is, is a speck there.
    #[test]
    fn a_ball_around_almost_nothing() {
        let mut rng = Rng::new(3);
        for _ in 0..500 {
            let p = at([0; 3].map(|_| 3.0 * rng.next() - 1.5));
            let b = Ball::around(&[p.map(|x| x as f32); 3]).unwrap();
            assert!(valid_point(&b.center) && b.radius() < 1e-5, "{b:?}");
            assert!(hdist(&b.center, &p) < 1e-5);
        }
    }

    /// Whatever the real projection puts on screen is never culled, from any camera
    /// and in any chart.
    #[test]
    fn nothing_on_screen_is_culled() {
        let mut rng = Rng::new(11);
        let mut u = |a: f64, b: f64| a + (b - a) * rng.next();
        let (mut shown, mut culled) = (0, 0);
        for _ in 0..4000 {
            // a camera somewhere in the root cell, a ball in some cell near it
            let cam = boost(unit3(u(-1.0, 1.0), u(-1.0, 1.0), u(-1.0, 1.0)), u(0.0, 0.8))
                .mul(&rot(unit3(u(-1.0, 1.0), u(-1.0, 1.0), 0.3), u(-3.0, 3.0)));
            let v = cam.linv();
            let root = Cell::new(0, 0, 0);
            let c = exp_map(
                &cam.col(3),
                &{
                    let d = unit3(u(-1.0, 1.0), u(-1.0, 1.0), u(-1.0, 1.0));
                    add(
                        &add(&scale(&cam.col(0), d[0]), &scale(&cam.col(1), d[1])),
                        &scale(&cam.col(2), d[2]),
                    )
                },
                u(0.0, 3.5),
            );
            let (cell, m) = locate(root, &c);
            let r = u(0.001, 0.5);
            let ball = Ball::new(m.apply(&c), r);
            let there = Frustum::new(&v, TX, TY, 0.0, 3.0).in_chart(&chart_map(cell, root));
            let see = there.visible(&ball);
            let mut on_screen = false;
            for _ in 0..64 {
                let d = unit3(u(-1.0, 1.0), u(-1.0, 1.0), u(-1.0, 1.0));
                let [a, b, e] = complete_basis(&c, &[]);
                let d = add(&add(&scale(&a, d[0]), &scale(&b, d[1])), &scale(&e, d[2]));
                let q = v.apply(&exp_map(&c, &d, r));
                on_screen |= q[2] < 0.0
                    && q[0].abs() <= -q[2] * TX
                    && q[1].abs() <= -q[2] * TY
                    && q[3].acosh() <= 3.0;
            }
            assert!(see || !on_screen, "culled a ball on screen");
            shown += see as i32;
            culled += !see as i32;
        }
        assert!(
            shown > 500 && culled > 1500,
            "{shown} shown, {culled} culled"
        );
    }

    fn unit3(x: f64, y: f64, z: f64) -> [f64; 3] {
        let l = (x * x + y * y + z * z).sqrt().max(1e-9);
        [x / l, y / l, z / l]
    }

    #[test]
    fn a_ball_around_points_holds_them_and_is_not_much_too_big() {
        let mut rng = Rng::new(5);
        for far in [0.0, 2.0, 5.0] {
            let c = at([0.3 + far, 0.2, -0.4]);
            let [a, b, _] = complete_basis(&c, &[]);
            // a disc of radius 0.2: the smallest ball is 0.2 too
            let pts: Vec<V4> = (0..300)
                .map(|_| {
                    let t = rng.next() * std::f64::consts::TAU;
                    let d = add(&scale(&a, t.cos()), &scale(&b, t.sin()));
                    exp_map(&c, &d, 0.2 * rng.next().sqrt())
                })
                .collect();
            let single: Vec<[f32; 4]> = pts.iter().map(|p| p.map(|x| x as f32)).collect();
            let ball = Ball::around(&single).unwrap();
            for p in &pts {
                assert!(hdist(&ball.center, p) <= ball.radius() + 2e-5 * far.exp());
            }
            assert!(ball.radius() < 0.2 * 1.15, "radius {}", ball.radius());
        }
        assert!(Ball::around(&[]).is_none());
    }
}
