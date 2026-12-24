//! Scenario files: a flat, hand-parsed script of a headless run. No deps, no
//! nesting — one `key = value` per line, `#` starts a comment:
//!
//! ```text
//! # scenarios/cylinder_smoke.scn
//! seed = 7
//! world = cylinder          # default | cylinder | sphere | hyperplane
//! ticks = 600
//! spawn = 1 0.0 0.0 12.0    # kind (or `spider`) + half-space coords (x y z)
//! at = 100 damage 5.0       # dig <r> | fill <r> | damage <amount>
//! ```
//!
//! `spawn` lines all fire at tick 0. `at` lines fire on the tick they name;
//! `dig`/`fill` act at the player's position, `damage` hits the most recently
//! spawned entity (the player if nothing spawned yet). The runner advances the
//! world at the fixed engine tick and syncs the streamer every tick, so the
//! fingerprint reproduces across runs.

use h3_engine::commands::Command;
use h3_engine::events::Event;
use h3_engine::tick::TICK_S;
use h3core::frame::Position;
use h3core::params::WorldParams;
use h3core::testworld::TestWorld;
use h3core::tiling::Cell;
use h3core::world::{kind_named, FrameInput, World};
use std::time::Instant;

/// One `at = <tick> …` command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScenarioCmd {
    Dig { radius: f64 },
    Fill { radius: f64 },
    Damage { amount: f64 },
}

/// The next whitespace-separated token, or a line-numbered error.
fn tok<'a>(
    it: &mut std::str::SplitWhitespace<'a>,
    line: usize,
    what: &str,
) -> Result<&'a str, String> {
    it.next().ok_or_else(|| format!("line {line}: {what}"))
}

/// A parsed scenario.
#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub seed: u32,
    pub world: TestWorld,
    /// `radius = <metres>`: the cylinder's or the sphere's radius; its usual one if absent.
    pub radius: Option<f64>,
    pub ticks: u64,
    /// `spawn = <kind> <x> <y> <z>` lines, in file order; all spawn at tick 0.
    pub spawns: Vec<(u32, f64, f64, f64)>,
    /// `at = <tick> <cmd>` lines, in file order.
    pub at: Vec<(u64, ScenarioCmd)>,
}

impl Scenario {
    /// Parse a scenario file. Every error names the 1-based line it came from;
    /// `seed`, `world` and `ticks` are all required.
    pub fn parse(text: &str) -> Result<Scenario, String> {
        let mut sc = Scenario {
            seed: 0,
            world: TestWorld::Default,
            radius: None,
            ticks: 0,
            spawns: vec![],
            at: vec![],
        };
        let mut seen = [false; 3]; // seed, world, ticks
        let mut radius = None;
        for (idx, raw) in text.lines().enumerate() {
            let line = idx + 1;
            let raw = match raw.find('#') {
                Some(i) => &raw[..i],
                None => raw,
            };
            let raw = raw.trim();
            if raw.is_empty() {
                continue;
            }
            let (key, val) = raw
                .split_once('=')
                .ok_or_else(|| format!("line {line}: expected `key = value`, got `{raw}`"))?;
            let key = key.trim();
            let val = val.trim();
            match key {
                "seed" => {
                    sc.seed = val
                        .parse()
                        .map_err(|_| format!("line {line}: bad seed `{val}`"))?;
                    seen[0] = true;
                }
                "world" => {
                    sc.world = TestWorld::parse(val)
                        .ok_or_else(|| format!("line {line}: unknown world `{val}`"))?;
                    seen[1] = true;
                }
                "radius" => {
                    radius = Some((line, val.to_string()));
                }
                "ticks" => {
                    sc.ticks = val
                        .parse()
                        .map_err(|_| format!("line {line}: bad ticks `{val}`"))?;
                    seen[2] = true;
                }
                "spawn" => {
                    let mut it = val.split_whitespace();
                    let what = "spawn needs `<kind> <x> <y> <z>`";
                    let coords = "bad spawn coords, need `<kind> <x> <y> <z>`";
                    let kind = tok(&mut it, line, what)?.to_string();
                    let kind = kind_named(&kind)
                        .ok_or_else(|| format!("line {line}: bad spawn kind, {coords}"))?;
                    let (x, y, z) = (
                        tok(&mut it, line, coords)?
                            .parse::<f64>()
                            .ok()
                            .ok_or_else(|| format!("line {line}: {coords}"))?,
                        tok(&mut it, line, coords)?
                            .parse::<f64>()
                            .ok()
                            .ok_or_else(|| format!("line {line}: {coords}"))?,
                        tok(&mut it, line, coords)?
                            .parse::<f64>()
                            .ok()
                            .ok_or_else(|| format!("line {line}: {coords}"))?,
                    );
                    if let Some(extra) = it.next() {
                        return Err(format!(
                            "line {line}: unexpected `{extra}` after spawn coords"
                        ));
                    }
                    sc.spawns.push((kind, x, y, z));
                }
                "at" => {
                    let mut it = val.split_whitespace();
                    let tick = it
                        .next()
                        .and_then(|s| s.parse::<u64>().ok())
                        .ok_or_else(|| format!("line {line}: `at` needs `<tick> <command>`"))?;
                    let verb = match it.next() {
                        Some(v @ ("dig" | "fill" | "damage")) => v,
                        Some(other) => {
                            return Err(format!(
                                "line {line}: unknown command `{other}`, need dig/fill/damage"
                            ))
                        }
                        None => return Err(format!("line {line}: `at` needs a command")),
                    };
                    let num = |it: &mut std::str::SplitWhitespace<'_>| {
                        it.next()
                            .and_then(|s| s.parse::<f64>().ok())
                            .ok_or_else(|| {
                                format!("line {line}: command needs one number argument")
                            })
                    };
                    let cmd = match verb {
                        "dig" => ScenarioCmd::Dig {
                            radius: num(&mut it)?,
                        },
                        "fill" => ScenarioCmd::Fill {
                            radius: num(&mut it)?,
                        },
                        _ => ScenarioCmd::Damage {
                            amount: num(&mut it)?,
                        },
                    };
                    if let Some(extra) = it.next() {
                        return Err(format!(
                            "line {line}: unexpected `{extra}` after the argument"
                        ));
                    }
                    sc.at.push((tick, cmd));
                }
                other => return Err(format!("line {line}: unknown key `{other}`")),
            }
        }
        for (i, name) in ["seed", "world", "ticks"].into_iter().enumerate() {
            if !seen[i] {
                return Err(format!("missing required key `{name}`"));
            }
        }
        if let Some((line, typed)) = radius {
            let r = sc.world.parse_radius(&typed);
            sc.radius = Some(r.map_err(|e| format!("line {line}: {e}"))?);
        }
        Ok(sc)
    }

    /// Re-serialise; parsing the result gives the same scenario back. Only the
    /// round-trip test uses this — the runner never writes scenarios.
    #[allow(dead_code)]
    pub fn serialise(&self) -> String {
        let mut out = format!(
            "seed = {}\nworld = {}\nticks = {}\n",
            self.seed,
            self.world.name(),
            self.ticks
        );
        if let Some(r) = self.radius {
            out.push_str(&format!("radius = {r}\n"));
        }
        for (kind, x, y, z) in &self.spawns {
            out.push_str(&format!("spawn = {kind} {x} {y} {z}\n"));
        }
        for (tick, cmd) in &self.at {
            let c = match cmd {
                ScenarioCmd::Dig { radius } => format!("dig {radius}"),
                ScenarioCmd::Fill { radius } => format!("fill {radius}"),
                ScenarioCmd::Damage { amount } => format!("damage {amount}"),
            };
            out.push_str(&format!("at = {tick} {c}\n"));
        }
        out
    }
}

/// `h3-cli scenario …`: `run <file>`, or a listing of `scenarios/` with no file.
pub fn cli(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("run") => run(args.get(1).map(String::as_str)),
        Some(other) => {
            eprintln!("unknown scenario command `{other}`");
            2
        }
        None => {
            eprintln!("usage: h3-cli scenario run [<file>] [--workers N]");
            2
        }
    }
}

fn run(file: Option<&str>) -> i32 {
    let file = match file {
        Some(f) => f,
        None => {
            // no file: list what is available to run
            let names = match std::fs::read_dir("scenarios") {
                Ok(rd) => {
                    let mut v: Vec<String> = rd
                        .filter_map(|e| e.ok())
                        .filter_map(|e| e.file_name().into_string().ok())
                        .collect();
                    v.sort();
                    v
                }
                Err(e) => {
                    eprintln!("no scenarios/ directory here: {e}");
                    return 2;
                }
            };
            for n in &names {
                println!("{n}");
            }
            return 0;
        }
    };
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cannot read {file}: {e}");
            return 2;
        }
    };
    let sc = match Scenario::parse(&text) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{file}: {e}");
            return 2;
        }
    };
    run_scenario(&sc);
    0
}

/// The world a scenario asks for.
fn params_of(sc: &Scenario) -> WorldParams {
    let p = WorldParams::default();
    WorldParams {
        seed: sc.seed,
        test: sc.world,
        test_radius: sc.world.radius(sc.radius, p.r_meters),
        ..p
    }
}

fn run_scenario(sc: &Scenario) {
    // World::new already respawned the player and waited for ground.
    let mut world = World::new(params_of(sc));
    crate::use_scripts(&mut world);
    for (kind, x, y, z) in &sc.spawns {
        let Some(at) = Position::from_half(Cell::default(), [*x, *y, *z]) else {
            eprintln!("spawn {kind} {x} {y} {z}: past the edge of the world");
            continue;
        };
        world.enqueue(Command::Spawn { kind: *kind, at });
    }
    let input = FrameInput::default();
    // `damage` without a prior spawn hits the player.
    let mut last_spawned = world.player_entity();
    let t0 = Instant::now();
    for t in 0..sc.ticks {
        for (_, cmd) in sc.at.iter().filter(|(k, _)| *k == t) {
            let cmd = match cmd {
                ScenarioCmd::Dig { radius } => Command::Dig {
                    at: player_at(&world),
                    radius: *radius,
                },
                ScenarioCmd::Fill { radius } => Command::Fill {
                    at: player_at(&world),
                    radius: *radius,
                },
                ScenarioCmd::Damage { amount } => Command::Damage {
                    e: last_spawned,
                    amount: *amount,
                },
            };
            world.enqueue(cmd);
        }
        world.update(TICK_S, &input);
        // one streamer step per tick, acknowledged: the field the next tick's
        // physics sees is the one built from this tick's position, every run.
        world.sync_streamer();
        for ev in world.drain_events() {
            if let Event::Spawned { e } = ev {
                last_spawned = e;
            }
        }
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("scenario.tick {}", world.engine_tick());
    println!("scenario.fingerprint {}", world.fingerprint());
    println!("scenario.ms_per_tick {:.3}", ms / sc.ticks.max(1) as f64);
}

fn player_at(w: &World) -> Position {
    Position::new(w.player.cell, w.player.pos())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMOKE: &str = "# smoke\nseed = 7\nworld = cylinder # pick one\n\nticks = 600\nspawn = 1 0.0 0.0 12.0\nat = 100 damage 5.0\nat = 200 dig 1.5\n";

    #[test]
    fn parse_reads_every_key() {
        let sc = Scenario::parse(SMOKE).unwrap();
        assert_eq!(sc.seed, 7);
        assert_eq!(sc.world, TestWorld::Cylinder);
        assert_eq!(sc.ticks, 600);
        assert_eq!(sc.spawns, vec![(1, 0.0, 0.0, 12.0)]);
        assert_eq!(
            sc.at,
            vec![
                (100, ScenarioCmd::Damage { amount: 5.0 }),
                (200, ScenarioCmd::Dig { radius: 1.5 }),
            ]
        );
    }

    #[test]
    fn parse_round_trips() {
        let sc = Scenario::parse(SMOKE).unwrap();
        let again = Scenario::parse(&sc.serialise()).unwrap();
        assert_eq!(sc, again);
        // and the serialised form is stable under another round trip
        assert_eq!(again.serialise(), sc.serialise());
    }

    #[test]
    fn the_world_follows_the_file() {
        let sc = Scenario::parse("seed = 41\nworld = cylinder\nradius = 3\nticks = 1\n").unwrap();
        let p = params_of(&sc);
        assert!((p.test_radius * p.r_meters - 3.0).abs() < 1e-9);
        assert_eq!((p.seed, p.test), (41, TestWorld::Cylinder));
    }

    #[test]
    fn errors_name_the_line() {
        let e = Scenario::parse("seed = 1\nworld = cylinder\nticks = 5\nbogus = 3\n").unwrap_err();
        assert!(e.contains("line 4"), "{e}");
        let e = Scenario::parse("seed = 1\nworld = cube\nticks = 5\n").unwrap_err();
        assert!(e.contains("line 2"), "{e}");
        let e =
            Scenario::parse("seed = 1\nradius = 3\nworld = hyperplane\nticks = 5\n").unwrap_err();
        assert!(
            e.contains("line 2: the hyperplane world has no radius"),
            "{e}"
        );
        let e = Scenario::parse("seed = 1\nworld = cylinder\n").unwrap_err();
        assert!(e.contains("ticks"), "{e}");
        let e =
            Scenario::parse("seed = 1\nworld = cylinder\nticks = 5\nspawn = 1 0 0\n").unwrap_err();
        assert!(e.contains("line 4"), "{e}");
        let e =
            Scenario::parse("seed = 1\nworld = cylinder\nticks = 5\nat = 9 fly 3\n").unwrap_err();
        assert!(e.contains("line 4"), "{e}");
    }
}
