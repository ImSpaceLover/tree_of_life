//! The threads of a world end with it. This test has a program of its own, so nobody
//! else's threads are counted.
#![cfg(target_os = "linux")]

use h3_terrain::edits::{EditMode, EditOp};
use h3_terrain::params::WorldParams;
use h3_terrain::solid::spawn_slot;
use h3_terrain::stream::{Cmd, Streamer};
use h3_terrain::tree::{anchor, first_limb};
use std::time::{Duration, Instant};

fn threads() -> Vec<String> {
    let all = std::fs::read_dir("/proc/self/task").unwrap().flatten();
    let name = |t: std::fs::DirEntry| std::fs::read_to_string(t.path().join("comm")).ok();
    all.filter_map(name).collect()
}

/// Godot takes the game out of memory when you quit: a thread that runs on crashes it.
#[test]
fn no_thread_outlives_its_world() {
    let before = threads().len();
    let params = WorldParams::default();
    let limb = first_limb(&params, spawn_slot()).unwrap();
    // leave at different moments, while trees grow, meshes are made and holes are dug
    for wait in [0, 30, 300, 1500, 4000] {
        let (tx, rx, world) = Streamer::spawn(params.clone());
        let at = anchor(params.seed, spawn_slot());
        tx.send(Cmd::Pos {
            cell: at.cell,
            p: at.p,
            speed_m_s: 0.0,
            others: vec![],
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(wait));
        let hole = EditOp::ball(spawn_slot(), limb.pts[0], 0.004, EditMode::Dig);
        tx.send(Cmd::Edit(0, hole)).unwrap();
        std::thread::sleep(Duration::from_millis(wait / 10));
        assert!(wait == 0 || threads().len() > before + 2);
        tx.send(Cmd::Shutdown).unwrap();
        let asked = Instant::now();
        world.join().unwrap();
        let took = asked.elapsed();
        drop(rx);
        assert!(took < Duration::from_secs(10), "quitting took {took:?}");
        // the system needs a moment to strike them off its list
        let end = Instant::now() + Duration::from_millis(50);
        while threads().len() > before && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        let left = threads();
        assert_eq!(
            left.len(),
            before,
            "after {wait} ms these are left: {left:?}"
        );
        println!("left after {wait} ms in {took:?}");
    }
}
