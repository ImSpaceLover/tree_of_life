# Tree of Life

A prototype of a gravity-free survival world in hyperbolic 3-space (H³). The world is a procedural forest of giant branching trees. Near a surface you are pulled onto it like a magnet; out of range you drift along a geodesic until you hit something, or until you use the jetpack or grapple.

This first milestone is the **skeleton and movement prototype**: procedural trees rendered as tubes, free flight, and the walking/drifting physics. There is no voxel terrain yet.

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

**World settings** (top right) changes the curvature radius R in meters, trunk radius, bough and twig density, how often trees are linked to the tree above, view distance, magnet range and the seed.

## How it works

**Geometry.** Points are stored on the hyperboloid model, and isometries are 4×4 Lorentz matrices. The Klein model is the perspective divide by W, so geodesic triangles rasterize with an ordinary GPU pipeline. The fragment shader writes the true hyperbolic distance to the depth buffer, because Klein coordinates crowd everything near the edge of the unit ball.

**Grid.** The world uses the 3D binary tiling of the upper half-space. Cell `(i, j, k)` spans `x, y ∈ [i·2^k, (i+1)·2^k]`, `z ∈ [2^k, 2^(k+1)]`. All cells are congruent, and moving between cell charts is a half-space similarity (a dilation plus a translation), so it is exact integer arithmetic plus one Lorentz matrix. Positions are always stored as a cell address plus local coordinates, never as global coordinates, which would lose float precision within a few curvature radii.

**Trees.** A *block* is a cell at level `K ≡ 3 (mod 4)` plus its descendants three levels down (85 cells). Each block grows at most one tree, generated from hashes of the block and cell addresses:

- a trunk of two or three geodesic segments with a jittered midpoint and an optional fork,
- boughs, one candidate pair per order-2 sub-block, attached to the nearest point on the trunk,
- twigs, two candidates per cell, attached to the nearest bough or trunk, some ending in glowing pods,
- optionally a stalk linking the trunk to the nearest branch of the tree in the parent block.

All of this is deterministic and local: a block's tree depends only on its own hashes and, for the stalk, its parent's skeleton.

**Physics.** The surface is the union of capsules around the segments. Distance to a geodesic segment has a closed form, so collision, the magnet pull and the grapple raycast all use exact hyperbolic distance at any curvature scale. The player's frame is parallel-transported along its velocity, so drifting really is geodesic motion. Inside magnet range, "up" turns toward the nearest surface normal.

**Visibility.** A breadth-first search over the block graph (same-level neighbors, parent, 256 children) collects trees whose bounding slab is within view distance. Volume grows like e^(2d/R), so each extra R of view costs roughly 7× the geometry.

## Next milestones

1. Voxel chunks: sample the skeleton SDF on per-cell Klein grids and mesh it with marching cubes, with seam ownership between cells.
2. Terrain editing: an edit layer over the procedural base, hyperbolic brushes, saves keyed by cell address.
3. Collision and magnet against the edited voxel field.
4. Structures placed in Fermi coordinates on large branches, and ore strata by depth.
