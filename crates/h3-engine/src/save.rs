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
pub const FORMAT: u32 = 1;
const MAGIC: [u8; 4] = *b"H3ES";
/// Smallest a saved entity can be: slot+gen+kind (12) + cell (24) + point
/// (32) + vel tag (1) + health (8). Used only to reject absurd counts early.
const MIN_ENTITY_BYTES: usize = 77;

/// One saved entity, with the slot handle it had, so a load restores handles
/// exactly and stale handles keep reading dead.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedEntity {
    pub slot: u32,
    pub gen: u32,
    pub kind: u32,
    pub pos: Position,
    pub vel: Option<Vel>,
    pub health: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedState {
    pub tick: u64,
    pub entities: Vec<SavedEntity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadError {
    BadMagic,
    Truncated,
    /// A known format older than [`FORMAT`] with no migration step registered.
    Version(u32),
    /// A format never seen here — usually a newer build's save.
    UnknownVersion(u32),
}

impl SavedState {
    /// The alive entities of `store`, in slot order, as saveable records.
    pub fn of(tick: u64, store: &Store) -> SavedState {
        let mut out = SavedState {
            tick,
            entities: vec![],
        };
        store.each(&mut |e| {
            if let (Some(pos), Some(kind), Some(health)) =
                (store.pos(e), store.kind(e), store.health(e))
            {
                out.entities.push(SavedEntity {
                    slot: e.slot(),
                    gen: e.gen(),
                    kind,
                    pos,
                    vel: store.vel(e),
                    health,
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
        store.restore(&ents);
        store
    }
}

/// Walk the migration chain from `from` up to [`FORMAT`]. Only [`FORMAT`]
/// exists so far, so anything else has no step yet; M5 adds real steps
/// (3 → 4) here and tests them on a stored file.
pub fn migrate(data: &[u8], from: u32) -> Result<Vec<u8>, LoadError> {
    match from {
        FORMAT => Ok(data.to_vec()),
        v => Err(LoadError::Version(v)),
    }
}

/// Serialise a state: magic, format, tick, then every entity.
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
        out.extend_from_slice(&e.health.to_le_bytes());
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
    let mut entities = Vec::with_capacity(n);
    for _ in 0..n {
        let slot = r.u32()?;
        let gen = r.u32()?;
        let kind = r.u32()?;
        let pos = read_position(&mut r)?;
        let vel = if r.take(1)?[0] != 0 {
            let c = read_cell(&mut r)?;
            Some(Vel {
                cell: c,
                v: read_v4(&mut r)?,
            })
        } else {
            None
        };
        let health = r.f64()?;
        entities.push(SavedEntity {
            slot,
            gen,
            kind,
            pos,
            vel,
            health,
        });
    }
    Ok(SavedState { tick, entities })
}

fn write_position(out: &mut Vec<u8>, p: &Position) {
    for x in [p.cell.i, p.cell.j, p.cell.k] {
        out.extend_from_slice(&x.to_le_bytes());
    }
    for x in p.p {
        out.extend_from_slice(&x.to_le_bytes());
    }
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], LoadError> {
        if self.at + n > self.b.len() {
            return Err(LoadError::Truncated);
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, LoadError> {
        let mut b = [0u8; 4];
        b.copy_from_slice(self.take(4)?);
        Ok(u32::from_le_bytes(b))
    }
    fn u64(&mut self) -> Result<u64, LoadError> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(u64::from_le_bytes(b))
    }
    fn i64(&mut self) -> Result<i64, LoadError> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(i64::from_le_bytes(b))
    }
    fn f64(&mut self) -> Result<f64, LoadError> {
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

fn read_position(r: &mut Reader<'_>) -> Result<Position, LoadError> {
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
    /// velocities and some not at all. The hole is the last slot: a freed
    /// middle slot would be reused by the next spawn, so only despawning the
    /// final one leaves a gap behind.
    fn busy_store() -> Store {
        let mut s = Store::default();
        for i in 0..6i64 {
            let e = s.spawn(i as u32, pos(i));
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
            assert_eq!(restored.health(h), Some(e.health));
        }
        // the hole survived: slot 5 is dead in the restored store, so the
        // generation the slot had when it died reads dead there too
        let hole = Entity::new(5, 2);
        assert!(!restored.alive(hole));
        assert!(hole.dead(restored.gen_of_slot(5)));
        // and re-saving is byte-identical
        assert_eq!(save(&SavedState::of(42, &restored)), bytes);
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
        // 1 -> 1 is the identity; the current format parses as itself
        assert_eq!(migrate(&bytes, FORMAT).expect("identity"), bytes);
        assert!(load(&bytes).is_ok());
        // an older format has no step yet
        assert_eq!(migrate(&bytes, 0), Err(LoadError::Version(0)));
    }
}
