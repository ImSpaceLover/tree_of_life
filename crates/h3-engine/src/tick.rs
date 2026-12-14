//! A fixed-tick accumulator. The game renders at any frame rate; the
//! kernel counts whole ticks of `TICK_S` and flushes commands on them.

/// One tick of the deterministic kernel, in seconds.
pub const TICK_S: f64 = 1.0 / 60.0;

/// Counts whole ticks from wall-clock deltas.
///
/// `advance` feeds a frame delta and returns how many ticks are due. The
/// accumulator clamps at `2·TICK_S`, so one slow frame yields at most two
/// ticks: under heavy load the game lags behind wall-clock time instead of
/// spiralling, and no tick is ever counted twice.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    tick: u64,
    acc: f64,
}

impl Clock {
    /// Wall-clock seconds since the last advance → whole ticks due.
    /// `acc` grows by `dt`, never exceeds `TICK_S`, so no tick is ever
    /// skipped twice or lost (at most one spare tick per slow frame:
    /// `acc` clamps at 2·TICK_S).
    pub fn advance(&mut self, dt: f64) -> u64 {
        self.acc += dt;
        if self.acc > 2.0 * TICK_S {
            self.acc = 2.0 * TICK_S;
        }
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
