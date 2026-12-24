//! Standing things on the ground: where a model goes and how much sky it sees.

use super::*;
use h3_engine::query::{dir_of, tangent_of, Probe, TerrainQuery};
use h3_space::local::LocalFrame;

/// How far above its last place a thing looks for ground, and how far below (metres).
const LOOK_UP: f64 = 1.5;
const LOOK_DOWN: f64 = 8.0;

impl World {
    /// The body's own frame in metres: y up, −z ahead, the origin at its middle.
    pub fn body_frame(&self) -> LocalFrame {
        LocalFrame::new(
            Frame {
                cell: self.player.cell,
                m: self.player.frame,
            },
            self.params.r_meters,
        )
    }

    /// A frame standing on the ground `ahead` metres in front of the body and `side`
    /// metres to its right, facing the same way. None where there is no ground.
    pub fn stand_ahead(&self, ahead: f64, side: f64) -> Option<LocalFrame> {
        let mut f = self.body_frame();
        f.step([side, 0.0, -ahead]);
        self.stand(&f)
    }

    /// Put a frame on the ground under it: its origin on the surface, its y axis
    /// against gravity, facing as before. None where there is no ground (or none
    /// loaded yet).
    pub fn stand(&self, f: &LocalFrame) -> Option<LocalFrame> {
        stand_on(&self.query(), f)
    }

    /// Where feet would touch: for each point of `f`'s space (metres), the surface
    /// straight below or above it (along `f`'s y), at most `up` above and `down`
    /// below. None where there is nothing in reach, or nothing loaded yet.
    pub fn feet(
        &self,
        f: &LocalFrame,
        rest: &[[f64; 3]],
        up: f64,
        down: f64,
    ) -> Vec<Option<[f64; 3]>> {
        let rays: Vec<_> = rest
            .iter()
            .map(|p| {
                let from = f.to_h([p[0], p[1] + up, p[2]]);
                let to = f.to_h([p[0], p[1] - down, p[2]]);
                let d = toward(&from.p, &to.in_chart(from.cell));
                (from, dir_of(&from.p, &d), (up + down) / f.r_meters)
            })
            .collect();
        self.query()
            .probe_batch(&rays)
            .into_iter()
            .map(|p| match p {
                Probe::Hit { point, .. } => Some(f.to_m(&point)),
                _ => None,
            })
            .collect()
    }

    /// Signed distance (metres) from a point of `f`'s space to the ground.
    pub fn height_above_ground(&self, f: &LocalFrame, p: [f64; 3]) -> Option<f64> {
        Some(self.query().sample(&f.to_h(p))? * f.r_meters)
    }

    /// How open to the sky a point is, 1 outside to 0 deep in a dug cave: the rule
    /// the terrain's own vertices are lit by.
    pub fn openness(&self, at: &Position) -> f64 {
        let (c, m) = locate(at.cell, &at.p);
        let Some(f) = self.snap.fields.get(&c) else {
            return 1.0;
        };
        let depth = -f.eval_base(&m.apply(&at.p)) * self.params.r_meters;
        let x = ((depth - 2.0) / 12.0).clamp(0.0, 1.0);
        1.0 - x * x * (3.0 - 2.0 * x)
    }
}

/// See [`World::stand`].
pub fn stand_on(q: &(impl TerrainQuery + ?Sized), f: &LocalFrame) -> Option<LocalFrame> {
    let r = f.r_meters;
    let here = f.anchor.pos();
    let g = q.gravity(&here);
    if mdot(&g, &g) < 1e-24 {
        return None;
    }
    let down = snorm(&g);
    let mut from = Position::new(here.cell, exp_map(&here.p, &down, -LOOK_UP / r));
    from.rechart();
    let on = toward(&from.p, &here.in_chart(from.cell));
    let Probe::Hit { point, .. } = q.probe(from, dir_of(&from.p, &on), (LOOK_UP + LOOK_DOWN) / r)
    else {
        return None;
    };
    let up = scale(&q.gravity(&point), -1.0);
    let ahead = tangent_of(&point.p, {
        // the old forward axis, carried to the ground
        let mut c = f.anchor;
        c.move_to(&point);
        dir_of(
            &point.p,
            &chart_map(c.cell, point.cell).apply(&scale(&c.m.col(2), -1.0)),
        )
    });
    Some(LocalFrame::upright(point, &up, &ahead, r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn landed() -> World {
        let mut w = World::new(WorldParams {
            test: crate::testworld::TestWorld::Cylinder,
            view: 1.5,
            voxel_range: 0.3,
            ..WorldParams::default()
        });
        w.wait_for_ground(std::time::Duration::from_secs(30));
        for _ in 0..1200 {
            w.update(1.0 / 60.0, &FrameInput::default());
            if w.player.grounded {
                break;
            }
        }
        assert!(w.player.grounded);
        w
    }

    #[test]
    fn a_model_stands_ahead_on_the_ground() {
        let w = landed();
        let f = w.stand_ahead(3.0, 1.0).expect("ground ahead");
        let m = w.body_frame().to_m(&f.anchor.pos());
        assert!(
            (m[2] + 3.0).abs() < 0.2 && (m[0] - 1.0).abs() < 0.2,
            "{m:?}"
        );
        let d = w.query().sample(&f.anchor.pos()).unwrap() * w.params.r_meters;
        assert!(d.abs() < 0.02, "{d} m from the surface");
        // y is up and −z still points the way the body looks
        let g = w.query().gravity(&f.anchor.pos());
        let g = f.dir_to_m(&f.anchor.pos(), &snorm(&g));
        assert!(g[1] < -0.999_999, "{g:?}");
        let b = w.body_frame();
        let fwd = f.dir_to_m(&b.anchor.pos(), &b.dir_to_h([0.0, 0.0, -1.0]));
        assert!(fwd[2] < -0.95, "{fwd:?}");
        assert_eq!(w.openness(&f.anchor.pos()), 1.0);
        // feet land on the bark, whatever the height of their rest points
        let rest = [
            [-0.8, 0.3, 0.6],
            [0.8, 0.0, 0.6],
            [0.0, -0.2, -0.9],
            [0.0, 40.0, 0.0],
        ];
        let feet = w.feet(&f, &rest, 0.8, 1.2);
        for (p, foot) in rest.iter().zip(&feet).take(3) {
            let q = foot.expect("bark below");
            assert!((q[0] - p[0]).abs() < 1e-3 && (q[2] - p[2]).abs() < 1e-3);
            assert!(w.height_above_ground(&f, q).unwrap().abs() < 0.005);
        }
        assert_eq!(feet[3], None, "nothing 40 m up");
        let deep = f.to_h([0.0, -30.0, 0.0]);
        assert!(w.openness(&deep) < 0.01);
    }

    /// Walking straight on takes a model from cell to cell; it stays on the ground,
    /// upright, and its place never jumps when the chart changes.
    #[test]
    fn walking_crosses_cells_on_the_ground() {
        let mut w = World::new(WorldParams::default());
        w.enter_world(crate::testworld::TestWorld::Cylinder, Some(40.0));
        for _ in 0..1200 {
            w.update(1.0 / 60.0, &FrameInput::default());
            if w.player.grounded {
                break;
            }
        }
        assert!(w.player.grounded);
        let r = w.params.r_meters;
        let mut crossed = 0;
        let mut f = w.stand_ahead(2.0, 0.0).expect("bark ahead");
        for n in 0..1000 {
            if n % 10 == 0 {
                // the ground stays loaded around the walker, as around the body
                (w.player.cell, w.player.frame) = (f.anchor.cell, f.anchor.m);
                w.send_pos();
                w.sync_streamer();
            }
            let before = f;
            f.step([0.0, 0.0, -2.0]);
            f = w.stand(&f).expect("ground all along the branch");
            let d = w.height_above_ground(&f, [0.0; 3]).expect("ground");
            assert!(d.abs() < 0.05, "{d} m off the ground");
            let q = before.anchor.pos().in_chart(f.anchor.cell);
            let went = hdist(&q, &f.anchor.pos().p) * r;
            assert!((1.8..2.2).contains(&went), "a step of {went} m");
            crossed += (before.anchor.cell != f.anchor.cell) as i32;
        }
        assert!(crossed >= 1, "never left the first cell");
        println!("crossed {crossed} cells");
    }
}
