//! Versioned binary saves and the migration chain.
//!
//! A save is magic `H3ES`, a u32 format version, then the state: little-endian
//! throughout, every read bounds-checked, so a truncated or foreign file is an
//! error rather than garbage. [`FORMAT`] is bumped per change and each older
//! format gets a step in [`migrate`]; the chain walks a file up to the current
//! format before it is parsed.

use h3_space::frame::Position;
use h3_space::tiling::Cell;

use crate::entities::{Store, Vel};

/// The save format this build writes. Bump per change; add a migration step.
pub const FORMAT: u32 = 3;
const MAGIC: [u8; 4] = *b"H3ES";
/// Smallest a saved entity can be since v2: slot+gen+kind (12) + cell (24) +
/// point (32) + vel tag (1) + health tag (1), and no health for an invulnerable
/// one. Used only to reject absurd counts early.
const MIN_ENTITY_BYTES: usize = 70;
/// The same, for a v1 file: health was always there, an untagged f64.
const V1_MIN_ENTITY_BYTES: usize = 77;

/// Slots past this are a corrupt file, not a world: loading allocates up to the
/// highest slot.
const MAX_SLOT: u32 = 1 << 22;

/// One saved entity, with the slot handle it had, so a load restores handles
/// exactly and stale handles keep reading dead. `health: None` is an
/// invulnerable entity; v1 saves never had one (every v1 health migrates to
/// `Some`).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedEntity {
    pub slot: u32,
    pub gen: u32,
    pub kind: u32,
    pub pos: Position,
    pub vel: Option<Vel>,
    pub health: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedState {
    pub tick: u64,
    pub entities: Vec<SavedEntity>,
    /// Freed slots in reuse order, with the generation their next occupant gets
    /// (`Store::free_slots`); empty in files older than v3.
    pub free: Vec<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    BadMagic,
    Truncated,
    /// Every field reads, but together they describe no store: a slot used
    /// twice or absurdly high, or a point that is not a number.
    Corrupt,
    /// A known format older than [`FORMAT`] with no migration step registered.
    Version(u32),
    /// A format never seen here — usually a newer build's save.
    UnknownVersion(u32),
}

impl SavedState {
    /// The alive entities of `store`, in slot order, as saveable records, and its
    /// freed slots.
    pub fn of(tick: u64, store: &Store) -> SavedState {
        let mut out = SavedState {
            tick,
            entities: vec![],
            free: store.free_slots(),
        };
        store.each(&mut |e| {
            if let (Some(pos), Some(kind)) = (store.pos(e), store.kind(e)) {
                out.entities.push(SavedEntity {
                    slot: e.slot(),
                    gen: e.gen(),
                    kind,
                    pos,
                    vel: store.vel(e),
                    health: store.health(e),
                });
            }
        });
        out
    }

    /// A store holding exactly these entities, with their original slot
    /// handles and generations.
    pub fn restore(&self) -> Store {
        let ents: Vec<_> = self
            .entities
            .iter()
            .map(|e| {
                (
                    crate::entities::Entity::new(e.slot, e.gen),
                    e.kind,
                    e.pos,
                    e.vel,
                    e.health,
                )
            })
            .collect();
        let mut store = Store::default();
        store.restore(&ents, &self.free);
        store
    }
}

/// Walk the migration chain from `from` up to [`FORMAT`].
pub fn migrate(data: &[u8], from: u32) -> Result<Vec<u8>, LoadError> {
    match from {
        FORMAT => Ok(data.to_vec()),
        1 => {
            // v1 wrote health as a bare f64; v2 tags it (0 = None, the
            // invulnerable marker). No v1 entity was invulnerable, so every
            // v1 health migrates to Some(h).
            let mut r = Reader { b: data, at: 8 };
            let tick = r.u64()?;
            let n = r.u32()? as usize;
            if n.saturating_mul(V1_MIN_ENTITY_BYTES) > r.b.len() - r.at {
                return Err(LoadError::Truncated);
            }
            let entities = read_entities(&mut r, n, false)?;
            Ok(save(&SavedState {
                tick,
                entities,
                free: vec![],
            }))
        }
        2 => {
            // v3 appends the freed slots; a v2 file never knew them
            let mut out = data.to_vec();
            out[4..8].copy_from_slice(&FORMAT.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            Ok(out)
        }
        v => Err(LoadError::Version(v)),
    }
}

/// Serialise a state: magic, format, tick, every entity, then the freed slots.
pub fn save(state: &SavedState) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&FORMAT.to_le_bytes());
    out.extend_from_slice(&state.tick.to_le_bytes());
    out.extend_from_slice(&(state.entities.len() as u32).to_le_bytes());
    for e in &state.entities {
        out.extend_from_slice(&e.slot.to_le_bytes());
        out.extend_from_slice(&e.gen.to_le_bytes());
        out.extend_from_slice(&e.kind.to_le_bytes());
        write_position(&mut out, &e.pos);
        match &e.vel {
            None => out.push(0),
            Some(v) => {
                out.push(1);
                // the vel's chart cell and vector, both as positions of bytes
                write_position(&mut out, &Position::new(v.cell, v.v));
            }
        }
        match e.health {
            None => out.push(0),
            Some(h) => {
                out.push(1);
                out.extend_from_slice(&h.to_le_bytes());
            }
        }
    }
    out.extend_from_slice(&(state.free.len() as u32).to_le_bytes());
    for (slot, gen) in &state.free {
        out.extend_from_slice(&slot.to_le_bytes());
        out.extend_from_slice(&gen.to_le_bytes());
    }
    out
}

/// Parse a save, migrating it up the chain first when it is an older format.
pub fn load(bytes: &[u8]) -> Result<SavedState, LoadError> {
    let mut r = Reader { b: bytes, at: 0 };
    if r.take(4)? != MAGIC {
        return Err(LoadError::BadMagic);
    }
    let version = r.u32()?;
    if version > FORMAT {
        return Err(LoadError::UnknownVersion(version));
    }
    let data: std::borrow::Cow<'_, [u8]> = if version == FORMAT {
        std::borrow::Cow::Borrowed(bytes)
    } else {
        std::borrow::Cow::Owned(migrate(bytes, version)?)
    };
    let mut r = Reader { b: &data, at: 8 };
    let tick = r.u64()?;
    let n = r.u32()? as usize;
    if n.saturating_mul(MIN_ENTITY_BYTES) > r.b.len() - r.at {
        return Err(LoadError::Truncated);
    }
    let entities = read_entities(&mut r, n, true)?;
    let n = r.u32()? as usize;
    if n.saturating_mul(8) > r.b.len() - r.at {
        return Err(LoadError::Truncated);
    }
    let mut free = Vec::with_capacity(n);
    for _ in 0..n {
        free.push((r.u32()?, r.u32()?));
    }
    let mut seen = std::collections::HashSet::new();
    let slots = entities.iter().map(|e| e.slot);
    let sane = slots
        .chain(free.iter().map(|f| f.0))
        .all(|s| s < MAX_SLOT && seen.insert(s))
        && entities.iter().all(|e| {
            e.pos.p.iter().all(|x| x.is_finite()) && e.health.is_none_or(|h| h.is_finite())
        });
    if !sane {
        return Err(LoadError::Corrupt);
    }
    Ok(SavedState {
        tick,
        entities,
        free,
    })
}

/// Parse `n` entities from `r`. `health_tagged` selects the wire format: since
/// v2 files tag health (0 = None, invulnerable); v1 wrote a bare f64 and migrates
/// every health to `Some`.
fn read_entities(
    r: &mut Reader<'_>,
    n: usize,
    health_tagged: bool,
) -> Result<Vec<SavedEntity>, LoadError> {
    let mut entities = Vec::with_capacity(n);
    for _ in 0..n {
        let slot = r.u32()?;
        let gen = r.u32()?;
        let kind = r.u32()?;
        let pos = read_position(r)?;
        let vel = if r.take(1)?[0] != 0 {
            let c = read_cell(r)?;
            Some(Vel {
                cell: c,
                v: read_v4(r)?,
            })
        } else {
            None
        };
        let health = if health_tagged {
            if r.take(1)?[0] != 0 {
                Some(r.f64()?)
            } else {
                None
            }
        } else {
            Some(r.f64()?)
        };
        entities.push(SavedEntity {
            slot,
            gen,
            kind,
            pos,
            vel,
            health,
        });
    }
    Ok(entities)
}

/// Append a position: its cell and its point.
pub fn write_position(out: &mut Vec<u8>, p: &Position) {
    for x in [p.cell.i, p.cell.j, p.cell.k] {
        out.extend_from_slice(&x.to_le_bytes());
    }
    for x in p.p {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

/// Reads little-endian numbers off a file; running out is [`LoadError::Truncated`].
pub struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(b: &'a [u8]) -> Reader<'a> {
        Reader { b, at: 0 }
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], LoadError> {
        if n > self.b.len() - self.at {
            return Err(LoadError::Truncated);
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    pub fn u32(&mut self) -> Result<u32, LoadError> {
        let mut b = [0u8; 4];
        b.copy_from_slice(self.take(4)?);
        Ok(u32::from_le_bytes(b))
    }
    pub fn u64(&mut self) -> Result<u64, LoadError> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(u64::from_le_bytes(b))
    }
    pub fn i64(&mut self) -> Result<i64, LoadError> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(i64::from_le_bytes(b))
    }
    pub fn f64(&mut self) -> Result<f64, LoadError> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(f64::from_le_bytes(b))
    }
}

fn read_cell(r: &mut Reader<'_>) -> Result<Cell, LoadError> {
    Ok(Cell::new(r.i64()?, r.i64()?, r.i64()?))
}

fn read_v4(r: &mut Reader<'_>) -> Result<[f64; 4], LoadError> {
    Ok([r.f64()?, r.f64()?, r.f64()?, r.f64()?])
}

/// Read what [`write_position`] wrote.
pub fn read_position(r: &mut Reader<'_>) -> Result<Position, LoadError> {
    Ok(Position::new(read_cell(r)?, read_v4(r)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::Entity;
    use h3_space::lorentz::to_h;

    fn pos(i: i64) -> Position {
        Position::new(Cell::new(i, 0, 0), to_h(0.5, 0.5, 1.5))
    }

    /// A store with five alive entities and one dead-slot hole, some with
    /// velocities, one invulnerable, one damaged. The hole is the last slot:
    /// a freed middle slot would be reused by the next spawn, so only
    /// despawning the final one leaves a gap behind.
    fn busy_store() -> Store {
        let mut s = Store::default();
        for i in 0..6i64 {
            let e = if i == 4 {
                s.spawn_with(i as u32, pos(i), None) // invulnerable
            } else {
                s.spawn(i as u32, pos(i))
            };
            if i % 2 == 0 {
                s.set_vel(
                    e,
                    Vel {
                        cell: Cell::new(i, 0, 0),
                        v: [0.0, 0.0, 1.0, 0.0],
                    },
                );
            }
            if i == 3 {
                s.damage(e, 37.5); // health 62.5, still alive
            }
            if i == 5 {
                s.despawn(e); // the hole: slot 5 dies and is never reused
            }
        }
        s
    }

    #[test]
    fn round_trip_keeps_handles_and_bytes() {
        let store = busy_store();
        let bytes = save(&SavedState::of(42, &store));
        let state = load(&bytes).expect("load");
        assert_eq!(state.tick, 42);
        assert_eq!(state.entities.len(), 5);
        let restored = state.restore();
        assert_eq!(restored.count(), 5);
        for e in &state.entities {
            let h = Entity::new(e.slot, e.gen);
            assert!(restored.alive(h), "slot {} not alive", e.slot);
            assert_eq!(restored.kind(h), Some(e.kind));
            assert_eq!(restored.pos(h), Some(e.pos));
            assert_eq!(restored.vel(h), e.vel);
            assert_eq!(restored.health(h), e.health); // None stays invulnerable
        }
        // the hole survived: slot 5 is free in the restored store, and the handle
        // that died there reads dead
        let hole = Entity::new(5, 1);
        assert!(!restored.alive(hole));
        assert!(hole.dead(restored.gen_of_slot(5)));
        // and re-saving is byte-identical
        assert_eq!(save(&SavedState::of(42, &restored)), bytes);
    }

    /// A slot that lived several lives before the save must not hand one of its
    /// old handles to a new occupant after the load.
    #[test]
    fn stale_handles_stay_dead_across_a_load() {
        let mut s = Store::default();
        let keep = s.spawn(0, pos(0));
        let mut stale = vec![];
        for _ in 0..5 {
            let e = s.spawn(1, pos(1));
            s.despawn(e);
            stale.push(e);
        }
        let bytes = save(&SavedState::of(1, &s));
        let mut back = load(&bytes).unwrap().restore();
        assert!(back.alive(keep));
        assert_eq!(back.spawn(2, pos(2)), s.spawn(2, pos(2)), "same handles");
        for _ in 0..5 {
            let e = back.spawn(2, pos(2));
            assert!(!stale.contains(&e), "{e:?} was handed out twice");
            back.despawn(e);
        }
        for e in stale {
            assert!(!back.alive(e), "{e:?} came back to life");
        }
    }

    #[test]
    fn nonsense_states_are_refused() {
        let good = SavedState::of(1, &busy_store());
        let mut twice = good.clone();
        twice.entities[1].slot = twice.entities[0].slot;
        let mut high = good.clone();
        high.entities[0].slot = u32::MAX;
        let mut nan = good.clone();
        nan.entities[0].pos.p[2] = f64::NAN;
        let mut both = good.clone();
        both.free.push((good.entities[0].slot, 9));
        for bad in [twice, high, nan, both] {
            assert_eq!(load(&save(&bad)), Err(LoadError::Corrupt));
        }
    }

    #[test]
    fn a_v2_file_loads_through_migration() {
        let state = SavedState {
            free: vec![],
            ..SavedState::of(5, &busy_store())
        };
        let mut v2 = save(&state);
        v2.truncate(v2.len() - 4);
        v2[4..8].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(load(&v2), Ok(state));
    }

    #[test]
    fn corrupt_files_get_their_matching_error() {
        let store = busy_store();
        let bytes = save(&SavedState::of(1, &store));
        // bad magic
        let mut bad = bytes.clone();
        bad[0] = b'X';
        assert_eq!(load(&bad), Err(LoadError::BadMagic));
        // truncated: every proper prefix errors, the last byte included
        for cut in [0, 1, 8, bytes.len() - 1] {
            assert_eq!(
                load(&bytes[..cut]),
                Err(LoadError::Truncated),
                "cut at {cut}"
            );
        }
        // a future version
        let mut future = bytes.clone();
        future[4..8].copy_from_slice(&99u32.to_le_bytes());
        assert_eq!(load(&future), Err(LoadError::UnknownVersion(99)));
        // an absurd entity count is truncated, not an allocation: the count
        // field sits after magic, version and the u64 tick
        let mut greedy = bytes.clone();
        greedy[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(load(&greedy), Err(LoadError::Truncated));
    }

    #[test]
    fn the_migration_chain_starts_at_the_current_format() {
        let bytes = save(&SavedState::of(7, &busy_store()));
        // the current format parses as itself
        assert_eq!(migrate(&bytes, FORMAT).expect("identity"), bytes);
        assert!(load(&bytes).is_ok());
        // a format older than the chain has no step
        assert_eq!(migrate(&bytes, 0), Err(LoadError::Version(0)));
    }

    /// A v1 file by hand: magic, version 1, tick 9, one entity with no
    /// velocity and health 42.5 as a bare f64 — the pre-v2 wire format, with
    /// no health tag byte.
    fn v1_blob() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&9u64.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes()); // one entity
        out.extend_from_slice(&3u32.to_le_bytes()); // slot
        out.extend_from_slice(&2u32.to_le_bytes()); // gen
        out.extend_from_slice(&7u32.to_le_bytes()); // kind
        for x in [1i64, 2, 3] {
            out.extend_from_slice(&x.to_le_bytes()); // cell
        }
        for x in [0.5f64, 0.25, 0.75, 1.5] {
            out.extend_from_slice(&x.to_le_bytes()); // chart point
        }
        out.push(0); // no velocity
        out.extend_from_slice(&42.5f64.to_le_bytes()); // health, untagged
        out
    }

    #[test]
    fn a_v1_file_loads_through_migration() {
        let bytes = v1_blob();
        let state = load(&bytes).expect("a v1 file migrates and loads");
        assert_eq!(state.tick, 9);
        assert_eq!(state.entities.len(), 1);
        let e = &state.entities[0];
        assert_eq!((e.slot, e.gen, e.kind), (3, 2, 7));
        assert_eq!(e.health, Some(42.5), "every v1 health migrates to Some");
        assert!(e.vel.is_none());
        // the migrated store keeps the handle, the position and the health
        let store = state.restore();
        let h = Entity::new(3, 2);
        assert!(store.alive(h));
        assert_eq!(store.kind(h), Some(7));
        assert_eq!(store.health(h), Some(42.5));
        assert_eq!(store.pos(h), Some(e.pos));
        // and re-saving is byte-stable from then on
        let again = save(&SavedState::of(9, &store));
        let twice = load(&again).unwrap().restore();
        assert_eq!(save(&SavedState::of(9, &twice)), again);
    }

    /// A store of nothing but invulnerable entities is the smallest there is per entity.
    #[test]
    fn invulnerable_entities_alone_load() {
        let mut s = Store::default();
        for i in 0..3 {
            s.spawn_with(1, pos(i), None);
        }
        let state = SavedState::of(7, &s);
        assert_eq!(load(&save(&state)), Ok(state));
    }
}
