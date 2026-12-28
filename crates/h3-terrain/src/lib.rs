//! `h3-terrain`: the world's shape and how it is streamed, edited and meshed.
// Re-exported so `crate::lorentz` and friends keep resolving inside this crate.
pub use h3_space::{frame, lorentz, rng, tiling};

pub mod bake;
pub mod bark;
pub mod cuts;
pub mod edits;
pub mod features;
pub mod field;
mod fruit_mesh;
pub mod fruits;
pub mod gravity;
pub mod growing;
pub mod helpers;
pub mod islands;
pub mod lod;
pub mod materials;
pub mod mesh;
pub mod mushrooms;
pub mod params;
pub mod places;
pub mod shine;
pub mod solid;
pub mod stream;
pub mod terrain;
pub mod testworld;
pub mod tree;
pub mod tubes;
pub mod uploads;
pub mod visibility;
pub mod voxel;
