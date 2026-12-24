//! A fixed-tick accumulator. The game renders at any frame rate; the
//! kernel counts whole ticks of `TICK_S` and flushes commands on them.

/// One tick of the deterministic kernel, in seconds.
pub const TICK_S: f64 = 1.0 / 60.0;

/// The most ticks one frame yields at normal speed.
pub const MAX_TICKS: u64 = 2;

/// Counts whole ticks from wall-clock deltas.
///
/// `advance` feeds a frame delta and returns how many ticks are due. One slow
/// frame yields at most `MAX_TICKS` ticks (`advance_up_to` takes another limit,
/// for sped-up worlds): under heavy load the game lags behind wall-clock time
/// instead of spiralling, and no tick is ever counted twice.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    tick: u64,
    acc: f64,
}

impl Clock {
    /// Seconds of world time since the last advance → whole ticks due, at most
    /// `MAX_TICKS`.
    pub fn advance(&mut self, dt: f64) -> u64 {
        self.advance_up_to(dt, MAX_TICKS)
    }

    /// The same, with at most `max` ticks due; time beyond that is dropped.
    pub fn advance_up_to(&mut self, dt: f64, max: u64) -> u64 {
        self.acc = (self.acc + dt).min(max as f64 * TICK_S);
        let mut due = 0;
        while self.acc >= TICK_S {
            self.acc -= TICK_S;
            self.tick += 1;
            due += 1;
        }
        due
    }

    /// Ticks counted so far; monotonic.
    pub fn tick(&self) -> u64 {
        self.tick
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_frame_yields_two_ticks() {
        let mut c = Clock::default();
        // 0.05 s is three ticks' worth, but a slow frame yields at most
        // two; the third tick's time clamps away instead of spiralling.
        assert_eq!(c.advance(0.05), 2);
        assert_eq!(c.advance(0.05), 2);
        assert_eq!(c.advance(0.05), 2);
        assert_eq!(c.tick(), 6);
    }

    #[test]
    fn a_big_jump_clamps() {
        let mut c = Clock::default();
        assert!(c.advance(1.0) <= 2);
        assert_eq!(c.advance(1.0), 2);
        assert!(c.tick() <= 4);
    }

    #[test]
    fn sub_tick_time_is_never_lost() {
        let mut c = Clock::default();
        assert_eq!(c.advance(TICK_S / 2.0), 0);
        // the two halves add up to exactly one tick
        assert_eq!(c.advance(TICK_S / 2.0), 1);
        assert_eq!(c.advance(0.0), 0);
        assert_eq!(c.tick(), 1);
    }

    #[test]
    fn tick_is_monotonic() {
        let mut c = Clock::default();
        let mut last = 0;
        for dt in [0.001, 0.02, 0.0, 0.5, 0.016] {
            c.advance(dt);
            assert!(c.tick() >= last);
            last = c.tick();
        }
    }
}
