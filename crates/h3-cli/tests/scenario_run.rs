//! Integration: the shipped smoke scenario runs headless and reproduces the
//! same fingerprint every time — the acceptance gate M3's foot-sliding probe
//! grows from, and the reason the runner syncs the streamer every tick.

use std::process::Command;

fn run_scenario(path: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_h3-cli"))
        .args(["scenario", "run", path])
        .output()
        .expect("run h3-cli")
}

fn field(out: &str, key: &str) -> String {
    out.lines()
        .find_map(|l| l.strip_prefix(key))
        .unwrap_or_else(|| panic!("no `{key}` line in:\n{out}"))
        .trim()
        .to_string()
}

#[test]
fn shipped_scenario_is_stable() {
    let scn = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../scenarios/cylinder_smoke.scn"
    );
    let mut fps = Vec::new();
    for _ in 0..2 {
        let t0 = std::time::Instant::now();
        let out = run_scenario(scn);
        assert!(
            out.status.success(),
            "exit {:?}\nstderr: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(field(&stdout, "scenario.tick "), "600");
        fps.push(field(&stdout, "scenario.fingerprint "));
        let secs = t0.elapsed().as_secs_f64();
        assert!(secs < 10.0, "run took {secs:.1}s, want under a few seconds");
    }
    assert_eq!(fps[0], fps[1], "fingerprint differs across two runs");
}

#[test]
fn bad_file_exits_2() {
    let path = std::env::temp_dir().join("h3-cli-bad-scenario.scn");
    std::fs::write(&path, "seed = 1\nworld = sphere\nticks = 5\n").unwrap();
    let out = run_scenario(path.to_str().unwrap());
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("line 2"));
    std::fs::remove_file(&path).ok();
}
