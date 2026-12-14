//! `h3-engine`: the minimal game kernel. No terrain, no Godot, no content:
//! entities live at `h3_space::frame::Position`, terrain is whatever a
//! `query::TerrainQuery` says it is.
//!
//! The kernel runs on a fixed tick ([`tick::Clock`]); intents arrive as
//! [`commands::Command`]s, are flushed at tick boundaries in a fixed order,
//! and the results come back out as [`events::Event`]s.
pub mod commands;
pub mod entities;
pub mod events;
pub mod interest;
pub mod query;
pub mod replay;
pub mod save;
pub mod spatial;
pub mod tick;
