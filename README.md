# Tree of Life

A prototype of a gravity-free survival world in hyperbolic 3-space (H³). The world is a sparse procedural forest of giant trees whose limbs are kilometers wide. Near a surface you are pulled onto it like a magnet; out of range you drift along a geodesic until you hit something, or until you use the jetpack or grapple.

This milestone is the **skeleton and movement prototype**: procedural branches rendered as tapered tubes, three interchangeable branch generators, free flight, and the walking/drifting physics. There is no voxel terrain yet.

## Run it

Open `index.html` in a current desktop browser. It needs WebGL 2 and has no build step or dependencies.

| Input | Action |
|---|---|
| Mouse | Look (click the view to capture the mouse, Esc to release) |
| W A S D | Walk on a surface, or jetpack thrust in the air |
| Space / Shift | Jump, or thrust up / down |
| X | Jetpack brake |
| E / Q | Fire or release the grapple / reel it in |
| F | Toggle free flight (scroll changes flight speed) |
| H / R | Set home here / return to spawn |
| G | Show the tiling's cells and the current tree block |

**World settings** (top right) changes the curvature radius R (20 m to 4 km, default 4 km), the branch generator, main limb radius, branching, foliage, trees per region, view distance, magnet range and the seed.

The world is built in units of R, so changing R rescales the world relative to your 1.8 m body. At R = 4 km the default main limbs are about 1.8 km across.

## How it works

**Geometry.** Points are stored on the hyperboloid model, and isometries are 4×4 Lorentz matrices. The Klein model is the perspective divide by W, so geodesic triangles rasterize with an ordinary GPU pipeline. The fragment shader writes the true hyperbolic distance to the depth buffer, because Klein coordinates crowd everything near the edge of the unit ball.

**Grid.** The world uses the 3D binary tiling of the upper half-space. Cell `(i, j, k)` spans `x, y ∈ [i·2^k, (i+1)·2^k]`, `z ∈ [2^k, 2^(k+1)]`. All cells are congruent, and moving between cell charts is a half-space similarity (a dilation plus a translation), so it is exact integer arithmetic plus one Lorentz matrix. Positions are always stored as a cell address plus local coordinates, never as global coordinates, which would lose float precision within a few curvature radii.

**Blocks.** A block of order *m* is a cell at level `K ≡ m−1 (mod m)` plus its descendants *m−1* levels down. Order-7 blocks (*slots*, about 7R across) each hold at most one tree. Order-4 blocks (*chunks*) are the units of meshing, culling and float precision: a tree's geometry is split by chunk and each piece is stored in its chunk's own chart.

**Branch generators.** Each generator produces *chains* (polylines with a radius per point) and balls (foliage clumps, knots, rare glowing spores), deterministically from hashes of the slot address. Chains are swept into tubes using parallel-transported frames, so they taper and bend without twisting or cracking.

| | Generator | How it grows | Trade-offs |
|---|---|---|---|
| A | Turtle growth | Each branch steps along geodesics, turning by smooth noise and bending toward the light (the ideal point the sky glows from). Forks split the radius by the pipe model r^2.5 = Σ rᵢ^2.5. The root grows two opposing limbs. | Cheap and controllable, and could stream branch by branch. Branches can pass through each other. |
| B | Space colonization | Attractor points are scattered in two lobes around the root. Each iteration, every attractor pulls its nearest branch node; nodes step toward the pull and attractors die when reached. Radii come from the pipe model, then the paths are smoothed. | Most natural spacing. Iterative over the whole tree, so slower to generate (about 5–10 ms per tree here). |
| C | Noise network | Random nodes in each slot are joined into a relative-neighborhood graph across neighboring slots, and each link is bent by smooth noise and flared at the nodes. | Fully local and infinite, no tree to finish. Forms loops like roots rather than a tree. |

A and B keep every tree within 4R of its root, so the visibility search can reject a slot from its root alone, without generating it.

**Physics.** The surface is the union of capsules around the segments. Distance to a geodesic segment has a closed form, so collision, the magnet pull and the grapple raycast all use exact hyperbolic distance at any curvature scale. The player's frame is parallel-transported along its velocity, so drifting really is geodesic motion. Inside magnet range, "up" turns toward the nearest surface normal.

**Visibility.** A breadth-first search over the slot graph (same-level neighbors, parent, and the children that can come within range) collects candidate trees. Their chunk pieces are drawn if they are within view distance and more than a few pixels wide. Volume grows like e^(2d/R), so the number of trees that can reach your view grows like e^(2(view + reach)/R): each extra R of view or tree reach costs roughly 7× the work.

## Next milestones

1. Voxel chunks: sample the skeleton SDF on per-cell Klein grids and mesh it with marching cubes, with seam ownership between cells.
2. Terrain editing: an edit layer over the procedural base, hyperbolic brushes, saves keyed by cell address.
3. Collision and magnet against the edited voxel field.
4. Structures placed in Fermi coordinates on large branches, and ore strata by depth.
