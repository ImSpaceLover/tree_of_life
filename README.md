# Tree of Life

A gravity-free survival world in hyperbolic 3-space (H³). Giant floating trees, with limbs kilometers wide, grow through a sparse sky. Near a surface its magnet pulls you down onto it; out of range you drift along a geodesic until you hit something, or until you use the jetpack or the grappling hook. The terrain is voxel-based, so you can dig into it and build it up.

The game runs in **Godot 4.6+** (tested with 4.7.2), with the hyperbolic engine written in **Rust** as a GDExtension.

## Download a Windows build

Every push builds a Windows version with GitHub Actions (`.github/workflows/windows-build.yml`) and publishes it to the **Latest Windows build** pre-release:

**[Download TreeOfLife-windows.zip](https://github.com/ImSpaceLover/tree_of_life/releases/download/latest-windows/TreeOfLife-windows.zip)** (no GitHub account needed)

Unzip it and keep `TreeOfLife.exe` and `tree_of_life_gd.dll` in the same folder. Windows may warn that the app is unrecognized because it isn't signed; choose "More info", then "Run anyway".

Pushing a tag that starts with `v` (for example `v0.1`) also publishes a versioned release. Each Actions run also keeps the build as an artifact, which only signed-in GitHub users can download.

## Build and run

You need [Rust](https://rustup.rs) (stable) and [Godot 4.6 or newer](https://godotengine.org/download).

```bash
cargo build
```

Then open `godot/project.godot` in Godot and press **Play**. The editor loads the debug library from `target/debug` (the maths is compiled optimized even there). For a release export, build with `cargo build --release` first.

Run the core library's tests (no Godot needed):

```bash
cargo test --release -p h3core
```

Run the scripted smoke test in Godot. It lands, digs, grapples, saves and reloads; `--shots` saves screenshots to `user://`.

```bash
godot --path godot --script res://tests/smoke_test.gd -- --shots
```

## Controls

| Input | Action |
|---|---|
| Click | Capture the mouse (Esc releases it) |
| Mouse | Look |
| W A S D | Walk on a surface, or jetpack thrust in the air |
| Space / Shift | Jump, or thrust up / down. Shift also sprints. |
| X | Jetpack brake |
| E | Fire or release the grapple. It reels you in and lets go near the surface. |
| Q (hold) | Reel faster |
| Left / right mouse | Dig / fill |
| Mouse wheel | Brush size when walking, flight speed when flying |
| F | Toggle free flight |
| H / R | Set home here / go back to spawn |
| Tab | World settings |
| F5 / F9 | Save / load (`user://world.tol`). The game also autosaves on quit. |

## Layout

```
core/    h3core: the engine-independent world (plain Rust, unit-tested)
gd/      tree_of_life_gd: the Godot extension (HyperWorld node)
godot/   the Godot project: scene, shaders, HUD, smoke test
web/     the original WebGL prototype, kept for reference
```

## How it works

**Geometry** (`core/src/lorentz.rs`). Points live on the hyperboloid model and isometries are 4×4 Lorentz matrices. The Klein model is the perspective divide by W, so geodesic triangles rasterize with an ordinary GPU pipeline. The shader (`godot/shaders/hyper.gdshader`) projects `(xyz·S, w)` with the camera's projection, so Godot's reversed-Z depth buffer keeps precision out to the edge of the Klein ball.

**Grid** (`core/src/tiling.rs`). The world uses the 3D binary tiling of the upper half-space. Cell `(i, j, k)` spans `x, y ∈ [i·2^k, (i+1)·2^k]`, `z ∈ [2^k, 2^(k+1)]`. All cells are congruent, addresses are canonical by construction, and moving between cell charts is a half-space similarity computed with exact integer shifts. Positions are always a cell plus local coordinates, never global coordinates. A *block* of order *m* is a cell at level `K ≡ m−1 (mod m)` plus its descendants `m−1` levels down. Trees grow one per order-7 block (a *slot*, about 7R across).

**Trees** (`core/src/tree.rs`, rules in `core/src/params.rs`). Generator A grows each branch as a turtle stepping along geodesics, turning by smooth noise and bending toward the sky's light point. Forks split the radius by the pipe model `r^2.5 = Σ rᵢ^2.5`. Near the edge of the allowed region (4R from the root, and the slot), limbs turn back and taper out, so no branch ends blunt. All rules are in `RulesA`. `GEN_VERSION` is mixed into every seed, so saves can tell which rules built their terrain.

**Visibility** (`core/src/visibility.rs`). A best-first search over slots, ordered by exact distance, finds every tree whose root is close enough to be seen. A larger view distance can only add trees.

**Distance field** (`core/src/field.rs`). The terrain is a signed distance field: a smooth union of the branches' tapered capsules, with bark relief in each branch's own coordinates, followed by the edit layer. Each cell caches the capsules and edits that can affect it, already transformed into its chart.

**Voxels** (`core/src/voxel.rs`). Each cell holds an octree of nodes of 16³ cubes, sampled uniformly in `(u, v, log₂ w)` of the cell chart and meshed with marching cubes. The case table is generated at startup with a face-consistent rule for ambiguous faces, so neighboring cubes always agree. Every sample is evaluated in the chart of its owner cell (faces belong to the low side), so nodes that share a point get bit-identical values and same-resolution neighbors share their boundary vertices exactly. Where resolutions differ (level-of-detail changes, and every vertical cell boundary, where the binary tiling always meets 2:1), skirts hide the cracks.

**Level of detail** (`core/src/world.rs`). Within the voxel range (1R by default), nodes split while closer than about twice their size, down to roughly the finest voxel size (1 m by default), with hysteresis. A node's old mesh stays until its replacement is ready. Meshing runs on worker threads. Beyond the voxel range, branches are drawn as tapered tube meshes, split by order-4 block and culled when they would be only a few pixels wide.

**Edits and saves** (`core/src/edits.rs`). Digging and filling add spheres to an ordered list of operations, indexed by the cells they touch. Every chunk at every level of detail sees the same edited terrain, and only affected nodes are remeshed. A save holds the seed, scale, rules, generator version and the operation list.

**Physics** (`core/src/player.rs`). The player's frame is moved by boosts, so drifting is geodesic motion. The magnet, collision, walking and grapple all evaluate the edited field directly, so tunnels you dig are solid to walk in. The grapple sphere-traces the field, then reels you toward the anchor and lets go near the surface so the magnet lands you.

## Rendering notes

- Each mesh instance carries its chart → player-chart matrix as instance uniforms, re-sent only when the player changes cell. The player-chart → camera matrix is one material uniform per frame.
- Godot's culling and transforms are not used: positions are hyperboloid vectors and every instance has a huge custom AABB. The visibility search does the culling.
- The project uses the Forward+ renderer.
