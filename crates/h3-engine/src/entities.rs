//! Entities: stable handles and a generation-checked store.
//!
//! An [`Entity`] is a slot index plus a generation. A freed slot's generation
//! increments on reuse, so a stale handle reads `alive == false` and every
//! accessor returns `None` — never a wrong entity ("no lost entities").
//!
//! The store is the only place entity data lives; [`super::spatial::SpatialHash`]
//! only indexes handles by cell and always exact-tests through the store.
//!
//! Each alive entity is either **active** (simulated, holds interest) or
//! **dormant** (kept, saved, still hashed — but never ticked). Spawns start
//! dormant; the world's activation pass decides who qualifies.

use h3_space::frame::Position;
use h3_space::lorentz::V4;
use h3_space::tiling::Cell;

/// Low 32 bits: slot index; high 32: generation. The default is slot 0 at
/// generation 0 — a handle no fresh spawn can ever produce (generations
/// start at 1), so it reads dead everywhere until assigned.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Entity(pub u64);

impl Entity {
    pub const fn new(slot: u32, gen: u32) -> Entity {
        Entity(((gen as u64) << 32) | slot as u64)
    }
    pub const fn slot(self) -> u32 {
        self.0 as u32
    }
    pub const fn gen(self) -> u32 {
        (self.0 >> 32) as u32
    }
    /// True if this handle is stale: its generation is no longer the slot's
    /// live one (`live_gen`, from the store).
    pub const fn dead(self, live_gen: u32) -> bool {
        self.gen() != live_gen
    }
}

/// A velocity: a tangent vector in the chart of `cell`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vel {
    pub cell: Cell,
    pub v: V4,
}

/// Health a spawned entity starts with. [`Store::damage`] drives it to <= 0;
/// the death is reported once, by the call that crosses zero. `None` health
/// (an invulnerable entity, [`Store::spawn_with`]) never dies.
pub const SPAWN_HEALTH: f64 = 100.0;

/// One record of [`Store::restore`]: `(entity, kind, pos, vel, health)`,
/// health `None` for an invulnerable entity.
pub type RestoredEntity = (Entity, u32, Position, Option<Vel>, Option<f64>);

#[derive(Default)]
pub struct Store {
    gen: Vec<u32>,
    alive: Vec<bool>,
    /// Whether each alive entity is simulated: near the player, in a loaded
    /// cell. A dormant entity keeps its place in the store and the spatial
    /// hash — it is saved, and the activation check stays cheap — but it does
    /// not tick and holds no interest. Spawns start dormant; the world
    /// activates whoever qualifies, and saves keep `active` out (it is
    /// recomputed after a load).
    active: Vec<bool>,
    free: Vec<u32>,
    pos: Vec<Option<Position>>,
    vel: Vec<Option<Vel>>,
    health: Vec<Option<f64>>,
    kind: Vec<Option<u32>>,
}

impl Store {
    /// A new entity of `kind` at `at`, with the standard [`SPAWN_HEALTH`].
    /// Reuses a freed slot when there is one; the handle's generation makes
    /// it distinct from every stale handle.
    pub fn spawn(&mut self, kind: u32, at: Position) -> Entity {
        self.spawn_with(kind, at, Some(SPAWN_HEALTH))
    }

    /// A new entity with an explicit health. `None` makes it **invulnerable**:
    /// [`Store::damage`] returns `false` and changes nothing (the camera, F3,
    /// is one).
    pub fn spawn_with(&mut self, kind: u32, at: Position, health: Option<f64>) -> Entity {
        let slot = match self.free.pop() {
            Some(s) => s as usize,
            None => {
                self.gen.push(1);
                self.alive.push(false);
                self.active.push(false);
                self.pos.push(None);
                self.vel.push(None);
                self.health.push(None);
                self.kind.push(None);
                self.gen.len() - 1
            }
        };
        self.alive[slot] = true;
        // dormant until the world's activation pass says otherwise
        self.active[slot] = false;
        self.pos[slot] = Some(at);
        self.vel[slot] = None;
        self.health[slot] = health;
        self.kind[slot] = Some(kind);
        Entity::new(slot as u32, self.gen[slot])
    }

    /// Frees the entity. `false` if the handle is stale (already dead or from
    /// a recycled slot's earlier generation).
    pub fn despawn(&mut self, e: Entity) -> bool {
        let s = e.slot() as usize;
        if !self.alive(e) || s >= self.gen.len() || self.gen[s] != e.gen() {
            return false;
        }
        self.kill(s);
        true
    }

    pub fn alive(&self, e: Entity) -> bool {
        let s = e.slot() as usize;
        s < self.gen.len() && self.alive[s] && self.gen[s] == e.gen()
    }

    pub fn set_pos(&mut self, e: Entity, at: Position) {
        if self.alive(e) {
            self.pos[e.slot() as usize] = Some(at);
        }
    }
    pub fn pos(&self, e: Entity) -> Option<Position> {
        if self.alive(e) {
            self.pos[e.slot() as usize]
        } else {
            None
        }
    }

    /// Removes `amount` health. `true` if this call killed the entity (health
    /// reached 0 or below); a second damage on the stale handle is a no-op.
    /// An entity with `health: None` is invulnerable: `false`, changed
    /// nothing.
    pub fn damage(&mut self, e: Entity, amount: f64) -> bool {
        if !self.alive(e) {
            return false;
        }
        let s = e.slot() as usize;
        let Some(h) = self.health[s] else {
            return false; // invulnerable
        };
        if !amount.is_finite() {
            return false; // NaN health would never reach 0
        }
        let h = h - amount;
        self.health[s] = Some(h);
        if h <= 0.0 {
            self.kill(s);
            true
        } else {
            false
        }
    }

    /// Gives back up to `amount` health, never past [`SPAWN_HEALTH`].
    pub fn heal(&mut self, e: Entity, amount: f64) {
        if !self.alive(e) || amount.is_nan() || amount <= 0.0 {
            return;
        }
        if let Some(h) = &mut self.health[e.slot() as usize] {
            *h = h.max((*h + amount).min(SPAWN_HEALTH));
        }
    }

    pub fn health(&self, e: Entity) -> Option<f64> {
        if self.alive(e) {
            self.health[e.slot() as usize]
        } else {
            None
        }
    }

    pub fn kind(&self, e: Entity) -> Option<u32> {
        if self.alive(e) {
            self.kind[e.slot() as usize]
        } else {
            None
        }
    }

    pub fn set_vel(&mut self, e: Entity, v: Vel) {
        if self.alive(e) {
            self.vel[e.slot() as usize] = Some(v);
        }
    }
    pub fn vel(&self, e: Entity) -> Option<Vel> {
        if self.alive(e) {
            self.vel[e.slot() as usize]
        } else {
            None
        }
    }

    /// Every alive entity, in slot order.
    pub fn each(&self, f: &mut dyn FnMut(Entity)) {
        for s in 0..self.gen.len() {
            if self.alive[s] {
                f(Entity::new(s as u32, self.gen[s]));
            }
        }
    }

    /// Mark `e` active (simulated, holds interest) or dormant. A no-op on
    /// stale handles.
    pub fn set_active(&mut self, e: Entity, on: bool) {
        let s = e.slot() as usize;
        if self.alive(e) {
            self.active[s] = on;
        }
    }

    /// True if `e` is alive and active.
    pub fn is_active(&self, e: Entity) -> bool {
        let s = e.slot() as usize;
        self.alive(e) && self.active[s]
    }

    /// Every alive, active entity with its position, in slot order.
    pub fn each_active<F: FnMut(Entity, Position)>(&self, mut f: F) {
        for s in 0..self.gen.len() {
            if self.alive[s] && self.active[s] {
                if let Some(p) = self.pos[s] {
                    f(Entity::new(s as u32, self.gen[s]), p);
                }
            }
        }
    }

    pub fn count(&self) -> usize {
        self.alive.iter().filter(|a| **a).count()
    }

    /// The freed slots, the next one to be reused last, and the generation each
    /// one's next occupant will get.
    pub fn free_slots(&self) -> Vec<(u32, u32)> {
        self.free
            .iter()
            .map(|&s| (s, self.gen[s as usize]))
            .collect()
    }

    /// The slot's live generation, for [`Entity::dead`]. Unallocated slots
    /// read 0, which no fresh handle matches (generations start at 1).
    pub fn gen_of_slot(&self, slot: u32) -> u32 {
        self.gen.get(slot as usize).copied().unwrap_or(0)
    }

    /// A store holding exactly these entities, each at its saved handle:
    /// `(entity, kind, pos, vel, health)`, health `None` for an invulnerable
    /// entity. Used to restore a save; whatever the store held is gone. `free`
    /// are the freed slots and the generation each one's next occupant gets, so
    /// every handle from before the save stays dead. A slot in neither list
    /// starts past every generation in the save.
    pub fn restore(&mut self, ents: &[RestoredEntity], free: &[(u32, u32)]) {
        let slots = ents.iter().map(|&(e, ..)| (e.slot(), e.gen()));
        let (mut n, mut next) = (0, 1);
        for (s, g) in slots.chain(free.iter().copied()) {
            n = n.max(s as usize + 1);
            next = next.max(g.wrapping_add(1));
        }
        // restored entities start dormant: activation is recomputed after a
        // load, never trusted from the save
        *self = Store {
            gen: vec![next; n],
            alive: vec![false; n],
            active: vec![false; n],
            free: vec![],
            pos: vec![None; n],
            vel: vec![None; n],
            health: vec![None; n],
            kind: vec![None; n],
        };
        for &(s, g) in free {
            self.gen[s as usize] = g;
        }
        for &(e, kind, pos, vel, health) in ents {
            let s = e.slot() as usize;
            self.gen[s] = e.gen();
            self.alive[s] = true;
            self.pos[s] = Some(pos);
            self.vel[s] = vel;
            self.health[s] = health;
            self.kind[s] = Some(kind);
        }
        let mut listed = self.alive.clone();
        for &(s, _) in free {
            listed[s as usize] = true;
        }
        self.free = (0..n as u32).filter(|&s| !listed[s as usize]).collect();
        // in the order they were freed, so a loaded world hands out the same
        // handles as one that kept running
        self.free.extend(free.iter().map(|f| f.0));
    }

    fn kill(&mut self, s: usize) {
        self.alive[s] = false;
        self.active[s] = false;
        self.pos[s] = None;
        self.vel[s] = None;
        self.health[s] = None;
        self.kind[s] = None;
        // Bump on reuse, so stale handles never match the new occupant.
        // (Wraps only after 2^32 reuses of one slot.)
        self.gen[s] = self.gen[s].wrapping_add(1);
        self.free.push(s as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use h3_space::tiling::Cell;

    fn at(i: i64, j: i64, k: i64) -> Position {
        Position::new(Cell::new(i, j, k), h3_space::lorentz::to_h(0.5, 0.5, 1.5))
    }

    #[test]
    fn stale_handles_read_dead_and_generations_bump() {
        let mut store = Store::default();
        let a = store.spawn(1, at(0, 0, 0));
        assert!(store.alive(a));
        assert_eq!(store.kind(a), Some(1));
        assert!(store.despawn(a));
        assert!(!store.alive(a));
        assert!(store.pos(a).is_none());
        assert!(a.dead(store.gen_of_slot(0)));
        // The slot is reused with a bumped generation: the stale handle must
        // not answer to the new occupant.
        let b = store.spawn(2, at(1, 1, 1));
        assert_ne!(a, b);
        assert!(store.alive(b));
        assert!(!store.alive(a));
        assert!(store.pos(a).is_none());
        assert!(!store.despawn(a)); // stale: no-op
        assert_eq!(store.kind(b), Some(2));
        assert_eq!(store.count(), 1);
    }

    #[test]
    fn damage_reports_death_once() {
        let mut store = Store::default();
        let e = store.spawn(0, at(0, 0, 0));
        assert!(!store.damage(e, 99.0));
        assert_eq!(store.health(e), Some(1.0));
        assert!(store.damage(e, 1.0)); // health hits 0: death, reported once
        assert!(!store.alive(e));
        assert!(store.health(e).is_none());
        assert!(!store.damage(e, 100.0)); // stale: no-op
        assert!(!store.despawn(e));
    }

    #[test]
    fn invulnerable_entities_take_no_damage() {
        let mut store = Store::default();
        let e = store.spawn_with(1, at(0, 0, 0), None);
        assert_eq!(store.health(e), None);
        assert!(!store.damage(e, 1e9), "an invulnerable entity never dies");
        assert!(store.alive(e));
        assert_eq!(store.health(e), None);
        // and it is a normal entity otherwise: saved, killed, slot freed
        assert!(store.despawn(e));
        // a normal spawn still starts at SPAWN_HEALTH and dies as before
        let b = store.spawn(2, at(1, 1, 1));
        assert_eq!(store.health(b), Some(SPAWN_HEALTH));
        assert!(store.damage(b, SPAWN_HEALTH));
        assert!(!store.alive(b));
    }

    #[test]
    fn each_and_count_track_alive_entities() {
        let mut store = Store::default();
        let a = store.spawn(1, at(0, 0, 0));
        let b = store.spawn(2, at(1, 0, 0));
        let _c = store.spawn(3, at(2, 0, 0));
        assert_eq!(store.count(), 3);
        assert!(store.despawn(b));
        assert_eq!(store.count(), 2);
        let mut seen = vec![];
        store.each(&mut |e| seen.push(e));
        assert_eq!(seen, vec![a, _c]); // slot order, dead slot skipped
    }

    #[test]
    fn spawns_start_dormant_and_each_active_only_sees_active() {
        let mut store = Store::default();
        let a = store.spawn(1, at(0, 0, 0));
        let b = store.spawn(2, at(1, 0, 0));
        assert!(!store.is_active(a), "a fresh spawn is dormant");
        assert!(!store.is_active(b));
        store.set_active(a, true);
        assert!(store.is_active(a));
        let mut seen = vec![];
        store.each_active(&mut |e, p| seen.push((e, p)));
        assert_eq!(seen, vec![(a, at(0, 0, 0))]);
        // dormancy does not remove the entity: it stays alive, hashed, saved
        store.set_active(a, false);
        assert!(store.alive(a));
        assert_eq!(store.count(), 2);
        let mut seen = vec![];
        store.each_active(&mut |e, _| seen.push(e));
        assert!(seen.is_empty());
        // killing clears the flag; a stale handle cannot set it
        store.despawn(a);
        store.set_active(b, true);
        store.despawn(b);
        assert!(!store.is_active(b));
        store.set_active(b, true); // no-op on the stale handle
        assert!(!store.is_active(b));
    }

    #[test]
    fn restore_starts_everyone_dormant() {
        let mut store = Store::default();
        let a = store.spawn(1, at(0, 0, 0));
        store.set_active(a, true);
        let saved = vec![(a, 1u32, at(3, 3, 3), None, Some(50.0))];
        let mut restored = Store::default();
        restored.restore(&saved, &[]);
        let b = Entity::new(a.slot(), a.gen());
        assert!(restored.alive(b));
        assert!(
            !restored.is_active(b),
            "activation is never trusted from a save"
        );
    }

    #[test]
    fn writes_on_stale_handles_are_noops() {
        let mut store = Store::default();
        let e = store.spawn(0, at(0, 0, 0));
        store.despawn(e);
        let p2 = at(9, 9, 9);
        store.set_pos(e, p2);
        store.set_vel(
            e,
            Vel {
                cell: Cell::new(0, 0, 0),
                v: [0.0, 0.0, 1.0, 0.0],
            },
        );
        assert!(store.pos(e).is_none());
        assert!(store.vel(e).is_none());
    }
}
