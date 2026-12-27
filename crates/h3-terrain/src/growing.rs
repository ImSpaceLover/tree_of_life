//! Trees that grow on threads of their own, the most urgent first.
//!
//! A whole tree takes up to a second. Whoever chooses the ground around you can't wait for
//! that: at speed, everything would stand still each time one comes near.

use crate::helpers::Helpers;
use crate::params::WorldParams;
use crate::solid::Solid;
use crate::stream::grow_whole;
use crate::tiling::Cell;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct State {
    params: Option<Arc<WorldParams>>,
    /// Nobody has begun with these. The most urgent last.
    todo: Vec<Cell>,
    /// These are growing, or have grown and nobody has asked for them yet.
    taken: Vec<Cell>,
    threads: usize,
    /// How many threads there may be.
    most: usize,
}

/// Dropping it leaves only the trees that somebody has begun with, and those go nowhere.
pub struct Growing {
    state: Arc<Mutex<State>>,
    tx: Sender<Arc<Solid>>,
    rx: Receiver<Arc<Solid>>,
}

impl Default for Growing {
    fn default() -> Self {
        let (tx, rx) = channel();
        Growing {
            state: Default::default(),
            tx,
            rx,
        }
    }
}

impl Drop for Growing {
    fn drop(&mut self) {
        self.state.lock().unwrap().todo.clear();
    }
}

impl Growing {
    /// Grow these, the first first, and nothing else that nobody has begun with, on at most
    /// `most` threads.
    pub fn want(
        &mut self,
        params: &WorldParams,
        slots: &[Cell],
        most: usize,
        helpers: &mut Helpers,
    ) {
        let mut st = self.state.lock().unwrap();
        st.todo.clear();
        if slots.is_empty() {
            return;
        }
        let new = slots.iter().rev().filter(|s| !st.taken.contains(s));
        st.todo = new.cloned().collect();
        st.params = Some(Arc::new(params.clone()));
        st.most = most;
        for _ in st.threads..most.min(st.threads + st.todo.len()) {
            st.threads += 1;
            let (state, tx) = (self.state.clone(), self.tx.clone());
            helpers.run(move || loop {
                let (params, slot) = {
                    let mut st = state.lock().unwrap();
                    let next = (st.threads <= st.most).then(|| st.todo.pop()).flatten();
                    let (Some(slot), Some(params)) = (next, st.params.clone()) else {
                        st.threads -= 1;
                        return;
                    };
                    st.taken.push(slot);
                    (params, slot)
                };
                let _ = tx.send(grow_whole(&params, slot));
            });
        }
    }

    /// The trees that have grown since the last time.
    pub fn grown(&mut self) -> Vec<Arc<Solid>> {
        let new: Vec<_> = self.rx.try_iter().collect();
        if !new.is_empty() {
            let mut st = self.state.lock().unwrap();
            st.taken.retain(|s| new.iter().all(|t| t.slot != *s));
        }
        new
    }

    /// Whether any are growing.
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        !self.state.lock().unwrap().taken.is_empty()
    }
}
