//! The player: a frame `[right, up, back, position]` in the chart of the cell that
//! contains it, moved by boosts so drifting is true geodesic motion, with magnet
//! surfaces, jetpack, collision and a reeling grappling hook, all on the field.

use crate::lorentz::*;
use crate::tiling::*;

/// Anything that can answer "how far is the surface from this point".
pub trait FieldQuery {
    /// Signed distance (R) at `p`, given in the chart of `cell`.
    fn at(&mut self, cell: Cell, p: &V4) -> f64;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Walk,
    Fly,
}

#[derive(Clone, Copy, Debug)]
pub struct Grapple {
    /// Anchor point in the player's current chart.
    pub anchor: V4,
    pub len: f64,
}

/// Input for one frame. Movement axes are -1..1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub right: f64,
    pub up: f64,
    pub forward: f64,
    /// Look deltas in radians.
    pub yaw: f64,
    pub pitch: f64,
    pub jump: bool,
    pub sprint: bool,
    pub brake: bool,
    pub hook: bool,
    pub reel_fast: bool,
    pub toggle_fly: bool,
}

/// Body size and movement constants in meters and seconds.
pub mod tuning {
    pub const BODY_RADIUS: f64 = 0.9;
    pub const WALK: f64 = 7.0;
    pub const SPRINT: f64 = 2.5;
    pub const JUMP: f64 = 6.5;
    pub const JET: f64 = 9.0;
    pub const PULL: f64 = 9.8;
    pub const REEL: f64 = 30.0;
    pub const REEL_FAST: f64 = 80.0;
    pub const HOOK_RANGE: f64 = 220.0;
    /// The grapple lets go this close to its anchor, so the magnet lands you.
    pub const HOOK_RELEASE: f64 = 2.5;
}

#[derive(Clone, Debug)]
pub struct Player {
    pub cell: Cell,
    pub frame: M4,
    pub pitch: f64,
    /// Velocity in the body frame (R/s).
    pub vel: [f64; 3],
    pub mode: Mode,
    pub fuel: f64,
    /// Free-flight speed in m/s.
    pub fly_speed: f64,
    pub grapple: Option<Grapple>,
    pub home: (Cell, V4),
    pub grounded: bool,
    /// Distance to the surface (R), if known.
    pub surface: Option<f64>,
}

fn len3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
fn add3(a: [f64; 3], b: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm3(v: [f64; 3]) -> [f64; 3] {
    let l = len3(v);
    if l < 1e-300 {
        v
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

impl Player {
    pub fn new(cell: Cell, frame: M4) -> Player {
        let home = (cell, frame.col(3));
        Player { cell, frame, pitch: 0.0, vel: [0.0; 3], mode: Mode::Walk, fuel: 1.0, fly_speed: 400.0, grapple: None, home, grounded: false, surface: None }
    }
    pub fn pos(&self) -> V4 {
        self.frame.col(3)
    }
    pub fn to_local(&self, w: &V4) -> [f64; 3] {
        [mdot(w, &self.frame.col(0)), mdot(w, &self.frame.col(1)), mdot(w, &self.frame.col(2))]
    }
    pub fn to_world(&self, v: [f64; 3]) -> V4 {
        self.frame.apply(&[v[0], v[1], v[2], 0.0])
    }
    pub fn cam_forward(&self) -> [f64; 3] {
        [0.0, self.pitch.sin(), -self.pitch.cos()]
    }
    pub fn cam_up(&self) -> [f64; 3] {
        [0.0, self.pitch.cos(), self.pitch.sin()]
    }
    /// Camera frame (body frame pitched).
    pub fn camera(&self) -> M4 {
        self.frame.mul(&rot([1.0, 0.0, 0.0], self.pitch))
    }
    pub fn view(&self) -> M4 {
        self.camera().linv()
    }
    fn move_local(&mut self, dir: [f64; 3], s: f64) {
        if s > 0.0 {
            self.frame = self.frame.mul(&boost(dir, s));
        }
    }
    fn rotate_body(&mut self, axis: [f64; 3], ang: f64) {
        self.frame = self.frame.mul(&rot(axis, ang));
        self.vel = rot3(axis, -ang, self.vel);
    }
    /// Re-express the player (and anything in its chart) in the chart of the cell
    /// that now contains it. Returns the chart change, if any.
    pub fn rechart(&mut self) -> Option<M4> {
        let (c, m) = rechart(self.cell, &self.pos())?;
        self.frame = m.mul(&self.frame);
        if let Some(g) = &mut self.grapple {
            g.anchor = m.apply(&g.anchor);
        }
        self.cell = c;
        reorth(&mut self.frame);
        Some(m)
    }
    pub fn set_home(&mut self) {
        self.home = (self.cell, self.pos());
    }
    pub fn home_distance(&self) -> f64 {
        hdist(&self.pos(), &chart_map(self.home.0, self.cell).apply(&self.home.1))
    }

    /// Surface distance and outward normal (body-local), by central differences.
    pub fn surface_normal(&self, f: &mut dyn FieldQuery, h: f64) -> (f64, [f64; 3]) {
        let p = self.pos();
        let d0 = f.at(self.cell, &p);
        let mut g = [0.0; 3];
        for (i, gi) in g.iter_mut().enumerate() {
            let e = self.frame.col(i);
            let a = f.at(self.cell, &exp_map(&p, &e, h));
            let b = f.at(self.cell, &exp_map(&p, &e, -h));
            *gi = (a - b) / (2.0 * h);
        }
        (d0, norm3(g))
    }

    /// Sphere-trace the field along the look direction. Returns (point, distance).
    pub fn trace(&self, f: &mut dyn FieldQuery, range: f64, eps: f64, min_step: f64) -> Option<(V4, f64)> {
        let p = self.pos();
        let dir = snorm(&self.to_world(self.cam_forward()));
        let mut s = 0.0;
        for _ in 0..300 {
            if s > range {
                return None;
            }
            let q = exp_map(&p, &dir, s);
            let g = f.at(self.cell, &q);
            if g < eps {
                return Some((q, s));
            }
            s += g.max(min_step);
        }
        None
    }

    /// Advance one step. `r_m` is the curvature radius in meters, `magnet_m` the range.
    pub fn step(&mut self, dt: f64, input: &Input, f: &mut dyn FieldQuery, r_m: f64, magnet_m: f64) {
        use tuning::*;
        let m = |x: f64| x / r_m; // meters → R
        if input.yaw != 0.0 {
            self.rotate_body([0.0, 1.0, 0.0], input.yaw);
        }
        self.pitch = (self.pitch + input.pitch).clamp(-1.55, 1.55);
        if input.toggle_fly {
            self.mode = if self.mode == Mode::Walk { Mode::Fly } else { Mode::Walk };
            self.vel = [0.0; 3];
            self.grapple = None;
        }
        let fwd = self.cam_forward();
        let up = self.cam_up();
        let right = [1.0, 0.0, 0.0];
        let wish = add3(add3(add3([0.0; 3], right, input.right), fwd, input.forward), up, input.up);

        if self.mode == Mode::Fly {
            if len3(wish) > 0.0 {
                self.move_local(norm3(wish), m(self.fly_speed) * dt);
            }
            self.grounded = false;
            let (d, _) = self.surface_normal(f, m(0.3));
            self.surface = Some(d);
            return;
        }

        let pr = m(BODY_RADIUS);
        let (d, nl) = self.surface_normal(f, m(0.3));
        self.surface = Some(d);
        let in_range = d < m(magnet_m);
        self.grounded = d < pr + m(0.08);

        if in_range {
            // turn "up" toward the surface normal
            let upb = [0.0, 1.0, 0.0];
            let ax = [upb[1] * nl[2] - upb[2] * nl[1], upb[2] * nl[0] - upb[0] * nl[2], upb[0] * nl[1] - upb[1] * nl[0]];
            let sa = len3(ax);
            let ang = sa.atan2(dot3(upb, nl));
            if ang > 1e-5 {
                let axis = if sa > 1e-9 { [ax[0] / sa, ax[1] / sa, ax[2] / sa] } else { [1.0, 0.0, 0.0] };
                let rate = if self.grounded { 10.0 } else { 4.0 };
                self.rotate_body(axis, ang * (1.0 - (-dt * rate).exp()));
            }
        }
        let (_, nl) = if in_range { self.surface_normal(f, m(0.3)) } else { (d, [0.0, 1.0, 0.0]) };

        if self.grounded {
            let f3 = norm3(add3([0.0, 0.0, -1.0], nl, -dot3([0.0, 0.0, -1.0], nl)));
            let r3 = norm3(add3([1.0, 0.0, 0.0], nl, -dot3([1.0, 0.0, 0.0], nl)));
            let speed = m(WALK) * if input.sprint { SPRINT } else { 1.0 };
            let mut want = add3(add3([0.0; 3], f3, input.forward), r3, input.right);
            if len3(want) > 0.0 {
                want = norm3(want);
            }
            want = [want[0] * speed, want[1] * speed, want[2] * speed];
            let vn = dot3(self.vel, nl);
            let vt = add3(self.vel, nl, -vn);
            let k = 1.0 - (-12.0 * dt).exp();
            self.vel = add3(add3(vt, add3(want, vt, -1.0), k), nl, vn);
            if input.jump {
                self.vel = add3(self.vel, nl, m(JUMP));
            }
            self.fuel = (self.fuel + 0.35 * dt).min(1.0);
        } else {
            if len3(wish) > 0.0 && self.fuel > 0.0 {
                self.vel = add3(self.vel, norm3(wish), m(JET) * dt);
                self.fuel = (self.fuel - 0.1 * dt).max(0.0);
            }
            if input.brake && self.fuel > 0.0 && len3(self.vel) > 0.0 {
                let sp = len3(self.vel);
                let dv = sp.min(m(JET) * dt);
                self.vel = add3(self.vel, self.vel, -dv / sp);
                self.fuel = (self.fuel - 0.1 * dt).max(0.0);
            }
        }
        if in_range && !self.grounded {
            self.vel = add3(self.vel, nl, -m(PULL) * dt);
        }

        if input.hook {
            if self.grapple.is_some() {
                self.grapple = None;
            } else if let Some((q, s)) = self.trace(f, m(HOOK_RANGE), m(0.1), m(0.25)) {
                self.grapple = Some(Grapple { anchor: q, len: s });
            }
        }
        // The grapple reels you in: the rope shortens steadily, and lets go near the
        // anchor so the magnet takes over and lands you on the surface.
        if let Some(g) = &mut self.grapple {
            let reel = if input.reel_fast { REEL_FAST } else { REEL };
            g.len = (g.len - m(reel) * dt).max(0.0);
        }

        let sp = len3(self.vel);
        if sp > 0.0 {
            self.move_local(norm3(self.vel), sp * dt);
        }

        if let Some(g) = self.grapple {
            let p = self.pos();
            let dist = hdist(&p, &g.anchor);
            if dist < m(HOOK_RELEASE) + pr {
                self.grapple = None;
            } else if dist > g.len {
                let ul = norm3(self.to_local(&toward(&p, &g.anchor)));
                self.move_local(ul, dist - g.len);
                let vr = dot3(self.vel, ul);
                let reel_v = m(if input.reel_fast { REEL_FAST } else { REEL });
                if vr < reel_v {
                    self.vel = add3(self.vel, ul, reel_v - vr);
                }
            }
        }

        // collide against the field
        let (d2, n2) = self.surface_normal(f, m(0.3));
        if d2 < pr {
            self.move_local(n2, pr - d2);
            let vn = dot3(self.vel, n2);
            if vn < 0.0 {
                self.vel = add3(self.vel, n2, -vn);
            }
        }
        reorth(&mut self.frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat-ish test world: a big ball of radius 1 around the origin of cell (0,0,0)'s chart.
    struct Ball(V4, f64);
    impl FieldQuery for Ball {
        fn at(&mut self, cell: Cell, p: &V4) -> f64 {
            let c = chart_map(Cell::new(0, 0, 0), cell).apply(&self.0);
            hdist(p, &c) - self.1
        }
    }

    fn start(dist_from_surface_m: f64, r_m: f64) -> (Player, Ball) {
        let center = to_h(0.5, 0.5, 1.4);
        let ball = Ball(center, 0.3);
        let [e0, e1, e2] = complete_basis(&center, &[]);
        let d = 0.3 + dist_from_surface_m / r_m;
        let p = exp_map(&center, &e1, d);
        let up = lin(&center, d.sinh(), &e1, d.cosh());
        let mut f = M4::from_cols([e0, up, e2, p]);
        reorth(&mut f);
        let mut pl = Player::new(Cell::new(0, 0, 0), f);
        pl.rechart();
        (pl, ball)
    }

    #[test]
    fn magnet_lands_you_and_collision_holds_you() {
        let (mut pl, mut ball) = start(30.0, 1000.0);
        for _ in 0..600 {
            pl.step(1.0 / 60.0, &Input::default(), &mut ball, 1000.0, 267.0);
            pl.rechart();
        }
        let d = pl.surface.unwrap() * 1000.0;
        assert!(pl.grounded, "not grounded, {d} m from surface");
        assert!((d - tuning::BODY_RADIUS).abs() < 0.2, "rests at {d} m");
    }

    #[test]
    fn outside_magnet_range_you_drift() {
        let (mut pl, mut ball) = start(500.0, 1000.0);
        pl.vel = [0.0, 0.0, -0.01];
        let d0 = pl.surface_normal(&mut ball, 0.0003).0;
        for _ in 0..60 {
            pl.step(1.0 / 60.0, &Input::default(), &mut ball, 1000.0, 267.0);
            pl.rechart();
        }
        assert!((pl.vel[2] + 0.01).abs() < 1e-9, "velocity changed: {:?}", pl.vel);
        assert!(pl.surface_normal(&mut ball, 0.0003).0 >= d0 - 1e-9);
    }

    #[test]
    fn grapple_reels_you_to_the_surface() {
        let (mut pl, mut ball) = start(150.0, 1000.0); // beyond the jump, inside hook range
        pl.pitch = -1.55; // look straight down at the ball
        let mut inp = Input { hook: true, ..Default::default() };
        pl.step(1.0 / 60.0, &inp, &mut ball, 1000.0, 20.0);
        assert!(pl.grapple.is_some(), "hook missed");
        inp.hook = false;
        for _ in 0..60 * 15 {
            pl.step(1.0 / 60.0, &inp, &mut ball, 1000.0, 20.0);
            pl.rechart();
        }
        assert!(pl.grounded, "ended {} m away", pl.surface.unwrap() * 1000.0);
    }
}
