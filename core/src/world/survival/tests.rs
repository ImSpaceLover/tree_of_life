//! A living tree from waking up on.

use super::super::creatures::tests::{run, small_branch};
use super::growths::*;
use super::wand::*;
use super::*;

/// A living tree of the usual generator, with the ground around you loaded.
pub(super) fn tree(seed: u32) -> World {
    let params = WorldParams {
        seed,
        ..Default::default()
    };
    let mut w = World::new(params);
    w.start_survival();
    w.wait_for_ground(Duration::from_secs(60));
    run(&mut w, 60);
    know_all(&mut w);
    w
}

/// Look at every patch around you at once.
pub(super) fn know_all(w: &mut World) {
    let mut s = w.survival.take().unwrap();
    w.set_out_start(&mut s);
    w.tend_growths(&mut s.growths, true);
    w.survival = Some(s);
}

/// Survival on a plain branch, to try single things.
pub(super) fn branch() -> World {
    let mut w = small_branch(60.0);
    w.start_survival();
    run(&mut w, 60);
    know_all(&mut w);
    w
}

/// Leave a clear line of sight to the one thing a test is aiming at.
pub(super) fn clear_but(w: &mut World, keep: Option<(Spot, u8)>) {
    let growths = &mut w.survival.as_mut().unwrap().growths;
    let standing: Vec<_> = growths
        .standing()
        .map(|(spot, _, g)| (*spot, g.index))
        .collect();
    for (spot, i) in standing {
        if Some((spot, i)) != keep {
            growths.cut_down(spot, i, u64::MAX / 2);
        }
    }
}

#[test]
fn a_sandbox_gives_way_to_a_new_living_tree() {
    let mut w = small_branch(60.0);
    w.params.set_scale(1000.0);
    w.params.surface_g = 3.0;
    w.params.view = 1.5;
    w.params.voxel_m = 4.0;
    w.free_building = true;
    w.new_living_tree(2);
    let p = &w.params;
    assert_eq!((p.seed, p.r_meters, p.surface_g), (2, 2000.0, 9.8));
    assert_eq!((p.view, p.voxel_m), (1.5, 4.0), "what the machine can take");
    assert!(p.test == TestWorld::Default && p.rules == WorldParams::default().rules);
    assert!(w.survival.is_some() && w.in_tree && !w.free_building);
    assert!(w.edits().ops.is_empty());
}

/// Turn so that the middle of your view is at `to`.
pub(super) fn look_at(w: &mut World, to: &Position) {
    for _ in 0..3 {
        let d = w.eyes_now().to_m(to);
        w.player.look(&Input {
            yaw: -d[0].atan2(-d[2]),
            ..Default::default()
        });
        let d = w.eyes_now().to_m(to);
        w.player.pitch = (w.player.pitch + d[1].atan2(-d[2])).clamp(-1.5, 1.5);
    }
}

/// Hold the first or second button for one tick.
fn press(w: &mut World, first: bool) {
    let input = FrameInput {
        dig: first,
        fill: !first,
        ..Default::default()
    };
    w.update(TICK_S, &input);
}

fn give(w: &mut World, id: &str, n: u64) {
    let kind = w.item_kinds().by_id(id).unwrap();
    assert_eq!(w.give(kind, n), 0, "no room for {id}");
}

pub(super) fn state(w: &World) -> &Survival {
    w.survival.as_ref().unwrap()
}

/// A single outward-pointing spell on the chosen button.
pub(super) fn hold(w: &mut World, button: web::Button, spell: Spell) {
    let (cell, own) = w.wand_in_use().unwrap();
    let mut stack = w.held().unwrap();
    stack.kind = w.good_kind("ash_wand");
    w.replace_stack(cell, stack);
    let s = w.survival.as_mut().unwrap();
    s.put_away(own, w.engine.now);
    let mut a = Wand::new(s.most_mana(web::kind("ash_wand").unwrap()));
    a.web.grow_into_ash();
    let i = match button {
        web::Button::Left => 2,
        web::Button::Right => 3,
        web::Button::Steady => 6,
    };
    a.web.cells[i] = Some(web::Placed {
        knot: Knot::Spell(spell),
        side: 3,
    });
    s.wands.insert(own, a);
}

pub(super) fn notice(w: &World) -> String {
    state(w).notice_at(w.engine.now).to_string()
}

/// Let everything that lives near be gone, and nothing come.
pub(super) fn alone(w: &mut World) {
    w.drop_creatures();
    w.survival.as_mut().unwrap().homes.clear();
}

/// Something that can be cut and what it is, nearest to you.
pub(super) fn nearest(w: &World, id: &str) -> (Spot, u8, Position) {
    let you = w.body_pos();
    let all = state(w).growths.standing();
    let all = all.filter(|(_, _, g)| g.prefab().id == id);
    let all = all.map(|(s, _, g)| (*s, g.index, g.frame.pos()));
    all.min_by(|a, b| a.2.dist(&you).total_cmp(&b.2.dist(&you)))
        .unwrap_or_else(|| panic!("no {id}"))
}

/// Stand next to a place and look at it.
pub(super) fn go_to(w: &mut World, at: &Position) {
    let up = scale(&Ground(w.field()).gravity(at), -1.0);
    let ahead = complete_basis(&at.p, &[snorm(&up)])[1];
    let mut f = LocalFrame::upright(*at, &up, &ahead, w.params.r_meters);
    f.step([0.0, 1.6, 1.9]);
    w.player.cell = f.anchor.cell;
    w.player.frame = f.anchor.m;
    w.player.vel = [0.0; 3];
    w.body_jumped();
    w.wait_for_ground(Duration::from_secs(60));
    run(w, 40);
    look_at(w, at);
}

#[test]
fn the_start_has_what_you_need() {
    let w = tree(WorldParams::default().seed);
    assert!(w.player.grounded);
    let s = state(&w);
    let at_feet: Vec<_> = s
        .growths
        .standing()
        .filter(|(spot, _, _)| spot.chain == START)
        .map(|(_, _, g)| g.prefab().id)
        .collect();
    let many = |id| at_feet.iter().filter(|x| **x == id).count();
    assert_eq!(many("amber"), 3, "{at_feet:?}");
    for (id, n) in [
        ("heartwood", 2),
        ("fern", 1),
        ("shell", 1),
        ("d_leaf", 1),
        ("twig", 2),
    ] {
        assert!(many(id) >= n, "{id}: {at_feet:?}");
    }
    // everything grows somewhere near, but for what only a current brings
    for p in PREFABS
        .iter()
        .filter(|p| !["seedling", "stuck_seed"].contains(&p.id))
    {
        let there = s.growths.standing().any(|(_, _, g)| g.prefab().id == p.id);
        assert!(there, "no {}", p.id);
    }
    // everything stands on the ground
    let r_m = w.params.r_meters;
    let ground = Ground(w.field());
    for (_, _, g) in s.growths.standing().filter(|g| g.0.chain != START) {
        let off = ground.sample(&g.frame.pos()).unwrap() * r_m;
        assert!(off.abs() < 0.2, "{} is {off} m off", g.prefab().id);
    }
    // everyone lives near, but nobody at your feet
    let homes = w.homes_near(&w.body_pos(), 150.0);
    for k in [
        KIND_THREADLING,
        KIND_WEAVER,
        KIND_CENTIPEDE,
        KIND_FEEDER,
        KIND_BEETLE,
    ] {
        assert!(homes.iter().any(|h| h.0.kind == k), "nobody of kind {k}");
    }
    // the same world grows the same
    let v = tree(WorldParams::default().seed);
    let list = |w: &World| -> Vec<_> {
        let s = state(w);
        let near = s
            .growths
            .patches()
            .filter(|p| p.1.at.dist(&w.body_pos()) * r_m < 30.0);
        near.flat_map(|(s, p)| p.growths.iter().map(|g| (*s, g.index, g.what)))
            .collect()
    };
    let (a, mut b) = (list(&w), list(&v));
    b.sort();
    let same = a
        .iter()
        .filter(|x| b.binary_search_by(|y| y.cmp(x)).is_ok())
        .count();
    assert!(
        a.len() > 200 && same * 100 > a.len() * 95,
        "{same} of {}",
        a.len()
    );
}

#[test]
fn sever_takes_a_growth_once_and_a_save_keeps_it() {
    let mut w = branch();
    alone(&mut w);
    let (spot, index, at) = nearest(&w, "twig");
    assert!(w.with_survival(|s, w| s.hit(w, spot, index, 25.0, false)));
    go_to(&mut w, &at);
    assert!(state(&w).target(&w).is_some());
    let mana = wand(&w).mana;
    press(&mut w, true);
    assert!(wand(&w).mana < mana - 3.0);
    let wood = w.have("piece_wood");
    assert!(wood > 0, "{:?}", notice(&w));
    assert!(state(&w).growths.is_cut(&spot, index));
    let saved = w.save();
    let mut v = branch();
    v.load(&saved).unwrap();
    v.wait_for_ground(Duration::from_secs(60));
    run(&mut v, 60);
    know_all(&mut v);
    assert_eq!(v.have("piece_wood"), wood);
    assert!(state(&v).growths.is_cut(&spot, index));
    assert_eq!(v.save().len(), saved.len());
    // it grows back
    v.survival
        .as_mut()
        .unwrap()
        .growths
        .cut
        .insert((spot, index), v.engine.now + 5);
    run(&mut v, 10);
    assert!(!state(&v).growths.is_cut(&spot, index));
}

#[test]
fn you_make_a_station_a_wand_and_a_graft() {
    let mut w = branch();
    alone(&mut w);
    let (_, _, at) = nearest(&w, "twig");
    go_to(&mut w, &at);
    assert!(!w.craft("grafting"), "for nothing");
    give(&mut w, "piece_wood", 4);
    give(&mut w, "fibre", 5);
    give(&mut w, "piece_resin", 2);
    assert!(w.craft("grafting"), "{}", notice(&w));
    assert_eq!((w.have("piece_wood"), w.have("fibre")), (0, 2));
    assert_eq!(w.station_near(), Some(StationKind::Grafting));
    give(&mut w, "graft_bolt", 1);
    let pocket = |w: &World, id: &str| (0..29).find(|&i| w.pocket(i).is_some_and(|p| p.0 == id));
    let bolt = pocket(&w, "graft_bolt").unwrap();
    assert!(!w.graft(3, Some(bolt as u16)), "a bare cell needs the loom");
    assert!(w.graft(2, None), "the first wand can be changed");
    assert!(w.graft(2, Some(pocket(&w, "graft_sever").unwrap() as u16)));
    give(&mut w, "piece_heartwood", 3);
    give(&mut w, "amber", 1);
    assert!(w.craft("ash_wand"), "{}", notice(&w));
    assert!(w.graft(3, Some(bolt as u16)), "{}", notice(&w));
    assert_eq!(w.have("graft_bolt"), 0);
    assert!(!w.weave_take(2), "only the loom removes a knot");
    let mut expected = Web::first();
    expected.grow_into_ash();
    expected
        .exchange(3, Some(Knot::Spell(Spell::Bolt)))
        .unwrap();
    assert_eq!(wand(&w).web, expected);
    // a loom changes all of it
    for (id, n) in [
        ("piece_wood", 6),
        ("piece_heartwood", 2),
        ("silk", 6),
        ("organ_silk", 1),
    ] {
        give(&mut w, id, n);
    }
    w.player.look(&Input {
        yaw: 1.8,
        ..Default::default()
    });
    run(&mut w, 2);
    assert!(w.craft("loom"), "{}", notice(&w));
    for (yaw, kind) in [(0.0, StationKind::Loom), (-1.8, StationKind::Grafting)] {
        let look = Input {
            yaw,
            ..Default::default()
        };
        w.player.look(&look);
        run(&mut w, 2);
        assert_eq!(w.station_near(), Some(kind), "the one you face");
    }
    // stand by the loom
    let loom = state(&w)
        .station(StationKind::Loom)
        .next()
        .unwrap()
        .frame
        .pos();
    go_to(&mut w, &loom);
    assert_eq!(w.station_near(), Some(StationKind::Loom));
    assert!(w.weave_move(2, 3), "{}", notice(&w));
    assert!(w.weave_move(2, 7), "a Bolt can follow another Bolt");
    assert!(w.weave_move(3, 2));
    assert!(w.weave_take(2));
    assert_eq!(w.have("graft_sever"), 1);
    let saved = w.save();
    let web = wand(&w).web.clone();
    w.load(&saved).unwrap();
    assert_eq!((wand(&w).web.clone(), state(&w).stations.len()), (web, 2));
}

#[test]
fn you_walk_around_what_is_hard() {
    let mut w = branch();
    alone(&mut w);
    let r_m = w.params.r_meters;
    // a station two metres ahead
    let f = w.stand_ahead(2.0, 0.0).unwrap();
    let at = f.anchor.pos();
    w.survival.as_mut().unwrap().stations.push(Station {
        kind: StationKind::Loom,
        frame: f.anchor,
    });
    let input = FrameInput {
        player: Input {
            forward: 1.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let (mut least, mut fastest) = (f64::INFINITY, 0.0f64);
    let mut last = w.body_pos();
    for _ in 0..240 {
        w.update(TICK_S, &input);
        let here = w.body_pos();
        fastest = fastest.max(here.dist(&last) * r_m);
        last = here;
        let [x, _, z] = LocalFrame::new(w.frame_at(&here), r_m).to_m(&at);
        least = least.min(x.hypot(z));
    }
    // the body's middle keeps off it, and nothing flings it
    assert!(least > 0.9, "{least} m");
    assert!(fastest < 0.2, "{fastest} m in a tick");
}

#[test]
fn a_bridge_grows_and_holds_you() {
    let mut w = branch();
    alone(&mut w);
    hold(&mut w, web::Button::Left, Spell::Bind);
    press(&mut w, true);
    assert!(notice(&w).contains("wood"));
    give(&mut w, "piece_wood", 2);
    let own = w.held().unwrap().own;
    w.survival
        .as_mut()
        .unwrap()
        .wands
        .get_mut(&own)
        .unwrap()
        .ready = [0; 3];
    w.player.pitch = 0.75;
    press(&mut w, true);
    assert_eq!((w.bridges.len(), w.have("piece_wood")), (1, 0));
    for _ in 0..20 {
        w.sync_streamer();
        run(&mut w, 1);
    }
    let b = w.bridges[0];
    let ground = Ground(w.field());
    let r_m = w.params.r_meters;
    // there is wood in the middle of it, and it pulls
    let mut end = LocalFrame::new(w.frame_at(&b.from), r_m);
    let to = end.to_m(&b.to);
    end.step(to.map(|x| 0.7 * x));
    let mid = end.anchor.pos();
    assert!(ground.sample(&mid).unwrap() < 0.0);
    let up = complete_basis(&mid.p, &[snorm(&toward(&mid.p, &b.to.in_chart(mid.cell)))])[1];
    let beside = Position::new(mid.cell, exp_map(&mid.p, &up, 1.9 / r_m));
    let g = snorm(&ground.gravity(&beside));
    assert!(mdot(&g, &snorm(&toward(&beside.p, &mid.p))) > 0.8);
    let saved = w.save();
    w.load(&saved).unwrap();
    assert_eq!((w.bridges.len(), w.bridge_caps.len()), (1, 1));
}

#[test]
fn silk_and_gravity_carry_you() {
    for spell in [Spell::Silk, Spell::Gravity] {
        let mut w = branch();
        alone(&mut w);
        hold(&mut w, web::Button::Left, spell);
        // along the branch, up a little
        w.player.pitch = -0.12;
        let to = w.sight(30.0).expect("the ground ahead");
        let far = |w: &World| w.body_pos().dist(&to) * w.params.r_meters;
        assert!(far(&w) > 6.0, "{}", far(&w));
        press(&mut w, true);
        assert!(state(&w).ride.is_some(), "{spell:?}");
        for _ in 0..500 {
            run(&mut w, 1);
            if state(&w).ride.is_none() {
                break;
            }
        }
        assert!(far(&w) < 6.5, "{spell:?} left you {} m away", far(&w));
        run(&mut w, 120);
        assert!(w.player.grounded, "{spell:?}");
    }
}

#[test]
fn spells_move_creatures() {
    let mut w = branch();
    alone(&mut w);
    let e = super::super::creatures::tests::creature(&mut w, KIND_CENTIPEDE);
    super::super::creatures::tests::put(&mut w, e, 60.0, 5.0, 0.0);
    run(&mut w, 2);
    let place = |w: &World| w.engine.store.pos(e).unwrap();
    let health = |w: &World| w.engine.store.health(e).unwrap();
    let r_m = w.params.r_meters;
    // silk holds it where it is
    hold(&mut w, web::Button::Left, Spell::Silk);
    let there = place(&w);
    look_at(&mut w, &there);
    press(&mut w, true);
    assert!(state(&w).tied.contains_key(&e), "{}", notice(&w));
    let at = place(&w);
    run(&mut w, 120);
    assert!(at.dist(&place(&w)) * r_m < 0.4);
    // an impulse throws it away from you
    hold(&mut w, web::Button::Left, Spell::Impulse);
    let there = place(&w);
    look_at(&mut w, &there);
    let (at, had) = (place(&w), health(&w));
    press(&mut w, true);
    run(&mut w, 26);
    assert!(
        at.dist(&place(&w)) * r_m > 0.8,
        "{}",
        at.dist(&place(&w)) * r_m
    );
    assert!(health(&w) < had);
    // gravity lifts it and lets it fall
    hold(&mut w, web::Button::Left, Spell::Gravity);
    let there = place(&w);
    look_at(&mut w, &there);
    let (at, had) = (place(&w), health(&w));
    press(&mut w, true);
    run(&mut w, 200);
    assert!(at.dist(&place(&w)) * r_m > 1.5);
    run(&mut w, 120);
    assert!(health(&w) < had);
}

#[test]
fn nobody_waits_where_you_wake_up() {
    let mut w = branch();
    alone(&mut w);
    let e = super::super::creatures::tests::creature(&mut w, KIND_BEETLE);
    super::super::creatures::tests::put(&mut w, e, 60.0, 9.0, 0.0);
    let region = homes::Region {
        chain: 0,
        along: 0,
        side: 0,
    };
    let there = homes::Tenant {
        out: Some(e),
        back: 0,
    };
    let s = w.survival.as_mut().unwrap();
    s.homes.insert(region, there);
    run(&mut w, 1);
    let body = w.engine.body;
    w.hurt(body, 1e4);
    run(&mut w, 60);
    assert!(w.is_dead());
    assert!(state(&w).homes.contains_key(&region));
    for _ in 0..600 {
        run(&mut w, 1);
        if !w.is_dead() {
            break;
        }
    }
    run(&mut w, 2);
    assert!(!w.is_dead() && !state(&w).homes.contains_key(&region));
    assert!(!w.engine.store.alive(e));
}

#[test]
fn a_dead_creature_leaves_its_organ() {
    for kind in KINDS.iter().filter(|k| k.id != KIND_SPIDER) {
        let mut w = branch();
        alone(&mut w);
        let e = super::super::creatures::tests::creature(&mut w, kind.id);
        super::super::creatures::tests::put(&mut w, e, 60.0, 1.5, 0.0);
        run(&mut w, 1);
        w.hurt(e, 1e4);
        run(&mut w, 1);
        assert!(w.creatures.walkers.is_empty(), "{}", kind.name);
        for _ in 0..200 {
            run(&mut w, 1);
        }
        assert_eq!(w.have(kind.leaves), 1, "{}", kind.name);
    }
}

#[test]
fn a_bolt_hatches_a_light() {
    let mut w = branch();
    alone(&mut w);
    hold(&mut w, web::Button::Left, Spell::Bolt);
    let id = w.held().unwrap().own;
    let web = &mut w.survival.as_mut().unwrap().wands.get_mut(&id).unwrap().web;
    web.turn(2, -3).unwrap();
    web.cells[0] = Some(web::Placed {
        knot: Knot::Hatch,
        side: 6,
    });
    web.cells[7] = Some(web::Placed {
        knot: Knot::Spell(Spell::Light),
        side: 3,
    });
    w.player.pitch = -0.3;
    press(&mut w, true);
    run(&mut w, 60);
    assert_eq!(state(&w).lit.len(), 1);
    assert_eq!(w.slice_glows().count(), 1);
}

#[test]
fn creatures_shoot_and_bind() {
    let mut w = branch();
    alone(&mut w);
    let e = super::super::creatures::tests::creature(&mut w, KIND_WEAVER);
    super::super::creatures::tests::put(&mut w, e, 60.0, 9.0, 0.0);
    w.order_creatures(None);
    let full = w.body_health().unwrap();
    let mut bound = false;
    for _ in 0..900 {
        run(&mut w, 1);
        bound |= w.moved.bound;
        if bound && w.body_health().unwrap() < full {
            return;
        }
    }
    panic!("bound {bound}, health {:?}", w.body_health());
}

#[test]
fn charms_work_from_the_pouch_and_food_from_the_keys() {
    let mut w = branch();
    alone(&mut w);
    assert_eq!(w.boons(), Boons::default());
    give(&mut w, "sap_heart", 1);
    give(&mut w, "moss", 3);
    run(&mut w, 11);
    // they lie next to each other: it is fed
    assert!(w.boons().mana > 1.0, "{:?}", w.boons());
    assert!(state(&w).most_mana(web::kind("twig_wand").unwrap()) > 140.);
    // raw organs do nothing
    let before = w.boons();
    give(&mut w, "organ_gravity", 1);
    assert_eq!(w.boons(), before);
    let body = w.engine.body;
    w.engine.store.damage(body, 40.0);
    give(&mut w, "fruit", 2);
    let pocket = (0..29).find(|&i| w.pocket(i).is_some_and(|p| p.0 == "fruit"));
    w.shift_pocket(pocket.unwrap() as u16, 30, 2);
    let had = w.body_health().unwrap();
    assert!(w.eat_pocket(30), "{}", notice(&w));
    assert!(w.body_health().unwrap() > had + 20.0);
    assert_eq!(w.have("fruit"), 1);
    assert!(!w.eat_pocket(30), "not twice in one bite");
}

#[test]
fn old_saves_stay_sandboxes() {
    let mut w = small_branch(60.0);
    let sandbox = w.save();
    let mut v = branch();
    v.load(&sandbox).unwrap();
    assert!(v.survival.is_none() && !v.in_tree);
    let living = branch().save();
    w.load(&living).unwrap();
    assert!(w.survival.is_some() && w.in_tree);
    for n in 0..living.len() {
        // any part of a save is an error, never a panic
        assert!(w.load(&living[..n]).is_err() || n > living.len() - 1);
    }
}

#[test]
#[ignore = "a look at the numbers"]
fn starts() {
    let seeds = std::env::var("SEEDS").unwrap_or("7,2".into());
    for seed in seeds.split(',').map(|s| s.parse().unwrap()) {
        let t = Instant::now();
        let params = WorldParams {
            seed,
            ..Default::default()
        };
        let mut w = World::new(params);
        let made = t.elapsed();
        let found = w.wake_place(&w.params.clone());
        println!(
            "seed {seed}: new {made:?}, with search {:?}, found {}",
            t.elapsed(),
            found.is_some()
        );
        w.start_survival();
        run(&mut w, 60);
        let mut s = w.survival.take().unwrap();
        w.set_out_start(&mut s);
        std::thread::sleep(Duration::from_secs(6));
        run(&mut w, 1);
        let t = Instant::now();
        w.tend_growths(&mut s.growths, true);
        let n = s.growths.patches().count();
        println!("  {n} patches in {:?}", t.elapsed());
        let mut count = BTreeMap::new();
        for (_, _, g) in s.growths.standing() {
            *count.entry(PREFABS[g.what as usize].id).or_insert(0) += 1;
        }
        println!("  {count:?}");
        let mut near = BTreeMap::new();
        for (h, _) in w.homes_near(&w.body_pos(), 130.0) {
            *near.entry(Kind::of(h.kind).unwrap().name).or_insert(0) += 1;
        }
        println!(
            "  homes {near:?}, light {:?} grounded {}",
            w.light_at(&w.body_pos()).1,
            w.player.grounded
        );
        for (slot, shine) in &w.snap.shine {
            let you = w.body_pos().in_chart(*slot);
            let near = shine.fruits().map(|f| hdist(&f.0, &you) * 2000.0);
            println!(
                "  tree {slot:?}: {} fruits, the nearest {:.0} m off",
                shine.fruits().count(),
                near.fold(f64::MAX, f64::min)
            );
        }
        let t = Instant::now();
        let c = w.currents_near(&w.body_pos(), 1500.0);
        println!("  currents in {:?}", t.elapsed());
        let off: Vec<_> = c.iter().map(|c| c.near(&w.body_pos()).2 * 2000.0).collect();
        println!("  {} currents, {off:.0?} m off", c.len());
    }
}

/// Under a sail you fall slowly, and it closes by itself.
#[test]
fn a_sail_lets_you_fall_slowly() {
    let falls = |sails: bool| {
        let mut w = branch();
        alone(&mut w);
        hold(&mut w, web::Button::Left, Spell::Sail);
        let mut f = w.body_frame();
        f.step([0.0, 40.0, 0.0]);
        w.teleport_to(f.anchor.pos());
        let (mut ticks, mut most) = (0, 0.0f64);
        while ticks < 5 || !w.player.grounded && ticks < 3000 {
            let input = FrameInput {
                dig: sails,
                ..Default::default()
            };
            w.update(TICK_S, &input);
            most = most.max(w.player.speed_m_s(w.params.r_meters));
            ticks += 1;
        }
        let sails = state(&w).sails(w.engine.now);
        run(&mut w, wand::SAILS as usize + 1);
        assert!(!state(&w).sails(w.engine.now));
        (ticks, most, sails)
    };
    let (soon, fast, _) = falls(false);
    let (late, slow, sailed) = falls(true);
    assert!(sailed && slow < 7.0 && fast > 12.0, "{slow} and {fast} m/s");
    assert!(late > 2 * soon, "{late} and {soon} ticks");
}

/// Where the current goes through the trunk seeds are stuck and sprout, tall things lean
/// with it, and the mayfly lives there, and feeders.
#[test]
fn a_current_leaves_its_mark_on_the_bark() {
    for out in [true, false] {
        let mut w = tree(2);
        let slot = crate::solid::spawn_slot();
        w.teleport_to(w.beside_root(slot, out).unwrap());
        w.wait_for_ground(Duration::from_secs(60));
        let at = w.mouth(slot, out).expect("a way through");
        w.teleport_to(at);
        w.wait_for_ground(Duration::from_secs(60));
        run(&mut w, 60);
        know_all(&mut w);
        let r_m = w.params.r_meters;
        let all: Vec<_> = state(&w).growths.standing().map(|g| *g.2).collect();
        let near = |g: &&Growth, m: f64| g.frame.pos().dist(&at) * r_m < m;
        let many = |id: &str, m: f64| {
            let all = all.iter().filter(|g| g.prefab().id == id && near(g, m));
            all.count()
        };
        let (young, stuck) = (many("seedling", 40.0), many("stuck_seed", 40.0));
        println!("out {out}: {young} seedlings, {stuck} stuck seeds");
        assert!(young > 40 && stuck > 8, "{young} and {stuck}");
        assert_eq!(many("seedling", 60.0), young, "none farther off");
        // toward it where it comes out, away from it where it goes in
        let (mut to, mut n) = (0.0, 0.0);
        for g in all.iter().filter(|g| g.prefab().id == "moss_stalk") {
            let f = LocalFrame::new(g.frame, r_m);
            let far = f.to_m(&at);
            let flat = far[0].hypot(far[2]);
            if !(8.0..35.0).contains(&flat) {
                continue;
            }
            let g_up = Ground(w.field()).gravity(&g.frame.pos());
            let g_up = f.dir_to_m(&g.frame.pos(), &scale(&snorm(&g_up), -1.0));
            // how gravity's up leans from the stalk's: the other way round
            to -= (g_up[0] * far[0] + g_up[2] * far[2]) / flat;
            n += 1.0;
        }
        println!("  {n} stalks lean {:.2} toward it", to / n);
        let to = if out { to / n } else { -to / n };
        assert!(n > 10.0 && to > 0.15, "{to} of {n}");
        let homes = w.homes_near(&at, 90.0);
        let live = |k: u32| homes.iter().filter(|h| h.0.kind == k).count();
        println!(
            "  {} mayflies, {} feeders",
            live(KIND_MAYFLY),
            live(KIND_FEEDER)
        );
        assert!(live(KIND_MAYFLY) > 0);
    }
}

/// The mayfly turns its head to the flow, flits away when you come close, and flees into
/// the current when it is hurt.
#[test]
fn the_mayfly_sits_in_the_flow_and_is_shy() {
    let mut w = tree(2);
    let slot = crate::solid::spawn_slot();
    w.teleport_to(w.beside_root(slot, true).unwrap());
    w.wait_for_ground(Duration::from_secs(60));
    let at = w.mouth(slot, true).expect("a way through");
    let r_m = w.params.r_meters;
    // some way off, and you farther
    let up = snorm(&scale(&Ground(w.field()).gravity(&at), -1.0));
    let side = complete_basis(&at.p, &[up])[1];
    let there = |m: f64| {
        let mut p = Position::new(at.cell, exp_map(&at.p, &side, m / r_m));
        p.p = exp_map(&p.p, &snorm(&tangent_at(&p.p, &up)), 4.0 / r_m);
        p.rechart();
        p
    };
    w.teleport_to(there(45.0));
    w.wait_for_ground(Duration::from_secs(60));
    run(&mut w, 60);
    alone(&mut w);
    let e = w.engine.store.spawn(KIND_MAYFLY, there(22.0));
    w.engine.spatial.insert(e, there(22.0));
    run(&mut w, 900);
    let you = |w: &World| {
        let s = w.engine.store.pos(e).unwrap();
        s.dist(&w.body_pos()) * r_m
    };
    let current = |w: &World| {
        let s = w.engine.store.pos(e).unwrap();
        w.currents_near(&s, 500.0)[0].near(&s).2 * r_m
    };
    let body = w.creatures().find(|c| c.entity == e).expect("it lives");
    assert!(!body.flies);
    let walker = &w.creatures.walkers[&e];
    let c = w.senses(e, walker).current.expect("a current near");
    let off = (-c.flow[0]).atan2(c.flow[2]).abs();
    println!("{off:.2} rad off the flow, {:.0} m from you", you(&w));
    assert!(off < 0.4, "it looks {off} rad past the flow");
    // you come close
    let pos = w.engine.store.pos(e).unwrap();
    w.teleport_to(pos);
    run(&mut w, 150);
    println!("{:.0} m after you came", you(&w));
    assert!(you(&w) > 7.0, "{} m", you(&w));
    // and hurt it
    w.hurt(e, 10.0);
    run(&mut w, 390);
    println!("{:.0} m from the current when hurt", current(&w));
    assert!(w.creatures().any(|c| c.entity == e && c.flies));
    assert!(current(&w) < 15.0, "{} m", current(&w));
    run(&mut w, 1200);
    assert!(
        w.creatures().any(|c| c.entity == e && !c.flies),
        "it never lands"
    );
}

#[test]
fn part_of_a_pocket_moves_or_is_dropped() {
    let mut w = branch();
    alone(&mut w);
    give(&mut w, "piece_wood", 10);
    let from = (0..29)
        .find(|&i| w.pocket(i) == Some(("piece_wood", 10)))
        .unwrap() as u16;
    let free: Vec<u16> = (0..29)
        .filter(|&i| w.pocket(i as usize).is_none())
        .collect();
    w.shift_pocket(from, free[0], 4);
    assert_eq!(w.pocket(from as usize), Some(("piece_wood", 6)));
    assert_eq!(w.pocket(free[0] as usize), Some(("piece_wood", 4)));
    give(&mut w, "silk", 1);
    let silk = (0..29)
        .find(|&i| w.pocket(i).is_some_and(|p| p.0 == "silk"))
        .unwrap() as u16;
    w.shift_pocket(from, silk, 2);
    assert_eq!(
        w.pocket(from as usize),
        Some(("piece_wood", 6)),
        "no part of a swap"
    );
    let lay = w.items().count();
    assert_eq!(w.drop_pocket(from, 2), 2);
    assert_eq!((w.have("piece_wood"), w.items().count()), (8, lay + 1));
    assert_eq!(w.drop_pocket(from, 99), 4, "no more than there is");
    assert_eq!(w.drop_pocket(from, 1), 0, "nothing is left");
    let body = w.engine.body;
    w.hurt(body, 1e9);
    run(&mut w, 2);
    assert!(w.is_dead());
    let before = w.items().count();
    assert_eq!(
        w.drop_pocket(free[0], 1),
        0,
        "the dead drop nothing by hand"
    );
    assert_eq!(w.pocket(free[0] as usize), Some(("piece_wood", 4)));
    assert_eq!(w.items().count(), before);
}

#[test]
fn the_hotbar_is_not_the_pouch() {
    let mut w = branch();
    alone(&mut w);
    give(&mut w, "sap", 5);
    let sap = (0..29)
        .find(|&i| w.pocket(i).is_some_and(|p| p.0 == "sap"))
        .unwrap();
    w.shift_pocket(sap as u16, 31, 5);
    assert_eq!((w.pocket(sap), w.pocket(31)), (None, Some(("sap", 5))));
    give(&mut w, "sap", 2);
    assert_eq!(
        w.pocket(31),
        Some(("sap", 7)),
        "it joins its like there first"
    );
    give(&mut w, "silk", 1);
    let silk = (0..29)
        .find(|&i| w.pocket(i).is_some_and(|p| p.0 == "silk"))
        .unwrap();
    w.shift_pocket(silk as u16, 31, 1);
    assert_eq!(
        (w.pocket(silk), w.pocket(31)),
        (Some(("sap", 7)), Some(("silk", 1)))
    );
    give(&mut w, "silk", 1);
    w.shift_pocket(33, 0, 1);
    assert_eq!((w.have("silk"), w.pocket(31)), (2, Some(("silk", 2))));
    assert!(w.charm(31).is_none());
    let saved = w.save();
    w.load(&saved).unwrap();
    assert_eq!(w.pocket(31), Some(("silk", 2)));
}

#[test]
fn crafting_pays_from_the_pouch_first() {
    let mut w = branch();
    alone(&mut w);
    give(&mut w, "piece_wood", 6);
    let wood = (0..29)
        .find(|&i| w.pocket(i) == Some(("piece_wood", 6)))
        .unwrap();
    w.shift_pocket(wood as u16, 30, 3);
    assert_eq!(w.pocket(wood), Some(("piece_wood", 3)));
    assert_eq!(w.pocket(30), Some(("piece_wood", 3)));
    assert!(w.pay(&[("piece_wood", 4)]));
    assert_eq!(w.pocket(wood), None);
    assert_eq!(w.pocket(30), Some(("piece_wood", 2)));
}

#[test]
fn grafting_spends_the_actual_stack() {
    let mut w = branch();
    alone(&mut w);
    hold(&mut w, web::Button::Left, Spell::Sever);
    let frame = w.traveller_frame().anchor;
    w.survival.as_mut().unwrap().stations.push(Station {
        kind: StationKind::Loom,
        frame,
    });
    give(&mut w, "graft_bolt", 2);
    w.shift_pocket(0, 31, 1);
    assert!(w.weave_put(3, Some(31)), "{}", notice(&w));
    assert_eq!(w.pocket(31), None);
    assert_eq!(w.pocket(0), Some(("graft_bolt", 1)));
    assert_eq!(w.have("graft_bolt"), 1);
}

pub(super) fn wand(w: &World) -> &Wand {
    &state(w).wands[&w.held().unwrap().own]
}

fn set_mana(w: &mut World, mana: f64) {
    let own = w.held().unwrap().own;
    w.survival
        .as_mut()
        .unwrap()
        .wands
        .get_mut(&own)
        .unwrap()
        .mana = mana;
}

#[test]
fn you_start_with_a_wand_in_your_hand() {
    let w = branch();
    assert_eq!(w.pocket(29), Some(("twig_wand", 1)));
    assert_eq!(state(&w).selected, Some(0));
    assert_ne!(w.held().unwrap().own, 0);
    assert_eq!(wand(&w).mana, 100.0);
    assert_eq!(wand(&w).web, Web::first());
}

#[test]
fn only_what_you_hold_acts() {
    let mut w = branch();
    alone(&mut w);
    let (spot, i, at) = nearest(&w, "twig");
    assert!(w.with_survival(|s, w| s.hit(w, spot, i, 25.0, false)));
    go_to(&mut w, &at);
    // glowcaps nearby can load at any time
    let wand_lights = |w: &World| w.slice_sources().filter(|l| l.color == WAND_COLOR).count();
    assert_eq!(wand_lights(&w), 1);
    w.select_place(1);
    assert!(w.held().is_none());
    assert!(state(&w).lights(&w));
    run(&mut w, 30);
    assert!(!state(&w).lights(&w) && !state(&w).perceives(&w));
    assert_eq!(wand_lights(&w), 0);

    press(&mut w, true);
    assert!(!state(&w).growths.is_cut(&spot, i));
    assert!(!state(&w).lights(&w));
    w.select_place(0);
    press(&mut w, true);
    assert!(state(&w).growths.is_cut(&spot, i));
    w.select_place(0);
    assert_eq!(state(&w).selected, None);
    assert!(w.held().is_none());
}

#[test]
fn continuous_never_complains() {
    for (button, told) in [(web::Button::Left, true), (web::Button::Steady, false)] {
        // without wood
        let mut w = branch();
        alone(&mut w);
        hold(&mut w, button, Spell::Bind);
        press(&mut w, true);
        assert_eq!(notice(&w), if told { "Bind takes 2 wood" } else { "" });
        // off the ground
        give(&mut w, "piece_wood", 2);
        w.survival.as_mut().unwrap().notice_until = 0;
        hold(&mut w, button, Spell::Bind);
        w.player.grounded = false;
        press(&mut w, true);
        let text = if told { "Stand on something first" } else { "" };
        assert_eq!(notice(&w), text);
        assert_eq!(w.have("piece_wood"), 2);
        // with a full pouch, from the wand and where a Bolt hatches
        let mut w = branch();
        alone(&mut w);
        let (spot, i, at) = nearest(&w, "twig");
        go_to(&mut w, &at);
        let silk = w.item_kinds().by_id("silk").unwrap();
        w.give(silk, 5000);
        for hatched in [false, true] {
            w.survival.as_mut().unwrap().notice_until = 0;
            hold(&mut w, button, Spell::Sever);
            w.survival
                .as_mut()
                .unwrap()
                .growths
                .wound(spot, i, 39.9, w.engine.now);
            if hatched {
                let mut s = w.survival.take().unwrap();
                let source = Source {
                    wand: 1,
                    button,
                    cell: 2,
                };
                let way = scale(&Ground(w.field()).gravity(&at), -1.);
                let from = wand::From::Place {
                    at,
                    way: snorm(&way),
                    on: None,
                };
                s.cast_spell(
                    &mut w,
                    Spell::Sever,
                    &web::Numbers::default(),
                    &from,
                    source,
                    false,
                );
                w.survival = Some(s);
            } else {
                press(&mut w, true);
            }
            assert_eq!(notice(&w), if told { "The pouch is full" } else { "" });
            assert!(!state(&w).growths.is_cut(&spot, i));
        }
    }
}

#[test]
fn a_press_eats_one() {
    let mut w = branch();
    alone(&mut w);
    w.hurt(w.engine.body, 40.0);
    give(&mut w, "mushroom", 3);
    w.shift_pocket(0, 30, 3);
    w.select_place(1);
    for _ in 0..120 {
        press(&mut w, true);
    }
    assert_eq!(w.have("mushroom"), 2);
    run(&mut w, 1);
    press(&mut w, true);
    assert_eq!(w.have("mushroom"), 1);
    run(&mut w, 32);
    press(&mut w, false);
    assert!(w.held().is_none());
}

#[test]
fn wands_fill_in_the_hotbar_only() {
    let mut w = branch();
    alone(&mut w);
    give(&mut w, "ash_wand", 1);
    run(&mut w, 1);
    for item in w.survival.as_mut().unwrap().wands.values_mut() {
        item.mana = 10.0;
    }
    let first = w.held().unwrap().own;
    w.select_place(1);
    run(&mut w, 60);
    assert_eq!(state(&w).wands.len(), 2);
    for (&id, item) in &state(&w).wands {
        let expected = if id == first { 13.0 } else { 10.0 };
        assert!((item.mana - expected).abs() < 1e-8);
    }
}

#[test]
fn it_may_go_while_you_use_it() {
    let mut w = branch();
    alone(&mut w);
    hold(&mut w, web::Button::Left, Spell::Bolt);
    press(&mut w, true);
    let own = w.held().unwrap().own;
    let mana = wand(&w).mana;
    w.shift_pocket(29, 0, 1);
    for _ in 0..60 {
        press(&mut w, true);
    }
    assert!(w.held().is_none());
    assert_eq!(state(&w).wands[&own].mana, mana);
}

#[test]
fn sap_fills_the_wand_in_use() {
    let mut w = branch();
    alone(&mut w);
    set_mana(&mut w, 30.0);
    give(&mut w, "sap", 3);
    w.shift_pocket(0, 30, 2);
    w.select_place(1);
    press(&mut w, true);
    assert_eq!(w.pocket(30), Some(("sap", 1)));
    assert_eq!(w.pocket(0), Some(("sap", 1)));
    let (cell, own) = w.wand_in_use().unwrap();
    assert_eq!(cell, 29);
    assert!((state(&w).wands[&own].mana - 50.0).abs() < 0.1);
}

#[test]
fn the_last_save_before_the_hotbar_opens() {
    let mut w = branch();
    w.load(include_bytes!("../../../tests/data/world-living10.sav"))
        .unwrap();
    assert_eq!(state(&w).selected, Some(0));
    assert_eq!(w.pocket(29), Some(("ash_wand", 1)));
    assert_eq!(wand(&w).mana, 61.0);
    assert_eq!(
        wand(&w).web,
        Web::of_sockets(
            true,
            [Spell::Sever, Spell::Bolt, Spell::Light, Spell::Silk].map(Some)
        )
        .0
    );
    assert_eq!(w.pocket(30), Some(("sap", 12)));
    assert_eq!(w.pocket(31), None);
    assert_eq!(w.pocket(32), Some(("mushroom", 3)));
    assert_eq!((w.pocket(3), w.pocket(9)), (None, None));
}

#[test]
fn an_ash_wand_grows_from_a_twig_wand() {
    let mut w = branch();
    alone(&mut w);
    let frame = w.traveller_frame().anchor;
    w.survival.as_mut().unwrap().stations.push(Station {
        kind: StationKind::Grafting,
        frame,
    });
    for &(id, n) in goods::recipe("ash_wand").unwrap().needs {
        give(&mut w, id, 3 * n);
    }
    give(&mut w, "twig_wand", 1);
    run(&mut w, 1);
    set_mana(&mut w, 37.0);
    let own = w.held().unwrap().own;
    let mut web = wand(&w).web.clone();
    web.grow_into_ash();
    assert!(w.craft("ash_wand"));
    assert_eq!(w.pocket(29), Some(("ash_wand", 1)));
    assert_eq!(w.held().unwrap().own, own);
    assert_eq!((wand(&w).mana, wand(&w).web.clone()), (37.0, web));
    assert!(w.craft("ash_wand"));
    assert_eq!(w.have("ash_wand"), 2);
    assert!(!w.craft("ash_wand"));
    assert_eq!(notice(&w), "You need a twig wand");
    assert_eq!(w.have("amber"), 1);
}

#[test]
fn a_dropped_wand_keeps_what_it_is() {
    let mut w = branch();
    alone(&mut w);
    hold(&mut w, web::Button::Left, Spell::Bolt);
    set_mana(&mut w, 40.0);
    let own = w.held().unwrap().own;
    give(&mut w, "ash_wand", 1);
    run(&mut w, 1);
    set_mana(&mut w, 40.0);
    assert_eq!(w.drop_pocket(29, 1), 1);
    assert_eq!(w.drop_pocket(0, 1), 1);
    assert!(w.wand_in_use().is_none());
    press(&mut w, true);
    assert_eq!(w.items.lying.len(), 2);
    let body = w.body_at();
    for l in w.items.lying.values_mut() {
        l.thrown = false;
        l.frame.anchor = body;
        l.still = true;
    }
    run(&mut w, 10);
    assert_eq!(w.have("ash_wand"), 2);
    assert!(w.wand_in_use().is_none());
    let bag = w.items.satchel().unwrap().slots();
    assert_ne!(bag[0].unwrap().own, bag[1].unwrap().own);
    assert!(bag.iter().flatten().any(|a| a.own == own));
    assert_eq!(state(&w).wands[&own].mana, 40.0);
    assert_eq!(
        state(&w).wands[&own].web.cells[2].unwrap().knot,
        Knot::Spell(Spell::Bolt)
    );
}

#[test]
fn a_save_keeps_every_wand() {
    let mut w = branch();
    alone(&mut w);
    hold(&mut w, web::Button::Left, Spell::Bolt);
    give(&mut w, "twig_wand", 2);
    run(&mut w, 1);
    for (&id, wand) in &mut w.survival.as_mut().unwrap().wands {
        wand.mana = 30.0 + f64::from(id);
    }
    w.select_place(0);
    assert_eq!(w.drop_pocket(0, 1), 1);
    let all = |w: &World| {
        let wands: Vec<_> = state(w)
            .wands
            .iter()
            .map(|(&id, a)| (id, a.mana, a.web.clone()))
            .collect();
        let ground: Vec<_> = w.items.lying.values().map(|l| l.stack).collect();
        (wands, ground, w.containers().clone(), state(w).selected)
    };
    let before = all(&w);
    assert_eq!(before.0.len(), 3);
    assert_eq!(before.3, None);
    let saved = w.save();
    w.load(&saved).unwrap();
    assert_eq!(all(&w), before);
}

/// Put just one growth in reach and under the cursor.
fn within_reach(w: &mut World, what: u8, index: u8) {
    let mut f = w.eyes_now();
    f.step([0.0, -PREFABS[what as usize].middle, -1.6]);
    let growths = &mut w.survival.as_mut().unwrap().growths;
    growths.arrange(Patch {
        at: f.anchor.pos(),
        open: 1.0,
        light: ([0.0; 4], 1.0),
        growths: vec![Growth {
            what,
            model: PREFABS[what as usize].models[0],
            index,
            size: 1.0,
            frame: f.anchor,
        }],
    });
}

#[test]
fn twigs_seeds_and_small_mushrooms_need_no_wand() {
    let mut w = branch();
    alone(&mut w);
    let own = w.held().unwrap().own;
    w.select_place(0);
    for (i, (what, id)) in [
        (TWIG, "piece_wood"),
        (STUCK, "seed"),
        (GLOWCAP, "glowcap"),
        (FERN, ""),
        (RESIN, ""),
        (SPLINTER, ""),
    ]
    .into_iter()
    .enumerate()
    {
        within_reach(&mut w, what, i as u8);
        assert_eq!(w.pick_up_ahead(), !id.is_empty(), "{what}");
        if !id.is_empty() {
            assert_eq!(w.have(id), 1);
            assert!(!w.pick_up_ahead());
        }
    }
    assert_eq!(state(&w).wands[&own].mana, 100.0);
}

#[test]
fn three_twigs_make_a_wand() {
    let mut w = branch();
    alone(&mut w);
    w.drop_pocket(29, 1);
    for i in 0..3 {
        within_reach(&mut w, TWIG, i);
        assert!(w.pick_up_ahead());
    }
    assert_eq!(w.have("piece_wood"), 3);
    assert!(w.craft("twig_wand"));
    run(&mut w, 1);
    assert_eq!(w.pocket(0), Some(("twig_wand", 1)));
    assert!(w.held().is_none());
    w.shift_pocket(0, 29, 1);
    assert_eq!(wand(&w).web, Web::handmade());
    give(&mut w, "piece_wood", 4);
    give(&mut w, "silk", 28 * 40);
    let before = w.containers().clone();
    assert!(!w.craft("twig_wand"));
    assert_eq!(notice(&w), "The pouch is full");
    assert_eq!(&before, w.containers());
}

mod numbered_spells {
    use super::super::super::creatures::tests::{creature, put};
    use super::super::wand::{From, Source};
    use super::super::web::{Button, Numbers};
    use super::*;

    const SOURCE: Source = Source {
        wand: 1,
        button: Button::Left,
        cell: 2,
    };
    fn place(w: &World, at: Position) -> From {
        let way = scale(&Ground(w.field()).gravity(&at), -1.);
        From::Place {
            at,
            way: snorm(&way),
            on: None,
        }
    }
    fn fire(w: &mut World, spell: Spell, by: Numbers, from: From) -> End {
        let mut s = w.survival.take().unwrap();
        let source = Source {
            cell: if spell == Spell::Sail { 3 } else { 2 },
            ..SOURCE
        };
        let end = s.cast_spell(w, spell, &by, &from, source, false);
        w.survival = Some(s);
        end
    }
    fn fresh() -> World {
        let mut w = branch();
        alone(&mut w);
        w
    }
    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 0.001, "{a} != {b}");
    }
    fn endpoint(end: End) -> Position {
        let End::Place { at, .. } = end else {
            panic!("{end:?}")
        };
        at
    }
    #[test]
    fn every_aimed_spell_turns() {
        use super::super::web::ARC;
        // no time passes between them, so nothing moves or grows
        let mut w = fresh();
        w.player.pitch = -0.18;
        w.give(w.good_kind("piece_wood"), 9);
        let eyes = w.eyes_now();
        for spell in [
            Spell::Sever,
            Spell::Bind,
            Spell::Silk,
            Spell::Gravity,
            Spell::Impulse,
        ] {
            let x = [ARC, 0., -ARC].map(|turn| {
                let by = Numbers {
                    turn,
                    ..Default::default()
                };
                let [x, _, z] = eyes.to_m(&endpoint(fire(&mut w, spell, by, From::Wand)));
                (-x).atan2(-z)
            });
            assert!(x[0] - x[1] > 0.6 * ARC, "{spell:?} left: {x:?}");
            assert!(x[1] - x[2] > 0.6 * ARC, "{spell:?} right: {x:?}");
        }
    }

    #[test]
    fn each_spell_from_the_wand_and_from_a_place() {
        for local in [true, false] {
            let mut w = fresh();
            let (spot, i, at) = nearest(&w, "twig");
            assert!(w.with_survival(|s, w| s.hit(w, spot, i, 25.0, false)));
            if local {
                go_to(&mut w, &at);
            }
            let from = if local { From::Wand } else { place(&w, at) };
            let end = fire(&mut w, Spell::Sever, Numbers::default(), from);
            assert!(state(&w).growths.is_cut(&spot, i));
            endpoint(end);
            // Start the bridge check without wood from the Sever check.
            let mut w = fresh();
            w.player.pitch = -0.3;
            let at = w.sight(30.).unwrap();
            let origin = if local { From::Wand } else { place(&w, at) };
            for (s, way, ticks) in [
                (Spell::Silk, Way::Strand, 420),
                (Spell::Gravity, Way::Fall, 600),
            ] {
                let end = fire(&mut w, s, Numbers::default(), origin);
                close(endpoint(end).dist(&at) * w.params.r_meters, 0.);
                let ride = state(&w).ride.unwrap();
                assert_eq!((ride.way, ride.until - w.now()), (way, ticks));
            }
            let end = fire(&mut w, Spell::Impulse, Numbers::default(), origin);
            close(endpoint(end).dist(&at) * w.params.r_meters, 0.);
            assert_eq!(state(&w).bursts.len(), 1);
            give(&mut w, "piece_wood", 2);
            let end = fire(&mut w, Spell::Bind, Numbers::default(), origin);
            let b = w.bridges.last().unwrap();
            close(b.from.dist(&b.to) * w.params.r_meters, 8.);
            close(endpoint(end).dist(&b.to) * w.params.r_meters, 0.);
            assert_eq!(w.have("piece_wood"), 0);
            let end = fire(&mut w, Spell::Light, Numbers::default(), origin);
            assert!(matches!(end, End::Light(_)));
            if local {
                assert!(state(&w).lights(&w));
            } else {
                let l = state(&w).lit.last().unwrap();
                assert_eq!((l.lasts, l.range), (300, 45.));
            }
            let end = fire(&mut w, Spell::Bolt, Numbers::default(), origin);
            assert!(matches!(end, End::Bolt(_)));
            for s in [Spell::Perception, Spell::Sail] {
                let origin = if local {
                    From::Wand
                } else {
                    place(&w, w.body_pos())
                };
                assert!(
                    matches!(fire(&mut w,s,Numbers::default(),origin),End::On(e) if e==w.engine.body)
                );
                assert!(state(&w)
                    .worn
                    .iter()
                    .any(|a| a.spell == s && a.lasts == if s == Spell::Sail { 240 } else { 300 }));
            }
        }
    }

    #[test]
    fn numbers_change_what_they_should() {
        let mut w = fresh();
        let e = creature(&mut w, KIND_SPIDER);
        put(&mut w, e, 60., 10., 0.);
        run(&mut w, 2);
        let at = w.engine.store.pos(e).unwrap();
        let there = place(&w, at);
        fire(
            &mut w,
            Spell::Silk,
            Numbers {
                duration: 0.1,
                ..Default::default()
            },
            there,
        );
        assert_eq!(state(&w).tied[&e] - w.now(), 30);
        fire(
            &mut w,
            Spell::Gravity,
            Numbers {
                power: 0.1,
                ..Default::default()
            },
            there,
        );
        close(state(&w).shoved[&e].hurts, 3.);
        let boom = place(&w, w.body_pos());
        let before = w.player.vel;
        fire(
            &mut w,
            Spell::Impulse,
            Numbers {
                power: 2.,
                size: 2.,
                ..Default::default()
            },
            boom,
        );
        let by = state(&w).shoved[&e].by;
        close(by[0].hypot(by[2]), 18.);
        close(
            (w.player.vel[0] - before[0]).hypot(w.player.vel[2] - before[2]) * w.params.r_meters,
            18.,
        );
        let mut w = fresh();
        let e = creature(&mut w, KIND_SPIDER);
        put(&mut w, e, 60., 10., 0.);
        run(&mut w, 2);
        let at =
            w.creatures.walkers[&e]
                .frame
                .to_h([0., Kind::of(KIND_SPIDER).unwrap().middle, 0.]);
        look_at(&mut w, &at);
        clear_but(&mut w, None);
        let hp = w.engine.store.health(e).unwrap();
        fire(
            &mut w,
            Spell::Bolt,
            Numbers {
                power: 2.,
                ..Default::default()
            },
            From::Wand,
        );
        run(&mut w, 15);
        close(hp - w.engine.store.health(e).unwrap(), 80.);
        let mut w = fresh();
        let twig = nearest(&w, "twig");
        clear_but(&mut w, Some((twig.0, twig.1)));
        let at = w.body_pos();
        let origin = place(&w, at);
        for (speed, reach, ticks) in [(1., 1., 90), (2., 1., 45), (1., 0.5, 45)] {
            let End::Bolt(id) = fire(
                &mut w,
                Spell::Bolt,
                Numbers {
                    speed,
                    reach,
                    ..Default::default()
                },
                origin,
            ) else {
                panic!()
            };
            run(&mut w, ticks - 1);
            assert!(w.fights.landed.is_empty());
            run(&mut w, 1);
            let (landed, point, _, hit) = w.fights.landed[0];
            assert_eq!((landed, hit), (id, None));
            close(point.dist(&at) * w.params.r_meters, 90. * reach);
        }
        give(&mut w, "piece_wood", 2);
        fire(
            &mut w,
            Spell::Bind,
            Numbers {
                reach: 0.5,
                ..Default::default()
            },
            From::Wand,
        );
        let b = w.bridges.last().unwrap();
        close(b.from.dist(&b.to) * w.params.r_meters, 4.);
        let (spot, i, at) = twig;
        let p = LocalFrame::new(w.frame_at(&at), w.params.r_meters).to_h([3., 0., 0.]);
        let origin = place(&w, p);
        for size in [1., 2.] {
            fire(
                &mut w,
                Spell::Sever,
                Numbers {
                    size,
                    ..Default::default()
                },
                origin,
            );
            assert!(!state(&w).growths.is_cut(&spot, i));
            close(
                state(&w).growths.lost(spot, i, w.now()),
                if size == 2. { 25. } else { 0. },
            );
        }
    }

    #[test]
    fn silk_and_gravity_take_everyone_in_their_range() {
        let mut w = fresh();
        for side in [-1., 1.] {
            let at = w.stand_ahead(1., side).unwrap().anchor.pos();
            w.enqueue(Command::Spawn {
                kind: KIND_SPIDER,
                at,
            });
        }
        run(&mut w, 2);
        let origin = place(&w, w.body_pos());
        for s in [Spell::Silk, Spell::Gravity] {
            fire(&mut w, s, Numbers::default(), origin);
            assert!(state(&w).ride.is_none());
        }
        assert_eq!((state(&w).tied.len(), state(&w).shoved.len()), (2, 2));
        w.drop_creatures();
        for s in [Spell::Silk, Spell::Gravity] {
            fire(&mut w, s, Numbers::default(), origin);
            assert!(state(&w).ride.is_some());
        }
    }

    #[test]
    fn what_achieves_nothing_still_has_an_end() {
        let mut w = fresh();
        w.player.pitch = 1.5;
        let eyes = w.eyes_now().anchor.pos();
        for (s, d) in [
            (Spell::Silk, 32.),
            (Spell::Sever, 3.8),
            (Spell::Bind, 8.),
            (Spell::Impulse, 26.),
        ] {
            let end = fire(&mut w, s, Numbers::default(), From::Wand);
            close(endpoint(end).dist(&eyes) * w.params.r_meters, d);
        }
        assert!(state(&w).ride.is_none());
        give(&mut w, "piece_wood", 2);
        w.player.grounded = false;
        fire(&mut w, Spell::Bind, Numbers::default(), From::Wand);
        assert_eq!(w.have("piece_wood"), 2);
    }

    #[test]
    fn perception_and_glide_reach_who_is_near() {
        let mut w = fresh();
        let e = creature(&mut w, KIND_SPIDER);
        put(&mut w, e, 60., 10., 0.);
        run(&mut w, 2);
        let at = w.engine.store.pos(e).unwrap();
        let mut f = w.creatures.walkers[&e].frame;
        f.step([1., 0., 0.]);
        let boom = place(&w, f.anchor.pos());
        let there = place(&w, at);
        let push = |w: &mut World| {
            fire(w, Spell::Impulse, Numbers::default(), boom);
            let by = state(w).shoved[&e].by;
            by[0].hypot(by[2])
        };
        let ordinary = push(&mut w);
        for s in [Spell::Perception, Spell::Sail] {
            assert!(matches!(fire(&mut w,s,Numbers::default(),there),End::On(who) if who==e));
        }
        assert!(state(&w).keen.contains_key(&e) && state(&w).gliding.contains_key(&e));
        assert!(!state(&w).sails(w.now()) && !state(&w).perceives(&w));
        close(push(&mut w), 2. * ordinary);
        fire(
            &mut w,
            Spell::Gravity,
            Numbers {
                duration: 0.1,
                ..Default::default()
            },
            there,
        );
        let hp = w.engine.store.health(e);
        run(&mut w, 30);
        assert_eq!(hp, w.engine.store.health(e));
        for s in [Spell::Perception, Spell::Sail] {
            fire(&mut w, s, Numbers::default(), From::Wand);
        }
        assert!(state(&w).sails(w.now()) && state(&w).perceives(&w));
    }

    #[test]
    fn an_effect_fades_at_its_end() {
        let mut a = Worn {
            spell: Spell::Light,
            source: SOURCE,
            range: 45.,
            lasts: 300,
            until: 300,
            held: false,
        };
        for (now, n) in [(269, 1.), (285, 0.5), (300, 0.)] {
            close(a.strength(now), n);
        }
        a.lasts = 30;
        a.until = 30;
        close(a.strength(15), 0.5);
        a.held = true;
        close(a.strength(1000), 1.);
        a.release(1000);
        close(a.strength(1030), 0.);
    }
    #[test]
    fn lights_left_behind_are_16_at_most() {
        let mut w = fresh();
        let origin = place(&w, w.body_pos());
        for _ in 0..17 {
            fire(&mut w, Spell::Light, Numbers::default(), origin);
        }
        assert_eq!(state(&w).lit.len(), 16);
        assert_eq!(state(&w).lit.last().unwrap().id - state(&w).lit[0].id, 15);
    }
}

#[test]
fn wood_in_the_hand_strikes() {
    use super::super::creatures::tests::{put, spider};
    for first in [true, false] {
        let mut w = branch();
        alone(&mut w);
        let id = w.held().unwrap().own;
        w.shift_pocket(29, 0, 1);
        give(&mut w, "piece_wood", 1);
        w.shift_pocket(1, 29, 1);
        let e = spider(&mut w);
        let mana = state(&w).wands[&id].mana;
        for (d, damage) in [(2., 30.), (2.5, 0.)] {
            put(&mut w, e, 60., d, 0.);
            run(&mut w, 1); // set_down queues the walker for its first tick
            let at = w.engine.store.pos(e).unwrap();
            look_at(&mut w, &at);
            let before = w.engine.store.health(e).unwrap();
            for _ in 0..61 {
                press(&mut w, first)
            }
            assert_eq!(
                before - w.engine.store.health(e).unwrap(),
                damage,
                "{d} m, left: {first}"
            );
            assert_eq!(w.pocket(29), Some(("piece_wood", 1)));
            assert_eq!(state(&w).wands[&id].mana, mana);
        }
    }
}

#[test]
fn never_without_sever() {
    let mut w = branch();
    alone(&mut w);
    // Start with no items, even on the ground.
    w.items
        .containers
        .get_mut(items::HOTBAR)
        .unwrap()
        .take_from(0, 1);
    w.survival.as_mut().unwrap().wands.clear();
    assert!((0..33).all(|i| w.pocket(i).is_none()));
    for i in 0..7 {
        let (_, _, at) = nearest(&w, "twig");
        go_to(&mut w, &at);
        assert!(w.pick_up_ahead(), "twig {i}");
    }
    w.shift_pocket(0, 29, 7);
    assert_eq!(w.pocket(29), Some(("piece_wood", 7)));
    for (id, good) in [
        ("bast", "fibre"),
        ("bast", "fibre"),
        ("resin_drop", "piece_resin"),
        ("resin_drop", "piece_resin"),
        ("shell", "chitin"),
        ("sap_blister", "sap"),
    ] {
        let (spot, i, at) = nearest(&w, id);
        go_to(&mut w, &at);
        for _ in 0..12 {
            w.update(
                TICK_S,
                &FrameInput {
                    player: Input {
                        forward: 1.,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            );
        }
        let g = state(&w)
            .growths
            .get(&spot)
            .unwrap()
            .growths
            .iter()
            .find(|g| g.index == i)
            .unwrap();
        let middle = LocalFrame::new(g.frame, w.params.r_meters).to_h([
            0.,
            g.prefab().middle * g.size as f64,
            0.,
        ]);
        look_at(&mut w, &middle);
        let before = w.have(good);
        for _ in 0..400 {
            press(&mut w, true);
            if w.have(good) > before {
                break;
            }
        }
        assert!(
            w.have(good) > before,
            "{id} at {:?}: {}",
            w.eyes_now().to_m(&middle),
            notice(&w)
        );
    }
    assert!(w.craft("grafting"), "{}", notice(&w));
    assert!(w.craft("twig_wand"), "{}", notice(&w));
    assert!(w.craft("graft_sever"), "{}", notice(&w));
    run(&mut w, 1);
    let pocket = |w: &World, id: &str| {
        (0..29u16)
            .find(|&i| w.pocket(i as usize).is_some_and(|p| p.0 == id))
            .unwrap()
    };
    w.shift_pocket(pocket(&w, "twig_wand"), 29, 1);
    assert!(
        w.graft(2, Some(pocket(&w, "graft_sever"))),
        "{}",
        notice(&w)
    );
    assert_eq!(
        wand(&w).web.cells[2].unwrap().knot,
        Knot::Spell(Spell::Sever)
    );
    assert_eq!(w.have("graft_sever"), 0);
}
