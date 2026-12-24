//! World-wide constants and the tunable parameters of a world.

use crate::testworld::TestWorld;

/// Bumped whenever generation rules change, so saved worlds can tell which rules
/// built the ground under their edits. Mixed into every generation seed.
pub const GEN_VERSION: i64 = 1;

/// One generated solid lives per order-`SLOT` block ("slot", about 7R across).
pub const SLOT: i64 = 7;
/// Order of the blocks that tube pieces are split by (units of culling and float precision).
pub const CHUNK: i64 = 4;
/// How far outside its slot a solid may grow.
pub const SLOT_MARGIN: f64 = 1.2;
/// Solids stay within this distance of their root, so a root alone tells where a solid can be.
pub const SOLID_REACH: f64 = 4.0;
/// Lowest `w` inside a slot, in the slot's top-cell chart.
pub fn slot_bottom() -> f64 {
    (2.0f64).powi((1 - SLOT) as i32)
}
pub const SLOT_N: i64 = 1 << SLOT;

/// Tunable rules of generator A (turtle growth). All lengths are in units of R.
#[derive(Clone, Debug, PartialEq)]
pub struct RulesA {
    /// Main limb radius.
    pub girth: f64,
    /// 0..1: more forks, closer together.
    pub branching: f64,
    /// 0..1: more and larger leaf clumps.
    pub foliage: f64,
    /// Chance that a slot grows a tree.
    pub density: f64,
    /// Step length of the turtle.
    pub step: f64,
    /// Turning rate range (radians per R).
    pub curvature: (f64, f64),
    /// Pull toward the light (the ideal point the sky glows from), per R.
    pub tropism: f64,
    /// Fork spacing in R at branching 0 / 1 (randomized ±60%).
    pub fork_spacing: (f64, f64),
    /// Side-branch angle range (radians).
    pub fork_angle: (f64, f64),
    /// Fraction of the cross-section that goes to the side branch.
    pub side_fraction: (f64, f64),
    /// Pipe-model exponent: r^e = Σ rᵢ^e.
    pub pipe_exponent: f64,
    /// Length of each of the two main limbs (R).
    pub limb_length: (f64, f64),
    /// Radius multiplier over one limb length, excluding forks.
    pub taper: f64,
    /// Smallest radius before a branch ends.
    pub min_radius: f64,
    pub max_depth: u32,
    pub max_nodes: usize,
    /// Distance from the reach/slot boundary where limbs start to turn back and taper out.
    pub boundary_soft: f64,
    /// Leaf clump size at branch tips.
    pub tip_clump: (f64, f64),
}

impl Default for RulesA {
    fn default() -> Self {
        RulesA {
            girth: 0.22,
            branching: 0.9,
            foliage: 0.85,
            density: 0.6,
            step: 0.2,
            curvature: (0.2, 0.55),
            tropism: 0.1,
            fork_spacing: (2.2, 0.8),
            fork_angle: (0.5, 0.95),
            side_fraction: (0.2, 0.5),
            pipe_exponent: 2.5,
            limb_length: (6.0, 10.0),
            taper: 0.5,
            min_radius: 0.012,
            max_depth: 5,
            max_nodes: 9000,
            boundary_soft: 1.2,
            tip_clump: (0.12, 0.22),
        }
    }
}

/// The farthest (R) that terrain is ever built, where it has to be: for what was dug, and
/// for the worlds of one whole shape. A dug hole is far under a pixel by then.
pub const TERRAIN_SIGHT: f64 = 4.0;

/// Everything that defines a world besides the edits.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldParams {
    /// Curvature radius in meters (the world is built in units of R).
    pub r_meters: f64,
    pub seed: u32,
    pub rules: RulesA,
    /// View distance (R).
    pub view: f64,
    /// The smallest angle (radians) worth drawing: branches and leaves with a smaller
    /// radius on screen are left out, and what is drawn is off by no more than this
    /// (see `crate::lod`). A pixel is about 0.0012 on a screen 1920 wide.
    pub detail: f64,
    /// Surface gravity of a main limb (radius `girth`), in m/s²; thinner chains
    /// pull less (see `gravity::surface_scale`). Each chain pulls toward its own
    /// axis, strongest at its surface, zero on the axis. Read live at query time;
    /// the runtime `GravityModifier` scales it globally.
    pub surface_g: f64,
    /// Voxel terrain is used out to this distance (R); tubes beyond.
    pub voxel_range: f64,
    /// Target size of the finest voxels (meters).
    pub voxel_m: f64,
    /// Which synthetic world to build instead of the tree rules; scenarios set
    /// it, the game leaves it at `Default`. Not saved with edits.
    pub test: TestWorld,
    /// The test cylinder's or sphere's radius (R). Thin cylinders are where curvature under a
    /// creature's feet shows; at the default it is flat to anything smaller than
    /// a house.
    pub test_radius: f64,
    /// At most this many threads mesh terrain at once; 0 is all of them.
    pub mesh_workers: usize,
}

/// How much a machine can take. Changes what is drawn, never what is generated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Pc,
    /// A slower machine: 4 cores and a GPU of about 1.6 TFLOPS.
    Low,
}

/// Triangles (millions) the low preset may draw in the worst view.
pub const LOW_MILLION_TRIS: f64 = 1.5;

impl Preset {
    pub fn parse(name: &str) -> Option<Preset> {
        match name {
            "pc" => Some(Preset::Pc),
            "low" => Some(Preset::Low),
            _ => None,
        }
    }
}

/// Voxel terrain to 1 km, but no more than 1 R of it and no less than a quarter: how
/// much there is grows with R, not with metres.
fn usual_voxel_range(r_meters: f64) -> f64 {
    (1000.0 / r_meters).clamp(0.25, 1.0)
}

impl WorldParams {
    /// Set what depends on the machine, and nothing else.
    pub fn use_preset(&mut self, preset: Preset) {
        let range = usual_voxel_range(self.r_meters);
        (self.view, self.detail) = match preset {
            Preset::Pc => (5.5, 0.001),
            Preset::Low => (4.0, 0.002),
        };
        (self.voxel_range, self.voxel_m, self.mesh_workers) = match preset {
            Preset::Pc => (range, 1.0, 0),
            // 8 threads share their power with the GPU: leave it some
            Preset::Low => (0.5 * range, 2.0, 3),
        };
    }
    /// How far (R) anything is really shown: a sphere or a plane is terrain all the way,
    /// with nothing lighter to be seen by, so it ends sooner.
    pub fn sight(&self) -> f64 {
        if self.test.is_whole() {
            self.view.min(TERRAIN_SIGHT)
        } else {
            self.view
        }
    }
    /// Change the curvature radius (metres) and keep the voxel range what it was in
    /// metres, as far as that is sensible.
    pub fn set_scale(&mut self, r_meters: f64) {
        self.voxel_range *= usual_voxel_range(r_meters) / usual_voxel_range(self.r_meters);
        self.r_meters = r_meters;
    }
    /// These settings, but with what the generated world was built from (`seed`,
    /// `rules`, `test`) taken from `built`: new generation settings only make sense
    /// together with a full rebuild.
    pub fn with_generation_of(&self, built: &WorldParams) -> WorldParams {
        WorldParams {
            seed: built.seed,
            rules: built.rules.clone(),
            test: built.test,
            test_radius: built.test_radius,
            ..self.clone()
        }
    }
}

impl Default for WorldParams {
    fn default() -> Self {
        WorldParams {
            r_meters: 2000.0,
            seed: 7,
            rules: RulesA::default(),
            view: 5.5,
            detail: 0.001,
            surface_g: 9.8,
            voxel_range: 0.5,
            voxel_m: 1.0,
            test: TestWorld::default(),
            test_radius: crate::testworld::CYL_R,
            mesh_workers: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_change_only_what_is_drawn() {
        let start = WorldParams {
            seed: 3,
            r_meters: 500.0,
            surface_g: 5.0,
            ..WorldParams::default()
        };
        let mut p = start.clone();
        p.use_preset(Preset::Pc);
        let start = p.clone();
        p.use_preset(Preset::Low);
        assert_ne!(p, start);
        assert_eq!(p.with_generation_of(&start), p);
        assert_eq!((p.r_meters, p.surface_g), (500.0, 5.0));
        p.use_preset(Preset::Pc);
        assert_eq!(p, start);
        // the defaults are the PC preset
        let mut p = WorldParams::default();
        p.use_preset(Preset::Pc);
        assert_eq!(p, WorldParams::default());
        // another scale and back keeps your own voxel range
        p.voxel_range = 0.4;
        p.set_scale(1000.0);
        assert!((p.voxel_range - 0.8).abs() < 1e-12);
        p.set_scale(50.0);
        p.set_scale(2000.0);
        assert!((p.voxel_range - 0.4).abs() < 1e-12);
    }
}
