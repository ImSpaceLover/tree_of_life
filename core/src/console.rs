//! The in-game console: one line in, one line out. The Godot HUD and
//! `h3-cli console` share this parser, so a command behaves the same in both.
//!
//! Commands (space-separated, the first token dispatches):
//!
//! ```text
//! teleport <u> <v> <w>   move the player in its cell's chart
//! spawn <kind> [u v w]   queue a spawn at the player's feet, or in the chart; the
//!                        kind is a number, or a creature, which appears ahead of you
//! order <ahead> <turn>   send every creature on (m/s, rad/s to the left)
//! order <ahead> <turn> <climb>  the same in the air (m/s up), for those with wings
//! order off              let them decide for themselves again
//! damage <amount>        queue damage on the player entity
//! kill                   kill the body: the camera spectates its death point
//! param <name> <value>   queue a world parameter change
//! fly | walk             set the player's movement mode
//! respawn                back to the spawn solid
//! spectator              let the camera fly on its own, or bring it back
//! time <scale>           time scale, 0..8 (clamped); 0 freezes the world
//! entities               every entity, with its active/dormant flag
//! gathered               what you carry, and what you aim at
//! spell [name]           take a digging spell in your hand, or name those you know
//! learn <spell>          know one more digging spell
//! give <material> <m³>   put some of a material into your satchel
//! throw <slot> [m³]      throw what is in a slot of the satchel on the ground
//! current [in]           to where the current leaves the first trunk, or goes in: once to
//!                        get near, and again when the ground there is loaded
//! events                 how many engine events are pending
//! preset <pc | low>      view distance and detail for a machine
//! sun <here | back>      put the sun where the camera looks, or back in its place
//! ```
//!
//! Everything that changes the tick (spawn, damage, param) is queued and
//! applies at the next tick boundary, like every other intent. Errors say
//! what was wrong; nothing here panics.

use crate::frame::Position;
use crate::lorentz::to_half;
use crate::materials::ALL;
use crate::params::Preset;
use crate::player::Mode;
use crate::testworld::TestWorld;
use crate::world::items::{M3, SATCHEL};
use crate::world::{
    creatures::{MAX_AHEAD, MAX_CLIMB, MAX_FLY, MAX_TURN},
    kind_named, Kind, World, ACTIVE_RADIUS, MAX_TIME_SCALE, PARAM_RANGES, RESPAWN_DELAY_S,
};
use h3_engine::commands::Command;
use h3_sim::walker::Order;

const USAGE: &str =
    "usage: teleport <u> <v> <w> | spawn <kind | spider | centipede | beetle> [u v w] \
     | order <ahead> <turn> [climb] | order off | damage <amount> \
     | kill | param <name> <value> | fly | walk | respawn | spectator | time <scale> \
     | entities | gathered | spell [name] | learn <spell> | give <material> <m³> | throw <slot> [m³] | current [in] | events | world <default|cylinder|sphere|hyperplane|new|kept> [radius or number] \
     | preset <pc|low> | sun <here|back>";

/// Run one console line against `world`; the answer is exactly one line.
pub fn run(world: &mut World, line: &str) -> String {
    let mut it = line.split_whitespace();
    let Some(cmd) = it.next() else {
        return format!("error: nothing to run — {USAGE}");
    };
    let args: Vec<&str> = it.collect();
    match cmd {
        "teleport" => teleport(world, &args),
        "spawn" => spawn(world, &args),
        "order" => order(world, &args),
        "damage" => damage(world, &args),
        "kill" => {
            if !args.is_empty() {
                return usage("kill takes no arguments");
            }
            kill(world)
        }
        "param" => param(world, &args),
        "fly" => {
            if !args.is_empty() {
                return usage("fly takes no arguments");
            }
            set_mode(world, Mode::Fly);
            "flying".to_string()
        }
        "walk" => {
            if !args.is_empty() {
                return usage("walk takes no arguments");
            }
            set_mode(world, Mode::Walk);
            "walking".to_string()
        }
        "respawn" => {
            if !args.is_empty() {
                return usage("respawn takes no arguments");
            }
            world.respawn();
            "respawned".to_string()
        }
        "spectator" => {
            if !args.is_empty() {
                return usage("spectator takes no arguments");
            }
            if world.toggle_spectator() {
                "spectator on".to_string()
            } else {
                "spectator off".to_string()
            }
        }
        "time" => time(world, &args),
        "entities" => {
            if !args.is_empty() {
                return usage("entities takes no arguments");
            }
            entities(world)
        }
        "gathered" => {
            if !args.is_empty() {
                return usage("gathered takes no arguments");
            }
            gathered(world)
        }
        "spell" => spell(world, &args),
        "learn" => learn(world, &args),
        "give" => give(world, &args),
        "throw" => throw(world, &args),
        "current" => match args.as_slice() {
            [] => to_current(world, true),
            ["in"] => to_current(world, false),
            _ => usage("current takes nothing or `in`"),
        },
        "world" => enter_world(world, &args),
        "sun" => match args.as_slice() {
            ["here"] => {
                // looking at it already is no reason to put it back
                world.sun_back();
                world.move_sun();
                "the sun is where you look".to_string()
            }
            ["back"] => {
                world.sun_back();
                "the sun is back in its place".to_string()
            }
            _ => usage("sun takes `here` or `back`"),
        },
        "preset" => match args.as_slice() {
            [name] => match Preset::parse(name) {
                Some(p) => {
                    world.params.use_preset(p);
                    let p = &world.params;
                    format!(
                        "preset {name}: view {} R, voxels to {} R, finest {} m",
                        p.view, p.voxel_range, p.voxel_m
                    )
                }
                None => format!("error: unknown preset `{name}` — pc or low"),
            },
            _ => usage("preset takes a name"),
        },
        "events" => {
            if !args.is_empty() {
                return usage("events takes no arguments");
            }
            format!("{} events pending", world.event_count())
        }
        other => format!("error: unknown command `{other}` — {USAGE}"),
    }
}

fn usage(what: &str) -> String {
    format!("error: {what} — {USAGE}")
}

/// Take a digging spell in your hand, or say which you know.
fn spell(world: &mut World, args: &[&str]) -> String {
    match args {
        [] => {}
        [id] if world.choose_spell_called(id) => {}
        [id] => return format!("error: you know no spell `{id}`"),
        _ => return usage("spell takes one name"),
    }
    let known: Vec<_> = world.known_spells().map(|s| s.id.as_str()).collect();
    format!("{} in hand, of {}", world.spell().id, known.join(", "))
}

fn learn(world: &mut World, args: &[&str]) -> String {
    match args {
        [id] if world.learn_spell(id) => format!("you know {id}"),
        [id] => format!("error: there is no spell `{id}`"),
        _ => usage("learn takes the name of a spell"),
    }
}

/// Put something into the satchel that nobody dug.
fn give(world: &mut World, args: &[&str]) -> String {
    let [what, m3] = args else {
        return usage(
            "give takes a material and how many m³, or how many pieces in the living tree",
        );
    };
    let Some(kind) = world.item_kinds().by_id(what) else {
        let all: Vec<_> = world.item_kinds().iter().map(|k| k.1.id.clone()).collect();
        return format!("error: unknown item `{what}` — {}", all.join(", "));
    };
    let Ok(m3) = m3.parse::<f64>() else {
        return usage("an amount is a number");
    };
    // the living tree counts pieces, not volumes
    if world.survival.is_some() {
        let left = world.give(kind, m3.max(0.0) as u64);
        return format!("gave {what}; {left} did not fit");
    }
    let left = world.give(kind, (m3.max(0.0) * M3 as f64) as u64);
    format!("gave {what}; {:.1} m³ did not fit", left as f64 / M3 as f64)
}

/// Throw all or some of what is in a slot of the satchel on the ground.
fn throw(world: &mut World, args: &[&str]) -> String {
    let (slot, m3) = match args {
        [slot] => (slot.parse::<u16>(), Ok(f64::INFINITY)),
        [slot, m3] => (slot.parse(), m3.parse::<f64>()),
        _ => return usage("throw takes a slot and, if not all of it, how many m³"),
    };
    let (Ok(slot), Ok(m3)) = (slot, m3) else {
        return usage("a slot is a number, and so is an amount");
    };
    let satchel = world.containers().get(SATCHEL);
    let Some(have) = satchel.and_then(|c| *c.slots().get(slot as usize)?) else {
        return format!("error: nothing is in slot {slot}");
    };
    let n = ((m3.max(0.0) * M3 as f64) as u64).min(have.n);
    world.enqueue(Command::Throw {
        from: (SATCHEL, slot),
        n,
    });
    let what = &world.item_kinds().get(have.kind).id;
    format!("threw {:.1} m³ of {what}", n as f64 / M3 as f64)
}

/// What you carry (m³ by material), and what the terrain you look at is made of.
fn gathered(world: &World) -> String {
    let have = ALL.iter().zip(world.gathered());
    let have: Vec<String> = have
        .map(|(m, cm3)| format!("{} {:.1}", m.id, cm3 as f64 / 1e6))
        .collect();
    let aim = world.aimed_material().map_or("nothing", |m| ALL[m].id);
    format!("{} m³, aiming at {aim}", have.join(", "))
}

/// `world <name> [radius in metres]`: a test world, or back to the trees.
fn enter_world(world: &mut World, args: &[&str]) -> String {
    let (name, radius) = match args {
        [name] => (name, None),
        [name, r] => (name, Some(r)),
        _ => return usage("world takes a name and, for the cylinder and the sphere, a radius"),
    };
    let Some(test) = TestWorld::parse(name) else {
        return format!("error: unknown world `{name}` — default, cylinder, sphere or hyperplane");
    };
    let radius = match radius.map(|r| test.parse_radius(r)) {
        None => None,
        Some(Ok(r)) => Some(r),
        Some(Err(e)) => return format!("error: {e}"),
    };
    world.enter_world(test, radius);
    format!("entered the {name} world")
}

/// Three finite numbers, each a valid argument on its own.
fn parse3(args: &[&str]) -> Result<[f64; 3], String> {
    let mut out = [0.0f64; 3];
    for (i, a) in args.iter().enumerate() {
        out[i] = a
            .parse()
            .map_err(|_| format!("error: bad number `{a}` — expected a finite number"))?;
        if !out[i].is_finite() {
            return Err(format!("error: `{a}` is not finite"));
        }
    }
    Ok(out)
}

const PAST_THE_EDGE: &str = "error: that is past the edge of the world";

fn to_current(world: &mut World, out: bool) -> String {
    let slot = crate::solid::spawn_slot();
    if let Some(at) = world.mouth(slot, out) {
        world.teleport_to(at);
        return "where the current goes through the bark".to_string();
    }
    match world.beside_root(slot, out) {
        Some(at) => {
            world.teleport_to(at);
            "near the current: again when the ground is loaded".to_string()
        }
        None => "error: no current here".to_string(),
    }
}

fn teleport(world: &mut World, args: &[&str]) -> String {
    if args.len() != 3 {
        return usage("teleport takes three chart coordinates");
    }
    let [u, v, w] = match parse3(args) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if w <= 0.0 {
        return "error: the third coordinate (`w`) must be positive".to_string();
    }
    // chart coordinates of the player's current cell; `rechart` lands values
    // outside the cell's box in the cell that contains them
    let Some(at) = Position::from_half(world.player.cell, [u, v, w]) else {
        return PAST_THE_EDGE.to_string();
    };
    if world.is_dead() {
        // the body stays where it fell; only the spectating camera moves
        world.teleport_camera_to(at);
        return "dead: camera moved".to_string();
    }
    world.teleport_to(at);
    let [u, v, w] = to_half(&world.player.pos());
    format!("teleported to ({u:.3}, {v:.3}, {w:.3})")
}

fn spawn(world: &mut World, args: &[&str]) -> String {
    if args.is_empty() || args.len() > 4 {
        return usage("spawn takes a kind and optionally three chart coordinates");
    }
    let Some(kind) = kind_named(args[0]) else {
        return format!(
            "error: bad kind `{}` — expected {} or a number",
            args[0],
            Kind::names()
        );
    };
    let at = if args.len() == 4 {
        let [u, v, w] = match parse3(&args[1..]) {
            Ok(v) => v,
            Err(e) => return e,
        };
        if w <= 0.0 {
            return "error: the third coordinate (`w`) must be positive".to_string();
        }
        match Position::from_half(world.player.cell, [u, v, w]) {
            Some(at) => at,
            None => return PAST_THE_EDGE.to_string(),
        }
    } else if let Some(gait) = world.gait(kind) {
        // not where you stand, whichever way its tail lies
        match world.stand_ahead(4.0 + gait.length(), 0.0) {
            Some(f) => f.anchor.pos(),
            None => return "error: no ground ahead of you".to_string(),
        }
    } else {
        // the player's feet
        Position::new(world.player.cell, world.player.pos())
    };
    // say up front that a far spawn will sit dormant until it comes near
    let d = at.dist(&Position::new(world.player.cell, world.player.pos()));
    world.enqueue(Command::Spawn { kind, at });
    if d > ACTIVE_RADIUS {
        format!("spawn queued: kind {kind} (dormant: {d:.1} R from player)")
    } else {
        format!("spawn queued: kind {kind}")
    }
}

/// `order <ahead> <turn> [climb]`: what all creatures do until `order off`.
fn order(world: &mut World, args: &[&str]) -> String {
    if args == ["off"] {
        world.order_creatures(None);
        return "creatures decide for themselves".to_string();
    }
    let v: Vec<f64> = args.iter().filter_map(|a| a.parse().ok()).collect();
    match (args.len(), v.as_slice()) {
        (2, &[ahead, turn]) if ahead.abs() <= MAX_AHEAD && turn.abs() <= MAX_TURN => {
            world.order_creatures(Some(Order::walk(ahead, turn)));
            format!("creatures: {ahead} m/s ahead, turning {turn} rad/s")
        }
        (3, &[ahead, turn, climb])
            if ahead.abs() <= MAX_FLY && turn.abs() <= MAX_TURN && climb.abs() <= MAX_CLIMB =>
        {
            let climb = Some(climb);
            world.order_creatures(Some(Order { ahead, turn, climb }));
            format!("creatures with wings: {ahead} m/s ahead, turning {turn} rad/s, in the air")
        }
        _ => format!(
            "error: order takes `off`, or a speed up to {MAX_AHEAD} m/s and a turn up to {MAX_TURN} rad/s, \
             or up to {MAX_FLY} m/s, a turn and a climb up to {MAX_CLIMB} m/s"
        ),
    }
}

/// Every alive entity, with its kind and active/dormant flag, on one line.
fn entities(world: &mut World) -> String {
    let info = world.entity_info();
    if info.is_empty() {
        return "0 entities".to_string();
    }
    let mut parts = Vec::with_capacity(info.len());
    for (e, kind, active) in &info {
        parts.push(format!(
            "{}.{} kind={kind} {}",
            e.slot(),
            e.gen(),
            if *active { "active" } else { "dormant" }
        ));
    }
    format!("{} entities: {}", info.len(), parts.join("; "))
}

fn damage(world: &mut World, args: &[&str]) -> String {
    if args.len() != 1 {
        return usage("damage takes one amount");
    }
    let amount: f64 = match args[0].parse() {
        Ok(a) => a,
        Err(_) => return format!("error: bad amount `{}` — expected a number", args[0]),
    };
    if !amount.is_finite() || amount < 0.0 {
        return "error: the amount must be a finite, non-negative number".to_string();
    }
    // a dead body takes no more damage; a lethal hit announces the death and
    // the respawn delay up front, the way `kill` does
    let Some(health) = world.body_health() else {
        return "error: the body is dead".to_string();
    };
    world.enqueue(Command::Damage {
        e: world.player_entity(),
        amount,
    });
    if amount >= health {
        format!("body died; respawning in {} s", RESPAWN_DELAY_S)
    } else {
        format!("damage queued: {amount} on the player")
    }
}

/// Kill the body: queue damage equal to its current health. The death applies
/// at the next tick boundary; the answer announces it and the respawn delay up
/// front. A dead body answers with an error.
fn kill(world: &mut World) -> String {
    let Some(health) = world.body_health() else {
        return "error: the body is dead".to_string();
    };
    world.enqueue(Command::Damage {
        e: world.player_entity(),
        amount: health,
    });
    format!("body died; respawning in {} s", RESPAWN_DELAY_S)
}

fn param(world: &mut World, args: &[&str]) -> String {
    if args.len() != 2 {
        return usage("param takes a name and a value");
    }
    let (name, value) = (args[0], args[1]);
    let Some(&(_, lo, hi)) = PARAM_RANGES.iter().find(|p| p.0 == name) else {
        return format!(
            "error: unknown param `{name}` — known params: {}",
            PARAM_RANGES.map(|p| p.0).join(", ")
        );
    };
    let value: f64 = match value.parse() {
        Ok(v) => v,
        Err(_) => return format!("error: bad value `{value}` — expected a number"),
    };
    if !value.is_finite() {
        return "error: the value must be finite".to_string();
    }
    if !(lo..=hi).contains(&value) {
        return format!("error: {name} must be {lo}..{hi}");
    }
    if name == "time_scale" {
        // a frozen world has no ticks to apply it on
        world.time_scale = value;
        return format!("param {name} = {value}");
    }
    world.enqueue(Command::SetParam {
        name: name.to_string(),
        value,
    });
    format!("param {name} = {value} queued")
}

fn set_mode(world: &mut World, mode: Mode) {
    if world.player.mode != mode {
        // keep momentum across the switch, the way the fly key does
        if mode == Mode::Fly {
            world.player.fly_vel = world.player.vel;
        } else {
            world.player.vel = world.player.fly_vel;
        }
        world.player.mode = mode;
    }
}

fn time(world: &mut World, args: &[&str]) -> String {
    if args.len() != 1 {
        return usage("time takes one scale");
    }
    let scale: f64 = match args[0].parse() {
        Ok(s) => s,
        Err(_) => return format!("error: bad scale `{}` — expected a number", args[0]),
    };
    if !scale.is_finite() {
        return "error: the scale must be finite".to_string();
    }
    let clamped = scale.clamp(0.0, MAX_TIME_SCALE);
    world.time_scale = clamped;
    if clamped != scale {
        format!("time scale {clamped} (clamped from {scale})")
    } else {
        format!("time scale {clamped}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::WorldParams;
    use crate::player::Input;
    use crate::world::FrameInput;
    use std::time::Instant;

    // coarse, to keep tests quick — the same recipe as the world's tests
    fn params() -> WorldParams {
        WorldParams {
            view: 2.5,
            voxel_range: 0.5,
            voxel_m: 8.0,
            ..WorldParams::default()
        }
    }
    fn run_until(w: &mut World, input: FrameInput, secs: u64, done: impl Fn(&World) -> bool) {
        let t0 = Instant::now();
        while t0.elapsed().as_secs() < secs && !done(w) {
            w.update(1.0 / 30.0, &input);
        }
    }

    /// `param r_meters 30` changes the param, and the streamer gets the new
    /// params on the next tick: its finest LOD level follows the new R.
    #[test]
    fn param_r_meters_reaches_the_streamer() {
        let mut w = World::new(params());
        run_until(&mut w, FrameInput::default(), 60, |w| w.player.grounded);
        let lmax_before = w.stats.phase_ms[2];
        let out = run(&mut w, "param r_meters 30");
        assert_eq!(out, "param r_meters = 30 queued");
        // the tick boundary applies the queued SetParam ...
        for _ in 0..5 {
            w.update(1.0 / 60.0, &FrameInput::default());
            if w.params.r_meters == 30.0 {
                break;
            }
        }
        assert_eq!(w.params.r_meters, 30.0);
        // ... and the next update flows it to the streamer, which acknowledges
        // after processing it and running a step
        w.update(1.0 / 60.0, &FrameInput::default());
        w.sync_streamer();
        let lmax_after = w.stats.phase_ms[2];
        assert_ne!(
            lmax_after, lmax_before,
            "the streamer still bakes at the old r_meters (lmax {lmax_before})"
        );
    }

    /// `time 4` then `update(0.016)` moves physics 4x: the same frames cover
    /// four times as much world time, so the same flight covers 4x the ground.
    #[test]
    fn time_scale_moves_physics_four_times() {
        let mut w = World::new(params());
        run_until(&mut w, FrameInput::default(), 60, |w| w.player.grounded);
        w.player.mode = Mode::Fly;
        let input = FrameInput {
            player: Input {
                forward: 1.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // normal time: warm up past the flight ramp, then measure 0.96 s
        for _ in 0..240 {
            w.update(0.016, &input);
        }
        let a = Position::new(w.player.cell, w.player.pos());
        for _ in 0..60 {
            w.update(0.016, &input);
        }
        let d1 = a.dist(&Position::new(w.player.cell, w.player.pos()));
        // 4x time: the same 60 frames cover 3.84 s of world time
        let out = run(&mut w, "time 4");
        assert_eq!(out, "time scale 4");
        let b = Position::new(w.player.cell, w.player.pos());
        for _ in 0..60 {
            w.update(0.016, &input);
        }
        let d4 = b.dist(&Position::new(w.player.cell, w.player.pos()));
        assert!(
            (d4 - 4.0 * d1).abs() < 0.2 * d1,
            "60 frames moved {d1:.4} R at 1x but {d4:.4} R at 4x"
        );
    }

    /// Bad lines answer with an error and never panic; every answer is one line.
    #[test]
    fn bad_lines_answer_with_an_error() {
        let mut w = World::new(params());
        let bad = [
            "",
            "   ",
            "bogus",
            "teleport",
            "teleport 1 2",
            "teleport 1 2 3 4",
            "teleport x y z",
            "teleport 0.5 0.5 -1",
            "spawn",
            "spawn 1 2 3 4 5",
            "spawn x",
            "damage",
            "damage 1 2",
            "damage abc",
            "damage -5",
            "param",
            "param r_meters",
            "param r_meters abc",
            "param nosuchparam 1",
            "time",
            "time abc",
            "time 1 2",
            "fly extra",
            "walk extra",
            "respawn extra",
            "spectator extra",
            "kill extra",
            "events extra",
        ];
        for line in bad {
            let out = run(&mut w, line);
            assert!(out.starts_with("error:"), "`{line}` answered `{out}`");
            assert!(!out.contains('\n'), "`{line}` answered more than one line");
        }
    }

    /// Good lines answer with one line and queue what they promise.
    #[test]
    fn good_lines_answer_in_one_line() {
        let mut w = World::new(params());
        run_until(&mut w, FrameInput::default(), 60, |w| w.player.grounded);
        let good = [
            // while there is ground ahead: `respawn` puts you in the air above it
            ("spawn 3", "spawn queued: kind 3"),
            ("fly", "flying"),
            ("walk", "walking"),
            ("respawn", "respawned"),
            ("time 4", "time scale 4"),
            ("time 99", "time scale 8 (clamped from 99)"),
            ("time 0", "time scale 0"),
            ("time 1", "time scale 1"),
            ("spectator", "spectator on"),
            ("spectator", "spectator off"),
            ("spawn 3 0.5 0.5 1.5", "spawn queued: kind 3"),
            ("damage 10", "damage queued: 10 on the player"),
            ("param girth 0.2", "param girth = 0.2 queued"),
            ("param time_scale 2", "param time_scale = 2"),
            (
                "teleport 0.5 0.5 1.5",
                "teleported to (0.500, 0.500, 1.500)",
            ),
            ("kill", "body died; respawning in 3 s"),
        ];
        for (line, want) in good {
            let out = run(&mut w, line);
            assert_eq!(out, want, "`{line}`");
            assert!(!out.contains('\n'), "`{line}` answered more than one line");
        }
        // the queued commands apply at the next tick boundaries
        for _ in 0..5 {
            w.update(1.0 / 60.0, &FrameInput::default());
        }
        assert_eq!(w.params.rules.girth, 0.2);
        assert_eq!(w.time_scale, 2.0);
        let out = run(&mut w, "events");
        assert!(out.ends_with("events pending"), "{out}");
        // the kill landed at a tick boundary: the body is dead, and the
        // console refuses more damage until the respawn brings it back
        assert!(w.is_dead(), "kill did not kill the body");
        let out = run(&mut w, "damage 10");
        assert!(
            out.starts_with("error:"),
            "`damage 10` on a dead body answered `{out}`"
        );
        let out = run(&mut w, "kill");
        assert!(
            out.starts_with("error:"),
            "`kill` on a dead body answered `{out}`"
        );
        let out = run(&mut w, "respawn");
        assert_eq!(out, "respawned");
        assert!(!w.is_dead(), "respawn did not bring the body back");
    }

    /// `world cylinder 3` builds a branch of that radius under your feet, and
    /// `world default` brings the trees back.
    #[test]
    fn sun_goes_there_and_back() {
        let mut w = World::new(params());
        for bad in ["sun", "sun set", "sun here now"] {
            assert!(run(&mut w, bad).starts_with("error:"), "{bad}");
        }
        for _ in 0..2 {
            assert_eq!(run(&mut w, "sun here"), "the sun is where you look");
            assert!(w.sun_moved() && w.sky_dir()[2] < -0.999);
        }
        assert_eq!(run(&mut w, "sun back"), "the sun is back in its place");
        assert!(!w.sun_moved());
    }

    #[test]
    fn preset_sets_view_and_detail() {
        let mut w = World::new(params());
        for bad in ["preset", "preset toaster", "preset pc low"] {
            assert!(run(&mut w, bad).starts_with("error:"), "{bad}");
        }
        assert_eq!(
            run(&mut w, "preset low"),
            "preset low: view 4 R, voxels to 0.25 R, finest 2 m"
        );
        assert_eq!(w.params.mesh_workers, 3);
        run(&mut w, "preset pc");
        assert_eq!(
            (w.params.view, w.params.mesh_workers),
            (WorldParams::default().view, 0)
        );
    }

    #[test]
    fn world_enters_a_test_world_and_leaves_it() {
        let mut w = World::new(params());
        for bad in [
            "world",
            "world cube",
            "world sphere 1",
            "world hyperplane 3",
            "world cylinder 0",
            "world cylinder x",
        ] {
            assert!(run(&mut w, bad).starts_with("error:"), "{bad}");
        }
        assert_eq!(
            run(&mut w, "world cylinder 3"),
            "entered the cylinder world"
        );
        assert_eq!(w.params.test, TestWorld::Cylinder);
        run_until(&mut w, FrameInput::default(), 20, |w| w.player.grounded);
        assert!(w.player.grounded, "landed on the cylinder");
        // 3 m down is the axis, 3 m further the open air on the other side
        use h3_engine::query::TerrainQuery;
        let f = w.stand_ahead(1.0, 0.0).expect("ground");
        let q = w.query();
        assert!(q.sample(&f.to_h([0.0, -3.0, 0.0])).unwrap() < 0.0);
        assert!(q.sample(&f.to_h([0.0, -9.0, 0.0])).unwrap() > 0.0);
        // the start is on top of the others, and you stay standing there
        for line in ["world sphere 50", "world sphere", "world hyperplane"] {
            assert!(run(&mut w, line).starts_with("entered"), "{line}");
            run_until(&mut w, FrameInput::default(), 20, |w| w.player.grounded);
            assert!(w.player.grounded, "{line}: not landed");
            let at = w.player.home_distance();
            for _ in 0..120 {
                w.update(1.0 / 60.0, &FrameInput::default());
            }
            let slid = (w.player.home_distance() - at).abs() * w.params.r_meters;
            assert!(slid < 0.1, "{line}: slid {slid} m");
            let g = w.player.gravity_ms2;
            assert!((g - 9.8).abs() < 0.4, "{line}: {g} m/s²");
        }
        assert_eq!(run(&mut w, "world default"), "entered the default world");
        assert_eq!(w.params.test, TestWorld::Default);
    }

    #[test]
    fn nothing_goes_past_the_edge() {
        let mut w = World::new(params());
        for line in [
            "teleport 0.5 0.5 1e-300",
            "teleport 1e300 0 1",
            "spawn 7 0.5 0.5 1e40",
        ] {
            assert_eq!(run(&mut w, line), PAST_THE_EDGE, "{line}");
        }
    }

    /// Far teleports inside the world land where they should, and a frozen world can
    /// be let go by either command.
    #[test]
    fn far_teleports_arrive() {
        let mut w = World::new(params());
        for line in [
            "0.5 0.5 1e-5",
            "30000 10000 1.3",
            "20000 9000 1",
            "-1e5 0.5 0.5",
            "0.5 0.5 1e6",
        ] {
            let from = w.player.cell;
            let v: Vec<f64> = line.split(' ').map(|x| x.parse().unwrap()).collect();
            let want = Position::from_half(from, [v[0], v[1], v[2]]).unwrap();
            let out = run(&mut w, &format!("teleport {line}"));
            assert!(out.starts_with("teleported"), "{line}: {out}");
            assert!(
                w.body_pos().dist(&want) < 1e-6,
                "{line}: {:?}",
                w.body_pos()
            );
            run(&mut w, "respawn");
        }
        run(&mut w, "param time_scale 0");
        assert_eq!(w.time_scale, 0.0);
        run(&mut w, "param time_scale 1");
        assert_eq!(w.time_scale, 1.0);
    }
}
