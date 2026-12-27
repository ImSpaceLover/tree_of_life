//! Headless runner. `h3-cli probe <name|all> [--workers N] [--verbose]` prints
//! `name.key value` lines; set `--verbose` for the per-frame log the old ignored
//! tests printed. `h3-cli scenario run [<file>] [--workers N]` runs a scripted
//! world and prints its fingerprint (see `scenario.rs`). `h3-cli console` reads
//! console lines from stdin against a headless world (see `console.rs`).

mod console;
mod scenario;

/// Creatures' scripts as they are in the repository, if that is where we are; else the
/// ones built in.
fn use_scripts(world: &mut h3core::world::World) {
    let dir = std::path::Path::new("content/creatures");
    if dir.is_dir() {
        world.watch_scripts(dir);
    }
}

type Probe = (&'static str, fn() -> Vec<(String, f64)>);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--workers") {
        if let Some(n) = args.get(i + 1) {
            std::env::set_var("H3_WORKERS", n);
        }
    }
    if args.iter().any(|a| a == "--verbose") {
        std::env::set_var("H3_PROBE_VERBOSE", "1");
    }
    if args.get(1).map(String::as_str) == Some("scenario") {
        std::process::exit(scenario::cli(&args[2..]));
    }
    if args.get(1).map(String::as_str) == Some("console") {
        std::process::exit(console::cli());
    }
    if args.get(1).map(String::as_str) != Some("probe") {
        eprintln!("usage: h3-cli probe <name|all> [--workers N] [--verbose]");
        eprintln!("       h3-cli scenario run [<file>] [--workers N]");
        eprintln!("       h3-cli console");
        std::process::exit(2);
    }
    let which = args.get(2).map(String::as_str).unwrap_or("all");
    let probes: Vec<Probe> = vec![
        ("loading", h3core::stream::probes::loading_default_settings),
        ("edit", h3core::stream::probes::edit_latency),
        ("editslow", h3core::stream::probes::edit_walk_slow),
        ("visibility", h3core::visibility::probes::counts),
        ("cull", h3core::stream::probes::culling),
        ("budget", h3core::stream::probes::budget),
        ("gait", h3core::world::creatures::probes::gait),
        ("items", h3core::world::items::probes::items),
        ("flight", h3core::world::probes::fast_flight_main_thread),
    ];
    if which != "all" && !probes.iter().any(|(n, _)| *n == which) {
        eprintln!(
            "unknown probe {which}; known: loading, edit, editslow, visibility, cull, budget, gait, items, flight, all"
        );
        std::process::exit(2);
    }
    let mut failed = false;
    for (name, f) in probes {
        if which == "all" || which == name {
            for (k, v) in f() {
                println!("{name}.{k} {v:.3}");
                failed |= (k == "over_budget" || k == "failed") && v > 0.0;
            }
        }
    }
    if failed {
        eprintln!("a probe is over its budget or failed");
        std::process::exit(1);
    }
}
