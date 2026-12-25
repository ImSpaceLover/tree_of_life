//! Threads that are gone when what they work for is.
//!
//! The game is a library that Godot takes out of memory when you quit. A thread that still
//! runs then, if only to look for more work, crashes the whole program.

use std::thread::JoinHandle;

/// Threads that each do one thing. Dropping this waits for them, so first drop what tells
/// them to stop.
#[derive(Default)]
pub struct Helpers(Vec<JoinHandle<()>>);

impl Helpers {
    pub fn run(&mut self, work: impl FnOnce() + Send + 'static) {
        for i in (0..self.0.len()).rev() {
            if self.0[i].is_finished() {
                let _ = self.0.swap_remove(i).join();
            }
        }
        self.0.push(std::thread::spawn(work));
    }
}

impl Drop for Helpers {
    fn drop(&mut self) {
        for h in self.0.drain(..) {
            let _ = h.join();
        }
    }
}

/// How many threads rayon may use, from `H3_WORKERS` (`h3-cli --workers`). Without it, 0:
/// one for every core.
fn workers() -> usize {
    let set = std::env::var("H3_WORKERS").ok();
    set.and_then(|v| v.parse().ok())
        .map_or(0, |n: usize| n.max(1))
}

/// Set up the threads rayon has by itself, which are there until the program ends: only for
/// tests and tools, which work without a crew.
pub fn init_workers() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if rayon::current_thread_index().is_some() {
        return;
    }
    ONCE.call_once(|| {
        // another library may have done it first; that is fine
        let pool = rayon::ThreadPoolBuilder::new().num_threads(workers());
        let _ = pool.build_global();
    });
}

/// Do `work` with threads of its own for the parallel loops in it.
pub fn with_crew<T: Send>(name: &'static str, work: impl FnOnce() -> T + Send) -> T {
    let mut crew = vec![];
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers())
        .spawn_handler(|t| {
            let thread = std::thread::Builder::new().name(name.into());
            crew.push(thread.spawn(|| t.run())?);
            Ok(())
        })
        .build()
        .expect("threads for the world");
    let done = pool.install(work);
    drop(pool);
    for h in crew {
        let _ = h.join();
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    /// Takes its time to go, and says so.
    struct Slow(Arc<AtomicUsize>);
    impl Drop for Slow {
        fn drop(&mut self) {
            std::thread::sleep(Duration::from_millis(100));
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn nobody_leaves_before_their_helpers() {
        let gone = Arc::new(AtomicUsize::new(0));
        let mut helpers = Helpers::default();
        for _ in 0..3 {
            let slow = Slow(gone.clone());
            helpers.run(move || drop(slow));
        }
        drop(helpers);
        assert_eq!(gone.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn nobody_leaves_before_their_crew() {
        thread_local!(static HERE: RefCell<Option<Slow>> = const { RefCell::new(None) });
        let gone = Arc::new(AtomicUsize::new(0));
        let n = with_crew("crew", || {
            // every thread of the crew has something to clear away at its end
            rayon::broadcast(|_| HERE.set(Some(Slow(gone.clone()))));
            rayon::current_num_threads()
        });
        assert_eq!(gone.load(Ordering::SeqCst), n);
    }
}
