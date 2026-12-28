//! The camera is its own entity: it follows the body by rules, and keeps
//! rendering while the body is dead.
//!
//! Every update takes the REAL frame dt, never the time-scaled one: the camera
//! is the player's eyes, and time tricks should not move them.

use crate::frame::{Frame, Position};
use crate::lorentz::*;
use crate::player::{Input, Player};

/// Third-person camera: how far behind you it sits (m), how far above your center
/// it pivots (m), and how fast (1/s) its "up" catches up with gravity's turns.
pub(crate) const CAM_DISTANCE_M: f64 = 5.0;
pub(crate) const CAM_PIVOT_M: f64 = 0.5;
pub(crate) const CAM_FOLLOW: f64 = 1.6;
/// The camera keeps this far (m) from terrain, and never comes closer than
/// `CAM_MIN_M` to you.
pub(crate) const CAM_PAD_M: f64 = 0.35;
pub(crate) const CAM_MIN_M: f64 = 0.3;
/// While the body is dead the camera spectates: it drifts this far up (m) and
/// this far back (m) along its own axes, gently, over this many seconds.
pub(crate) const DEATH_RISE_M: f64 = 1.5;
pub(crate) const DEATH_BACK_M: f64 = 4.0;
pub(crate) const DEATH_EASE_S: f64 = 3.0;

/// What the camera is doing.
#[derive(Clone, Debug)]
pub enum CamMode {
    /// Eyes (first person) or behind and above (third person): today's update_camera.
    Follow,
    /// The body is dead: hold the last view, drift up and back slowly
    /// (DEATH_RISE_M, DEATH_BACK_M over DEATH_EASE_S), looking at the death point.
    Spectate { at: Position },
    /// One frame: jump to the body's view with no easing (respawn, teleport).
    Snap,
    /// Spectator: a mode of its own, entered and left only by the player
    /// (key `V`, console `spectator`). Flies freely; never chosen automatically
    /// (F4). `pitch` is the accumulated look angle, clamped like the body's.
    Spectator {
        return_mode: Box<CamMode>,
        pitch: f64,
    },
}

// Every camera update takes the REAL frame dt, never the time-scaled one.
#[derive(Clone, Debug)]
pub struct Camera {
    /// Move the chase boom to the right in the living tree scene.
    pub shoulder: bool,
    /// The camera's own view: its cell and its `[right, up, back, position]`.
    pub frame: Frame,
    /// Third person: the camera's turn relative to the body's view. Gravity's turns of
    /// "up" go in here first and then fade out, so the camera follows them slowly.
    pub lag: M4,
    /// Third person: current camera distance (R), eased outward after a wall.
    pub boom: f64,
    /// How long (s) the camera has been spectating this death.
    pub drift_s: f64,
    pub mode: CamMode,
}

impl Camera {
    fn boom_axis(&self) -> [f64; 3] {
        let (right, up): (f64, f64) = if self.shoulder {
            (0.45, 0.18)
        } else {
            (0.0, 0.25)
        };
        let len = (1.0 + up * up + right * right).sqrt();
        [right / len, up / len, 1.0 / len]
    }

    /// Place the camera on the body: your eyes in first person; behind and above
    /// you in third person, kept out of the terrain (`clear` reports how far it
    /// may go before the terrain), with "up" following gravity slowly. Returns
    /// how much of the view's turn your body did not make — for the comfort
    /// vignette.
    pub fn follow(
        &mut self,
        body: &Player,
        r_m: f64,
        dt: f64,
        gravity_turn: f64,
        third_person: bool,
        mut clear: impl FnMut(V4, V4, f64) -> f64,
    ) -> f64 {
        let unfelt_turn;
        if third_person {
            let (ax, ang) = rot_axis_angle(&self.lag);
            let ang = ang.min(2.0);
            let keep = (-dt * CAM_FOLLOW).exp();
            unfelt_turn = ang * (1.0 - keep);
            self.lag = rot(ax, ang * keep);
            let pivot = body.frame.mul(&boost([0.0, 1.0, 0.0], CAM_PIVOT_M / r_m));
            let c0 = pivot.mul(&rot([1.0, 0.0, 0.0], body.pitch)).mul(&self.lag);
            // behind you and a little above the line of sight
            let back = self.boom_axis();
            let want = CAM_DISTANCE_M / r_m;
            let dir = c0.apply(&[back[0], back[1], back[2], 0.0]);
            let clearance = clear(c0.col(3), dir, want);
            let target = clearance.clamp(CAM_MIN_M / r_m, want);
            // pull in at once in front of a wall; move back out gently
            self.boom = if target < self.boom {
                target
            } else {
                self.boom + (target - self.boom) * (1.0 - (-dt * 3.0).exp())
            };
            let mut c = c0.mul(&boost(back, self.boom));
            reorth(&mut c);
            self.frame = Frame {
                cell: body.cell,
                m: c,
            };
        } else {
            self.lag = M4::IDENTITY;
            self.boom = 0.0;
            unfelt_turn = gravity_turn;
            self.frame = Frame {
                cell: body.cell,
                m: body.camera(),
            };
        }
        unfelt_turn
    }

    /// One frame: jump to the body's view with no easing — respawn, teleport,
    /// load. `lag` resets and `boom` takes the full third-person distance (or
    /// 0), so the next [`Camera::follow`] does not yank the camera.
    pub fn snap(&mut self, body: &Player, r_m: f64, third_person: bool) {
        self.lag = M4::IDENTITY;
        self.boom = if third_person {
            CAM_DISTANCE_M / r_m
        } else {
            0.0
        };
        let m = if third_person {
            let pivot = body.frame.mul(&boost([0.0, 1.0, 0.0], CAM_PIVOT_M / r_m));
            let c0 = pivot.mul(&rot([1.0, 0.0, 0.0], body.pitch));
            let back = self.boom_axis();
            let mut c = c0.mul(&boost(back, self.boom));
            reorth(&mut c);
            c
        } else {
            body.camera()
        };
        self.frame = Frame { cell: body.cell, m };
        self.mode = CamMode::Follow;
    }

    /// The body died at `at`: watch it from here on.
    pub fn start_spectate(&mut self, at: Position) {
        self.drift_s = 0.0;
        self.mode = CamMode::Spectate { at };
    }

    /// The body is dead: hold the last view and drift up and back along the
    /// frame's own axes — DEATH_RISE_M up and DEATH_BACK_M back, easing in and
    /// out over DEATH_EASE_S, then resting — staying aimed at the death point
    /// `at`. Never touches the terrain: it only rises above the death point.
    pub fn spectate(&mut self, at: Position, r_m: f64, dt: f64) {
        let cell = self.frame.cell;
        let p = self.frame.m.col(3);
        let at_p = at.far_in_chart(cell); // a teleport may have taken the camera far
                                          // Look at the death point from here, keeping the current up as upright
                                          // as it allows; the back axis then points away from it. At the moment
                                          // of death the camera can sit exactly on the death point; then there is
                                          // nothing to aim at yet, and the drift below starts the move.
        if hdist(&p, &at_p) > 1e-6 {
            let dir = toward(&p, &at_p);
            // right over the death point "up" is where it already looks
            let flat = [1, 2, 0].map(|i| orth_to(&self.frame.m.col(i), &dir));
            let up = flat.iter().find(|u| mdot(u, u) > 1e-6);
            let up = snorm(up.unwrap_or(&flat[2]));
            let back = scale(&dir, -1.0);
            let right = complete_basis(&p, &[up, back])[2];
            let mut m = M4::from_cols([right, up, back, p]);
            if m.det() < 0.0 {
                m.set_col(0, &scale(&right, -1.0));
            }
            reorth(&mut m);
            self.frame.m = m;
        }
        // the planned rise and back, spread over DEATH_EASE_S; a frozen world never
        // respawns the body, so the camera has to stop on its own
        let ease = |t: f64| {
            let x = (t / DEATH_EASE_S).clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let nl = (DEATH_RISE_M * DEATH_RISE_M + DEATH_BACK_M * DEATH_BACK_M).sqrt();
        let step = nl / r_m * (ease(self.drift_s + dt) - ease(self.drift_s));
        self.drift_s += dt;
        if step > 0.0 {
            let local = [0.0, DEATH_RISE_M / nl, DEATH_BACK_M / nl];
            self.frame.m = self.frame.m.mul(&boost(local, step));
            self.frame.rechart();
        }
    }

    /// How far the view looks above (+) or below (−) the plane at right angles to
    /// `up`, a direction in the camera's chart.
    pub fn pitch_from(&self, up: &V4) -> f64 {
        let up = snorm(&tangent_at(&self.frame.m.col(3), up));
        (-mdot(&self.frame.m.col(2), &up)).clamp(-1.0, 1.0).asin()
    }

    /// Spectator flight (F4): the camera is a free point. Mouse look turns the
    /// view the way the body's does — yaw about the level "up" the pitch is
    /// measured from, so turning never rolls the horizon, and the pitch clamped
    /// like the body's — and the move keys fly it at `speed` (m/s) along
    /// its own axes, recharting as it goes. No collision, no gravity: the body
    /// stands or falls on its own. Takes the REAL frame dt: time tricks must
    /// not move the player's eyes.
    pub fn spectator(&mut self, r_m: f64, dt: f64, input: &Input, speed: f64) {
        if let CamMode::Spectator { pitch, .. } = &mut self.mode {
            let next = (*pitch + input.pitch).clamp(-1.55, 1.55);
            if input.yaw != 0.0 || next != *pitch {
                let x = [1.0, 0.0, 0.0];
                let turn = rot(x, -*pitch)
                    .mul(&rot([0.0, 1.0, 0.0], input.yaw))
                    .mul(&rot(x, next));
                self.frame.m = self.frame.m.mul(&turn);
                reorth(&mut self.frame.m);
            }
            *pitch = next;
        }
        // Fly along the camera's own axes: right, up, and forward (−back).
        let wish = [input.right, input.up, -input.forward];
        let l = (wish[0] * wish[0] + wish[1] * wish[1] + wish[2] * wish[2]).sqrt();
        if l > 0.0 {
            let dir = [wish[0] / l, wish[1] / l, wish[2] / l];
            self.frame.m = self.frame.m.mul(&boost(dir, (speed / r_m) * dt));
            self.frame.rechart();
            self.frame.hold_in_world();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiling::Cell;

    fn camera() -> Camera {
        Camera {
            shoulder: false,
            frame: Frame {
                cell: Cell::new(0, 0, 0),
                m: M4::IDENTITY,
            },
            lag: M4::IDENTITY,
            boom: 0.0,
            drift_s: 0.0,
            mode: CamMode::Follow,
        }
    }

    #[test]
    fn shoulder_boom_traces_the_offset_and_retracts_at_a_wall() {
        let body = Player::new(Cell::new(1, 2, 3), M4::IDENTITY);
        let mut cam = camera();
        cam.shoulder = true;
        cam.snap(&body, 1000.0, true);
        assert!(cam.frame.m.col(3)[0] > 0.001);
        cam.follow(&body, 1000.0, 0.016, 0.0, true, |_, dir, _| {
            assert!(dir[0] > 0.3);
            0.0007
        });
        assert!((cam.boom - 0.0007).abs() < 1e-8);
    }

    #[test]
    fn follow_first_person_is_the_body_camera() {
        let body = Player::new(Cell::new(1, 2, 3), M4::IDENTITY);
        let mut cam = camera();
        let turn = cam.follow(&body, 1000.0, 1.0 / 60.0, 0.3, false, |_, _, max| max);
        assert!((turn - 0.3).abs() < 1e-12, "unfelt turn {turn}");
        assert_eq!(cam.frame.cell, body.cell);
        assert_eq!(cam.frame.m, body.camera());
        assert_eq!(cam.boom, 0.0);
    }

    #[test]
    fn follow_third_person_eases_out_to_full_distance_and_pulls_in_at_walls() {
        let body = Player::new(Cell::new(0, 0, 0), M4::IDENTITY);
        let mut cam = camera();
        let r_m = 1000.0;
        // plenty of room: the boom eases out to the full distance
        for _ in 0..600 {
            cam.follow(&body, r_m, 1.0 / 60.0, 0.0, true, |_, _, max| max);
        }
        let want = CAM_DISTANCE_M / r_m;
        assert!((cam.boom - want).abs() < 1e-6, "boom {}", cam.boom);
        let d = hdist(&cam.frame.m.col(3), &body.pos()) * r_m;
        assert!(
            d > CAM_MIN_M && d < CAM_DISTANCE_M + CAM_PIVOT_M + 0.1,
            "camera {d} m from the body"
        );
        // a wall a metre behind: the boom pulls in at once
        cam.follow(&body, r_m, 1.0 / 60.0, 0.0, true, |_, _, _| 1.0 / r_m);
        assert!(
            (cam.boom - 1.0 / r_m).abs() < 1e-12,
            "boom did not pull in: {}",
            cam.boom
        );
    }

    #[test]
    fn snap_jumps_to_the_body_view_with_no_easing() {
        let body = Player::new(Cell::new(0, 0, 0), M4::IDENTITY);
        let mut cam = camera();
        cam.lag = rot([1.0, 0.0, 0.0], 1.0);
        cam.boom = 4.2 / 1000.0; // a stale, eased-in boom
        cam.snap(&body, 1000.0, false);
        assert_eq!(cam.lag, M4::IDENTITY);
        assert_eq!(cam.boom, 0.0);
        assert_eq!(cam.frame.cell, body.cell);
        assert_eq!(cam.frame.m, body.camera());
        cam.snap(&body, 1000.0, true);
        assert_eq!(cam.boom, CAM_DISTANCE_M / 1000.0);
        let d = hdist(&cam.frame.m.col(3), &body.pos()) * 1000.0;
        assert!(
            d > CAM_MIN_M && d < CAM_DISTANCE_M + CAM_PIVOT_M + 0.1,
            "camera {d} m from the body"
        );
    }

    #[test]
    fn spectate_drifts_up_and_back_aimed_at_the_death_point() {
        let body = Player::new(Cell::new(0, 0, 0), M4::IDENTITY);
        let mut cam = camera();
        cam.follow(&body, 1000.0, 1.0 / 60.0, 0.0, false, |_, _, max| max);
        let at = cam.frame.pos(); // the body dies at the camera's own position
        for _ in 0..180 {
            // 3 s at 60 fps: the whole drift
            cam.spectate(at, 1000.0, 1.0 / 60.0);
        }
        let drift = (DEATH_RISE_M * DEATH_RISE_M + DEATH_BACK_M * DEATH_BACK_M).sqrt();
        let d1 = cam.frame.pos().dist(&at);
        assert!(
            d1 * 1000.0 > 3.0 && d1 * 1000.0 < drift + 0.05,
            "drifted {} m of the planned {} m",
            d1 * 1000.0,
            drift
        );
        // the death point is still dead center of the view
        let u = toward(&cam.frame.m.col(3), &at.in_chart(cam.frame.cell));
        let lc = cam.frame.m.linv().apply(&u);
        assert!(
            lc[0].abs() < 0.02 && lc[1].abs() < 0.02 && lc[2] < -0.98,
            "death point not in view: {lc:?}"
        );
    }
}
