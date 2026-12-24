//! Recorded command streams that reproduce a world exactly.
//!
//! A replay is a seed plus the commands scripted per tick. Feeding it into a
//! [`CommandQueue`] one tick at a time and flushing at each tick boundary
//! makes a run deterministic: the same script over the same seed applied
//! twice produces the same [`Replay::fingerprint`], so a scenario run can be
//! checked by digest instead of by eyeball. The harness (h3-cli) owns world
//! stepping; this module only holds the script and computes the digest.

use std::collections::BTreeMap;

use crate::commands::Command;
use crate::entities::{Entity, Store};

/// A recorded script: a seed and the commands scripted for each tick.
#[derive(Default)]
pub struct Replay {
    seed: u32,
    per_tick: BTreeMap<u64, Vec<Command>>,
}

impl Replay {
    /// An empty script under `seed`.
    pub fn new(seed: u32) -> Replay {
        Replay {
            seed,
            per_tick: BTreeMap::new(),
        }
    }

    /// The seed this script ran under.
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// Schedule `cmd` for `tick`. Recording order within a tick is the push
    /// order the queue will use; the queue still sorts by fixed priority.
    pub fn record(&mut self, tick: u64, cmd: Command) {
        self.per_tick.entry(tick).or_default().push(cmd);
    }

    /// The commands scripted for `tick`, in recording order; empty past the
    /// end of the script.
    pub fn commands_for(&self, tick: u64) -> &[Command] {
        match self.per_tick.get(&tick) {
            Some(v) => v.as_slice(),
            None => &[],
        }
    }

    /// The last tick that has a command (inclusive), for a harness that runs
    /// a script to its end; `None` for an empty script.
    pub fn last_tick(&self) -> Option<u64> {
        self.per_tick.keys().next_back().copied()
    }

    /// A digest of engine state: the tick, then every alive entity in slot
    /// order by slot, generation, kind, position and health (floats quantised
    /// to a millimetre, like the generator's golden hashes, so last-bit libm
    /// differences never move the digest). An invulnerable entity (`health:
    /// None`) hashes as [`HEALTH_NONE`]. Two runs that agree here agree on
    /// everything the engine holds.
    pub fn fingerprint(tick: u64, store: &Store) -> u64 {
        Replay::fingerprint_of(tick, store, |_| true)
    }

    /// The same, of only the entities `counts` picks.
    pub fn fingerprint_of(tick: u64, store: &Store, counts: impl Fn(Entity) -> bool) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for b in tick.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        store.each(&mut |e| {
            if !counts(e) {
                return;
            }
            for b in e
                .slot()
                .to_le_bytes()
                .into_iter()
                .chain(e.gen().to_le_bytes())
            {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            if let (Some(kind), Some(pos)) = (store.kind(e), store.pos(e)) {
                for b in kind.to_le_bytes() {
                    h ^= b as u64;
                    h = h.wrapping_mul(0x100000001b3);
                }
                for x in [pos.cell.i, pos.cell.j, pos.cell.k] {
                    for b in x.to_le_bytes() {
                        h ^= b as u64;
                        h = h.wrapping_mul(0x100000001b3);
                    }
                }
                for x in pos.p {
                    fnv_f(&mut h, x);
                }
                match store.health(e) {
                    Some(hp) => fnv_f(&mut h, hp),
                    None => {
                        for b in HEALTH_NONE.to_le_bytes() {
                            h ^= b as u64;
                            h = h.wrapping_mul(0x100000001b3);
                        }
                    }
                }
            }
        });
        h
    }
}

/// The digest sentinel for `health: None` — an invulnerable entity. The
/// quiet-NaN bit pattern, quantised like every other float so that `None`
/// hashes distinctly from any health value.
const HEALTH_NONE: u64 = 0x7ff8_0000_0000_0001;

/// 1e-6 R ≈ 1 mm: robust to last-bit libm differences between platforms
/// (the same quantisation the generator's golden hashes use).
fn fnv_f(h: &mut u64, x: f64) {
    let q = (x * 1e6).round() as i64;
    for b in q.to_le_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::CommandQueue;

    use h3_space::frame::Position;
    use h3_space::lorentz::to_h;
    use h3_space::tiling::Cell;

    fn at(i: i64) -> Position {
        Position::new(Cell::new(i, 0, 0), to_h(0.5, 0.5, 1.5))
    }

    /// The engine-side half of a scenario run: every tick, feed the scripted
    /// commands into a queue and flush it. Spawn/Despawn/Damage change the
    /// store directly; the terrain-side commands (Dig/Fill, SetParam) are the
    /// harness's business and leave the engine state alone here.
    fn run(replay: &Replay, ticks: u64) -> u64 {
        let mut store = Store::default();
        let mut queue = CommandQueue::default();
        for tick in 0..ticks {
            for cmd in replay.commands_for(tick) {
                queue.push(cmd.clone());
            }
            for cmd in queue.drain() {
                match cmd {
                    Command::Spawn { kind, at } => {
                        store.spawn(kind, at);
                    }
                    Command::Despawn { e } => {
                        store.despawn(e);
                    }
                    Command::Damage { e, amount } => {
                        store.damage(e, amount);
                    }
                    _ => {}
                }
            }
        }
        Replay::fingerprint(ticks - 1, &store)
    }

    /// A 600-tick churn script: a spawn every 50 ticks, each killed 10 ticks
    /// later, digs and param changes sprinkled in. The handles are exact:
    /// the store's slot order is deterministic (free slots are reused LIFO),
    /// so the script mirrors it while recording.
    fn churn_script() -> Replay {
        let mut r = Replay::new(7);
        let mut gens: Vec<u32> = vec![];
        let mut free: Vec<u32> = vec![];
        let mut live: Vec<Entity> = vec![];
        for tick in 0..600u64 {
            if tick % 50 == 0 {
                let slot = match free.pop() {
                    Some(s) => s,
                    None => {
                        gens.push(1);
                        (gens.len() - 1) as u32
                    }
                };
                live.push(Entity::new(slot, gens[slot as usize]));
                r.record(
                    tick,
                    Command::Spawn {
                        kind: 1,
                        at: at(tick as i64),
                    },
                );
            }
            if tick % 50 == 10 && tick <= 500 {
                // kill the oldest spawn, but leave the last wave (spawned at
                // 500 and 550) alive so the run ends on a non-empty state
                if let Some(e) = live.first().copied() {
                    live.remove(0);
                    r.record(tick, Command::Damage { e, amount: 110.0 });
                    // it dies: the generation bumps and the slot is freed,
                    // exactly as Store::kill does
                    gens[e.slot() as usize] += 1;
                    free.push(e.slot());
                }
            }
            if tick % 75 == 30 {
                r.record(
                    tick,
                    Command::Dig {
                        at: at(tick as i64),
                        radius: 1.0,
                    },
                );
            }
            if tick % 100 == 10 {
                r.record(
                    tick,
                    Command::SetParam {
                        name: "surface_g".into(),
                        value: tick as f64,
                    },
                );
            }
        }
        r
    }

    #[test]
    fn commands_for_past_the_end_is_empty() {
        let mut r = Replay::new(3);
        r.record(2, Command::Spawn { kind: 1, at: at(0) });
        r.record(5, Command::Spawn { kind: 1, at: at(1) });
        assert_eq!(r.commands_for(2).len(), 1);
        assert_eq!(r.commands_for(5).len(), 1);
        assert!(r.commands_for(0).is_empty());
        assert!(r.commands_for(6).is_empty(), "past the end must be empty");
        assert_eq!(r.last_tick(), Some(5));
        assert_eq!(r.seed(), 3);
        assert_eq!(Replay::new(9).last_tick(), None);
    }

    #[test]
    fn the_same_script_twice_fingerprints_identically() {
        // run the churn script twice, independently; the digests must agree
        let a = run(&churn_script(), 600);
        let b = run(&churn_script(), 600);
        assert_eq!(a, b, "the same script must reproduce the same state");
        // and the digest is not a constant: empty and one-entity stores differ
        let empty = Store::default();
        assert_ne!(a, Replay::fingerprint(599, &empty));
        let one = {
            let mut s = Store::default();
            s.spawn(1, at(0));
            s
        };
        assert_ne!(a, Replay::fingerprint(599, &one));
    }

    #[test]
    fn the_fingerprint_tracks_deaths_and_slot_reuse() {
        let mut s = Store::default();
        s.spawn(1, at(0));
        let b = s.spawn(2, at(1));
        s.spawn(3, at(2));
        let base = Replay::fingerprint(9, &s);
        assert!(s.damage(b, 110.0));
        assert_ne!(
            base,
            Replay::fingerprint(9, &s),
            "a death must move the digest"
        );
        let d = s.spawn(4, at(3)); // reuses b's slot
        assert_eq!(d.slot(), b.slot());
        assert_ne!(d.gen(), b.gen());
        // the same kinds at the same positions but all fresh must NOT match:
        // generation is part of the digest
        let mut t = Store::default();
        t.spawn(1, at(0));
        t.spawn(2, at(1));
        t.spawn(3, at(2));
        t.spawn(4, at(3));
        assert_ne!(Replay::fingerprint(9, &s), Replay::fingerprint(9, &t));
        // and the digest is stable for one state
        assert_eq!(Replay::fingerprint(9, &s), Replay::fingerprint(9, &s));
    }

    #[test]
    fn invulnerable_health_hashes_as_the_sentinel() {
        use crate::entities::SPAWN_HEALTH;
        let mut a = Store::default();
        let ea = a.spawn_with(1, at(0), None);
        let mut b = Store::default();
        let _eb = b.spawn_with(1, at(0), Some(SPAWN_HEALTH));
        let fa = Replay::fingerprint(9, &a);
        let fb = Replay::fingerprint(9, &b);
        assert_ne!(fa, fb, "None and Some(100) must hash differently");
        // the digest is stable for the invulnerable state
        assert_eq!(fa, Replay::fingerprint(9, &a));
        // and an invulnerable entity that takes damage does not move it
        assert!(!a.damage(ea, 50.0));
        assert_eq!(fa, Replay::fingerprint(9, &a));
    }
}
