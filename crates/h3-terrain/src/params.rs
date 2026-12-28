//! World-wide constants and the tunable parameters of a world.

use crate::places::Older;
use crate::testworld::TestWorld;

/// The newest generator version: what new places grow by. Older ones are kept for good
/// (see [`crate::tree`]), and saves tell where they still hold (see [`crate::places`]).
pub const GEN_VERSION: i64 = crate::tree::v3::VERSION;
/// How far (R) you see on a fast computer. Trees that reach farther from their roots are
/// looked for farther out, so the view is as much shorter.
const VIEW: f64 = 5.0;

/// One generated solid lives per order-`SLOT` block ("slot", about 7R across) in the test
/// worlds and in the first versions of the generator; see `crate::tree::Lattice`.
pub const SLOT: i64 = 7;
/// Order of the blocks that tube pieces are split by (units of culling and float precision).
pub const CHUNK: i64 = 4;
/// How far outside its slot a solid may grow.
pub const SLOT_MARGIN: f64 = 2.5;
/// Solids stay within this distance of their root, whatever their version, so a root alone
/// tells where a solid can be.
pub const SOLID_REACH: f64 = 5.0;
/// And one that is only drawn is looked for this near to it (see `tree::Lattice::visible`).
pub const VISIBLE_REACH: f64 = 3.0;
/// Lowest `w` inside a slot, in the slot's top-cell chart.
pub fn slot_bottom() -> f64 {
    (2.0f64).powi((1 - SLOT) as i32)
}
pub const SLOT_N: i64 = 1 << SLOT;

/// The numbers of a world that you can change and that its saves keep. Each generator
/// version reads them in its own way; all its other numbers are its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    /// Main limb radius (R).
    pub girth: f64,
    /// 0..1: more forks, closer together.
    pub branching: f64,
    /// 0..1: more and larger leaf clumps.
    pub foliage: f64,
    /// Chance that a slot grows a tree.
    pub density: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            girth: 0.22,
            branching: 0.9,
            foliage: 0.85,
            density: 0.6,
        }
    }
}

/// The farthest (R) that a world of one whole shape is shown, since it is terrain all the
/// way.
pub const TERRAIN_SIGHT: f64 = 4.0;

/// Everything that defines a world besides the edits.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldParams {
    /// Curvature radius in meters (the world is built in units of R).
    pub r_meters: f64,
    pub seed: u32,
    pub rules: Rules,
    /// Where trees of older generator versions stand.
    pub older: Older,
    /// View distance (R).
    pub view: f64,
    /// The smallest angle (radians) worth drawing: branches and leaves with a smaller
    /// radius on screen are left out, and what is drawn is off by no more than this
    /// (see `crate::lod`). A pixel is about 0.0012 on a screen 1920 wide.
    pub detail: f64,
    /// Surface gravity of a main limb (radius `girth`), in m/s²; thinner chains
    /// pull harder (see `gravity::surface_scale`). Each chain pulls toward its own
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
    /// Whether you see through what is clear, like resin. Where not, it is drawn like all
    /// other ground.
    pub see_through: bool,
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
            Preset::Pc => (VIEW, 0.001),
            Preset::Low => (4.0, 0.002),
        };
        self.see_through = preset == Preset::Pc;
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
    /// `rules`, `older`, `test`) taken from `built`: new generation settings only make sense
    /// together with a full rebuild.
    pub fn with_generation_of(&self, built: &WorldParams) -> WorldParams {
        WorldParams {
            seed: built.seed,
            rules: built.rules,
            older: built.older.clone(),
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
            rules: Rules::default(),
            older: Older::default(),
            view: VIEW,
            detail: 0.001,
            surface_g: 9.8,
            voxel_range: 0.5,
            voxel_m: 1.0,
            test: TestWorld::default(),
            test_radius: crate::testworld::CYL_R,
            mesh_workers: 0,
            see_through: true,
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
