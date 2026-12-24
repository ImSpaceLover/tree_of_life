//! How living things move. Everything here runs on the tick, knows the ground only as
//! a [`h3_engine::query::TerrainQuery`], and works in metres in the creature's own
//! frame.

pub mod walker;
