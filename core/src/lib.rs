//! `h3core`: the engine-independent core of Tree of Life, a world in hyperbolic 3-space.
//!
//! Everything here is plain Rust with no Godot dependency, so it can be unit-tested
//! and reused by any front end.

pub mod bake;
pub mod debugview;
pub mod edits;
pub mod field;
pub mod gravity;
pub mod islands;
pub mod lorentz;
pub mod mesh;
pub mod params;
pub mod player;
pub mod rng;
pub mod stream;
pub mod terrain;
pub mod tiling;
pub mod tree;
pub mod visibility;
pub mod voxel;
pub mod world;
