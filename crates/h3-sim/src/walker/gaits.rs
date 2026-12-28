//! How each kind of creature walks. The models in `tools/` have the same measures.

use super::*;

impl Gait {
    /// The spider of `tools/slice/supplied.py`.
    pub fn spider() -> Gait {
        let legs = (0..8)
            .map(|n| {
                let azimuth = [38.0f64, 72.0, 108.0, 146.0][n % 4].to_radians();
                let side = if n < 4 { -1.0 } else { 1.0 };
                let (x, z) = (side * azimuth.sin(), -azimuth.cos());
                Leg {
                    hip: [0.17 * x, 0.42, 0.17 * z],
                    rest: [0.98 * x, 0.0, 0.98 * z],
                    length: 1.38,
                    // every other leg, and the opposite ones across the body
                    group: (n + n / 4) % 2,
                    segment: 0,
                }
            })
            .collect();
        Gait {
            legs,
            groups: 2,
            segments: 1,
            apart: 0.0,
            tightest: 0.0,
            drift: 0.25,
            reach: 0.42,
            step_time: (0.1, 0.3),
            lift: 0.22,
            accel: 6.0,
            turn_accel: 12.0,
            settle: 12.0,
            wings: None,
        }
    }

    /// The same creature `k` times as large.
    fn larger(mut self, k: f64) -> Gait {
        for leg in &mut self.legs {
            leg.hip = leg.hip.map(|x| x * k);
            leg.rest = leg.rest.map(|x| x * k);
            leg.length *= k;
        }
        for x in [
            &mut self.apart,
            &mut self.tightest,
            &mut self.drift,
            &mut self.reach,
            &mut self.lift,
        ] {
            *x *= k;
        }
        self
    }

    /// The weaver: the spider, half as large again.
    pub fn weaver() -> Gait {
        let mut g = Gait::spider().larger(1.5);
        g.step_time = (0.1, 0.3);
        // it steps early: on rough bark its body would wait for the last feet
        g.drift *= 0.8;
        g
    }

    /// The threadling of `tools/slice/creatures.py`: small, on eight quick legs.
    pub fn threadling() -> Gait {
        let legs = (0..8)
            .map(|n| {
                let azimuth = [34.0f64, 70.0, 110.0, 150.0][n % 4].to_radians();
                let side = if n < 4 { -1.0 } else { 1.0 };
                let (x, z) = (side * azimuth.sin(), -azimuth.cos());
                Leg {
                    hip: [0.08 * x, 0.2, 0.08 * z],
                    rest: [0.4 * x, 0.0, 0.4 * z],
                    length: 0.62,
                    group: (n + n / 4) % 2,
                    segment: 0,
                }
            })
            .collect();
        Gait {
            legs,
            drift: 0.13,
            reach: 0.2,
            step_time: (0.06, 0.2),
            lift: 0.1,
            ..Gait::spider()
        }
    }

    /// The filter feeder of `tools/slice/creatures.py`: six short legs under a stalk.
    pub fn feeder() -> Gait {
        let legs = (0..6)
            .map(|n| {
                let azimuth = [35.0f64, 90.0, 145.0][n % 3].to_radians();
                let side = if n < 3 { -1.0 } else { 1.0 };
                let (x, z) = (side * azimuth.sin(), -azimuth.cos());
                Leg {
                    hip: [0.16 * x, 0.26, 0.16 * z],
                    rest: [0.4 * x, 0.0, 0.4 * z],
                    length: 0.55,
                    group: (n + n / 3) % 2,
                    segment: 0,
                }
            })
            .collect();
        Gait {
            legs,
            drift: 0.1,
            reach: 0.17,
            step_time: (0.15, 0.5),
            lift: 0.06,
            accel: 2.0,
            turn_accel: 3.0,
            ..Gait::spider()
        }
    }

    /// The mayfly of `tools/slice/creatures.py`: six thin legs, and wings like sails.
    pub fn mayfly() -> Gait {
        let legs = (0..6)
            .map(|n| {
                let (row, side) = (n % 3, if n < 3 { -1.0 } else { 1.0 });
                let (hip_z, rest_x, rest_z) = [
                    (-0.34, 0.32, -0.56),
                    (-0.2, 0.42, -0.16),
                    (-0.08, 0.38, 0.2),
                ][row];
                Leg {
                    hip: [0.09 * side, 0.36, hip_z],
                    rest: [rest_x * side, 0.0, rest_z],
                    length: 0.77,
                    group: n % 2,
                    segment: 0,
                }
            })
            .collect();
        Gait {
            legs,
            drift: 0.08,
            reach: 0.14,
            step_time: (0.07, 0.2),
            lift: 0.08,
            accel: 5.0,
            turn_accel: 8.0,
            wings: Some(Wings {
                accel: 9.0,
                clear: 0.7,
            }),
            ..Gait::spider()
        }
    }

    /// The centipede of `tools/slice/supplied.py`: a heavy body of twelve segments, low on
    /// short legs that take quick small steps, a pair on each segment.
    pub fn centipede() -> Gait {
        const SEGMENTS: usize = 12;
        let legs = (0..2 * SEGMENTS)
            .map(|n| {
                let (segment, side) = (n / 2, [-1.0, 1.0][n % 2]);
                // the first legs point ahead, the last ones back
                let sweep = -0.06 + 0.14 * segment as f64 / (SEGMENTS - 1) as f64;
                Leg {
                    hip: [0.27 * side, 0.2, 0.0],
                    rest: [0.5 * side, 0.0, sweep],
                    length: 0.56,
                    group: (segment + n % 2) % 2,
                    segment,
                }
            })
            .collect();
        Gait {
            legs,
            groups: 2,
            segments: SEGMENTS,
            apart: 0.4,
            tightest: 1.1,
            drift: 0.13,
            reach: 0.28,
            step_time: (0.03, 0.25),
            lift: 0.08,
            accel: 6.0,
            turn_accel: 12.0,
            settle: 12.0,
            wings: None,
        }
    }

    /// The rhinoceros beetle of `tools/slice/supplied.py`: two tripods and wings.
    pub fn beetle() -> Gait {
        let legs = (0..6)
            .map(|n| {
                let (row, side) = (n % 3, if n < 3 { -1.0 } else { 1.0 });
                let (hip_z, rest_x, rest_z) =
                    [(-0.3, 0.62, -0.62), (0.0, 0.78, 0.05), (0.28, 0.66, 0.68)][row];
                Leg {
                    hip: [0.26 * side, 0.36, hip_z],
                    rest: [rest_x * side, 0.0, rest_z],
                    length: 1.16,
                    group: (n + n / 3) % 2,
                    segment: 0,
                }
            })
            .collect();
        Gait {
            legs,
            groups: 2,
            segments: 1,
            apart: 0.0,
            tightest: 0.0,
            drift: 0.2,
            reach: 0.45,
            step_time: (0.12, 0.35),
            lift: 0.14,
            accel: 4.0,
            turn_accel: 8.0,
            settle: 10.0,
            wings: Some(Wings {
                accel: 9.0,
                clear: 0.8,
            }),
        }
    }
}
