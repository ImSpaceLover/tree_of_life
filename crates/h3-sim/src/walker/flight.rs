//! Walkers with wings. In the air there is no ground to stand on, but the nearest one
//! still says which way is up, so a flyer that crosses to another branch arrives there
//! the right way up, whatever side it comes to.

use super::*;

/// How a kind of creature flies.
#[derive(Clone, Debug)]
pub struct Wings {
    /// How fast its speed and climb change (m/s²).
    pub accel: f64,
    /// It keeps this far (m) from any ground.
    pub clear: f64,
}

/// How fast (1/s) it turns to the nearest ground's "up": on its way, and coming down.
const RIGHT: (f64, f64) = (2.0, 5.0);
/// How fast (m/s) it gets clear of the ground when it takes off.
const LIFT_OFF: f64 = 3.0;
/// Coming down: the slowest and fastest (m/s), and how near (m) the legs take over.
const DOWN: (f64, f64) = (1.0, 6.0);
const TOUCH: f64 = 0.2;
/// And how fast (m/s) it goes ahead meanwhile, at most: faster, it circles a thin branch
/// for ever.
pub(super) const GLIDE_IN: f64 = 0.5;
/// How fast (m/s) it falls when its feet lose hold: it opens its wings. Those without
/// fall like this while they turn the right way up.
pub(super) const GLIDE: f64 = 4.0;

impl Walker {
    /// Whether it is in the air by its own will.
    pub fn flies(&self) -> bool {
        self.flying
    }

    pub(super) fn take_off(&mut self) {
        self.flying = true;
        (self.lift, self.climb, self.fall, self.pace) = (0.0, 0.0, 0.0, 1.0);
        (self.aloft, self.held_back, self.stuck) = (false, false, 0);
        for f in &mut self.feet {
            (f.holds, f.swing, f.wait) = (false, None, 0);
        }
    }

    /// One tick in the air. Without a climb in the order it comes down and lands. None
    /// where the ground is unknown: it stays where it is.
    pub(super) fn fly(
        &mut self,
        wings: &Wings,
        q: &(impl TerrainQuery + ?Sized),
        order: Order,
        dt: f64,
    ) -> Option<()> {
        let r_m = self.frame.r_meters;
        let up = up_at(q, &self.frame)?;
        let landing = order.climb.is_none();
        let off = q.sample(&self.frame.anchor.pos())? * r_m;
        let climb = order
            .climb
            .unwrap_or_else(|| -(1.5 * off).clamp(DOWN.0, DOWN.1));
        self.climb = toward_by(self.climb, climb, wings.accel * dt);

        let mut f = self.ahead_by(dt, 1.0);
        f.step([0.0, self.climb * dt, 0.0]);
        let ease = 1.0 - (-(if landing { RIGHT.1 } else { RIGHT.0 }) * dt).exp();
        // over on its back there is no short way round: roll to one side
        let up = if up[1] < -0.8 {
            [1f64.copysign(up[0]), 0.0, 0.0]
        } else {
            up
        };
        let up = add3([0.0, 1.0, 0.0], mul(sub(up, [0.0, 1.0, 0.0]), ease));
        let ahead = f.dir_to_h([0.0, 0.0, -1.0]);
        let mut f = LocalFrame::upright(f.anchor.pos(), &f.dir_to_h(up), &ahead, r_m);

        self.lift = if landing {
            0.0
        } else {
            (self.lift + LIFT_OFF * dt).min(wings.clear)
        };
        let off = q.sample(&f.anchor.pos())? * r_m;
        if off < self.lift {
            let away = up_at(q, &f)?;
            f.step(mul(away, self.lift - off));
            // too near another wall now: there is no room, so half way between the two
            let short = self.lift - q.sample(&f.anchor.pos())? * r_m;
            if short > 0.0 {
                f.step(mul(away, -0.5 * short));
            }
        }
        self.frame = f;
        if landing && off < TOUCH {
            // the legs do the rest
            self.flying = false;
            self.climb = 0.0;
        }
        Some(())
    }
}

/// Where a leg is folded in the air, in the body's frame.
pub(super) fn tucked(leg: &Leg) -> V3 {
    let out = sub(leg.rest, leg.hip);
    add3(leg.hip, [0.45 * out[0], 0.45 * out[1], 0.6 * out[2]])
}
