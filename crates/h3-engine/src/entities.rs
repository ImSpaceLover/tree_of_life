//! Entity handles. Low 32 bits: slot index; high 32: generation, so a
//! recycled slot never answers to a stale handle.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Entity(pub u64);
