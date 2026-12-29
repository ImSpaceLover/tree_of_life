//! The player: a frame `[right, up, back, position]` in the chart of the cell that
//! contains it, moved by boosts so drifting is true geodesic motion. Gravity pulls
//! toward chain axes (see `gravity.rs`), "up" follows it smoothly, and collision,
//! walking, digging and the reeling grappling hook use the edited terrain field.

use crate::lorentz::*;
use crate::tiling::*;
use h3_space::frame::{Frame, Position, EDGE};
use h3_space::local::LocalFrame;

/// The world as physics sees it.
pub trait FieldQuery {
    /// Signed distance (R) to the terrain surface at `p`, given in the chart of `cell`.
    fn at(&mut self, cell: Cell, p: &V4) -> f64;
    /// Gravitational acceleration at `p` (tangent vector in the chart of `cell`, R/s²).
    fn gravity(&mut self, _cell: Cell, _p: &V4) -> V4 {
        [0.0; 4]
    }
    /// Largest safe sphere-tracing step (R): the field is exact only this far out.
    fn max_step(&self) -> f64 {
        f64::INFINITY
    }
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
    /// Step (m) of the finite differences that give the surface normal in collisions:
    /// small, so creases left by digs push you the right way.
    pub const COLLIDE_H_M: f64 = 0.1;
    pub const WALK: f64 = 1.2;
    pub const SPRINT: f64 = 2.0;
    pub const JUMP: f64 = 6.5;
    pub const JET: f64 = 9.0;
    /// The jets push you up to this speed (m/s) and no further: slower than what it takes
    /// to circle a branch.
    pub const JET_TOP: f64 = 4.0;
    /// Near branches there is air: off the ground it takes this share of your speed a
    /// second, so that no orbit lasts.
    pub const AIR: f64 = 0.3;
    /// Below this gravity (m/s²) you are drifting: "up" stops following it.
    pub const FELT_G: f64 = 0.05;
    pub const REEL: f64 = 9.0;
    pub const REEL_FAST: f64 = 24.0;
    /// The grapple speeds you up and slows you down at most this fast (m/s²), and
    /// slows you before the anchor so you arrive gently.
    pub const REEL_ACCEL: f64 = 20.0;
    /// Free flight reaches its set speed in about this long (s) ...
    pub const FLY_RAMP: f64 = 1.5;
    /// ... but accelerates at least this fast (m/s²).
    pub const FLY_ACCEL_MIN: f64 = 5.0;
    /// Starting free-flight speed (m/s), and what it was in saves of before; one that was
    /// never changed there becomes the new one.
    pub const FLY_SPEED: f64 = 7.5;
    pub const OLD_FLY_SPEEDS: [f64; 2] = [60.0, 25.0];
    pub const HOOK_RANGE: f64 = 220.0;
    /// The grapple lets go this close to its anchor, so gravity lands you.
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
    /// Free-flight speed setting in m/s.
    pub fly_speed: f64,
    /// Walking, sprinting, flying, the jets and the grapple go this many times as fast as they are set to: the
    /// player's own choice, not part of the world.
    pub pace: f64,
    /// Free-flight velocity in the body frame (R/s): it eases toward the set speed.
    pub fly_vel: [f64; 3],
    pub grapple: Option<Grapple>,
    pub home: (Cell, V4),
    pub grounded: bool,
    /// Distance to the surface (R), if known.
    pub surface: Option<f64>,
    /// Gravity felt at the last step (m/s²).
    pub gravity_ms2: f64,
}

fn len3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}
fn add3(a: [f64; 3], b: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s]
}
fn scale3(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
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
        Player {
            cell,
            frame,
            pitch: 0.0,
            vel: [0.0; 3],
            mode: Mode::Walk,
            fuel: 1.0,
            fly_speed: tuning::FLY_SPEED,
            pace: 1.0,
            fly_vel: [0.0; 3],
            grapple: None,
            home,
            grounded: false,
            surface: None,
            gravity_ms2: 0.0,
        }
    }
    /// Current speed in m/s, in either mode.
    pub fn speed_m_s(&self, r_m: f64) -> f64 {
        len3(if self.mode == Mode::Fly {
            self.fly_vel
        } else {
            self.vel
        }) * r_m
    }
    pub fn pos(&self) -> V4 {
        self.frame.col(3)
    }
    pub fn to_local(&self, w: &V4) -> [f64; 3] {
        [
            mdot(w, &self.frame.col(0)),
            mdot(w, &self.frame.col(1)),
            mdot(w, &self.frame.col(2)),
        ]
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
    /// The same body, looking this far (radians) to the left of where it does.
    pub fn turned(&self, left: f64) -> Self {
        let mut body = self.clone();
        let x = [1.0, 0.0, 0.0];
        body.frame = self
            .camera()
            .mul(&rot([0.0, 1.0, 0.0], left))
            .mul(&rot(x, -self.pitch));
        body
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
        self.fly_vel = rot3(axis, -ang, self.fly_vel);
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
        let home = Position::new(self.home.0, self.home.1);
        Position::new(self.cell, self.pos()).dist(&home)
    }

    /// Whether you are as far out as the world goes.
    pub fn at_edge(&self) -> bool {
        Position::new(self.cell, self.pos()).from_start() > EDGE - 0.01
    }

    /// Go round something that stands at `at`, `wide` and `high` metres. What is lower
    /// than a step you walk over.
    pub fn keep_out(&mut self, at: &Position, wide: f64, high: f64, r_m: f64) {
        const FEET: f64 = 0.3;
        const STEP: f64 = 0.35;
        // no faster than this in a tick (m), so that nothing throws you
        const PUSH: f64 = 0.06;
        let here = Frame {
            cell: self.cell,
            m: self.frame,
        };
        let [x, y, z] = LocalFrame::new(here, r_m).to_m(at);
        let (far, feet) = (x.hypot(z), -tuning::BODY_RADIUS);
        let deep = wide + FEET - far;
        if deep <= 0.0 || y + high < feet + STEP || y > tuning::BODY_RADIUS || far < 1e-6 {
            return;
        }
        let out = [-x / far, 0.0, -z / far];
        self.frame = self.frame.mul(&boost(out, deep.min(PUSH) / r_m));
        let into = (self.vel[0] * out[0] + self.vel[2] * out[2]).min(0.0);
        for (v, o) in self.vel.iter_mut().zip(out) {
            *v -= into * o;
        }
    }

    /// At the world's edge you glide along it.
    pub fn hold_in_world(&mut self) {
        let mut f = Frame {
            cell: self.cell,
            m: self.frame,
        };
        let Some(way) = f.hold_in_world() else {
            return;
        };
        (self.cell, self.frame) = (f.cell, f.m);
        for v in [&mut self.vel, &mut self.fly_vel] {
            let out = (v[0] * way[0] + v[1] * way[1] + v[2] * way[2]).min(0.0);
            for (x, w) in v.iter_mut().zip(way) {
                *x -= out * w;
            }
        }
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
    pub fn trace(
        &self,
        f: &mut dyn FieldQuery,
        range: f64,
        eps: f64,
        min_step: f64,
    ) -> Option<(V4, f64)> {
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
            s += g.max(min_step).min(f.max_step());
        }
        None
    }

    /// Turn the view and nothing else.
    pub fn look(&mut self, input: &Input) {
        if input.yaw != 0.0 {
            self.rotate_body([0.0, 1.0, 0.0], input.yaw);
        }
        self.pitch = (self.pitch + input.pitch).clamp(-1.55, 1.55);
    }

    /// Advance one step. `r_m` is the curvature radius in meters.
    pub fn step(&mut self, dt: f64, input: &Input, f: &mut dyn FieldQuery, r_m: f64) {
        self.step_with_grip(dt, input, f, r_m, false);
    }

    pub(crate) fn step_with_grip(
        &mut self,
        dt: f64,
        input: &Input,
        f: &mut dyn FieldQuery,
        r_m: f64,
        grip: bool,
    ) {
        use tuning::*;
        let m = |x: f64| x / r_m; // meters → R
        self.look(input);
        if input.toggle_fly {
            // keep your momentum across the switch; each mode then eases it as usual
            if self.mode == Mode::Walk {
                self.mode = Mode::Fly;
                self.fly_vel = self.vel;
            } else {
                self.mode = Mode::Walk;
                self.vel = self.fly_vel;
            }
            self.grapple = None;
        }
        let fwd = self.cam_forward();
        let up = self.cam_up();
        let right = [1.0, 0.0, 0.0];
        let wish = add3(
            add3(add3([0.0; 3], right, input.right), fwd, input.forward),
            up,
            input.up,
        );

        if self.mode == Mode::Fly {
            // ease toward the wished velocity instead of jumping to it
            let target = if len3(wish) > 0.0 {
                scale3(norm3(wish), m(self.fly_speed * self.pace))
            } else {
                [0.0; 3]
            };
            let accel = m((self.fly_speed * self.pace / FLY_RAMP).max(FLY_ACCEL_MIN));
            let dv = add3(target, self.fly_vel, -1.0);
            let l = len3(dv);
            self.fly_vel = add3(
                self.fly_vel,
                dv,
                if l > accel * dt { accel * dt / l } else { 1.0 },
            );
            let sp = len3(self.fly_vel);
            if sp > 0.0 {
                self.move_local(norm3(self.fly_vel), sp * dt);
            }
            self.grounded = false;
            let (d, _) = self.surface_normal(f, m(0.3));
            self.surface = Some(d);
            return;
        }

        let pr = m(BODY_RADIUS);
        let (d, nl) = self.surface_normal(f, m(0.3));
        self.surface = Some(d);
        self.grounded = d < pr + m(0.08);
        // gravity toward chain axes, in body coordinates
        let g_world = f.gravity(self.cell, &self.pos());
        let g_local = self.to_local(&g_world);
        let g_mag = len3(g_local);
        self.gravity_ms2 = g_mag * r_m;
        let felt = self.gravity_ms2 > FELT_G;

        if felt {
            // turn "up" smoothly against gravity; slower when gravity is weak, so the
            // view never snaps, and independent of the surface's local shape
            let target = [
                -g_local[0] / g_mag,
                -g_local[1] / g_mag,
                -g_local[2] / g_mag,
            ];
            let upb = [0.0, 1.0, 0.0];
            let ax = [
                upb[1] * target[2] - upb[2] * target[1],
                upb[2] * target[0] - upb[0] * target[2],
                upb[0] * target[1] - upb[1] * target[0],
            ];
            let sa = len3(ax);
            let ang = sa.atan2(dot3(upb, target));
            if ang > 1e-5 {
                let axis = if sa > 1e-9 {
                    [ax[0] / sa, ax[1] / sa, ax[2] / sa]
                } else {
                    [1.0, 0.0, 0.0]
                };
                let strength = (self.gravity_ms2 / 2.0).min(1.0);
                let rate = if self.grounded { 6.0 } else { 3.0 } * strength;
                let turn = ang * (1.0 - (-dt * rate).exp());
                self.rotate_body(axis, turn);
            }
        }
        // walking happens in the plane of the ground under you
        let up_g = if felt {
            norm3(self.to_local(&scale(&g_world, -1.0)))
        } else {
            [0.0, 1.0, 0.0]
        };
        let ground = if self.grounded && dot3(nl, up_g) > 0.2 {
            nl
        } else {
            up_g
        };

        if self.grounded {
            let f3 = norm3(add3(
                [0.0, 0.0, -1.0],
                ground,
                -dot3([0.0, 0.0, -1.0], ground),
            ));
            let r3 = norm3(add3(
                [1.0, 0.0, 0.0],
                ground,
                -dot3([1.0, 0.0, 0.0], ground),
            ));
            let speed = m(WALK * self.pace) * if input.sprint { SPRINT } else { 1.0 };
            let mut want = add3(add3([0.0; 3], f3, input.forward), r3, input.right);
            if len3(want) > 0.0 {
                want = norm3(want);
            }
            want = [want[0] * speed, want[1] * speed, want[2] * speed];
            let vn = dot3(self.vel, ground);
            let vt = add3(self.vel, ground, -vn);
            let k = 1.0 - (-12.0 * dt).exp();
            self.vel = add3(add3(vt, add3(want, vt, -1.0), k), ground, vn);
            if input.jump {
                self.vel = add3(self.vel, up_g, m(JUMP));
            }
            self.fuel = (self.fuel + 0.35 * dt).min(1.0);
        } else {
            if len3(wish) > 0.0 && self.fuel > 0.0 {
                let way = norm3(wish);
                let left = m(JET_TOP * self.pace) - dot3(self.vel, way);
                self.vel = add3(self.vel, way, (m(JET) * dt).min(left.max(0.0)));
                self.fuel = (self.fuel - 0.1 * dt).max(0.0);
            }
            if input.brake && self.fuel > 0.0 && len3(self.vel) > 0.0 {
                let sp = len3(self.vel);
                let dv = sp.min(m(JET) * dt);
                self.vel = add3(self.vel, self.vel, -dv / sp);
                self.fuel = (self.fuel - 0.1 * dt).max(0.0);
            }
        }
        if felt {
            // Static friction on walkable bark. Leave takeoff and steep slopes alone.
            let steady = grip
                && self.grounded
                && !input.jump
                && dot3(nl, up_g) >= 0.7
                && dot3(self.vel, nl) <= m(0.1);
            let acceleration = if steady {
                scale3(nl, dot3(g_local, nl))
            } else {
                g_local
            };
            self.vel = add3(self.vel, acceleration, dt);
            if !self.grounded {
                self.vel = scale3(self.vel, (-AIR * dt).exp());
            }
        }

        if input.hook {
            if self.grapple.is_some() {
                self.grapple = None;
            } else if let Some((q, s)) = self.trace(f, m(HOOK_RANGE), m(0.1), m(0.25)) {
                self.grapple = Some(Grapple { anchor: q, len: s });
            }
        }
        // move in pieces no longer than a fifth of your body, colliding after each,
        // so a fast step can't carry you into (or through) a wall
        let sp = len3(self.vel);
        if sp > 0.0 {
            let pieces = ((sp * dt) / (0.2 * pr)).ceil().clamp(1.0, 32.0) as usize;
            for _ in 0..pieces {
                let sp = len3(self.vel);
                if sp <= 0.0 {
                    break;
                }
                self.move_local(norm3(self.vel), sp * dt / pieces as f64);
                self.collide(f, pr, r_m);
            }
        }

        // The grapple reels you in: your speed toward the anchor eases up to the reel
        // speed, eases down again before the anchor, and the rope lets go near it so
        // gravity takes over and lands you on the surface. The rope never lengthens.
        if let Some(g) = self.grapple {
            let p = self.pos();
            let dist = hdist(&p, &g.anchor);
            if dist < m(HOOK_RELEASE) + pr {
                self.grapple = None;
            } else {
                let ul = norm3(self.to_local(&toward(&p, &g.anchor)));
                if dist > g.len {
                    // the taut rope holds: no moving away from the anchor
                    self.move_local(ul, dist - g.len);
                    let out = dot3(self.vel, ul);
                    if out < 0.0 {
                        self.vel = add3(self.vel, ul, -out);
                    }
                }
                let a = m(REEL_ACCEL);
                let left = (g.len.min(dist) - m(HOOK_RELEASE) - pr).max(0.0);
                let want = m(self.pace * if input.reel_fast { REEL_FAST } else { REEL })
                    .min((2.0 * a * left).sqrt());
                let vr = dot3(self.vel, ul);
                self.vel = add3(self.vel, ul, (want - vr).clamp(-a * dt, a * dt));
                if let Some(g) = &mut self.grapple {
                    g.len = g.len.min(dist);
                }
            }
        }

        self.collide(f, pr, r_m);
        reorth(&mut self.frame);
    }

    /// Push the body sphere (radius `pr`) out of the terrain and drop the velocity
    /// into it. Several passes: after digs the field has creases (where a dug shape
    /// meets the wood) and one push along a blended normal may not clear them.
    fn collide(&mut self, f: &mut dyn FieldQuery, pr: f64, r_m: f64) {
        for _ in 0..4 {
            let (d, n) = self.surface_normal(f, tuning::COLLIDE_H_M / r_m);
            if d >= pr || len3(n) < 0.5 {
                return;
            }
            self.move_local(n, pr - d);
            let vn = dot3(self.vel, n);
            if vn < 0.0 {
                self.vel = add3(self.vel, n, -vn);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gravity::profile;

    /// A test world: a big ball around a point of cell (0,0,0)'s chart, pulling toward
    /// its center with the chain gravity profile (surface gravity `g` m/s²).
    struct Ball {
        c: V4,
        r: f64,
        g: f64,
    }
    impl FieldQuery for Ball {
        fn at(&mut self, cell: Cell, p: &V4) -> f64 {
            let c = chart_map(Cell::new(0, 0, 0), cell).apply(&self.c);
            hdist(p, &c) - self.r
        }
        fn gravity(&mut self, cell: Cell, p: &V4) -> V4 {
            let c = chart_map(Cell::new(0, 0, 0), cell).apply(&self.c);
            let d = hdist(p, &c);
            if d < 1e-12 {
                return [0.0; 4];
            }
            scale(&toward(p, &c), self.g / 1000.0 * profile(d, self.r))
        }
    }

    fn start(dist_from_surface_m: f64, g: f64) -> (Player, Ball) {
        let center = to_h(0.5, 0.5, 1.4);
        let ball = Ball {
            c: center,
            r: 0.3,
            g,
        };
        let [e0, e1, e2] = complete_basis(&center, &[]);
        let d = 0.3 + dist_from_surface_m / 1000.0;
        let p = exp_map(&center, &e1, d);
        let up = lin(&center, d.sinh(), &e1, d.cosh());
        let mut f = M4::from_cols([e0, up, e2, p]);
        reorth(&mut f);
        let mut pl = Player::new(Cell::new(0, 0, 0), f);
        pl.rechart();
        (pl, ball)
    }

    #[test]
    fn gravity_lands_you_and_collision_holds_you() {
        let (mut pl, mut ball) = start(30.0, 9.8);
        for _ in 0..600 {
            pl.step(1.0 / 60.0, &Input::default(), &mut ball, 1000.0);
            pl.rechart();
        }
        let d = pl.surface.unwrap() * 1000.0;
        assert!(pl.grounded, "not grounded, {d} m from surface");
        assert!((d - tuning::BODY_RADIUS).abs() < 0.2, "rests at {d} m");
        assert!(
            (pl.gravity_ms2 - 9.8).abs() < 0.3,
            "surface gravity {}",
            pl.gravity_ms2
        );
    }

    #[test]
    fn far_away_gravity_fades_and_you_drift() {
        let (mut pl, mut ball) = start(4000.0, 9.8);
        pl.vel = [0.0, 0.0, -0.01];
        for _ in 0..60 {
            pl.step(1.0 / 60.0, &Input::default(), &mut ball, 1000.0);
            pl.rechart();
        }
        assert!(
            pl.gravity_ms2 < tuning::FELT_G,
            "gravity {}",
            pl.gravity_ms2
        );
        assert!(
            (pl.vel[2] + 0.01).abs() < 1e-9,
            "velocity changed: {:?}",
            pl.vel
        );
    }

    #[test]
    fn flight_eases_in_and_out() {
        let (mut pl, mut ball) = start(500.0, 0.0);
        pl.mode = Mode::Fly;
        let dt = 1.0 / 60.0;
        let fwd = Input {
            forward: 1.0,
            ..Default::default()
        };
        let max_dv = (tuning::FLY_SPEED / tuning::FLY_RAMP).max(tuning::FLY_ACCEL_MIN) * dt + 1e-9;
        let mut last = 0.0;
        for i in 0..240 {
            let inp = if i < 180 { fwd } else { Input::default() };
            pl.step(dt, &inp, &mut ball, 1000.0);
            let v = pl.speed_m_s(1000.0);
            assert!(
                (v - last).abs() <= max_dv,
                "speed jumped from {last} to {v} m/s"
            );
            if i == 5 {
                assert!(
                    v < 0.2 * tuning::FLY_SPEED,
                    "flight should start gently: {v} m/s"
                );
            }
            if i == 179 {
                assert!(
                    (v - tuning::FLY_SPEED).abs() < 1e-6,
                    "reaches the set speed: {v}"
                );
            }
            last = v;
        }
        assert!(
            last < 0.5 * tuning::FLY_SPEED,
            "and slows down gently when you let go: {last}"
        );
    }

    /// Walking and sprinting go at their set speeds, times your own choice of pace.
    #[test]
    fn walking_keeps_to_the_set_pace() {
        let speed = |pace: f64, sprint: bool| {
            let (mut pl, mut ball) = start(tuning::BODY_RADIUS, 9.8);
            pl.pace = pace;
            let mut walk = Input::default();
            for i in 0..240 {
                walk.forward = (i > 60) as i32 as f64;
                walk.sprint = sprint;
                pl.step(1.0 / 60.0, &walk, &mut ball, 1000.0);
            }
            assert!(pl.grounded);
            pl.speed_m_s(1000.0)
        };
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.1 * b, "{a} m/s, not {b}");
        near(speed(1.0, false), tuning::WALK);
        near(speed(1.0, true), tuning::WALK * tuning::SPRINT);
        near(speed(2.0, false), 2.0 * tuning::WALK);
    }

    #[test]
    fn grapple_changes_speed_gently() {
        let (mut pl, mut ball) = start(150.0, 0.2);
        pl.pitch = -1.55;
        let dt = 1.0 / 60.0;
        pl.step(
            dt,
            &Input {
                hook: true,
                ..Default::default()
            },
            &mut ball,
            1000.0,
        );
        assert!(pl.grapple.is_some());
        let mut last = pl.speed_m_s(1000.0);
        let mut top: f64 = 0.0;
        while pl.grapple.is_some() {
            pl.step(dt, &Input::default(), &mut ball, 1000.0);
            pl.rechart();
            let v = pl.speed_m_s(1000.0);
            // the reel's own change, plus a little from the weak gravity
            assert!(
                (v - last).abs() < (tuning::REEL_ACCEL + 1.0) * dt,
                "speed jumped from {last} to {v} m/s"
            );
            top = top.max(v);
            last = v;
        }
        assert!(top > 0.9 * tuning::REEL, "reaches reel speed: {top}");
        assert!(last < 12.0, "arrives slowly, not at {last} m/s");
    }

    #[test]
    fn grapple_reels_you_to_the_surface() {
        // weak gravity, so only the grapple can bring you back in time
        let (mut pl, mut ball) = start(150.0, 0.2);
        pl.pitch = -1.55; // look straight down at the ball
        let mut inp = Input {
            hook: true,
            ..Default::default()
        };
        pl.step(1.0 / 60.0, &inp, &mut ball, 1000.0);
        assert!(pl.grapple.is_some(), "hook missed");
        inp.hook = false;
        for _ in 0..60 * 30 {
            pl.step(1.0 / 60.0, &inp, &mut ball, 1000.0);
            pl.rechart();
        }
        assert!(pl.grounded, "ended {} m away", pl.surface.unwrap() * 1000.0);
    }
}
