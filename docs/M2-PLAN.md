# M2: models and culling — development plan

A step-by-step plan for an implementing agent. Do the tasks in order. Each
task lists its goal, the facts it builds on (with paths), the change, its
tests and when it's done. One commit per task on the M2 branch. Start only
after `docs/M1-FIXES.md` has landed: M2 renders from the camera entity's
`render_cell()`.

## Why M2
- M3 needs a spider: an animated, rigged mesh that stands on curved
  branches. Today the renderer can draw only terrain meshes whose vertices
  are hyperboloid points (`CUSTOM0`). Godot's skinning, `AnimationTree` and
  IK all work in **Euclidean metres**, so we need a bridge: **author and
  animate in metres, then place it in H³ in the shader**.
- Nothing is culled: every instance has a ±1e7 custom AABB
  (`gd/src/meshes.rs:120,155,242`), so Godot draws all ~5 M triangles every
  frame. The Steam Deck budget can't afford that, and swarms (M4) add more.
  Culling has to be ours, because Godot's frustum test runs on the
  Euclidean `MODEL_MATRIX` and doesn't know our projection.

## Facts this plan builds on
- **Space:** points are hyperboloid vectors `V4` (`crates/h3-space/src/
  lorentz.rs`).
  - Useful functions: `exp_map`, `log_map`, `boost`, `rot`, `M4::linv`,
    `reorth`, `check_lorentz`.
  - `Position { cell, p }` and `Frame { cell, m }` (`frame.rs`) already
    have `Frame::exp(v: [f64; 3]) -> Position` and `Frame::log(&Position)
    -> [f64; 3]` (tangent coordinates in R, in the frame's own basis), and
    `rechart`.
- **Units:** one R (curvature radius) = `params.r_meters` metres.
- **Shader** `godot/shaders/hyper.gdshader`:
  - `skip_vertex_transform`;
  - per-material chart columns `c0..c3` (chart → render cell);
  - `global uniform mat4 hyp_view_m`;
  - `POSITION = PROJECTION_MATRIX * vec4(vh.xyz * klein_scale, vh.w)` with
    `klein_scale = 1000`;
  - unshaded, with its own lighting from `hyp_lp*` globals.
- **Meshes:** `gd/src/meshes.rs` creates RenderingServer instances
  directly; `charts_of` (line ~267) computes each cell's chart into the
  render cell; `hyp_view_m` is set at ~334.
- **Voxel nodes:** `NodeKey` (`crates/h3-terrain/src/voxel.rs`) has
  `center() -> V4`, `radius() -> f64` and `extent()`: **a bounding ball
  per node exists already**. `node_may_have_surface(fields, key)` (~294)
  already skips nodes far from any surface.
- **Engine:** Godot 4.7.2, as pinned in CI. Bridge: godot-rust (`gd`
  crate).

## Non-goals
- No gait, no spider AI, no Luau: those are M3.
- No instancing for swarms (M4), but the shader must not block it.
- No LOD meshes or impostors yet; only the culling that LOD will need.

---

## T1: local frame service (Rust)
**Goal.** One place that converts between "metres in a local, flat-looking
frame" and H³. Used by models (T2), IK targets (T4) and culling (T5).

**Change.** New module `crates/h3-space/src/local.rs`, re-exported:

```rust
//! A local tangent frame at an anchor: metres in, H³ out (and back).
//! Up = against gravity where given, so authored "y up" stands on the ground.
pub struct LocalFrame {
    pub anchor: Frame,   // origin + orthonormal basis (columns 0..2 = x,y,z, 3 = position)
    pub r_meters: f64,
}
impl LocalFrame {
    pub fn new(anchor: Frame, r_meters: f64) -> Self;
    /// Anchor at `at`, y axis = `up` (unit tangent at `at`), x as close to `forward` as possible.
    pub fn upright(at: Position, up: V4, forward: V4, r_meters: f64) -> Self;
    /// Metres → point (geodesic from the anchor: exact; use for IK targets and bones).
    pub fn to_h(&self, m: [f64; 3]) -> Position;            // anchor.exp(m / r)
    /// Point → metres (inverse of to_h).
    pub fn to_m(&self, q: &Position) -> [f64; 3];           // anchor.log(q) * r
    /// Direction in metres → unit tangent at a point (for normals and aims).
    pub fn dir_at(&self, at: &Position, d: [f64; 3]) -> V4;
    /// The 4×4 the shader needs: anchor matrix in the render cell's chart (f32, column-major).
    pub fn model_matrix(&self, render_cell: Cell) -> [f32; 16];
}
```

- `model_matrix` = `chart_map(anchor.cell, render_cell) · anchor.m`
  (`chart_map` from `cells.rs`), then `to_f32()`.
- Keep `upright` numerically safe: when `forward` is parallel to `up`, pick
  any orthogonal axis (use `complete_basis`).

**Tests** (`local.rs`):
- `to_m(to_h(v)) ≈ v` for |v| up to 50 m at `r_meters` 10 and 100 (error
  < 1e-6 m).
- `to_h(0) == anchor.pos()`.
- `model_matrix` is Lorentz (`check_lorentz`) and maps the origin to the
  anchor position in the render chart.
- Distance check: `to_h([d,0,0]).dist(anchor.pos()) · r == d`.

---

## T2: `hyper_model.gdshader` — draw a Euclidean mesh in H³
**Goal.** A mesh authored in metres (glTF, skinned or not) draws at a
`LocalFrame`, with the same lighting, fog and view as terrain.

**Design.**
- After skinning, Godot passes `VERTEX` in model space (metres). We turn it
  into a hyperboloid point **in the model's tangent frame**, then apply the
  model matrix (anchor in the render chart), then `hyp_view_m`, then the
  same projection as terrain.
- Two mappings; a uniform picks one:
  - **rigid** (`bend = 0`, default for small models ≤ 2 m):
    `h = normalize_h(vec4(v / R, 1.0))`. That's Klein → hyperboloid, which
    is exact at the origin and distorts by less than 0.1% at 2 m with R ≥
    10 m.
  - **exp-map** (`bend = 1`, for long things: tails, legs spanning metres):
    `s = length(v)/R; h = vec4(sinh(s) * v/length(v), cosh(s))`. Lengths
    along rays from the anchor stay exact.
- **Normals:** treat `NORMAL` as a tangent at the vertex. Push it forward
  with the same map (rigid: the Klein Jacobian; exp: use the tangent at `h`
  approximated by `normalize(NORMAL - dot(...) h)` in Minkowski). Then the
  lighting code from `hyper.gdshader` runs as it is.

**Change.**
1. Move the shared lighting and fog functions in `hyper.gdshader` into
   `godot/shaders/hyper_common.gdshaderinc`.
   - Keep `hyper.gdshader` behaving byte for byte the same; test with a
     screenshot diff, below.
2. New `godot/shaders/hyper_model.gdshader`:

   ```glsl
   shader_type spatial;
   render_mode unshaded, cull_back, skip_vertex_transform, fog_disabled, shadows_disabled;
   #include "res://shaders/hyper_common.gdshaderinc"
   uniform mat4 model_h;          // LocalFrame::model_matrix (anchor in render chart)
   uniform float inv_r = 0.1;     // 1 / r_meters
   uniform int bend = 0;
   varying vec4 vh_world; varying vec4 nh_world;
   vec4 to_h(vec3 v) { ... }      // rigid or exp, see above
   void vertex() {
       vec4 h  = to_h(VERTEX * inv_r);
       vec4 hw = model_h * h;                    // render chart
       vh_world = hw; nh_world = model_h * push_normal(h, NORMAL);
       vec4 vh = hyp_view_m * hw;
       POSITION = PROJECTION_MATRIX * vec4(vh.xyz * klein_scale, vh.w);
   }
   void fragment() { ALBEDO/EMISSION from hyp_light(vh_world, nh_world, albedo) }
   ```

   - Render mode: models are closed meshes, so `cull_back`; check the
     winding with a test model (Klein keeps orientation when `vh.w > 0`).
3. **Rust side.** New file `gd/src/models.rs`:
   - `ModelHandle { node: Gd<Node3D>, frame: LocalFrame, bend: bool }`.
   - Every frame, after the camera updates: set
     `material.set_shader_parameter("model_h", frame.model_matrix(world.render_cell()))`
     on each surface's material (a `ShaderMaterial` with `next_pass`
     none).
   - Use per-instance uniforms (`instance uniform mat4 model_h`, set via
     `GeometryInstance3D.set_instance_shader_parameter`) so instances of
     the same mesh can share a material. If 4.7.2 doesn't allow `mat4`
     instance uniforms, use 4 `vec4` (as terrain does with c0..c3).
   - The node's own `Transform3D` stays the **identity**, because the
     shader ignores it. Set `extra_cull_margin` very large until T5 (as
     terrain does now).
4. `api.rs`:
   - `spawn_model(path: GString, at: Vector3 /* metres in the body's frame */) -> i64`;
   - `set_model_frame(id, …)`;
   - `free_model(id)`.
   - For now the debug console drives them: `model <path>` places one 3 m
     in front of the body, standing upright on the ground (`ground_frame`
     from `TerrainQuery`).

**Tests.**
- Unit (Rust): `LocalFrame::model_matrix` against a CPU version of `to_h`.
  Projecting 8 cube corners on the CPU gives the same screen points as the
  shader formula (write a tiny CPU copy of the vertex function in a test).
- Godot smoke (`godot/tests/smoke_test.gd`):
  - spawn `res://models/test_cube.glb` (1 m) 3 m ahead;
  - screenshot `model.png`;
  - assert the centre pixel isn't sky colour.
- Visual check: a 1 m cube looks like a cube at 3 m; at 30 m it shrinks
  more than in Euclidean space (hyperbolic); walking around it shows no
  popping when the render cell changes (the chart switch happens in
  `model_matrix`).
- Regression: the terrain screenshot before and after step 1 differs by
  < 1% of pixels (move-only refactor).

---

## T3: prototype — skinned glTF spider and AnimationTree
**Goal.** Answer the open question: **does Godot 4.7.2 skin on the CPU/GPU
before our vertex shader**, so that `VERTEX` in `hyper_model` is already
posed? Then show an animated spider standing on a branch.

**Steps.**
1. Add `godot/models/proto_spider.glb`:
   - a simple low-poly rig: body + 8 legs × 3 bones;
   - two clips, `idle` and `walk`;
   - made in Blender or by a script, CC0, < 300 KB;
   - record its source in `godot/models/README.md`.
2. Load it under a `Node3D`, replace every surface material with
   `hyper_model`, and play `walk` with an `AnimationTree` (blend space 1D
   idle↔walk on a `speed` parameter).
3. **Verify skinning order.**
   - If the legs move on screen, skinning ran before `vertex()` (expected:
     Godot 4 skins in a compute pass for `MeshInstance3D` with a
     `Skeleton3D` before the material shader, and `VERTEX` is then
     skinned).
   - If they don't move, the fallback is to skin in our shader: read the
     bone transforms from a `Skeleton3D` into a texture and skin `VERTEX`
     with `BONE_INDICES`/`BONE_WEIGHTS` ourselves. Write down which case
     applies in `docs/M2-PLAN.md` "Findings".
4. Place it with a `LocalFrame::upright` at a ground point (`ground_frame`),
   up = −gravity direction. Every frame it slides 0.5 m/s along the ground
   by re-anchoring: new anchor = `to_h([0,0,0.5·dt])`, re-grounded, then
   `rechart`. No gait yet; feet will slide, which is fine.

**Done when:**
- the spider animates and stays on the ground across a cell boundary;
- a 60 s run shows no drift of the anchor off the ground (> 5 cm), as
  checked against `TerrainQuery::probe`;
- the finding is written down.

---

## T4: prototype — IK from code
**Goal.** Feet can be pinned to world points that come from our queries, so
M3's gait can plant feet on curved bark.

**Steps.**
1. On 4.7.2, list the available `SkeletonModifier3D` IK classes and write
   down the exact names found (expected: `TwoBoneIK3D` or `FABRIK3D` /
   `CCDIK3D` / `ChainIK3D`). If none fits, implement a 3-bone FABRIK in
   Rust (`crates/h3-engine/src/ik.rs`, Euclidean, on the metre frame) and
   write the bone poses with `Skeleton3D.set_bone_pose_rotation`.
2. For each leg:
   - target = `ground` probe below the hip, done in H³ with
     `TerrainQuery::probe` from the hip point along −up for 1.5 m;
   - the hit point is converted back to metres with `LocalFrame::to_m`
     (the body's frame);
   - that becomes the IK target node's position.
3. The body frame is the same `LocalFrame` as in T3, so everything IK sees
   is plain Euclidean metres. **Rule: never feed H³ coordinates into
   Godot nodes; always go through `to_m`.**
4. Batch the 8 probes per spider with `probe_batch`.

**Tests.**
- Rust unit (if our FABRIK): reaches a reachable target within 1 mm in ≤
  10 iterations; an unreachable target gives a straight chain pointing at
  it.
- Godot: the spider on a 1 R cylinder test world (`test cylinder`) with
  feet pinned; tilt the body 20°; the feet stay on the bark (screenshot
  plus a log of the foot-to-surface distance < 3 cm).

**Done when** the feet stay on bark under body motion, with the IK choice
written down in Findings.

---

## T5: CPU culling with hyperbolic bounds
**Goal.** Don't draw what can't be seen. Target: ≥ 40% fewer triangles
submitted on the probe camera paths, with no visible popping.

**Design.**
- **Bounds:** every drawable gets a ball `(centre: Position, radius: f64)`
  in R:
  - voxel node meshes: `NodeKey::center()` / `radius()`, kept in that
    node's cell chart;
  - tube meshes (rough LOD): computed from the capsule list at build time
    (max over capsule endpoints + radius);
  - models: `LocalFrame` anchor + the mesh's Euclidean AABB half-diagonal /
    `r_meters`.
- **Test, per frame, on the main thread:**
  1. `d` = distance camera → centre (with `hdist` on the camera-chart
     coordinates: `chart_map` each node's cell into the render cell,
     cached per cell per frame, as `charts_of` already does).
  2. If `d ≤ radius` → visible.
  3. Angular radius: `sin α = sinh(radius) / sinh(d)`.
  4. Direction to the centre in camera space: `log_map(cam, c)`, expressed
     in the camera basis; angle θ to the view axis.
  5. Visible if `θ − α < half_fov_diag` (the diagonal half-angle of the
     frustum, + 2° margin).
  6. Also cull when `d − radius > view_distance` (`hyp_view_dist`, already
     a global).
- **Apply:** `RenderingServer::instance_set_visible(rid, v)`, but only when
  `v` changes (keep a `Vec<bool>`). Remove the ±1e7 custom AABBs' purpose:
  keep them (Godot's own test must still pass everything) but ours decides.
- **Cost budget:** ≤ 0.3 ms for 5,000 bounds on the Deck. Vectorise later
  if needed: store centres as `[f32; 4]` in the render chart, recomputed
  only when the render cell changes or the mesh set changes.

**Change.**
1. `crates/h3-space/src/cull.rs`:
   - `pub struct ViewCone { cam: M4 /* camera frame in render chart */, cos_half: f64, max_d: f64 }`;
   - `pub fn visible(&self, centre: &V4, radius: f64) -> bool`.
   - Pure math, unit tested.
2. `gd/src/meshes.rs`:
   - store a bound per instance next to its RID;
   - after `hyp_view_m` is set, run the cone over all bounds;
   - count visible meshes and triangles into the HUD info
     (`cull_visible`, `cull_total`, `tris_drawn`).
3. Debug view (F3 cycle, `core/src/debugview.rs`): draw the bounding balls
   as wireframe rings (three great circles each) for culled (red) and kept
   (green) meshes, frozen at the camera pose when "freeze culling" is on
   (console `cull freeze`).

**Tests.**
- `cull.rs`:
  - a ball straight ahead at d = 1 is visible;
  - one behind the camera isn't;
  - one at θ = half_fov + α − 0.01 is visible;
  - one beyond `max_d + radius` isn't;
  - a huge ball containing the camera is visible.
- Property test: for random balls and cameras, if any of 64 sample points
  on the ball's surface projects inside the frustum (via the real
  projection), `visible` must be true (no false negatives).
- Probe: extend `h3-cli probe` with `cull` (same camera paths as the
  existing probes) that reports the visible fraction. It must be ≤ 0.6 on
  the default world.
- Godot: `cull freeze` + turn 180° → the screenshot shows the frozen set
  is now mostly behind (manual).

---

## T6: chunk skipping with bounds — measure first
**Goal.** Fewer voxel nodes meshed and stored, without holes.

**Facts.** `node_may_have_surface` already skips nodes whose rough field is
far from zero (`rough.abs() < r + 0.05·r.max(0.2)`, unless edits touch the
node). That skips both empty and fully solid nodes.

**Steps.**
1. **Measure.** Add counters to the streamer:
   - nodes considered;
   - skipped by the bound test;
   - meshed;
   - meshed but empty (0 triangles).
   - Show them in the HUD and in `probe load`.
   - "Meshed but empty" is the waste to remove. Record the numbers for the
     default world in Findings.
2. **Tighten.**
   - The margin `0.05·r.max(0.2)` covers bark noise. Replace it with the
     actual maximum amplitude of the noise terms used by the field, a
     constant derived in `h3-terrain` next to the noise (`BARK_AMP_MAX`)
     plus the node radius.
   - Add a test: for 10,000 random points in random nodes of the default
     world, `|exact − rough| ≤ margin` (so skipping never drops a
     surface).
3. **Cache per cell:** the capsule subset that can affect a cell (the
   per-cell parameter cache from `docs/PLAN.md` "Rendering and
   performance"), built once per cell. `rough` then loops over that subset
   only. Measure the time per node before and after.
4. **Solid nodes as one value:** a node that is entirely inside (rough <
   −margin everywhere) stores no voxels and no mesh, only a flag (as
   Hypermine's `VoxelData::Solid`). Digging into it materialises the
   voxels from the field on demand. The flag goes into the stream state,
   not the save (saves store edits only, so no format change).

**Tests.**
- The golden generator hashes don't change (field values are the same;
  only skipping changed).
- The margin property test above.
- `probe load` time to first full view: ≥ 20% faster, or write down why
  not.
- Dig into a solid node in a test world: the hole appears and its walls
  are meshed (Rust test on `mesh_node` after the edit).

---

## T7: Steam Deck preset and budgets
**Goal.** One switch that makes the game fit the Deck floor decided in
`docs/PLAN.md` Decisions.

**Change.**
- `WorldParams::preset(Preset::Deck | Preset::Pc)` sets:
  - view distance ~2 R on Deck, 3 R on PC;
  - voxel range;
  - meshing workers (2 on Deck);
  - max uploads per frame;
  - the culling margin.
- HUD settings get a preset drop-down; the console gets `preset deck`.
- A new probe `probe deck` runs the probe camera paths with the Deck preset
  and 4 worker threads max. It reports the frame-time proxy (core ms +
  triangles drawn) and fails above the budget (core ≤ 4 ms, tris ≤ 1.5 M).

**Done when** `probe deck` passes in CI on Linux (CPU-only numbers, since
CI has no GPU; triangle counts are exact).

---

## T8: debug views and docs
- F3 cycle adds:
  - culling balls (T5);
  - model frames (axes of each `LocalFrame`, 0.5 m);
  - IK targets (crosses at probe hits) (T4).
- HUD shows `cull_visible/cull_total`, `tris_drawn`, `nodes meshed/
  skipped/empty`.
- README "How it works": a paragraph on models (metres → H³ in the shader)
  and on culling.
- `docs/PLAN.md`: tick M2 and copy the Findings (skinning order, IK class
  names, skip numbers) into the "Rendering and performance" section.

---

## Order and commits
1. T1 local frame;
2. T2a shader include refactor (no visual change);
3. T2b `hyper_model` + `models.rs` + test cube;
4. T3 skinned spider prototype;
5. T4 IK prototype;
6. T5a `cull.rs`;
7. T5b culling in `meshes.rs` + debug view;
8. T6a counters;
9. T6b margin + cell cache;
10. T6c solid nodes;
11. T7 Deck preset + probe;
12. T8 docs.

Every commit:
- tests, clippy, fmt and the gd build all pass;
- GitNexus impact analysis before edits and `detect-changes` before the
  commit, as `CLAUDE.md` requires.

## Risks and fallbacks
| Risk | Sign | Fallback |
|---|---|---|
| Skinning happens after the vertex shader, or `VERTEX` isn't posed | the T3 spider doesn't move | skin in our shader from a bone texture (T3 step 3) |
| No `mat4` instance uniforms | shader compile error | 4 × `vec4` instance uniforms |
| No usable IK modifier on 4.7.2 | the class is missing | Rust FABRIK (T4 step 1) |
| Culling pops at screen edges | objects flicker when turning | raise the margin; check the property test for false negatives |
| Klein's `w` near 0 for far bounds | NaNs in `log_map` | clamp `d` to `max_d`; skip balls with `d > max_d + r` first |
| Solid-node flag breaks digging | holes without walls | keep T6c behind a param `solid_nodes` (default on only once tests pass) |

## M2 done when
- A rigged, animated spider prototype:
  - stands on a branch;
  - keeps its feet on the bark with IK;
  - crosses cell boundaries without popping.
- Culling cuts submitted triangles by ≥ 40% on the probe paths with no
  visible popping.
- Chunk-skip numbers are measured, with `probe load` faster or the reason
  written down.
- `probe deck` passes; both workflows are green; golden hashes are
  unchanged.
- Findings are filled in below.

## Findings
_(fill in while working: skinning order, IK classes on 4.7.2, skip counts
before/after, culling fraction, Deck numbers)_
