//! `h3-cli console`: a headless world driven from stdin. The parser is the
//! same one the Godot HUD uses (`h3core::console::run`), so a command behaves
//! the same in both; engine events print as they arrive, one line each.
//!
//! The world ticks at the fixed engine rate while waiting for input, the way
//! the Godot front end ticks between frames — the streamer runs on its own
//! thread and is never blocked per tick.

use h3_engine::tick::TICK_S;
use h3core::params::WorldParams;
use h3core::world::{FrameInput, World};
use std::io::Write;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

pub fn cli() -> i32 {
    // stdin on its own thread: one line per message, EOF ends the session.
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines() {
            match line {
                Ok(l) => {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    // World::new respawns the player and waits for ground; the default
    // params are the scenario default's test world.
    let mut world = World::new(WorldParams::default());
    crate::use_scripts(&mut world);
    let input = FrameInput::default();
    let mut out = std::io::stdout();
    println!("console ready — type a command; an empty line prints the usage");
    loop {
        // One 16 ms window per tick; a line that arrives runs against it.
        // Buffered lines (a pasted script) return immediately, one per tick.
        match rx.recv_timeout(Duration::from_millis(16)) {
            Ok(line) => {
                let answer = h3core::console::run(&mut world, &line);
                let _ = writeln!(out, "{answer}");
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            // stdin closed and everything buffered has run: done.
            Err(mpsc::RecvTimeoutError::Disconnected) => return 0,
        }
        world.update(TICK_S, &input);
        for ev in world.drain_events() {
            let _ = writeln!(out, "[event] {ev}");
        }
    }
}
