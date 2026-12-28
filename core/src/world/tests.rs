use super::items::tests::everywhere;
use super::*;
use crate::camera::{CAM_DISTANCE_M, CAM_MIN_M, CAM_PIVOT_M};
use crate::player::tuning::WALK;
use crate::tree::generate;
use h3_engine::query::TerrainQuery;
use std::collections::HashMap;

/// Whatever the seed, you start above plain bark: not inside a burl, over a hole or
/// between other branches.
#[test]
fn you_start_in_the_open() {
    for seed in 0..4 {
        let params = WorldParams {
            seed,
            view: 0.5,
            voxel_range: 0.05,
            ..WorldParams::default()
        };
        let r_m = params.r_meters;
        let w = World::new(params.clone());
        let (slot, stand) = w.start();
        let (at, up) = (stand.col(3), stand.col(1));
        let t = generate(&params, slot);
        let mut index = crate::field::FieldIndex::new();
        index.set_world(&params);
        index.add_solid(&t);
        let solids = HashMap::from([(t.slot, std::sync::Arc::new(t))]);
        let mut ground = |h: f64| {
            let (cell, m) = locate(slot, &exp_map(&at, &up, h / r_m));
            let field = index.cell_field(&solids, cell);
            field.eval(&m.apply(&exp_map(&at, &up, h / r_m))) * r_m
        };
        let below = ground(0.0);
        assert!((15.0..45.0).contains(&below), "seed {seed}: {below} m");
        for h in [10.0, 20.0, 40.0] {
            let room = ground(h);
            assert!(room > 15.0, "seed {seed}: {room} m of room {h} m up");
        }
    }
}

/// What physics feels lies on the surface that is drawn: at every vertex of a
/// finest chunk (cut by a dug box, with its sharp edges) the collision field is ~0.
#[test]
fn collision_matches_the_drawn_surface_after_a_dig() {
    use crate::field::FieldIndex;
    use crate::voxel::{mesh_node, owner_cells, NodeJob, NodeKey, CHUNK_N};
    let params = WorldParams::default();
    let r_m = params.r_meters;
    let t = generate(&params, spawn_slot());
    let cap = *t
        .caps
        .iter()
        .max_by(|a, b| a.r0.partial_cmp(&b.r0).unwrap())
        .unwrap();
    let mid = hnorm(&add(&cap.a, &cap.b));
    let surf = exp_map(&mid, &cap.n0, cap.r0);
    let (cell, m) = locate(spawn_slot(), &surf);
    let q = m.apply(&surf);
    let n = snorm(&tangent_at(
        &q,
        &chart_map(spawn_slot(), cell).apply(&cap.n0),
    ));
    let side = snorm(&tangent_at(
        &q,
        &chart_map(spawn_slot(), cell).apply(&cap.t0),
    ));
    let third = {
        let b = crate::lorentz::complete_basis(&q, &[n, side]);
        b[2]
    };
    let mut index = FieldIndex::new();
    index.add_solid(&t);
    let solids: HashMap<Cell, Arc<crate::solid::Solid>> =
        [(t.slot, Arc::new(t.clone()))].into_iter().collect();
    index.push_edit(
        &solids,
        EditOp::cuboid(cell, q, [side, third, n], [2.0 / r_m; 3], EditMode::Dig),
    );
    let l = crate::terrain::Terrain::finest_level(r_m, 1.0, 0.0);
    let h = 1.0 / ((1u64 << l) as f64 * CHUNK_N as f64);
    let ph = to_half(&q);
    let s = (1u64 << l) as f64;
    let key = NodeKey {
        cell,
        level: l,
        x: (ph[0] * s) as u32,
        y: (ph[1] * s) as u32,
        z: (ph[2].log2() * s) as u32,
    };
    let mut fields = HashMap::new();
    let mut snap = Snapshot::default();
    for c in owner_cells(cell)
        .into_iter()
        .chain(crate::field::cells_near(cell, &q, 0.02))
    {
        let f = index.cell_field(&solids, c);
        fields.insert(c, f.clone());
        snap.fields.insert(c, f);
    }
    snap.ops_seen = 1;
    let mesh = mesh_node(&NodeJob {
        key,
        fields: Arc::new(fields),
        n: CHUNK_N,
        skirt: 0.0,
        color: [1.0; 3],
        cave: (0.0, 0.0),
        see_through: false,
    });
    assert!(mesh.tris() > 50, "the chunk should hold the dug surface");
    let cache = RefCell::new(GridCache::default());
    let mut grid = SnapField {
        snap: &snap,
        bridges: &[],
        bent: None,
        overlay: &[],
        grav: GravityModifier::default(),
        girth: params.rules.girth,
        g_main: params.surface_g / params.r_meters,
        grid: Some((h, &cache)),
        safe: 2.0 / r_m,
    };
    let mut worst: f64 = 0.0;
    for p in &mesh.pos {
        let v = hnorm(&[p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64]);
        worst = worst.max(grid.at(cell, &v).abs() * r_m);
    }
    assert!(
        worst < 0.05,
        "collision is {worst:.3} m off the drawn surface"
    );
}

fn run(w: &mut World, frames: usize, input: FrameInput) {
    for _ in 0..frames {
        w.update(1.0 / 30.0, &input);
        upload_all(w);
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn run_until(w: &mut World, input: FrameInput, secs: u64, done: impl Fn(&World) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs() < secs && !done(w) {
        run(w, 1, input);
    }
}
fn params() -> WorldParams {
    // coarse, to keep tests quick
    WorldParams {
        view: 2.5,
        voxel_range: 0.5,
        voxel_m: 8.0,
        ..WorldParams::default()
    }
}

#[test]
fn world_streams_lands_meshes_digs_and_saves() {
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| {
        w.player.grounded && w.stats.voxel_nodes > 0 && w.stats.jobs_in_flight == 0
    });
    assert!(
        w.stats.solids > 0 && w.stats.tube_meshes > 0,
        "{:?}",
        w.stats
    );
    assert!(w.stats.voxel_nodes > 0, "{:?}", w.stats);
    assert!(
        w.player.grounded,
        "player not grounded: {:?}",
        w.player.surface.map(|s| s * w.params.r_meters)
    );
    // Gravity near the ground: a main limb's declared surface pull or more, as
    // this branch is thinner, plus whatever neighbouring chains add to it.
    let g = w.player.gravity_ms2;
    assert!(
        (8.0..30.0).contains(&g),
        "gravity on a branch, declared {} m/s² on a main limb: {}",
        w.params.surface_g,
        g
    );
    // dig straight down, in fly mode too
    w.player.pitch = -1.5;
    let mut d = f;
    d.dig = true;
    let before = w.stats.edits;
    let (aim, cell) = {
        let mut fq = w.field();
        (
            w.player
                .trace(
                    &mut fq,
                    0.04,
                    0.05 / w.params.r_meters,
                    0.1 / w.params.r_meters,
                )
                .expect("ground below")
                .0,
            w.player.cell,
        )
    };
    run(&mut w, 5, d);
    assert!(w.stats.edits > before, "digging while walking");
    // each scoop is a ball whose cap takes the surface where you aim
    let op = *w.edits().ops.last().unwrap();
    assert!(
        matches!(op.shape, crate::edits::Shape::Ball) && op.mode == EditMode::Dig,
        "{op:?}"
    );
    assert!(
        w.field().at(cell, &aim) > 0.0,
        "the aimed-at surface should be dug away"
    );
    let mut fly = f;
    fly.player.toggle_fly = true;
    run(&mut w, 1, fly);
    assert_eq!(w.player.mode, crate::player::Mode::Fly);
    let mid = w.stats.edits;
    run(&mut w, 5, d);
    assert!(w.stats.edits > mid, "digging while flying");
    let bytes = w.save();
    let n = w.edits().len();
    let mut w2 = World::new(params());
    assert_eq!(w2.load(&bytes), Ok(Loaded::Whole));
    assert_eq!(w2.edits().len(), n);
}

/// F1: `surface_g` is read live at query time — changing it doubles the felt
/// pull on the next update, with no regeneration.
#[test]
fn surface_g_reads_live_without_regenerating() {
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| w.player.grounded);
    assert!(w.player.grounded, "{:?}", w.stats);
    let before = w.player.gravity_ms2;
    assert!((8.0..30.0).contains(&before), "gravity {before}");
    w.set_param("surface_g", 2.0 * 9.8);
    run(&mut w, 1, f);
    let after = w.player.gravity_ms2;
    assert!(
        (after - 2.0 * before).abs() < 0.05 * after,
        "surface_g did not apply live: {before} -> {after}"
    );
}

#[test]
fn brush_outline_marks_the_next_scoop() {
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| {
        w.player.grounded && w.stats.voxel_nodes > 0
    });
    w.player.pitch = -1.5;
    let r_m = w.params.r_meters;
    let (c, rad) = w.brush_camera(1.0).expect("ground in reach");
    assert!((rad * r_m - w.dig_radius_m(1.0)).abs() < 1e-6);
    // the aimed-at surface point is the scoop's bite inside its ball
    let mut fq = w.field();
    let (q, _) = w
        .player
        .trace(&mut fq, 40.0 / r_m, 0.05 / r_m, 0.1 / r_m)
        .unwrap();
    let qc = w.view().apply(&q);
    let inside = (rad - hdist(&hnorm(&c), &hnorm(&qc))) * r_m;
    assert!((inside - SCULPT_BITE_M).abs() < 0.1, "bite {inside} m");
}

/// The hand digs on the tick: as often whatever the frame rate, and a press that begins
/// and ends between two ticks still counts.
#[test]
fn digging_does_not_depend_on_the_frame_rate() {
    use super::creatures::tests::small_branch;
    let mut w = small_branch(40.0);
    w.player.pitch = -1.4;
    let dig = FrameInput {
        brush_scale: 1.0,
        dig: true,
        ..Default::default()
    };
    let scoops = [20.0, 60.0, 144.0].map(|fps| {
        let before = w.edits().len();
        let ticks = w.engine_tick() + 60;
        while w.engine_tick() < ticks {
            w.update(1.0 / fps, &dig);
            w.sync_streamer();
        }
        // let go for as long as a scoop takes
        for _ in 0..10 {
            w.update(TICK_S, &FrameInput::default());
        }
        w.edits().len() - before
    });
    assert_eq!(scoops, [12, 12, 12], "scoops in a second");
    let before = w.edits().len();
    w.update(TICK_S / 10.0, &dig);
    for _ in 0..10 {
        w.update(TICK_S, &FrameInput::default());
    }
    assert_eq!(w.edits().len(), before + 1, "a short press");
}

/// A branch 45 m thick, hovering over it and looking down, with time to load.
fn over_a_branch() -> World {
    let mut w = super::creatures::tests::small_branch(45.0);
    w.free_building = true;
    let mut fly = FrameInput::default();
    fly.player.toggle_fly = true;
    run(&mut w, 1, fly);
    w.player.pitch = -1.5;
    w
}

/// Hold dig until it reaches the heartwood; the ticks between scoops, by what they
/// were taken from.
fn dig_to_the_heart(brush: f64) -> (World, [Vec<u64>; materials::ALL.len()]) {
    let mut w = over_a_branch();
    let dig = FrameInput {
        brush_scale: brush,
        dig: true,
        ..Default::default()
    };
    let mut took: [Vec<u64>; materials::ALL.len()] = Default::default();
    let mut last: Option<(u64, materials::Id)> = None;
    for _ in 0..3000 {
        let before = w.items.unpaid() + w.edits().len();
        let aimed = w.aimed_material();
        w.update(TICK_S, &dig);
        if w.items.unpaid() + w.edits().len() > before {
            let now = w.engine_tick();
            if let Some((t, m)) = last {
                took[m].push(now - t);
            }
            last = aimed.map(|m| (now, m));
            if took[materials::HEARTWOOD].len() > 5 {
                break;
            }
        }
        w.sync_streamer();
    }
    (w, took)
}

/// Heartwood takes 2.4 times as long as wood, with the narrowest brush and the widest,
/// and no scoop of any of them is for nothing.
#[test]
fn hard_wood_takes_longer() {
    for brush in [0.3, 1.0, 8.0] {
        let (w, took) = dig_to_the_heart(brush);
        for (id, t) in took.iter().enumerate() {
            let want = materials::ALL[id].ticks;
            assert!(t.iter().all(|&t| t == want), "brush {brush}: {took:?}");
        }
        for id in [materials::BARK, materials::WOOD, materials::HEARTWOOD] {
            assert!(took[id].len() > 3, "brush {brush}: {took:?}");
            assert!(
                everywhere(&w)[id] > 100_000,
                "brush {brush}: {:?}",
                everywhere(&w)
            );
        }
        assert_eq!(everywhere(&w)[materials::PACKED], 0);
    }
}

/// What you dug out is in the save, even when you save at once; loading gives nothing
/// more; and with the holes it goes too.
#[test]
fn what_you_gathered_is_saved() {
    let mut w = over_a_branch();
    let dig = FrameInput {
        brush_scale: 1.0,
        dig: true,
        ..Default::default()
    };
    run(&mut w, 30, dig);
    let bytes = w.save();
    let have = everywhere(&w);
    assert!(have[materials::BARK] > 5_000_000, "{have:?}");
    let told: u64 = w
        .drain_events()
        .iter()
        .map(|e| match e {
            Event::Gathered { cm3, .. } => *cm3,
            _ => 0,
        })
        .sum();
    assert_eq!(
        told,
        have.iter().sum::<u64>(),
        "every event, and only those"
    );
    // dying costs nothing until there is a satchel to drop
    w.engine.queue.push(Command::Damage {
        e: w.engine.body,
        amount: 1e6,
    });
    run(&mut w, 5, FrameInput::default());
    assert!(w.is_dead());
    w.come_back();
    assert_eq!(everywhere(&w), have);

    let mut v = World::new(params());
    assert_eq!(v.load(&bytes), Ok(Loaded::Whole));
    assert_eq!(everywhere(&v), have);
    v.sync_streamer();
    run(&mut v, 30, FrameInput::default());
    v.sync_streamer();
    assert_eq!(everywhere(&v), have, "loading gives nothing");
    assert_eq!(v.save(), v.save());
    v.clear_edits();
    assert_eq!(everywhere(&v), Tally::default());
    v.sync_streamer();
    assert_eq!(everywhere(&v), Tally::default());
}

/// New rules or voxels right after digging, before the streamer got to it: the holes
/// stay, so what was in them is still yours.
#[test]
fn regenerating_costs_no_wood() {
    let dig = FrameInput {
        brush_scale: 4.0,
        dig: true,
        ..Default::default()
    };
    let have = [false, true].map(|again| {
        let mut w = over_a_branch();
        for _ in 0..30 {
            w.update(TICK_S, &dig);
        }
        assert!(w.items.unpaid() > 0);
        if again {
            w.params.voxel_m = 2.0;
            w.regenerate();
        }
        for _ in 0..8 {
            w.sync_streamer();
        }
        assert_eq!(w.items.unpaid(), 0);
        (w.edits().len(), everywhere(&w))
    });
    assert!(have[0].1.iter().sum::<u64>() > 5_000_000, "{have:?}");
    assert_eq!(have[0], have[1]);
}

/// A streamer that can't keep up slows the digging down: what is still to do, and with
/// it the wait for a save, doesn't grow without end.
#[test]
fn digging_waits_for_a_slow_streamer() {
    let mut w = over_a_branch();
    let dig = FrameInput {
        brush_scale: 8.0,
        dig: true,
        ..Default::default()
    };
    // ten seconds in the blink of an eye
    for _ in 0..600 {
        w.update(TICK_S, &dig);
        assert!(
            w.items.unpaid() <= MOST_UNPAID,
            "{} behind",
            w.items.unpaid()
        );
    }
    let edits = w.edits().len();
    assert!(edits >= MOST_UNPAID);
    for _ in 0..8 {
        w.sync_streamer();
    }
    for _ in 0..10 {
        w.update(TICK_S, &dig);
    }
    assert!(w.edits().len() > edits, "and then goes on");
}

#[test]
fn holding_dig_keeps_digging_deeper() {
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| {
        w.player.grounded && w.stats.voxel_nodes > 0
    });
    assert!(w.player.grounded);
    // you still slide from the landing, and flying would keep that
    run(&mut w, 60, f);
    // hover where you stand, looking straight down, and hold dig
    let mut fly = f;
    fly.player.toggle_fly = true;
    run(&mut w, 1, fly);
    w.player.pitch = -1.5;
    let mut d = f;
    d.dig = true;
    // the surface below keeps giving way while the button is held
    let mut depths = vec![];
    for _ in 0..8 {
        for _ in 0..5 {
            run(&mut w, 1, d);
            w.sync_streamer(); // or digging waits for it
        }
        let mut fq = w.field();
        depths.push(
            w.player
                .trace(
                    &mut fq,
                    0.05,
                    0.05 / w.params.r_meters,
                    0.1 / w.params.r_meters,
                )
                .map(|h| h.1 * w.params.r_meters)
                .unwrap_or(f64::INFINITY),
        );
    }
    for pair in depths.windows(2) {
        assert!(
            pair[1] > pair[0] + 0.1,
            "each moment of digging should reach deeper: {depths:?}"
        );
    }
}

#[test]
fn third_person_camera_sits_behind_you_outside_the_terrain() {
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| w.player.grounded);
    run(&mut w, 120, f); // let the landing settle
                         // standing still: gravity is down on screen and nothing calls for the vignette
    let (g, gm) = w.gravity_camera();
    assert!(gm > 1.0 && g[1] < -0.8, "gravity in camera: {g:?} {gm}");
    assert!(
        w.comfort_motion() < 0.05,
        "vignette while standing: {}",
        w.comfort_motion()
    );
    w.third_person = true;
    run(&mut w, 120, f);
    let r_m = w.params.r_meters;
    let cam = w.view().linv().col(3);
    let d = hdist(&cam, &w.player.pos()) * r_m;
    assert!(
        d > CAM_MIN_M && d < CAM_DISTANCE_M + CAM_PIVOT_M + 0.1,
        "camera {d} m from you"
    );
    let back = w.player.to_local(&toward(&w.player.pos(), &cam));
    assert!(back[2] > 0.5, "camera should be behind you: {back:?}");
    let clearance = w.field().at(w.player.cell, &cam) * r_m;
    assert!(
        clearance > CAM_PAD_M * 0.5,
        "camera {clearance} m from terrain"
    );
    assert_eq!(w.avatar().is_some(), d > AVATAR_HIDE_M);
    // back to first person: the camera is at your eyes again
    w.third_person = false;
    run(&mut w, 1, f);
    assert!(w.camera.frame.pos().dist(&w.shown.pos()) * w.params.r_meters < 1e-3);
}

#[test]
fn standing_player_up_follows_gravity_while_looking_down() {
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| w.player.grounded);
    assert!(w.player.grounded);
    let mut look = f;
    look.player.pitch = -0.02;
    run(&mut w, 60, look);
    let (cell, p) = (w.player.cell, w.player.pos());
    let g = w.field().gravity(cell, &p);
    let gl = w.player.to_local(&g);
    let gn = (gl[0] * gl[0] + gl[1] * gl[1] + gl[2] * gl[2]).sqrt();
    assert!(-gl[1] / gn > 0.99, "body up is not against gravity: {gl:?}");
    let (_, n) = w.surface_normal_local();
    assert!(n[1] > 0.5, "standing on a wall: {n:?}");
    let r_m = w.params.r_meters;
    let mut fr = w.field();
    let hit = w.player.trace(&mut fr, 50.0 / r_m, 0.05 / r_m, 0.1 / r_m);
    assert!(
        hit.map(|h| h.1 * r_m < 5.0).unwrap_or(false),
        "looking down should hit the ground within a few meters: {:?}",
        hit.map(|h| h.1 * r_m)
    );
}

/// T3: a probe over the generated world agrees with `Player::trace`, and
/// terrain the streamer has not sent answers `NotLoaded`, never `Miss`.
#[test]
fn probes_agree_with_player_trace_and_unknown_is_not_loaded() {
    use h3_engine::query::Probe;
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| w.player.grounded);
    assert!(w.player.grounded, "{:?}", w.stats);
    // look straight down, as the dig probe does
    w.player.pitch = -1.5;
    let r_m = w.params.r_meters;
    let range = 40.0 / r_m;
    let mut fq = w.field();
    let (tp, td) = w
        .player
        .trace(&mut fq, range, 0.05 / r_m, 0.1 / r_m)
        .expect("ground below");
    let q = w.query();
    let at = Position::new(w.player.cell, w.player.pos());
    let v = snorm(&w.player.to_world(w.player.cam_forward()));
    let b = complete_basis(&at.p, &[]);
    let dir = [mdot(&v, &b[0]), mdot(&v, &b[1]), mdot(&v, &b[2])];
    match q.probe(at, dir, range) {
        Probe::Hit {
            point,
            dist,
            material,
            ..
        } => {
            assert_eq!(material, 0);
            // the trace stops at its epsilon contour and steps no finer
            // than 0.1 m; the probe bisects the crossing. The two agree
            // to well under half a metre.
            assert!((dist - td).abs() < 0.5 / r_m, "probe {dist} vs trace {td}");
            assert!(
                point.dist(&Position::new(w.player.cell, tp)) < 0.5 / r_m,
                "hit points drifted apart: {point:?} vs {tp:?}"
            );
        }
        other => panic!("expected a hit below the player, got {other:?}"),
    }
    // Beyond every streamed field: unknown, not empty. Chart coordinates
    // are f64, so ~700 R is as far as they reach — the plan's 10 000 R is
    // past even that — and either way, outside the snapshot is NotLoaded.
    let far = Position::new(Cell::new(0, 0, 1000), to_h(0.5, 0.5, 1.5));
    assert_eq!(q.probe(far, [0.0, 0.0, -1.0], 1.0), Probe::NotLoaded);
}

/// T4: queued commands apply at the tick boundary in the fixed order,
/// each with its observable effect on the world.
#[test]
fn queued_commands_apply_at_tick_boundaries_in_order() {
    use h3_engine::events::Event;
    let mut w = World::new(params());
    let f = FrameInput {
        brush_scale: 1.0,
        ..Default::default()
    };
    run_until(&mut w, f, 60, |w| w.player.grounded);
    assert!(w.player.grounded, "{:?}", w.stats);
    // burn the first tick's interest burst so later assertions are clean
    w.drain_events();
    let before = w.edits().len();
    let at = Position::new(w.player.cell, w.player.pos());
    // pushed in the wrong order on purpose: the queue sorts them
    w.enqueue(Command::SetParam {
        name: "surface_g".into(),
        value: 12.0,
    });
    w.enqueue(Command::Dig { at, radius: 0.01 });
    w.enqueue(Command::Spawn { kind: 99, at });
    // one slow frame: two ticks due, the queue flushes on the first
    w.update(2.0 / 60.0, &f);
    // the dig went through the same edit path as the dig button
    assert_eq!(w.edits().len(), before + 1, "the queued dig did not apply");
    let ev = w.drain_events();
    assert!(
        ev.iter().any(|e| matches!(e, Event::TerrainChanged { .. })),
        "no TerrainChanged for the dig: {ev:?}"
    );
    // the spawn made an entity of its kind, and reported it
    let mut spawned = None;
    w.engine.store.each(&mut |e| {
        if w.engine.store.kind(e) == Some(99) {
            spawned = Some(e);
        }
    });
    let e = spawned.expect("no entity of kind 99");
    assert!(
        ev.contains(&Event::Spawned { e }),
        "spawn not reported: {ev:?}"
    );
    // damage drops health, and the killing blow is reported once
    w.enqueue(Command::Damage { e, amount: 60.0 });
    w.update(1.0 / 60.0, &f);
    assert_eq!(w.engine.store.health(e), Some(40.0));
    w.enqueue(Command::Damage { e, amount: 40.0 });
    w.update(1.0 / 60.0, &f);
    let ev = w.drain_events();
    assert!(
        ev.contains(&Event::Died { e }),
        "death not reported: {ev:?}"
    );
    assert!(w.engine.store.health(e).is_none());
    // SetParam reached the params; the sent_params check flows it on
    assert_eq!(w.params.surface_g, 12.0);
}

/// F3: the body is entity 1 and the camera entity 0, and `nearby` finds
/// each of them at its own position.
#[test]
fn nearby_finds_body_and_camera() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    let at = Position::new(w.player.cell, w.player.pos());
    let near = w.nearby(&at, 1.0);
    assert!(
        near.contains(&w.engine.body),
        "the body is not in its own nearby: {near:?}"
    );
    assert_eq!(w.engine.store.kind(w.engine.body), Some(KIND_BODY));
    // the camera rides on the body, and its own position finds it too
    let cat = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
    let near = w.nearby(&cat, 1.0);
    assert!(
        near.contains(&w.engine.camera),
        "the camera is not in its own nearby: {near:?}"
    );
    assert_eq!(w.engine.store.kind(w.engine.camera), Some(KIND_CAMERA));
}

/// F3: the camera entity has no health, so no damage ever touches it —
/// not even a killing blow — and it stays the render anchor.
#[test]
fn camera_is_unkillable() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    w.drain_events();
    let cam = w.engine.camera;
    w.enqueue(Command::Damage {
        e: cam,
        amount: 1000.0,
    });
    w.update(1.0 / 60.0, &f);
    assert_eq!(w.engine.store.health(cam), None, "the camera took damage");
    assert!(
        !w.drain_events()
            .iter()
            .any(|e| matches!(e, Event::Died { .. })),
        "the camera died"
    );
    // the view still comes from the camera's frame
    assert_eq!(w.render_cell(), w.camera.frame.cell);
}

/// F3: death keeps rendering. The camera spectates the death point — the
/// view drifts every frame and stays finite, the render cell stays valid,
/// the snapshot keeps its fields (the streamer follows the camera), and
/// the avatar hides.
#[test]
fn death_keeps_rendering() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    // draw the avatar first, so hiding it means something
    w.third_person = true;
    w.camera.boom = CAM_DISTANCE_M / w.params.r_meters;
    assert!(
        w.avatar().is_some(),
        "the avatar should draw in third person"
    );
    let body = w.engine.body;
    let cell = w.render_cell();
    w.drain_events();
    w.enqueue(Command::Damage {
        e: body,
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &f);
    assert!(
        matches!(w.life, Life::Dead { .. }),
        "the body did not die: {:?}",
        w.life
    );
    assert!(w.avatar().is_none(), "the dead body still draws its avatar");
    let mut prev = w.view();
    for _ in 0..30 {
        run(&mut w, 1, f);
        let v = w.view();
        assert!(
            v.0.iter().all(|x| x.is_finite()),
            "the spectate view went non-finite: {v:?}"
        );
        assert_ne!(v, prev, "the spectate view did not drift");
        prev = v;
        assert_eq!(w.render_cell(), w.camera.frame.cell);
    }
    // the streamer follows the camera: the death point's field is still
    // there, and the snapshot holds fields
    assert!(
        w.snap.fields.contains_key(&cell),
        "the snapshot lost the death point's field"
    );
    assert!(!w.snap.fields.is_empty(), "the snapshot holds no fields");
}

/// F3: the death timer brings the body back — a fresh handle, the old one
/// dead — and the camera snaps to it in the same frame, no easing.
#[test]
fn respawn_snaps_camera() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    w.third_person = true;
    w.camera.boom = CAM_DISTANCE_M / w.params.r_meters;
    // die far from the spawn chain, so the snap is unmistakable
    let d = 200.0 / w.params.r_meters;
    let dir = snorm(&tangent_at(&w.player.pos(), &[0.0, 1.0, 0.0, 0.0]));
    let q = lin(&w.player.pos(), d.cosh(), &dir, d.sinh());
    let mut at = Position::new(w.player.cell, q);
    at.rechart();
    w.teleport_to(at);
    w.drain_events();
    let old = w.engine.body;
    w.enqueue(Command::Damage {
        e: old,
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &f);
    assert!(matches!(w.life, Life::Dead { .. }));
    let death_at = match w.life {
        Life::Dead { at, .. } => at,
        Life::Alive => unreachable!(),
    };
    // past RESPAWN_DELAY_S of engine ticks the body respawns on its own
    let due = w.engine_tick() + (RESPAWN_DELAY_S / TICK_S).ceil() as u64;
    run_until(&mut w, f, 60, |w| w.engine_tick() > due);
    assert!(!w.is_dead(), "the body did not respawn");
    assert_ne!(w.engine.body, old, "the respawn reused the old handle");
    assert!(!w.engine.store.alive(old), "the old handle is still alive");
    // the snap is exact, not eased: in the same frame the camera sits at
    // the third-person boom pose around the new body
    let r_m = w.params.r_meters;
    let d = w
        .camera
        .frame
        .pos()
        .dist(&Position::new(w.player.cell, w.player.pos()))
        * r_m;
    assert!(
        d > CAM_MIN_M && d < CAM_DISTANCE_M + CAM_PIVOT_M + 0.1,
        "the camera did not snap to the body: {d:.2} m"
    );
    // and it left the death point behind, not drifted near it
    let dd = w.camera.frame.pos().dist(&death_at) * r_m;
    assert!(
        dd > 50.0,
        "the camera is still at the death point: {dd:.1} m"
    );
    // first person: the snap puts the camera on the body's eyes (0.1 m)
    // in the same frame — no easing
    w.third_person = false;
    w.enqueue(Command::Damage {
        e: w.engine.body,
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &f);
    assert!(matches!(w.life, Life::Dead { .. }));
    w.update(
        1.0 / 60.0,
        &FrameInput {
            respawn: true,
            ..Default::default()
        },
    );
    assert!(!w.is_dead(), "the respawn key did not bring the body back");
    let d = w
        .camera
        .frame
        .pos()
        .dist(&Position::new(w.player.cell, w.player.pos()))
        * r_m;
    assert!(d < 0.1, "the first-person snap is {d:.2} m off the body");
}

/// F3: after a respawn the old body handle is stale — damage through it is
/// inert — and the fresh handle takes the hits.
#[test]
fn stale_body_handle_is_inert() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    let old = w.engine.body;
    w.enqueue(Command::Damage {
        e: old,
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &f);
    assert!(w.is_dead(), "the body did not die");
    // the respawn key brings a fresh body back
    w.update(
        1.0 / 60.0,
        &FrameInput {
            respawn: true,
            ..Default::default()
        },
    );
    assert!(!w.is_dead(), "the respawn key did not bring the body back");
    assert_ne!(w.engine.body, old, "the respawn reused the old handle");
    // damage through the stale handle: inert, the new body untouched —
    // and the fresh body activates on the same pass
    w.drain_events();
    w.enqueue(Command::Damage {
        e: old,
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &f);
    assert!(!w.is_dead(), "the stale handle killed the new body");
    assert_eq!(
        w.engine.store.health(w.engine.body),
        Some(h3_engine::entities::SPAWN_HEALTH)
    );
    // the fresh handle kills
    w.enqueue(Command::Damage {
        e: w.engine.body,
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &f);
    assert!(w.is_dead(), "the fresh handle did not kill");
}

/// A world whose body has landed on a field that stops changing.
///
/// Both runs must begin from one settled world, on a field that stops
/// changing. Two things couple the field to the wall clock: the drop to
/// the ground, during which each frame's physics collides against the
/// snapshot from the last sync, and the streamer's solid generation,
/// which is capped per step — so the indexed solids (and with them the
/// collision field and the gravity sources) at the moment of landing
/// depend on how loaded the machine is, enough to straddle the digest's
/// 1 mm quantisation step on a slope that never quite stops sliding.
/// So freeze the body at the spawn (time scale 0) and stream until every
/// candidate solid is generated and indexed: the fall below covers only
/// 0.025 R, well inside the distance that would re-cast the candidates,
/// so it lands on that one static field, at a deterministic tick. The
/// scenario is then the only frame-rate variable. Every frame ends with
/// the scenario runner's streamer sync, so the field is rebuilt from the
/// body's position, not the streamer's wall-clock: two runs of one script
/// agree. The scenario is inert to the one-tick lag a frame rate adds
/// between noticing a queued command and its due tick applying it — the
/// spawn is static, the damage a fixed amount, the dig a 1 cm scoop —
/// and the field is static while the body slides, so identical substeps
/// give an identical hash.
fn settled() -> World {
    let mut w = World::new(params());
    let f = FrameInput::default();
    // Freeze at the spawn and stream the field to a complete, static
    // state before the body moves.
    w.time_scale = 0.0;
    // other tests share the computer: this only ends what would never end
    let t0 = Instant::now();
    while !(w.stats.candidates > 0 && w.stats.solids >= w.stats.candidates)
        && t0.elapsed() < Duration::from_secs(90)
    {
        w.update(1.0 / 60.0, &f);
        w.sync_streamer();
        upload_all(&mut w);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        w.stats.candidates > 0 && w.stats.solids >= w.stats.candidates,
        "the field never finished streaming: {:?}",
        w.stats
    );
    // Release the fall onto the static field; it is tick-driven, so the
    // landing is deterministic.
    w.time_scale = 1.0;
    let mut frames = 0;
    while !w.player.grounded && frames < 7200 {
        w.update(1.0 / 60.0, &f);
        w.sync_streamer();
        frames += 1;
    }
    assert!(w.player.grounded, "the body never settled: {:?}", w.stats);
    w
}

/// F4: the same scripted scenario — a spawn, a damage and a dig, each
/// keyed on engine ticks — fingerprints the same at frame dt 1/30 (two
/// ticks per frame) and 1/120 (one tick every two frames): commands fire
/// on engine ticks, physics advances in fixed 1/120 s substeps, and the
/// streamer is synced after every frame, so the frame rate only changes
/// how many ticks a frame carries, not what the ticks do.
#[test]
fn scenario_fingerprint_is_frame_rate_independent() {
    fn scenario(dt: f64) -> (u64, u64, Vec<Position>) {
        let mut w = settled();
        let f = FrameInput::default();
        let base = w.engine_tick();
        let mut spawned = false;
        let mut damaged = false;
        let mut dug = false;
        for _ in 0..20000 {
            let t = w.engine_tick();
            if t >= base + 30 && !spawned {
                let at = Position::new(w.player.cell, w.player.pos());
                w.enqueue(Command::Spawn { kind: 99, at });
                spawned = true;
            }
            if t >= base + 60 && !damaged {
                w.enqueue(Command::Damage {
                    e: w.player_entity(),
                    amount: 5.0,
                });
                damaged = true;
            }
            if t >= base + 90 && !dug {
                let at = Position::new(w.player.cell, w.player.pos());
                w.enqueue(Command::Dig { at, radius: 0.01 });
                dug = true;
            }
            if t >= base + 400 {
                break;
            }
            w.update(dt, &f);
            w.sync_streamer();
        }
        assert_eq!(
            w.engine_tick(),
            base + 400,
            "the run did not reach the end tick"
        );
        // what was dug lies where you slid to, which is the same to less than a
        // millimetre, not to the last digit: it is compared below
        let (store, not) = (&w.engine.store, [KIND_CAMERA, items::KIND_ITEM]);
        let all = Replay::fingerprint_of(w.engine_tick(), store, |e| {
            store.kind(e).is_some_and(|k| !not.contains(&k))
        });
        let items = w.items().map(|i| i.frame.anchor.pos()).collect();
        (all, base, items)
    }
    let (slow, slow_base, a) = scenario(1.0 / 30.0);
    let (fast, fast_base, b) = scenario(1.0 / 120.0);
    // one of bark, and one of what is under it
    assert!(!a.is_empty(), "the dig left an item");
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        let apart = a.dist(b) * params().r_meters;
        assert!(apart < 0.01, "the item is {apart} m from where it was");
    }
    assert_eq!(
        slow_base, fast_base,
        "the two runs settled on different ticks"
    );
    assert_eq!(slow, fast, "the same scenario diverged across frame rates");
}

/// F4: `time 0` freezes the world — no ticks, the body does not move —
/// while the camera keeps its mode and still answers the mouse.
#[test]
fn time_zero_freezes_the_world_but_not_the_camera() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    assert_eq!(crate::console::run(&mut w, "time 0"), "time scale 0");
    let body = w.player.pos();
    let tick = w.engine_tick();
    let view_before = w.view();
    let mut look = f;
    look.player.yaw = 0.05;
    look.player.pitch = 0.02;
    run(&mut w, 60, look);
    assert_eq!(w.player.pos(), body, "the frozen body moved");
    assert_eq!(w.engine_tick(), tick, "the frozen world ticked");
    assert!(
        matches!(w.camera.mode, CamMode::Follow),
        "time 0 changed the camera mode: {:?}",
        w.camera.mode
    );
    assert_ne!(
        w.view(),
        view_before,
        "mouse look did not turn the frozen view"
    );
}

/// F4: at `time 0` the spectator still flies — the camera moves on the
/// real dt while the frozen body does not — and leaving snaps it back to
/// the body in the same frame, in Follow.
#[test]
fn time_zero_spectator_flies_and_lands() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    assert_eq!(crate::console::run(&mut w, "time 0"), "time scale 0");
    assert!(w.toggle_spectator(), "spectator should turn on");
    let body = w.player.pos();
    let tick = w.engine_tick();
    let before = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
    let mut fly = f;
    fly.player.forward = 1.0;
    run(&mut w, 60, fly);
    let after = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
    assert!(
        after.dist(&before) > 1.0 / w.params.r_meters,
        "the spectator camera did not fly: {}",
        after.dist(&before) * w.params.r_meters
    );
    assert_eq!(
        w.player.pos(),
        body,
        "the frozen body moved while spectating"
    );
    assert_eq!(
        w.engine_tick(),
        tick,
        "the frozen world ticked while spectating"
    );
    assert!(!w.toggle_spectator(), "spectator should turn off");
    // the camera is back at the body in the same frame, in Follow
    let cam = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
    assert!(
        cam.dist(&Position::new(w.player.cell, w.player.pos())) < 0.1 / w.params.r_meters,
        "leaving spectator did not land on the body"
    );
    assert!(
        matches!(w.camera.mode, CamMode::Follow),
        "leaving spectator gave {:?}",
        w.camera.mode
    );
}

/// F4: spectator survives death — leaving it then lands on the death
/// point in Spectate, not Follow.
#[test]
fn spectator_leaves_into_spectate_after_death() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    assert!(w.toggle_spectator(), "spectator should turn on");
    w.enqueue(Command::Damage {
        e: w.engine.body,
        amount: 1e9,
    });
    w.update(1.0 / 60.0, &f);
    assert!(
        matches!(w.life, Life::Dead { .. }),
        "the body did not die: {:?}",
        w.life
    );
    assert!(
        matches!(w.camera.mode, CamMode::Spectator { .. }),
        "death should not leave the spectator mode: {:?}",
        w.camera.mode
    );
    assert!(!w.toggle_spectator(), "spectator should turn off");
    match w.camera.mode {
        CamMode::Spectate { at } => {
            let cam = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
            assert!(
                cam.dist(&at) < 0.1 / w.params.r_meters,
                "leaving spectator after death did not land on the death point"
            );
        }
        ref m => panic!("leaving spectator after death gave {m:?}"),
    }
}

/// F4: the camera's follow lag eases in real time — `time 0.25` slows the
/// world, not the eyes: the lag converges in the same real time as at
/// `time 1`.
#[test]
fn camera_lag_converges_in_real_time_not_world_time() {
    let lag_angle = |scale: f64| {
        let mut w = World::new(params());
        let f = FrameInput::default();
        run_until(&mut w, f, 60, |w| w.player.grounded);
        w.third_person = true;
        // let the body's "up" settle against gravity, so the only turn
        // left is the lag set below
        run(&mut w, 120, f);
        w.camera.lag = rot([0.0, 1.0, 0.0], 1.0);
        w.time_scale = scale;
        // two real seconds of easing, at either time scale
        run(&mut w, 60, f);
        rot_axis_angle(&w.camera.lag).1
    };
    let slow = lag_angle(0.25);
    let fast = lag_angle(1.0);
    // two real seconds of easing: the lag must reach exp(-CAM_FOLLOW·2)
    // at either time scale — the world slows, the eyes do not
    let predicted = (-crate::camera::CAM_FOLLOW * 2.0).exp();
    assert!(
        (slow - predicted).abs() < 1e-3,
        "the lag at time 0.25 did not converge in two real seconds: {slow} vs {predicted}"
    );
    assert!(
        (fast - predicted).abs() < 1e-3,
        "the lag at time 1 did not converge in two real seconds: {fast} vs {predicted}"
    );
}

/// T4: moving the player across a cell boundary yields area events. The
/// camera rides on the body, so it moves with it — as a respawn snap does.
#[test]
fn crossing_a_cell_boundary_reports_area_changes() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    // burn the first tick's interest burst
    w.drain_events();
    // teleport two cells over, the way a respawn would move the entities
    let c = Cell::new(w.player.cell.i + 2, w.player.cell.j, w.player.cell.k);
    w.player.cell = c;
    w.player.frame.set_col(3, &to_h(0.5, 0.5, 1.5));
    let at = Position::new(w.player.cell, w.player.pos());
    w.engine.store.set_pos(w.engine.body, at);
    w.engine.spatial.move_to(w.engine.body, at);
    // the camera follows the body: move it too, as the respawn snap does
    w.camera.frame.cell = c;
    w.camera.frame.m.set_col(3, &to_h(0.5, 0.5, 1.5));
    let cat = Position::new(w.camera.frame.cell, w.camera.frame.m.col(3));
    w.engine.store.set_pos(w.engine.camera, cat);
    w.engine.spatial.move_to(w.engine.camera, cat);
    w.update(1.0 / 60.0, &f);
    let ev = w.drain_events();
    assert!(
        ev.iter().any(|e| matches!(e, Event::AreaLoaded { .. })),
        "no AreaLoaded: {ev:?}"
    );
    assert!(
        ev.iter().any(|e| matches!(e, Event::AreaUnloaded { .. })),
        "no AreaUnloaded: {ev:?}"
    );
    // and the next update, with the player still, churns nothing
    let ev = w.drain_events();
    assert!(
        ev.iter()
            .all(|e| matches!(e, Event::AreaLoaded { .. } | Event::AreaUnloaded { .. })),
        "unexpected events: {ev:?}"
    );
}
// ------------------------------------------------------------- F2 tests

/// Whether the cell containing the point `d` R from the player, along the
/// tangent at angle `th`, is in the player's interest region.
fn cell_at_is_loaded(w: &World, d: f64, th: f64) -> bool {
    let p0 = w.player.pos();
    let dir = snorm(&tangent_at(&p0, &[th.cos(), th.sin(), 0.0, 0.0]));
    let q = lin(&p0, d.cosh(), &dir, d.sinh());
    let mut at = Position::new(w.player.cell, q);
    at.rechart();
    w.engine.interest.contains(at.cell)
}

/// The first tangent angle (of 64 around the player's up) whose cell at
/// `d` R is in the player's interest region. Cells are large on the
/// hyperbolic plane, so only some directions qualify; the rest are the
/// material for `entity_in_an_unloaded_cell_is_dormant`.
fn loaded_direction_at(w: &World, d: f64) -> f64 {
    for i in 0..64 {
        let th = i as f64 * std::f64::consts::TAU / 64.0;
        if cell_at_is_loaded(w, d, th) {
            return th;
        }
    }
    panic!("no loaded direction at {d} R");
}

/// The first tangent angle whose cell at `d` R is *not* in the player's
/// interest region.
fn unloaded_direction_at(w: &World, d: f64) -> f64 {
    for i in 0..64 {
        let th = i as f64 * std::f64::consts::TAU / 64.0;
        if !cell_at_is_loaded(w, d, th) {
            return th;
        }
    }
    panic!("every direction at {d} R is loaded");
}

/// Spawn a `kind` entity `d` R from the player along the tangent at angle
/// `th`, run one tick (so the spawn and the activation pass both run), and
/// return its handle.
fn spawn_at(w: &mut World, f: &FrameInput, kind: u32, d: f64, th: f64) -> Entity {
    let p0 = w.player.pos();
    let dir = snorm(&tangent_at(&p0, &[th.cos(), th.sin(), 0.0, 0.0]));
    let q = lin(&p0, d.cosh(), &dir, d.sinh());
    let mut at = Position::new(w.player.cell, q);
    at.rechart();
    w.enqueue(Command::Spawn { kind, at });
    w.update(1.0 / 60.0, f);
    let mut found = None;
    w.engine.store.each(&mut |x| {
        if w.engine.store.kind(x) == Some(kind) {
            found = Some(x);
        }
    });
    found.expect("no entity of that kind")
}

/// The distance (R) from entity `e` to the player, measured at the player's
/// current position — the anchor `update_active` decides with.
fn dist_to_player(w: &World, e: Entity) -> f64 {
    w.engine
        .store
        .pos(e)
        .unwrap()
        .dist(&Position::new(w.player.cell, w.player.pos()))
}

/// F2: an entity spawned 1 R away is active after one `update`, and its
/// cell is in the interest set.
#[test]
fn entity_spawned_one_radius_away_is_active() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    w.drain_events();
    let th = loaded_direction_at(&w, 1.0);
    let e = spawn_at(&mut w, &f, 9, 1.0, th);
    assert!(
        w.engine.store.is_active(e),
        "an entity 1 R away should be active"
    );
    // its cell is in the interest set: an active entity holds its own
    let pos = w.engine.store.pos(e).unwrap();
    let (cell, _) = locate(pos.cell, &pos.p);
    assert!(w.engine.interest.contains(cell));
    // and the activation was reported
    let ev = w.drain_events();
    assert!(ev.contains(&Event::Activated { e }), "no Activated: {ev:?}");
}

/// F2: an entity spawned 3 R away is dormant: nothing around it loads, its
/// position does not change over 60 ticks, and it never activates by itself.
#[test]
fn entity_spawned_three_radii_away_is_dormant() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    w.drain_events();
    let e = spawn_at(&mut w, &f, 9, 3.0, 0.7);
    assert!(
        !w.engine.store.is_active(e),
        "an entity 3 R away should be dormant"
    );
    let pos = w.engine.store.pos(e).unwrap();
    let (cell, _) = locate(pos.cell, &pos.p);
    // no `AreaLoaded` for its surroundings: not on the spawn tick ...
    for ev in w.drain_events() {
        if let Event::AreaLoaded { cell: c } = ev {
            assert_ne!(c, cell, "loaded around a dormant entity");
        }
    }
    // ... and not over 60 ticks: the position does not change (no system
    // moves a dormant entity), and it does not activate.
    for _ in 0..60 {
        w.update(1.0 / 60.0, &f);
        for ev in w.drain_events() {
            if let Event::AreaLoaded { cell: c } = ev {
                assert_ne!(c, cell, "loaded around a dormant entity");
            }
        }
    }
    assert!(!w.engine.store.is_active(e), "activated by itself");
    let pos1 = w.engine.store.pos(e).unwrap();
    assert!(
        pos.dist(&pos1) < 1e-6,
        "a dormant entity moved: {pos:?} -> {pos1:?}"
    );
    assert!(!w.engine.interest.contains(cell), "its cell was loaded");
}

/// F2: walking the body toward a dormant entity activates it at ≤ 2 R (an
/// `Activated` event).
#[test]
fn walking_toward_activates_a_dormant_entity() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    w.drain_events();
    let e = spawn_at(&mut w, &f, 9, 3.0, 0.7);
    assert!(!w.engine.store.is_active(e));
    w.drain_events();
    // Walk the body toward it along the geodesic, teleporting in 0.1 R
    // steps and syncing the streamer each step (the harness's teleport
    // pattern). The decision anchor is the player position before the
    // tick's physics, so measure the distance before each `update`.
    let target = w.engine.store.pos(e).unwrap();
    let back = snorm(&toward(&target.p, &w.player.pos()));
    let mut activated_at = None;
    for step in 1..=28 {
        let remain = 3.0 - 0.1 * step as f64; // 2.9 .. 0.2
        let q = lin(&target.p, remain.cosh(), &back, remain.sinh());
        let mut at = Position::new(target.cell, q);
        at.rechart();
        w.teleport_to(at);
        w.sync_streamer();
        let d_before = dist_to_player(&w, e);
        w.update(1.0 / 60.0, &f);
        let ev = w.drain_events();
        if ev.contains(&Event::Activated { e }) {
            activated_at = Some(d_before);
            break;
        }
    }
    let d = activated_at.expect("walking to 0.2 R never activated it");
    assert!(d <= ACTIVE_RADIUS, "activated at {d} R, past ACTIVE_RADIUS");
}

/// F2: walking away keeps an active entity active until > 2.2 R, then
/// `Dormant` — and no flapping: oscillating ±0.05 R around 2.1 R emits no
/// activation events at all.
#[test]
fn walking_away_keeps_active_until_dormant_radius() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    w.drain_events();
    // spawn 0.5 R away in a loaded direction: active at once
    let th = loaded_direction_at(&w, 0.5);
    let e = spawn_at(&mut w, &f, 9, 0.5, th);
    assert!(w.engine.store.is_active(e));
    w.drain_events();
    let target = w.engine.store.pos(e).unwrap();
    let back = snorm(&toward(&target.p, &w.player.pos()));
    let walk = |w: &mut World, remain: f64| {
        let q = lin(&target.p, remain.cosh(), &back, remain.sinh());
        let mut at = Position::new(target.cell, q);
        at.rechart();
        w.teleport_to(at);
        w.sync_streamer();
    };
    // walk out to 2.1 R: the entity stays active the whole way — its cell
    // stays loaded because it holds its own cell, even after the player's
    // own region leaves it behind
    for step in 1..=16 {
        let remain = 0.5 + 0.1 * step as f64; // 0.6 .. 2.1
        walk(&mut w, remain);
        w.update(1.0 / 60.0, &f);
        let ev = w.drain_events();
        assert!(
            !ev.contains(&Event::Dormant { e }),
            "went dormant at {remain} R, inside DORMANT_RADIUS: {ev:?}"
        );
        assert!(w.engine.store.is_active(e), "not active at {remain} R");
    }
    // oscillate ±0.05 R around 2.1 R: no activation events, still active
    for &off in &[-0.05f64, 0.05, -0.05, 0.05, -0.05] {
        let remain = 2.1 + off;
        walk(&mut w, remain);
        w.update(1.0 / 60.0, &f);
        let ev = w.drain_events();
        assert!(
            ev.iter()
                .all(|ev| !matches!(ev, Event::Activated { .. } | Event::Dormant { .. })),
            "flapped at {remain} R: {ev:?}"
        );
        assert!(
            w.engine.store.is_active(e),
            "not active while oscillating at {remain} R"
        );
    }
    // now walk past 2.2 R: dormant, and only there
    let mut dormant_at = None;
    for step in 1..=8 {
        let remain = 2.15 + 0.1 * step as f64; // 2.25 .. 2.95
        walk(&mut w, remain);
        let d_before = dist_to_player(&w, e);
        w.update(1.0 / 60.0, &f);
        let ev = w.drain_events();
        if ev.contains(&Event::Dormant { e }) {
            dormant_at = Some(d_before);
            break;
        }
        assert!(w.engine.store.is_active(e), "not active at {remain} R");
    }
    let d = dormant_at.expect("walking away never went dormant");
    assert!(
        d > DORMANT_RADIUS,
        "went dormant at {d} R, inside DORMANT_RADIUS"
    );
}

/// F2: an entity at 1 R in a cell that is *not* loaded is dormant — the
/// distance rule alone does not activate it. (The plan's "shrink
/// `SNAP_FIELD_RADIUS`" made concrete: `loaded` reads the interest set, so
/// a direction whose cell at 1 R is outside the player's region is enough.)
#[test]
fn entity_in_an_unloaded_cell_is_dormant() {
    let mut w = World::new(params());
    let f = FrameInput::default();
    run_until(&mut w, f, 60, |w| w.player.grounded);
    w.drain_events();
    let th = unloaded_direction_at(&w, 1.0);
    let e = spawn_at(&mut w, &f, 9, 1.0, th);
    assert!(
        !w.engine.store.is_active(e),
        "an entity at 1 R in an unloaded cell went active"
    );
    // and it stays dormant: 60 ticks change nothing
    let p0 = w.engine.store.pos(e).unwrap();
    for _ in 0..60 {
        w.update(1.0 / 60.0, &f);
    }
    w.drain_events();
    assert!(!w.engine.store.is_active(e), "activated by itself");
    let p1 = w.engine.store.pos(e).unwrap();
    assert!(p0.dist(&p1) < 1e-6, "a dormant entity moved");
}

/// Walks for `ticks` ticks at `fps`, jumping once; returns the world.
fn walk(fps: f64, ticks: u64) -> World {
    let mut w = settled();
    let end = w.engine_tick() + ticks;
    let mut f = FrameInput::default();
    f.player.forward = 1.0;
    f.player.jump = true;
    while w.engine_tick() < end {
        // the last frame may not carry more ticks than are left
        let left = (end - w.engine_tick()) as f64 * TICK_S - w.engine.clock.phase() * TICK_S;
        w.update((1.0 / fps).min(left + 1e-9), &f);
        f.player.jump = false;
        w.sync_streamer();
    }
    assert_eq!(w.engine_tick(), end);
    w
}

/// M3 T2: what the body does doesn't depend on the frame rate, to the last bit.
#[test]
fn walking_is_the_same_at_every_frame_rate() {
    let runs: Vec<World> = std::thread::scope(|s| {
        let runs = [30.0, 60.0, 144.0].map(|fps| s.spawn(move || walk(fps, 240)));
        runs.map(|r| r.join().unwrap()).into()
    });
    let went = runs[0].player.home_distance() * runs[0].params.r_meters;
    assert!(went > 3.0 * WALK, "it only got {went} m");
    for w in &runs[1..] {
        assert_eq!(w.player.cell, runs[0].player.cell);
        assert_eq!(w.player.frame.to_f32(), runs[0].player.frame.to_f32());
        assert_eq!(w.player.pos(), runs[0].player.pos());
        assert_eq!(w.fingerprint(), runs[0].fingerprint());
    }
}

/// M3 T2: between ticks the body on screen is on its way: it moves in every frame,
/// about as far as the frame is long.
#[test]
fn a_fast_screen_shows_the_body_moving_every_frame() {
    let mut w = walk(144.0, 60);
    let mut f = FrameInput::default();
    f.player.forward = 1.0;
    let r_m = w.params.r_meters;
    for third_person in [false, true] {
        w.third_person = third_person;
        run(&mut w, 60, f);
        for _ in 0..60 {
            let (from, eye) = (w.shown, w.camera.frame.pos());
            w.update(1.0 / 144.0, &f);
            let step = from.log(&w.shown.pos()).map(|x| x * r_m * 144.0);
            // slower where the bark goes up
            let share = -step[2] / WALK;
            assert!((0.7..2.3).contains(&share), "{step:?} m/s");
            let seen = eye.dist(&w.camera.frame.pos()) * r_m * 144.0;
            let share = seen / WALK;
            assert!((0.7..3.0).contains(&share), "the eye went {seen} m/s");
        }
    }
}

/// M3 T2: a press in a frame that carries no tick still counts, once.
#[test]
fn a_press_between_ticks_is_not_lost() {
    let mut w = settled();
    let f = FrameInput::default();
    let mut press = f;
    press.player.toggle_fly = true;
    w.update(TICK_S / 4.0, &press);
    assert_eq!(w.player.mode, crate::player::Mode::Walk, "no tick yet");
    for _ in 0..12 {
        w.update(TICK_S / 4.0, &f);
    }
    assert_eq!(w.player.mode, crate::player::Mode::Fly);
}

/// Flying straight on at top speed, or with the spectator camera, ends at the edge of the
/// world: still somewhere, with ground to load, and able to fly back.
#[test]
fn the_far_edge_of_the_world_holds() {
    let mut w = World::new(params());
    w.player.mode = Mode::Fly;
    w.player.fly_speed = 20.0 * w.params.r_meters;
    let mut f = FrameInput::default();
    // out, straight back, and out again to push against the edge for long
    f.player.forward = 1.0;
    while !w.player.at_edge() {
        w.update(TICK_S, &f);
    }
    let far = w.player.home_distance();
    f.player.forward = -1.0;
    for _ in 0..120 {
        w.update(TICK_S, &f);
    }
    assert!(w.player.home_distance() < far - 20.0, "it can't get back");
    f.player.forward = 1.0;
    for i in 0..60 * 60 {
        w.update(TICK_S, &f);
        let p = w.player.pos();
        assert!(
            p.iter().all(|x| x.is_finite()),
            "lost after {i} ticks: {p:?}"
        );
    }
    assert!(w.player.at_edge(), "{} R", w.body_pos().from_start());
    assert!(w.body_pos().in_world());
    w.wait_for_ground(Duration::from_secs(20));
    assert!(w.stats.solids > 0);
    // the spectator camera, further on than the body
    w.toggle_spectator();
    for _ in 0..60 * 60 {
        w.update(1.0, &f);
        assert!(w.eye().in_world());
    }
    w.toggle_spectator();
    let e = w.engine.store.count();
    w.enqueue(Command::Spawn {
        kind: 7,
        at: Position::new(Cell::new(1 << 60, 0, -58), to_h(0.5, 0.5, 1.5)),
    });
    w.update(2.0 * TICK_S, &FrameInput::default());
    assert_eq!(w.engine.store.count(), e, "something is past the edge");
}

/// The light is where geometry puts it however far you are from the start. Fly straight
/// on, at right angles to it, and it swings round behind you: at `d` R the angle's
/// cosine is `-tanh d`, so from 2 or 3 R on you see lit sides ahead and dark ones behind.
#[test]
fn the_light_is_right_far_out() {
    let mut w = World::new(params());
    let start = Position::new(Cell::new(0, 0, 0), ORIGIN);
    let up = toward(&ORIGIN, &LIGHT);
    let b = complete_basis(&ORIGIN, &[up]);
    let mut f = Frame {
        cell: start.cell,
        m: M4::from_cols([b[1], b[0], b[2], ORIGIN]),
    };
    for d in 1..=30 {
        f.m = f.m.mul(&boost([0.0, 0.0, -1.0], 1.0));
        f.rechart();
        w.camera.frame = f;
        let s = w.sky_dir();
        let want = f.m.linv().apply(&toward(&f.m.col(3), &LIGHT));
        for i in 0..3 {
            assert!((s[i] - want[i]).abs() < 1e-9, "{d} R: {s:?}, not {want:?}");
        }
        let onward = -s[2];
        assert!((onward + (d as f64).tanh()).abs() < 1e-6, "{d} R: {onward}");
    }
}

/// Out at 30 R, a spectator whose body respawns at the start comes along, whole, and
/// the save made then is a good one. The lamp at home stays when you place one here.
#[test]
fn respawning_from_far_away_keeps_the_camera_whole() {
    let mut w = World::new(params());
    let idle = FrameInput::default();
    let home = Lamp {
        cell: w.player.cell,
        pos: w.player.pos(),
    };
    w.add_lamp(home);
    for half in [
        [3e4, 1e4, 1.0],
        [5e3, -4e5, 1.0],
        [0.9, -1.7, 2e-9],
        [-0.3, 0.8, 1e-12],
    ] {
        let at = Position::from_half(Cell::new(0, 0, 0), half).unwrap();
        assert!(at.from_start() > 16.0);
        w.teleport_to(at);
        w.player.mode = Mode::Fly;
        w.update(TICK_S, &idle);
        assert!(w.body_pos().dist(&at) < 0.1);
        assert!(
            w.lights_camera(15).is_empty(),
            "the lamp at home shines here"
        );
        w.toggle_spectator();
        w.respawn();
        w.update(TICK_S, &idle);
        assert!(w.eye().dist(&w.body_pos()) <= DORMANT_RADIUS + 1e-6);
        crate::lorentz::check_lorentz(&w.camera.frame.m);
        assert!(w.camera.frame.m.0.iter().all(|x| x.is_finite()));
        let bytes = w.save();
        assert_eq!(w.load(&bytes), Ok(Loaded::Whole));
        w.toggle_spectator();
    }
}

/// In open sky there is no ground to wait for.
#[test]
fn loading_far_from_any_branch_is_quick() {
    let mut w = World::new(params());
    w.player.mode = Mode::Fly;
    let mut tried = 0;
    for n in 0..40 {
        let u = 3.0 * (n as f64 * 1.7).sin();
        let v = 3.0 * (n as f64 * 2.3).cos();
        let up = Cell::new(0, 0, 3 * (n / 4));
        let at = Position::from_half(up, [u, v, 1.5]).unwrap();
        w.teleport_to(at);
        w.sync_streamer();
        if !w.snap.complete || !w.snap.gravity.is_empty() {
            continue;
        }
        tried += 1;
        let t0 = Instant::now();
        let bytes = w.save();
        assert_eq!(w.load(&bytes), Ok(Loaded::Whole));
        // Waiting in vain takes 30 s. Beside all other tests a good load can take over 10.
        assert!(t0.elapsed() < Duration::from_secs(20), "{:?}", t0.elapsed());
        if tried == 3 {
            break;
        }
    }
    assert!(tried > 0, "every place had a branch near");
}

/// A save from the smallest world, with its widest scoop in it.
#[test]
fn a_big_scoop_in_a_small_world_loads() {
    let mut w = World::new(WorldParams {
        r_meters: 20.0,
        ..params()
    });
    w.enqueue(Command::Dig {
        at: w.body_pos(),
        radius: 24.0 / 20.0,
    });
    w.update(2.0 * TICK_S, &FrameInput::default());
    assert_eq!(w.edits().len(), 1);
    let bytes = w.save();
    assert_eq!(w.load(&bytes), Ok(Loaded::Whole));
    assert_eq!(w.edits().len(), 1);
}

/// From far out no direction makes the lamp at home look near.
#[test]
fn a_lamp_at_home_is_far_from_far_away() {
    let mut w = World::new(params());
    let home = Lamp {
        cell: w.player.cell,
        pos: w.player.pos(),
    };
    w.add_lamp(home);
    assert_eq!(w.lights_camera(15).len(), 1);
    // down past the lamp, and a little to every side of that
    let [x, y, _] = to_half(&home.pos);
    for n in 0..200 {
        let a = n as f64 * 2.4;
        let r = 0.02 * n as f64;
        let half = [x + r * a.cos(), y + r * a.sin(), 1e-10 * (1.0 + n as f64)];
        w.teleport_to(Position::from_half(home.cell, half).unwrap());
        assert!(w.lights_camera(15).is_empty(), "it shines at {half:?}");
    }
}

/// What moves is lit by the fruits around it: from where they are, whichever way you look
/// and whichever cell its place is given in.
#[test]
fn a_creature_beside_a_fruit_is_lit_from_there() {
    use crate::solid::{spawn_slot, BallKind};
    let mut w = settled();
    let t = generate(&w.params, spawn_slot());
    let near = |b: &&crate::solid::Ball| hdist(&b.c, &t.caps[0].a);
    let fruits: Vec<_> = t
        .balls
        .iter()
        .filter(|b| b.kind == BallKind::Mango)
        .collect();
    // one that outshines the rest of its bunch
    let alone = |b: &&&crate::solid::Ball| {
        let close = |o: &&&crate::solid::Ball| hdist(&o.c, &b.c) < 0.15 && o.r > 0.3 * b.r;
        fruits.iter().filter(close).count() == 1
    };
    let lone = fruits.iter().filter(alone);
    let fruit = lone.min_by(|a, b| near(a).total_cmp(&near(b))).unwrap();
    let away = snorm(&tangent_at(&fruit.c, &[0.3, -0.5, 0.8, 0.0]));
    let mut last = f32::INFINITY;
    for off in [1.5 * fruit.r, 3.0 * fruit.r, 0.5] {
        let p = exp_map(&fruit.c, &away, off);
        let (cell, m) = locate(t.slot, &p);
        let at = Position::new(cell, m.apply(&p));
        let lit = w.shine_on(&at);
        assert!(lit[3] > 0.0 && lit[3] < last, "{lit:?} at {off}");
        last = lit[3];
        // the same place, written down in the next cell
        let next = cell.offset(1, 0);
        let same = w.shine_on(&Position::new(next, chart_map(cell, next).apply(&at.p)));
        for (a, b) in lit.iter().zip(&same) {
            assert!((a - b).abs() < 1e-4 * lit[3], "{lit:?} {same:?}");
        }
        if off > 2.0 * fruit.r {
            continue;
        }
        // look straight at the fruit from there: its light comes from ahead
        let to = m.apply(&toward(&p, &fruit.c));
        let b = complete_basis(&at.p, &[scale(&snorm(&to), -1.0)]);
        let kept = w.camera.frame;
        w.camera.frame = Frame {
            cell,
            m: M4::from_cols([b[1], b[2], b[0], at.p]),
        };
        let lit = w.shine_on(&at);
        let long = lit[0].hypot(lit[1]).hypot(lit[2]);
        assert!(lit[2] < -0.95 * long && long > 0.5 * lit[3], "{lit:?}");
        w.camera.frame = kept;
    }
}

/// What hangs in a tree is solid. Ripe fruits burn, more the nearer you are, and creatures
/// too; the others are harmless.
#[test]
fn ripe_fruits_burn_and_all_that_hangs_is_solid() {
    use crate::solid::{spawn_slot, BallKind};
    let mut w = settled();
    let r_m = w.params.r_meters;
    let t = generate(&w.params, spawn_slot());
    let you = w.body_pos().in_chart(t.slot);
    let place = |p: &V4| {
        let mut at = Position::new(t.slot, *p);
        at.rechart();
        at
    };
    for kind in [BallKind::Flower, BallKind::Unripe, BallKind::Mango] {
        let of_kind = t.balls.iter().filter(|b| b.kind == kind);
        let near = |b: &&crate::solid::Ball| hdist(&b.c, &you);
        let b = of_kind.min_by(|a, b| near(a).total_cmp(&near(b))).unwrap();
        w.teleport_to(place(&exp_map(&b.c, &b.way, b.r + 60.0 / r_m)));
        w.wait_for_ground(Duration::from_secs(60));
        assert!(w.snap.complete);
        // beyond its far end, where nothing else of the bunch is
        let (far, _) = crate::fruits::skin(kind, [1.0, 0.0, 0.0]);
        let end = if kind == BallKind::Flower { 0.3 } else { far };
        let at = |m: f64| place(&exp_map(&b.c, &b.way, end * b.r + m / r_m));
        let deep = |m: f64| w.query().sample(&at(m)).unwrap() * r_m;
        assert!(deep(0.5).abs() < 0.8, "{kind:?}: {} at its skin", deep(0.5));
        if kind != BallKind::Flower {
            assert!(deep(-3.0) < -1.5, "{kind:?}: {} inside", deep(-3.0));
        }
        let heat = [40.0, 15.9, 8.0, 0.5].map(|m| w.heat(&at(m)));
        if kind != BallKind::Mango {
            // the ripe ones of its bunch are felt here as well
            let field = w.snap.fields.get(&at(0.5).cell).unwrap();
            assert!(field.to_ripe(&at(0.5).p) * r_m > 0.0);
            continue;
        }
        assert_eq!(heat[0], 0.0, "{heat:?}");
        assert!((3.0..4.0).contains(&heat[1]) && heat[3] == 25.0, "{heat:?}");
        assert!(heat[1] < heat[2] && heat[2] < heat[3], "{heat:?}");
        // a second at a touch, for you and for a spider
        let hot = at(0.5);
        w.teleport_to(hot);
        let e = w.engine.store.spawn(KIND_SPIDER, hot);
        w.engine.spatial.insert(e, hot);
        w.apply_commands();
        let health = |w: &World, e| w.engine.store.health(e).unwrap();
        let before = [health(&w, w.engine.body), health(&w, e)];
        for _ in 0..60 {
            w.tick_heat();
        }
        let after = [health(&w, w.engine.body), health(&w, e)];
        let lost = before[0] - after[0];
        assert!((24.0..26.0).contains(&lost), "{before:?} {after:?}");
        assert!(after[1] < before[1], "{before:?} {after:?}");
    }
}

/// Deep in a hollow limb the only light is that of mushrooms, for creatures too. When their
/// ground is gone it is dark.
#[test]
fn a_creature_in_a_hollow_is_lit_by_mushrooms() {
    use crate::solid::spawn_slot;
    let mut w = settled();
    let t = generate(&w.params, spawn_slot());
    let alone = |a: &&crate::mushrooms::Cluster| {
        let close = |b: &&crate::mushrooms::Cluster| hdist(&a.at, &b.at) < 0.045;
        t.shine.glow.iter().filter(close).count() == 1
    };
    let place = |v: &V4| {
        let (cell, m) = locate(t.slot, v);
        Position::new(cell, m.apply(v))
    };
    // go to them in turn, until one is deep in the wood
    let some = t.shine.glow.iter().filter(alone).take(12);
    let found = some.copied().find(|c| {
        let at = place(&exp_map(&c.at, &c.up, 0.002));
        w.teleport_to(at);
        run_until(&mut w, FrameInput::default(), 60, |w| {
            let known = |v: &V4| w.snap.fields.contains_key(&place(v).cell);
            w.snap.complete && known(&c.at) && known(&exp_map(&c.at, &c.up, 0.002))
        });
        w.openness(&at) == 0.0
    });
    let c = found.expect("one deep in the wood");
    let at = place(&exp_map(&c.at, &c.up, 0.002));
    let lit = w.shine_on(&at);
    assert!(lit[3] > 0.5, "{lit:?}");
    let ground = place(&c.at);
    // as if someone had filled the place up: nothing else is said of the light
    let op = EditOp::ball(ground.cell, ground.p, 0.004, EditMode::Fill);
    let snap = Arc::get_mut(&mut w.snap).expect("nobody else holds it");
    let caps = snap.fields[&ground.cell].caps.clone();
    let filled = crate::field::CellField::baked(ground.cell, caps, &[op], 7, 0.002);
    snap.fields.insert(ground.cell, Arc::new(filled));
    let dark = w.shine_on(&at);
    assert!(dark[3] < 0.01 * lit[3], "{dark:?}");
}

/// Whatever you do with your feet and your jets, you come down again soon: nobody ends up
/// circling a branch. Round a twig a metre thick the jets carry you while there is fuel.
#[test]
fn nobody_circles_a_branch() {
    use super::creatures::tests::small_branch;
    std::thread::scope(|s| {
        for r in [1.0, 3.0, 10.0, 40.0] {
            for right in [0.0, 1.0] {
                s.spawn(move || {
                    let mut w = small_branch(r);
                    let mut input = FrameInput::default();
                    (input.player.forward, input.player.right) = (1.0 - right, right);
                    input.player.sprint = true;
                    let (mut up, mut air, mut longest) = (0.0f64, 0, 0);
                    for tick in 0..60 * 20 {
                        input.player.jump = tick % 60 == 0;
                        w.update(TICK_S, &input);
                        w.sync_streamer();
                        up = up.max(w.player.surface.unwrap() * w.params.r_meters);
                        air = if w.player.grounded { 0 } else { air + 1 };
                        longest = longest.max(air);
                    }
                    assert!(
                        up < 6.0 && longest < if r > 1.0 { 120 } else { 60 * 12 },
                        "r = {r}, right {right}: {up} m up, {longest} ticks in the air"
                    );
                });
            }
        }
    });
}
