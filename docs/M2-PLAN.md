# M2: models and culling — development plan

A step-by-step plan for an implementing agent. Do the tasks in order. Each
task lists its goal, the facts it builds on (with paths), the change, its
tests and when it's done. One commit per task on the M2 branch.

## Why M2
- M3 needs a spider: an animated, rigged mesh that stands on curved
  branches. Today the renderer can draw only terrain meshes whose vertices
  are hyperboloid points (`CUSTOM0`). Godot's skinning, `AnimationTree` and
  IK all work in **Euclidean metres**, so we need a bridge: **author and
  animate in metres, then place it in H³ in the shader**.
- Nothing is culled: every instance has a ±1e7 custom AABB
  (`gd/src/meshes.rs:120,155,242`), so Godot draws all ~5 M triangles every
  frame. A slower machine can't afford that, and swarms (M4) add more.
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
  - per-material chart columns `c0..c3` (chart → render cell), one material
    per cell drawn;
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
- **The render cell is the camera's**, not the body's
  (`World::render_cell()`); they differ while spectating.
- **Terrain around entities:** the streamer keeps the fields around the body
  and every active entity in the snapshot, so probes there answer.
- **Instance uniforms** can't be `mat4` (tried on 4.7.2) and share one
  fixed-size buffer. Models may use them, terrain may not.
- **Engine:** Godot 4.7.2, as pinned in CI. Bridge: godot-rust (`gd`
  crate).

## Non-goals
- No gait, no spider AI, no Luau: those are M3.
- No instancing for swarms (M4), but the shader must not block it.
- No LOD meshes or impostors yet; only the culling that LOD will need.

---

## T1: local frame service (Rust)
**Goal.** One place that converts between "metres in a local, flat-looking
frame" and H³. Used by models (T2) and IK targets (T4).

**Current code.** `Frame` has `exp`, `log` and `move_to` in units of R. What
is missing: metres, and building a frame that stands upright.

**Change.** New module `crates/h3-space/src/local.rs`:

```rust
pub struct LocalFrame {
    pub anchor: Frame,   // x, y, z axes and the position
    pub r_meters: f64,
}
impl LocalFrame {
    pub fn new(anchor: Frame, r_meters: f64) -> LocalFrame;
    /// At `at`, y axis = `up`, −z as close to `forward` as possible
    /// (Godot's forward).
    pub fn upright(at: Position, up: &V4, forward: &V4, r_meters: f64) -> LocalFrame;
    pub fn to_h(&self, m: [f64; 3]) -> Position;            // metres → point
    pub fn to_m(&self, q: &Position) -> [f64; 3];           // point → metres
    pub fn dir_to_h(&self, d: [f64; 3]) -> V4;              // direction → tangent at the anchor
    pub fn dir_to_m(&self, at: &Position, v: &V4) -> [f64; 3]; // tangent at a point → direction
    pub fn step(&mut self, m: [f64; 3]);                    // walk: the axes travel along
    pub fn matrix_in(&self, render_cell: Cell) -> M4;
}
```

- `upright` survives a `forward` parallel to `up`: it picks any other axis.

**Tests** (`local.rs`):
- `to_m(to_h(v)) ≈ v` for |v| up to 50 m at `r_meters` 20 and 1000 (error
  < 1e-6 m).
- `to_h([d, 0, 0])` is `d` metres away.
- `matrix_in` is Lorentz and maps the origin to the anchor in that chart.
- `upright` with a parallel `forward` is still orthonormal, right-handed
  and has y = `up`.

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
  - **Klein** (`bend = 0`, default): `h = normalize_h(vec4(v / R, 1.0))`.
    Exact at the origin; off by less than 0.1% at 2 m with R ≥ 50 m.
  - **exp map** (`bend = 1`, for long things: tails, legs spanning metres):
    `s = length(v) / R; h = vec4(sinh(s) * v / length(v), cosh(s))`.
    Lengths along rays from the anchor stay exact.
- **Normals**, both exact:
  - Klein takes planes to planes: `normalize_m(vec4(n, dot(n, v / R)))`.
  - Exp map: with `u = v / |v|`, the part of `n` along `u` goes to
    `(cosh s · u, sinh s)`, the part across it to `(n_across · s / sinh s,
    0)`; then normalise.

**Change.**
1. Move the shared lighting and fog functions in `hyper.gdshader` into
   `godot/shaders/hyper_common.gdshaderinc`.
   - Keep `hyper.gdshader` behaving byte for byte the same; test with a
     screenshot diff, below.
2. New `godot/shaders/hyper_model.gdshader`: the vertex function above, then
   the same lighting function as terrain.
   - `instance uniform vec4 m0..m3` hold the anchor in **camera** space, so
     all models share their materials. The product with the view is made on
     the CPU in doubles: near the camera, floats would lose millimetres.
   - `MODEL_MATRIX` is applied first, in metres, so node transforms inside a
     model (rigid parts, bone attachments) just work.
   - Models are closed meshes, so `cull_back`; the winding is checked with
     the test cube.
3. **Rust side.** New file `gd/src/models.rs`:
   - `Model { node: Gd<Node3D>, frame: LocalFrame, bend: bool, bound }`.
   - Every frame, after the camera updates, `m0..m3` are set on every
     `GeometryInstance3D` of the model from
     `view · frame.matrix_in(world.render_cell())`.
   - The model's root stays at the identity: Godot's world space is the
     model's local space in metres. `custom_aabb` is huge, as for terrain; T5 culls.
4. `api.rs`:
   - `spawn_model(path: GString, at: Vector3 /* metres in the body's frame */) -> i64`;
   - `set_model_frame(id, …)`;
   - `free_model(id)`.
   - For now the smoke test and the HUD's console drive them: `model
     <path>` places one 3 m in front of the body, standing upright on the
     ground (`ground_frame`). The core's console can't load Godot scenes, so
     `gd` handles this command itself.

**Tests.**
- Unit (Rust): `LocalFrame::model_matrix` against a CPU version of `to_h`.
  Projecting 8 cube corners on the CPU gives the same screen points as the
  shader formula (write a tiny CPU copy of the vertex function in a test).
- Godot smoke (`godot/tests/smoke_test.gd`):
  - spawn a 1 m cube 3 m ahead;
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
   - made by a script (`tools/make_spider.py`), so it can be changed
     without Blender; < 300 KB;
   - record its source in `godot/models/README.md`.
   - (The prototype is gone: the slice has models of its own. The script still
     gives them their bones and their walk.)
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
1. Use `TwoBoneIK3D` (it exists on 4.7.2). One node solves all 8 legs:
   `setting_count = 8`, each with a root, middle and end bone, a target
   node, and a pole direction that keeps the knees up.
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
5. `WorldParams` gets `test_radius`, and the console `world cylinder 3`.

**Tests.**
- Godot: the spider on a **thin** cylinder (`test cylinder` with radius
  3 m; at the default 220 m the bark is flat to a spider) with feet pinned;
  tilt the body 20°; every foot stays within 3 cm of the surface.

**Done when** the feet stay on bark under body motion, with the IK choice
written down in Findings.

---

## T5: CPU culling with hyperbolic bounds
**Goal.** Don't draw what can't be seen. Target: ≥ 40% fewer triangles
submitted on the probe camera paths, with no visible popping.

**Design.**
- **Bounds:** every mesh gets one ball `(centre: V4, radius: f64)`,
  computed from its own vertices when it is uploaded. Triangles are geodesic
  and balls are convex, so the ball covers the whole mesh, skirts included.
  Models use their mesh's box in metres.
- **Test, per frame, on the main thread.** The frustum's side planes pass
  through the camera, so each is a plane of H³ with a normal `(n, 0)` in
  camera coordinates, and a ball lies outside when `⟨n, c⟩ < −sinh r`.
  1. Once per frame: the five planes (four sides and "in front"), widened by
     a small margin, and the view distance.
  2. Once per cell: the planes in that cell's chart.
  3. Per mesh: five dot products, and `−⟨camera, c⟩ > cosh(max_d + r)`
     for too far.
- **Apply:** `RenderingServer::instance_set_visible(rid, v)`, but only when
  `v` changes (keep a `Vec<bool>`). Remove the ±1e7 custom AABBs' purpose:
  keep them (Godot's own test must still pass everything) but ours decides.
- **Cost:** ≤ 0.3 ms for 5,000 bounds.

**Change.**
1. `crates/h3-space/src/cull.rs`:
   - `Frustum::new(view: &M4, tan_x, tan_y, margin, max_d)`;
   - `in_chart(&self, chart: &M4) -> Frustum`;
   - `visible(&self, centre: &V4, radius: f64) -> bool`.
   - Pure math, unit tested.
2. `gd/src/meshes.rs`:
   - store a bound per instance next to its RID;
   - after `hyp_view_m` is set, test all bounds;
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
  - one that just touches a side plane is visible, one just past it isn't;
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

**Facts.**
- `node_may_have_surface` already skips nodes whose rough field is far from
  zero (`rough.abs() < r + 0.05·r.max(0.2)`, unless edits touch the node).
  That skips both empty and fully solid nodes.
- A skipped node stores nothing, and `CellField` already holds only the
  capsules that reach its cell. Nothing more to cache.

**Steps.**
1. **Measure.** Add counters to the streamer:
   - nodes considered;
   - skipped by the bound test;
   - meshed;
   - meshed but empty (0 triangles).
   - Show them in the HUD and in `probe loading`.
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
**Tests.**
- The golden generator hashes don't change (field values are the same;
  only skipping changed).
- The margin property test above.
- `probe loading` time to first full view, before and after.

---

## T7: low preset and budgets
**Goal.** One switch that makes the game fit the preferred specs in
`docs/PLAN.md` Decisions.

**Change.**
- `WorldParams::preset(Preset::Low | Preset::Pc)` sets:
  - view distance ~2 R on low, 3 R on PC;
  - voxel range;
  - meshing workers (2 on low);
  - max uploads per frame;
  - the culling margin.
- HUD settings get a preset drop-down; the console gets `preset low`.
- A new probe `probe budget` runs the probe camera paths with the low
  preset. It fails above 1.5 M triangles drawn; core times are printed, not
  judged.
- `bench` in the game's console plays a fixed camera path and prints CPU and
  GPU frame times, so anyone can measure a real machine.

**Done when** `probe budget` passes in CI on Linux.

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
9. T6b margin;
10. T7 low preset + probe + bench;
11. T8 docs.

Every commit:
- tests, clippy, fmt and the gd build all pass;
- GitNexus impact analysis before edits and `detect-changes` before the
  commit, as `CLAUDE.md` requires.

## Risks and fallbacks
| Risk | Sign | Fallback |
|---|---|---|
| Skinning happens after the vertex shader, or `VERTEX` isn't posed | the T3 spider doesn't move | skin in our shader from a bone texture (T3 step 3) |
| Too many models for the instance uniform buffer | models draw in the wrong place | a material per model |
| Culling pops at screen edges | objects flicker when turning | raise the margin; check the property test for false negatives |

## M2 done when
- A rigged, animated spider prototype:
  - stands on a branch;
  - keeps its feet on the bark with IK;
  - crosses cell boundaries without popping.
- Culling cuts submitted triangles by ≥ 40% on the probe paths with no
  visible popping.
- Chunk-skip numbers are measured and written down.
- `probe budget` passes; both workflows are green; golden hashes are
  unchanged.
- Findings are filled in below.

## Findings
- **Skinning runs before our vertex shader** (T3). `VERTEX` arrives posed, by
  the animation and by inverse kinematics, so no bone texture is needed.
- **Instance uniforms** carry the anchor as four `vec4`s; the camera's view is
  multiplied in on the CPU in doubles (T2).
- **`TwoBoneIK3D` solves all eight legs in one node** (T4), with two catches:
  - it leaves a leg alone, without a warning, unless the leg has a **pole
    node**; a pole direction isn't enough;
  - Godot puts the animated pose back after drawing, so the solved pose can
    only be read inside `Skeleton3D.skeleton_updated`.
- **Feet:** on a branch of 3 m radius every foot is less than 0.1 mm from the
  bark, with the body level and tilted 20° either way.
- **Walking:** after 90 m on that branch the spider is less than 0.1 mm off the
  ground, because `World::stand` puts it back on the surface every step. A 2 km walk
  through three cell boundaries has no jump (`core/src/world/placing.rs`).
- **Culling** (T5) keeps 14% of the triangles on average over 72 views of the
  default world (three heights, eight directions, three pitches), 50% in the
  worst view: 1.1 M instead of 7.7 M (`h3-cli probe cull`). Frames with it on
  and off are the same to the pixel (`godot/tests/cull_test.gd`).
- **Chunk skipping** (T6). The old margin was a guess: it kept every chunk
  within ~52 m of a surface. `CellField::bounds` now gives the least and most
  the field can be inside a chunk, blending and bark included. On the default
  world (`probe loading`, 3 workers):

  | | before | after |
  |---|---|---|
  | chunks looked at | 4,770 | 3,418 |
  | chunks meshed | 2,477 | 1,260 |
  | of those, empty | 1,640 | 423 |
  | with triangles | 837 | 837 |
  | first full view | 13.1 s | 8.0 s |
- **The low preset** (T7): view 2 R, voxels to 0.5 R, finest voxels 2 m, three
  meshing threads. The worst view draws 1.15 M triangles, the average one
  0.16 M (`probe budget`, which CI runs; it fails above 1.5 M).
  - The PC preset is what the defaults were: 4 R and 1 m. Its worst view is
    4.4 M triangles.
  - Nobody has run `bench` on a slower machine yet; frame times there are
    unknown.
- **Left for M3:** drawing model axes and foot targets. They are for judging a
  gait, and there is none yet.
- **Not done:** GitNexus impact and `detect-changes`. The indexer could not be
  run in this environment.
- **A thin test branch found a bug** of the M1 kernel: a new world could stand
  on the old one's ground. Fixed; messages now carry an epoch.
