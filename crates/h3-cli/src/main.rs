//! Headless runner: `h3-cli probe <name|all> [--workers N] [--verbose]` prints
//! `name.key value` lines. Set `--verbose` for the per-frame log the old ignored
//! tests printed.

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
    if args.get(1).map(String::as_str) != Some("probe") {
        eprintln!("usage: h3-cli probe <name|all> [--workers N] [--verbose]");
        std::process::exit(2);
    }
    let which = args.get(2).map(String::as_str).unwrap_or("all");
    let probes: Vec<Probe> = vec![
        ("loading", h3core::stream::probes::loading_default_settings),
        ("edit", h3core::stream::probes::edit_latency),
        ("editslow", h3core::stream::probes::edit_walk_slow),
        ("visibility", h3core::visibility::probes::counts),
        ("flight", h3core::world::probes::fast_flight_main_thread),
    ];
    if which != "all" && !probes.iter().any(|(n, _)| *n == which) {
        eprintln!("unknown probe {which}; known: loading, edit, editslow, visibility, flight, all");
        std::process::exit(2);
    }
    for (name, f) in probes {
        if which == "all" || which == name {
            for (k, v) in f() {
                println!("{name}.{k} {v:.3}");
            }
        }
    }
}
