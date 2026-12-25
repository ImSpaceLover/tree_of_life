//! Regression tests for the bugs (B1 to B16) that a review of M1 found.

use super::*;
use crate::camera::{DEATH_BACK_M, DEATH_RISE_M};
use h3_engine::query::TerrainQuery;

fn params() -> WorldParams {
    // coarse, to keep tests quick
    WorldParams {
        view: 2.5,
        voxel_range: 0.5,
        voxel_m: 8.0,
        ..WorldParams::default()
    }
}

/// A world with the player standing on the spawn chain.
fn landed() -> World {
    let mut w = World::new(params());
    let t0 = Instant::now();
    while t0.elapsed().as_secs() < 60 && !w.player.grounded {
        w.update(1.0 / 30.0, &FrameInput::default());
        upload_all(&mut w);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(w.player.grounded, "never landed: {:?}", w.stats);
    w
}

/// Largest deviation of a frame's columns from Minkowski orthonormality.
fn lorentz_error(m: &M4) -> f64 {
    let mut worst = 0.0f64;
    for i in 0..4 {
        for j in 0..4 {
            let want = if i != j {
                0.0
            } else if i == 3 {
                -1.0
            } else {
                1.0
            };
            worst = worst.max((mdot(&m.col(i), &m.col(j)) - want).abs());
        }
    }
    worst
}

/// The point `d` R from the player along its body axis `axis`.
fn away(w: &World, axis: usize, d: f64) -> Position {
    let q = exp_map(&w.player.pos(), &w.player.frame.col(axis), d);
    let mut at = Position::new(w.player.cell, q);
    at.rechart();
    at
}

fn body_at(w: &World) -> Position {
    Position::new(w.player.cell, w.player.pos())
}

/// B1: a frozen world takes nothing from the body's input but the look.
#[test]
fn b1_frozen_body_ignores_everything_but_the_look() {
    let mut w = landed();
    w.time_scale = 0.0;
    let (pos, vel, mode) = (w.player.pos(), w.player.vel, w.player.mode);
    let edits = w.edits().len();
    let mut f = FrameInput {
        brush_scale: 1.0,
        dig: true,
        toggle_lamp: true,
        ..Default::default()
    };
    f.player.forward = 1.0;
    f.player.jump = true;
    f.player.hook = true;
    f.player.toggle_fly = true;
    f.player.pitch = -0.02;
    for _ in 0..61 {
        w.update(1.0 / 60.0, &f);
    }
    assert_eq!(w.player.pos(), pos, "the frozen body moved");
    assert_eq!(w.player.vel, vel, "the frozen body gained speed");
    assert_eq!(w.player.mode, mode, "the frozen body switched mode");
    assert!(w.player.grapple.is_none(), "the frozen body fired its hook");
    assert_eq!(w.edits().len(), edits, "the frozen world was dug");
    assert_eq!(w.lamps().count(), 0, "a frozen body placed a lamp");
    assert!(w.player.pitch < -0.5, "the look must still work");
}

/// B2: while a spectator flies, the buttons belong to the camera: the body,
/// aiming wherever it was left, does not dig.
#[test]
fn b2_spectating_does_not_dig_from_the_body() {
    let mut w = landed();
    w.player.pitch = -1.4;
    w.toggle_spectator();
    let f = FrameInput {
        brush_scale: 1.0,
        dig: true,
        ..Default::default()
    };
    for _ in 0..30 {
        w.update(1.0 / 60.0, &f);
    }
    assert_eq!(w.edits().len(), 0, "the unattended body dug");
}

/// B3: the body keeps its ground while the spectator is far away.
#[test]
fn b3_body_keeps_standing_while_the_spectator_is_far() {
    let mut w = landed();
    let before = body_at(&w);
    w.toggle_spectator();
    let far = away(&w, 1, 1.9);
    w.camera.frame = Frame {
        cell: far.cell,
        m: M4::from_cols({
            let b = complete_basis(&far.p, &[]);
            [b[0], b[1], b[2], far.p]
        }),
    };
    for _ in 0..180 {
        w.update(1.0 / 60.0, &FrameInput::default());
        w.sync_streamer();
    }
    let fell = body_at(&w).dist(&before) * w.params.r_meters;
    assert!(fell < 5.0, "the body fell {fell:.1} m through its branch");
}

/// B4: an active entity's surroundings can be queried, also far from the player.
#[test]
fn b4_active_entities_have_terrain_to_query() {
    let mut w = landed();
    w.update(1.0 / 60.0, &FrameInput::default());
    let e = {
        let at = body_at(&w);
        w.enqueue(Command::Spawn { kind: 9, at });
        w.update(1.0 / 60.0, &FrameInput::default());
        w.drain_events()
            .iter()
            .rev()
            .find_map(|e| match e {
                Event::Spawned { e } => Some(*e),
                _ => None,
            })
            .unwrap()
    };
    let at = w.engine.store.pos(e).unwrap();
    let far = away(&w, 1, 1.5);
    w.player.mode = crate::player::Mode::Fly;
    w.teleport_to(far);
    for _ in 0..5 {
        w.update(1.0 / 60.0, &FrameInput::default());
        w.sync_streamer();
    }
    assert!(w.engine.store.is_active(e), "1.5 R away is still active");
    assert!(
        w.query().sample(&at).is_some(),
        "an active entity stands in terrain nobody loaded"
    );
}

/// B5: the camera entity never goes dormant, whatever teleports.
#[test]
fn b5_the_camera_entity_is_always_active() {
    let mut w = landed();
    w.drain_events();
    let cam = w.camera_entity();
    let far = away(&w, 1, 6.0);
    w.teleport_to(far);
    for _ in 0..5 {
        w.update(1.0 / 60.0, &FrameInput::default());
    }
    let ev = w.drain_events();
    assert!(!ev.contains(&Event::Dormant { e: cam }), "{ev:?}");
    // and while dead, when the camera is all that holds terrain
    w.enqueue(Command::Damage {
        e: w.player_entity(),
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &FrameInput::default());
    let far = away(&w, 0, 6.0);
    w.teleport_camera_to(far);
    for _ in 0..5 {
        w.update(1.0 / 60.0, &FrameInput::default());
    }
    assert!(w.engine.store.is_active(cam), "the dead man's camera slept");
}

/// B6: moving a frame keeps it a frame: the axes travel with the position.
#[test]
fn b6_teleports_and_the_spectator_leash_keep_orthonormal_frames() {
    let mut w = landed();
    for axis in 0..3 {
        let to = away(&w, axis, 0.2);
        w.teleport_to(to);
        let e = lorentz_error(&w.player.frame).max(lorentz_error(&w.camera.frame.m));
        assert!(
            e < 1e-6,
            "teleport along axis {axis} left a skewed frame: {e}"
        );
    }
    w.toggle_spectator();
    let mut f = FrameInput::default();
    f.player.forward = 1.0;
    f.player.right = 0.4;
    // fly against the leash for a while
    let far = away(&w, 1, 2.19);
    let b = complete_basis(&far.p, &[]);
    w.camera.frame = Frame {
        cell: far.cell,
        m: M4::from_cols([b[0], b[1], b[2], far.p]),
    };
    for _ in 0..600 {
        w.update(1.0 / 20.0, &f);
        let e = lorentz_error(&w.camera.frame.m);
        assert!(e < 1e-6, "the leash skewed the view: {e}");
    }
}

/// B7: everything handed to the renderer is in the camera's chart, also when
/// the camera is in another cell than the body.
#[test]
fn b7_drawing_uses_the_camera_chart() {
    let mut w = landed();
    let lamp = Lamp {
        cell: w.player.cell,
        pos: w.player.pos(),
    };
    w.add_lamp(lamp);
    w.third_person = true;
    w.update(1.0 / 60.0, &FrameInput::default());
    w.camera.boom = 5.0 / w.params.r_meters;
    w.toggle_spectator();
    // the camera hovers 30 m above the body, drawing from the neighbouring chart
    let r_m = w.params.r_meters;
    let near = Position::new(
        w.player.cell,
        exp_map(&w.player.pos(), &w.player.frame.col(1), 30.0 / r_m),
    );
    let other = w.player.cell.offset(1, 0);
    let p = near.in_chart(other);
    let b = complete_basis(&p, &[]);
    w.camera.frame = Frame {
        cell: other,
        m: M4::from_cols([b[0], b[1], b[2], p]),
    };
    let mut ls = w.lights_camera(15);
    // the beacon at home shines too
    ls.retain(|l| l.color == lights::LAMP_COLOR);
    assert_eq!(ls.len(), 1, "a lamp 30 m away is within range");
    let d = hdist(&ls[0].pos, &ORIGIN) * r_m;
    assert!(
        (d - 30.0).abs() < 0.1,
        "the lamp draws {d:.1} m away, not 30"
    );
    let a = w.avatar().expect("a spectator sees the body");
    let q = [a[12] as f64, a[13] as f64, a[14] as f64, a[15] as f64];
    let d = hdist(&hnorm(&q), &p) * r_m;
    assert!(
        (d - 30.0).abs() < 1.5,
        "the body draws {d:.1} m away, not 30"
    );
    // the brush works through the body's eyes only, so nothing shows it now
    w.player.pitch = -1.5;
    assert!(w.brush_target().is_none() && w.brush_camera(1.0).is_none());
    w.toggle_spectator();
    let d = hdist(&w.brush_target().expect("ground below"), &ORIGIN) * r_m;
    assert!(d < 45.0, "the brush marker draws {d:.1} m away");
}

/// B8: the death camera eases to its place above the body and stays there,
/// also when the frozen world never respawns it.
#[test]
fn b8_the_death_camera_stops() {
    let mut w = landed();
    w.enqueue(Command::Damage {
        e: w.player_entity(),
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &FrameInput::default());
    w.time_scale = 0.0;
    for _ in 0..(60 * 30) {
        w.update(1.0 / 60.0, &FrameInput::default());
    }
    let d = w.camera.frame.pos().dist(&body_at(&w)) * w.params.r_meters;
    let plan = DEATH_RISE_M.hypot(DEATH_BACK_M);
    assert!(
        d < plan + 1.0,
        "the camera drifted {d:.0} m, planned {plan:.1}"
    );
}

/// B9: unkillable means every way of dying, `Despawn` included.
#[test]
fn b9_the_camera_cannot_be_despawned() {
    let mut w = landed();
    let cam = w.camera_entity();
    w.enqueue(Command::Despawn { e: cam });
    w.update(1.0 / 60.0, &FrameInput::default());
    assert!(w.engine.store.alive(cam), "the camera entity was despawned");
}

/// B10: parameters that would hang or break the world are refused.
#[test]
fn b10_params_out_of_range_are_refused() {
    let mut w = landed();
    for line in [
        "param r_meters 0",
        "param voxel_m 0",
        "param girth -1",
        "param view 1e9",
        "param time_scale -1",
    ] {
        let out = crate::console::run(&mut w, line);
        assert!(out.starts_with("error:"), "`{line}` answered `{out}`");
    }
    // a command that did not come through the console cannot do it either
    w.enqueue(Command::SetParam {
        name: "r_meters".into(),
        value: 0.0,
    });
    w.update(1.0 / 60.0, &FrameInput::default());
    assert!(w.params.r_meters >= 1.0, "{}", w.params.r_meters);
}

/// B11: generation settings wait for `regenerate`; until then neither the
/// streamer nor gravity mixes old trees with new rules.
#[test]
fn b11_generation_settings_wait_for_regenerate() {
    let mut w = landed();
    let g = w.player.gravity_ms2;
    let girth = w.sent_params.rules.girth;
    w.params.rules.girth = 0.44; // the slider moved; "Apply" was not pressed
    for _ in 0..5 {
        w.update(1.0 / 60.0, &FrameInput::default());
    }
    assert_eq!(w.sent_params.rules.girth, girth, "half-applied settings");
    assert!((w.player.gravity_ms2 - g).abs() < 0.5, "gravity jumped");
    w.regenerate();
    assert_eq!(w.sent_params.rules.girth, 0.44);
}

/// B12: the engine clock keeps up with a sped-up world.
#[test]
fn b12_ticks_follow_the_time_scale() {
    let mut w = landed();
    w.time_scale = 4.0;
    let t = w.engine_tick();
    for _ in 0..60 {
        w.update(1.0 / 60.0, &FrameInput::default());
    }
    let ticks = w.engine_tick() - t;
    assert!((238..=242).contains(&ticks), "1 s at 4x made {ticks} ticks");
}

/// B13: the vignette fades out in a frozen world instead of sticking.
#[test]
fn b13_the_vignette_fades_while_frozen() {
    let mut w = landed();
    w.comfort = 0.8;
    w.time_scale = 0.0;
    for _ in 0..240 {
        w.update(1.0 / 60.0, &FrameInput::default());
    }
    assert!(w.comfort_motion() < 0.05, "stuck at {}", w.comfort_motion());
}

/// B14: digging by hand is reported like a queued dig.
#[test]
fn b14_the_dig_button_reports_terrain_changes() {
    let mut w = landed();
    w.player.pitch = -1.4;
    w.drain_events();
    let f = FrameInput {
        brush_scale: 1.0,
        dig: true,
        ..Default::default()
    };
    w.update(1.0 / 60.0, &f);
    assert!(w
        .drain_events()
        .iter()
        .any(|e| matches!(e, Event::TerrainChanged { .. })));
}

/// B15: looking down from a pitched start stops at straight down, and turning
/// while pitched keeps the horizon level.
#[test]
fn b15_the_spectator_looks_like_the_body_does() {
    let mut w = landed();
    w.player.pitch = -1.0;
    w.update(1.0 / 60.0, &FrameInput::default());
    let (cell, up) = (w.shown.cell, w.shown.m.col(1));
    w.time_scale = 0.0;
    w.toggle_spectator();
    let mut f = FrameInput::default();
    f.player.pitch = -0.1;
    for _ in 0..20 {
        w.update(1.0 / 60.0, &f);
    }
    let up = chart_map(cell, w.camera.frame.cell).apply(&up);
    let cam_up = mdot(&w.camera.frame.m.col(1), &up);
    assert!(cam_up > -1e-6, "the view went over its head: {cam_up}");
    f.player.pitch = 0.05;
    f.player.yaw = 0.1;
    for _ in 0..17 {
        w.update(1.0 / 60.0, &f);
    }
    let roll = mdot(&w.camera.frame.m.col(0), &up);
    assert!(roll.abs() < 1e-6, "turning rolled the horizon by {roll}");
}

/// B16: a new world never shows the old one's ground. What the streamer had sent
/// before it was told to start over used to be taken for the new terrain, and the
/// body fell past it.
#[test]
fn b16_a_new_world_never_shows_the_old_ground() {
    let mut w = landed();
    for radius in [3.0, 40.0, 3.0] {
        // the streamer is busy and has unread messages, as in the middle of a game
        for _ in 0..3 {
            w.update(1.0 / 60.0, &FrameInput::default());
        }
        w.enter_world(crate::testworld::TestWorld::Cylinder, Some(radius));
        // you start 25 m above the branch
        let d = TerrainQuery::sample(&w.query(), &body_at(&w)).expect("ground is loaded");
        let d = d * w.params.r_meters;
        assert!((d - 25.0).abs() < 1.0, "{d} m above a {radius} m branch");
        for _ in 0..30 {
            w.update(1.0 / 60.0, &FrameInput::default());
            let d = TerrainQuery::sample(&w.query(), &body_at(&w)).expect("still loaded");
            assert!(d * w.params.r_meters < 25.5);
        }
    }
}
