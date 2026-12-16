# Tree of Life: full-game plan (dense)

## Context
- The demo works: H³ world-trees, baked voxel digging, curved gravity, one player.
- It doesn't scale to a game:
  - one crate `core` (~7.7k lines) built around a hard-coded player;
  - one big bridge, `gd/src/lib.rs` (773 lines);
  - no entities, no data definitions, little tooling.
- Goal: modules for development and modding. The tools that catch errors
  come before the features.
- Core fact: H³. Position = (cell, V4); motion = a Lorentz matrix; no
  global grid or "up". Objects under ~50 m are flat to 0.04% (R = 1 km):
  author and simulate them in a local flat frame, place them
  hyperbolically.

## Decisions (user answers)
- **A persistent world per save.**
- **Old saves always load:**
  - generator versions per region, kept forever;
  - chained save migrations, each tested on a stored old save.
- **Co-op likely:** keep the deterministic tick and commands from M1;
  networking after the first slice.
- **Hardware floor: Steam Deck and laptops.**
  - Targets: 30–60 fps at 800p, 4-core Zen 2, ~1.6 TFLOPS.
  - A Deck preset with ~2 R view distance and aggressive LOD.
  - CI runs a Deck-like probe budget; Linux and Proton tested.
- **Death:** the satchel drops as a stash with a beacon; respawn at base;
  wands kept.
- **Logic: Rust core + Luau (mlua).**
  - Sandboxed, with a step budget per tick and the World API only.
  - Script state is saved.
- **Swarms:** 100 creatures on PC, ~40 on the Deck. Gameplay never depends
  on the exact count.
- **Solo, part-time.**
  - Minimal tools first; milestone slices of ~2 weeks.
  - Deferred until after the slice: liquids, giants, multiplayer, mod
    loading, inspectors, hot reload, Tracy.
- **First goal:** M0, then one spider walking around a branch.
- **Gravity scales with branch size:** surface pull = `surface_g · g_rel ·
  tanh r / tanh girth`, params read live (see `docs/M1-FIXES.md` F1).
- **Physics tick step is 1/60 s, not 1/120 s.** The engine tick is
  `TICK_S = 1/60` (`crates/h3-engine/src/tick.rs`); a normal physics step
  should match it. `World::update`'s substep splitter (`core/src/world.rs`,
  `dt * 120.0`) cuts physics into substeps of at most 1/120 s — revisit so a
  tick's physics is one 1/60 step, finer substeps only to stop tunnelling.
- **The player is two entities:** a killable body (hitbox, health) and an
  unkillable camera that follows it by rules, keeps rendering after death,
  and snaps to the body on respawn (`docs/M1-FIXES.md` F3).
- **GitNexus stays:** `CLAUDE.md`, `AGENTS.md` and the
  `.claude/skills/gitnexus-*` skills are part of the workflow.
- **Detailed plans:** `docs/M1-FIXES.md` (fixes before merging M1) and
  `docs/M2-PLAN.md` (models + culling).

**Risks:**
- 100 creatures with IK on the Deck (decided by M4's probe; fallback: fewer
  far IK legs).
- mlua's vendored Luau build on Windows and Linux (checked in M3's first
  week).
- Every generator version kept forever (guarded by golden hashes).

## Ground rules
1. One home per concept.
   - Rust: where things are, what happens.
   - Godot: look, sound, UI.
2. A fixed tick.
   - Writes are commands, applied in a fixed order.
   - Reads are queries on an immutable `Arc<Snapshot>`.
   - Reactions are events.
3. The core runs headless: tests, probes, replays, the future server.
4. One boundary, the World API. Nothing outside the core touches streaming,
   `FieldIndex` or bricks.
5. Queries answer Hit, Miss or **NotLoaded**. Unknown is never empty.
6. Content is data: string IDs → integer handles at load; the base game
   is the first mod.
7. Curved maths only in `h3-space`. Others use `Position`/`Frame` + the
   local flat frame; scripts never see Lorentz matrices.
8. No bit-identical floats across machines. The server corrects; integers
   only where lockstep is needed (liquids).
9. Versioned: `GEN_VERSION` per region, save format, mod hash, wand-program
   hash.
10. Runtime invariant checks behind the `dev` feature: Lorentz norms,
    charts invert, liquid volume, no lost entities, symmetric slot graphs.
11. Measure, don't assume: per-system times, probe numbers in CI; never
    wall time as pass/fail.
12. Godot↔Rust calls are batched with packed arrays; hot loops stay in
    Rust.

## Architecture
| Crate | Contents |
|---|---|
| `h3-space` | H³/H² maths, Lorentz 3×3 and 4×4, binary tiling + charts, {7,3}, RNG, `Position`/`Frame` |
| `h3-terrain` | generation pipeline, field + materials, edits/bake/islands, streaming, meshing, gravity + potential, liquids |
| `h3-engine` (M1) | tick, entities, registry, events, commands, spatial hash, saves + migrations, replay |
| `h3-sim` | physics/queries, controller, dynamic bodies, nav, AI, stats, damage, effects, gait |
| `h3-game` | items, H² container (inventory + wand rules), spell compiler, crafting, building, interaction, spawning |
| `h3-script` (M3) | Luau via mlua: sandbox, budgets, World API bindings |
| `h3-net` (later) | snapshots, interest, prediction |
| `h3-cli` | headless runner: scenarios, probes, benchmarks, fuzzing, replays |
| `gd` | Godot bridge, one file per system |
| `content/` | base-game data |

**Godot pieces, by how much of them we can use:**
- **As-is:**
  - Environment (sky, tonemap, glow, LUT); Godot fog stays off;
  - Controls, themes, drag and drop, tooltips, i18n;
  - InputMap; audio buses;
  - `.tres` Resources, ConfigFile, `user://`;
  - `.pck` for mods;
  - signals, Timers, Tweens; AStar3D over our graphs.
- **Through the local flat frame (log map at an anchor):**
  - glTF import, Skeleton3D, AnimationTree, IK modifiers, spring bones,
    ragdolls, via `hyper_model.gdshader` (frame matrix; exp-map option to
    bend big models);
  - GPUParticles3D;
  - AudioStreamPlayer3D with hyperbolic attenuation;
  - a Jolt bubble of ~50 m (scaled by R), re-anchored as you move;
  - NavigationServer3D only on the tops of limbs;
  - prototypes: shadows via OmniLight at the Klein position with a custom
    `light()`; SSAO afterwards.
- **Ours:**
  - maths and tiling;
  - generation;
  - field, digging, streaming, meshing;
  - world physics, gravity, controller;
  - entities and simulation;
  - building snap;
  - gameplay rules (data still in Resources).

## Systems (* = has a design below)
- **L0:**
  - space*;
  - RNG;
  - clock;
  - entities;
  - registry;
  - events/commands*;
  - spatial index;
  - saves;
  - input/settings;
  - dev tools*;
  - mods.
- **L1:**
  - generation*;
  - biomes;
  - field + materials;
  - editing;
  - streaming/LOD;
  - meshing;
  - structures*;
  - gravity/potential*;
  - liquids*.
- **L2:**
  - rendering/culling*;
  - models/animation*;
  - particles;
  - audio;
  - camera;
  - UI.
- **L3:**
  - physics;
  - controller;
  - nav;
  - AI;
  - stats;
  - damage;
  - effects;
  - gait*;
  - giants*.
- **L4:**
  - items;
  - H² container*;
  - spells*;
  - crafting;
  - gathering;
  - building;
  - interaction;
  - needs;
  - spawning;
  - progression;
  - multiplayer*.

## Designs

### Space
- `Position{cell, p}`, `Frame{cell, m}`, with automatic recharting.
- `Frame::log(pos) → Vec3`, `Frame::exp(Vec3) → Position`.
- The `gd` local frame service converts metres to and from H³ for models,
  audio, particles and the bubble.
- An H² module with 3×3 Lorentz matrices.

### World API
The seed is `player::FieldQuery` (`at`, `gravity`, `max_step`) on
`world::SnapField`.
- **Queries** (lock-free, any thread):
  - `probe(from, dir, max) → Hit{point, normal, dist, material} | Miss |
    NotLoaded`;
  - `sphere_trace`, `sample`, `ground_frame`, `gravity`, `potential`,
    `liquid_at`;
  - `nearby(point, r, filter)`, `ray_entities`.
- **Commands** at the next tick, in a fixed order: dig/fill, spawn/despawn,
  damage, `MoveItem`, `Cast`, set a parameter. The player's own move and
  dig apply in the same tick.
- **Events:** terrain changed, spawned/died, area loaded/unloaded, item
  moved, cast fired. Godot signals on the Godot side.
- **Interest regions:** chunk tickets (the snapshot covers ~300 m today).
- **Batching and async:** packed-array batches (8 legs × N spiders);
  paths return a ticket plus a signal.
- `h3-sim` sees terrain only via the `TerrainQuery` trait, so tests use
  fake terrain.
- Static dispatch on hot paths. About 1 µs per Godot call, so batch.

### Gravity and potential
- **Now (`gravity.rs`):**
  - per-branch axis gravity by Gauss's law in H³;
  - zero on the axis, peak at the surface, fades outside; `CUTOFF` 2.5;
  - pulls are summed;
  - surface g 9.8 m/s² at a main limb (radius = girth 0.22); thinner
    chains pull less (`tanh r / tanh girth`), times a per-solid `g_rel`
    and the global `GravityModifier`.
- **Decision:** surface gravity scales with chain radius (`tanh r /
  tanh girth`), times a per-solid `g_rel` and the global
  `GravityModifier`; params are read live.
- **Sources:** axes, balls (Sleeper, sphere regions), biome multipliers,
  anomalies, zero-g pockets, spell anchors.
- **Responses:**
  - follow (player, items);
  - stick to the surface normal (spiders);
  - ignore (flyers);
  - platform (riding).
- **Potential:** inside `Φ ∝ ln cosh d`; outside `Φ ∝ ½ sinh 2r · ln tanh
  d`; matched at the surface; summed. Used by liquids and the
  equipotential debug view.

### Terrain
- **Pipeline per tree slot:** skeleton → biome → structures → decoration →
  spawns. Seeded by `hash_n(seed, [slot, GEN_VERSION])`.
- **Field order:**
  1. wood;
  2. structure carve/fill (indexed per cell);
  3. edits baked into sparse 8³ bricks at the finest grid (4 m band, 2 m
     safe step, lazy rebakes).
- **Materials:** a second channel, for colour, hardness, yields and
  liquids.
- **Generic `Shape` trait:** SDF in a chart, bounding ball, material,
  optional gravity source, **far mesh**.
  - Primitives:
    - capsule chain;
    - ball, `acosh(−⟨p,c⟩) − R`;
    - box;
    - hyperplane, `asinh⟨p,n⟩`;
    - horosphere, `ln(z/c)`;
    - noise displacement;
    - smooth union and subtraction.
  - `FieldIndex` indexes any shape.
- **Far LOD per shape, not per cell.** A cell is the coarsest voxel chunk:
  level 0 is one cell (~850 m, 27 m cubes); level 5 is ~27 m chunks with
  ~0.8 m cubes, all 32³; voxels only within 1 R.
  - Far meshes: capsule → tube (today, `mesh.rs`); ball → icosphere;
    plane → patch; noise at low frequency.
  - Fallback: coarse marching cubes per object, cached, in its own frame.
  - Unions overlap; subtractions are skipped far away (cave mouths get a
    decal); edited regions keep voxels (`forced`).
  - Far meshes are hidden per fragment where voxels cover the area.
  - Objects spanning several R store vertices as hyperboloid V4s.
- **Region layer above slots:**
  - seeded noise picks a region type (a registry entry listing its stages
    and border blend);
  - "forest" is the first;
  - the save records each loaded region's generator version; unseen
    regions use the newest.
- **Golden hashes** of field and skeleton per version; accidental changes
  fail CI; deliberate changes add a version.
- **Sphere-cave region:**
  - balls spaced by hyperbolic distance;
  - worm tunnels and ball chambers subtracted;
  - a ball gravity source (zero at the centre).
  - Mostly data plus one stage.
- **Structures:**
  - sites from the skeleton (forks, thick limbs, undersides, gaps), filtered
    by biome and rules, spaced hyperbolically;
  - owned by the anchoring slot (bridges call `generate` for the other
    slot);
  - layout: prefabs under ~50 m from Godot scenes; modules + sockets for
    large ones (few loops, WFC only inside one module's local grid);
    growth rules for organic ones;
  - output: field shapes, props, spawn/loot/light markers;
  - saves store only deltas, keyed by seed + slot + index;
  - an export step turns scenes into plain data, because generation runs
    on worker threads.
  - First structure: a hollow chamber with a nest.
- **Curvature setting:** `r_meters` is already a parameter; error ≈ d²/6R².
  - Flat bubble, prefab size and build grid are derived from R (one
    `Flatness` config).
  - View distance is set in R units.
  - Small R: honeycomb building.
  - Tests at R = 1000, 100 and 50.
  - No varying curvature inside one world.

### Creatures
- Authored animation is Godot's, in the flat frame (AnimationTree, root
  motion via exp, ragdolls).
- **Legs:**
  1. *Body:* up = normal blended with gravity; height and tilt from the
     planted feet, through a spring.
  2. *Footholds:* batched `probe` from each rest point; stored as
     `Position`; on NotLoaded, keep the foot.
  3. *Gait (data):*
     - a leg steps on drift or overstretch;
     - groups: tetrapod (8 legs), tripod (6), wave (centipedes);
     - step time and height follow speed; the landing is predicted.
  4. *IK (Godot):* log-mapped targets; two-bone or chain IK after
     AnimationTree.
  5. *Extras:* look-at; the stuck leg steps first when turning.
- **Swarm LOD:**
  - full AI + IK within ~30 m;
  - flocking farther out;
  - one group agent far away;
  - instanced models with GPU skinning.
- AI (Luau) decides where to go; the gait decides how the legs move.

### Giants (after the slice)
- A living branch: segment frames carrying capsules in a dynamic field
  layer.
  - Analytic, so no re-meshing.
  - Axis gravity, so walkable and rideable.
  - Bounds per segment.
- Skeletons: follow-the-leader or geodesic FABRIK.
- Tube meshes, rigged details, impostors far away.
- Interest regions along the body. Dig commands leave real scars.
- **Examples:**
  1. Burrow Serpent: tunnels; body-local bricks; resin sacs.
  2. Canopy Weaver: legs on different trees, legs as bridges.
  3. Wandering Tree: roots when defeated, becoming static terrain.
  4. **Sleeper (not diggable):** a rigid terrain body with its own field,
     edits off, LOD chunks, moved by one matrix.
     - Ball gravity source.
     - Tentacles crush world wood with real edits.
     - Hit zones; an interior of fixed chambers entered through openings.

### Liquids (after the slice)
- Resting surfaces are equipotentials: sleeves, curved pools, saddles,
  zero-g blobs.
- **Cellular automaton on the brick grid:**
  - fixed-point volumes;
  - flow by Φ + pressure;
  - transfers weighted by `dV = ln2 du dv dτ / z²`;
  - active bricks tick at 10–20 Hz; settled liquid sleeps.
- Particles for splashes; optional thin films.
- Marching cubes with a translucent shader.
- **Types:** water, sap, resin (hardens; mana), rot (eats wood), glowsap.
- Buoyancy; `liquid_at`; brick-delta saves; generated pools free until
  disturbed.

### H² container (inventory + wands)
- **Geometry:**
  - {7,3}, `cosh r = cos(π/3)/sin(π/7)`;
  - breadth-first slot ids are stable;
  - rings 1, 7, 21, 56, 147; capacity 1, 8, 29, 85, 232, 617;
  - 7 neighbours per slot.
- **View** (Poincaré disk, a Lorentz matrix):
  - drag pans, with the grabbed point kept under the cursor, momentum, and
    re-levelling;
  - the wheel rotates; double-click centres a slot; Home recentres;
  - pan limit: owned rings + 1.
- **Drawing:** geodesic arcs; icons scaled by `(1−|z|²)`; tiles under 3 px
  culled.
- **Drag and drop** via Godot: hit test, edge panning, side-by-side disks;
  each move is a `MoveItem` command.
- **Inventory rules:**
  - centre + ring 1 are quick access;
  - adjacency recipes, set bonuses, triads;
  - sorting by sectors; search;
  - ring upgrades.
- **Wand rules:**
  - spell + rotation 0–6; edge arrows: Next, On hit/timer, On expire;
  - the root is the centre;
  - modifiers apply to the subtree they feed;
  - each spell fires once; first arrival in breadth-first order wins;
    echo spells re-enter with a cap;
  - **compiled on edit** to a cast program + hash, which drives both the
    cast and the preview;
  - mana balances splitter trees.

### Rendering and performance
**Measured today:** 15 ms per 32³ chunk; first load 4,750 meshes in 13 s;
5 M triangles on screen; 0.2 ms core time on the main thread.

**Hot spots, worst first:**
1. **Field and meshing.**
   - Bounds-based skipping of empty or full chunks, stored as one value
     (Hypermine `VoxelData::Solid`).
   - Per-cell parameter caches.
   - Capsule BVH; SIMD.
   - GPU meshing (Deck).
2. **No culling.** Use real camera-space bounds (Klein is projective), LOD
   by screen size, impostors.
3. **Edit storms.** Merge per tick; a meshing budget; mana caps.
4. **Liquids.**
5. **Entities.** Grid cache; batched queries; far tick rates.
6. **Nav.**
7. **The Godot bridge.**
8. **Interest-region memory.**

**Hypermine** has a 75 m view and 12³ blocky chunks with no LOD. Worth
copying from it:
- bound skipping;
- per-cell inputs;
- cell frustum culling;
- in-flight budgets;
- GPU extraction (later).

### Multiplayer (after the slice)
- 2–8 players co-op; a listen server, then a dedicated headless one;
  renet or quinn with Steam relays.
- **Free:**
  - terrain (seed, settings, versions, mod hash);
  - the ordered edit list (~100 KB per 1,500 scoops, lazy bakes);
  - legs computed locally.
- **Synced:**
  - entity snapshots at 20–30 Hz with interest management, quantised
    cell-local positions, geodesic interpolation;
  - own player and digs predicted, rebaked on conflict;
  - casts as a program hash;
  - `MoveItem` validated by the server;
  - fixed-point liquids with checksums;
  - giant head path + joints;
  - the death stash as a server entity.
- Players diverge, so server cost is ~linear in players; interest
  management is required.

## Dev tools
**Minimal set first:**
- test worlds: hyperplane, horosphere, one and two cylinders, void, box;
- scenario files;
- the console (teleport, spawn, give, set a parameter, toggle a view,
  time scale);
- debug views: F3 collision, chunks/cells, gravity arrows, SDF slice,
  footholds, interest regions, a free camera;
- time control;
- replay (seed + commands per tick; a repro export);
- probes and counters in HUD and CI;
- `h3-cli` headless;
- property tests, invariants, golden screenshots with a tolerance.

**Later:**
- inspectors;
- hot reload;
- Tracy;
- the projection switch.

All of it behind the `dev` feature.

## Game design
- **Setting:** wandwrights on an endless world-tree.
  - Your satchel is folded space (H²); a wand is folded heartwood (the H²
    grid).
  - Ruins of lost wandwrights.
- **Links between systems:**
  - wood → wands;
  - spells found in ruins, nests and creatures;
  - spells shape terrain;
  - divergence makes getting home the risk (beacons, ropeways, recall).
- **Loops:**
  - seconds: move and cast;
  - minutes: an expedition;
  - between: the workbench;
  - hours: zones that demand builds (dense heartwood, dark rot, colonies,
    canopy).
  - Giants are the bosses.
- **First slice:**
  1. Dig wood and resin.
  2. Carve a 2-ring wand.
  3. Place 3 spells.
  4. Fight a spider.
  5. Loot a spell.
  6. Find the way home by a beacon.

## Order of work (slices of ~2 weeks)
- **M0:** workspace + guardrails (no behaviour change). Tasks below.
- **M1: minimal kernel for the spider.**
  - Tick, commands, events, entities, spatial hash.
  - Queries: `probe` (batched), `ground_frame`, `gravity`, `nearby`, with
    NotLoaded; interest regions.
  - The player as an entity via `TerrainQuery`.
  - Tools: one-cylinder and hyperplane worlds, scenarios, console,
    replay.
- **M2: models + culling** (details: `docs/M2-PLAN.md`; first land
  `docs/M1-FIXES.md`).
  - Local frame service; `hyper_model`.
  - Prototypes: a rigged glTF spider (does skinning run before our
    shader?) and IK from code on 4.7.2.
  - Culling bounds; chunk skipping with bounds.
- **M3: one spider.**
  - Body, footholds, data-driven gait, IK.
  - `h3-script` with Luau; the spider's wander/chase behaviour in Luau.
  - Debug views: feet, groups, interest.
  - Probe: a replayed loop around a cylinder and under a limb, with no
    foot sliding.
- **M4: swarms.**
  - Stats, damage, effects, controller.
  - AI LOD, instancing, group agents, nav graph.
  - Presets 100/40.
  - Probe: 100 spiders on the Deck budget.
- **M5: H² inventory.**
  - Geometry and tests, Control, rules, `MoveItem`, pickups, death stash.
  - Save format 4 (entities, inventory, script state) with a migration
    from format 3, tested on a stored file.
- **M6:** registry, `Shape`, region layer, generator versions per region,
  materials and yields.
- **M7: wands.**
  - Rules, compiler, preview.
  - Spells (Luau + data): dig and fill bolts, splitter, light, trigger.
  - Edit-storm budget.
- **M8:** structures.
- **M9:** first playable slice.
- **After the slice:**
  - liquids;
  - giants;
  - multiplayer;
  - mod loading;
  - biomes, building, crafting;
  - the deferred tools.

---

## M0 tasks (zero-ambiguity)
**Constraints:**
- No behaviour change: same 47 tests, same screenshots, same probe numbers.
- Commit per task on `claude/adoring-heisenberg-es85wd` with the session
  trailers.

**Module map** (non-test `use`s):
- `lorentz`, `rng`, `params` have no deps; `tiling` → `lorentz`.
- `params, tree, mesh, field, bake, edits, islands, voxel, terrain,
  stream, visibility, gravity` reference each other in cycles (field↔bake,
  terrain↔stream), but never `player`, `world` or `debugview`.
- `player` → lorentz, tiling. `debugview` → player, mesh, voxel.
  `world` → everything.
- `gd` uses `h3core::{lorentz, mesh, params, player, tiling, world,
  debugview}`.

**Split** (cycles stay inside `h3-terrain`, so no logic moves):
- `crates/h3-space` = lorentz, tiling, rng.
- `crates/h3-terrain` = the 12 modules above.
- `core` (`h3core`) keeps player, debugview, world, and re-exports the
  rest, so `gd` and every `crate::x` path stay unchanged.
- The `h3-engine` skeleton is dropped from M0: an empty crate adds nothing;
  it arrives in M1.

### T1: create h3-space
- **Goal:** move lorentz, tiling and rng into their own crate.
- **Files:** `crates/h3-space/Cargo.toml`,
  `crates/h3-space/src/lib.rs`, root `Cargo.toml`.

```bash
mkdir -p crates/h3-space/src
git mv core/src/lorentz.rs core/src/tiling.rs core/src/rng.rs crates/h3-space/src/
```
```toml
# crates/h3-space/Cargo.toml
[package]
name = "h3-space"
version = "0.1.0"
edition = "2021"
description = "Hyperbolic space maths: Lorentz transforms, binary tiling, seeded random numbers"

[dependencies]
```
```rust
// crates/h3-space/src/lib.rs
//! `h3-space`: maths of hyperbolic 3-space with no game knowledge.
pub mod frame;
pub mod lorentz;
pub mod rng;
pub mod tiling;
```
- Create an empty `frame.rs` here; T3 fills it.
- **Root `Cargo.toml`:**
  - `members = ["core", "gd", "crates/h3-space", "crates/h3-terrain",
    "crates/h3-cli"]`;
  - add `[profile.dev.package.h3-space] opt-level = 3`, and the same for
    `h3-terrain`.
- **Verify:** `cargo build -p h3-space && cargo test --release -p
  h3-space` (the tiling, lorentz and rng tests move with their files).
- **Checkpoint:** the tests pass; commit "Split h3-space out of core".

### T2: create h3-terrain, make core a facade
- **Goal:** move the 12 terrain modules with zero edits inside them.
- **Files:** `crates/h3-terrain/{Cargo.toml,src/lib.rs}`,
  `core/src/lib.rs`, `core/Cargo.toml`.

```bash
mkdir -p crates/h3-terrain/src
cd core/src && git mv params.rs tree.rs mesh.rs field.rs bake.rs edits.rs islands.rs voxel.rs terrain.rs stream.rs visibility.rs gravity.rs ../../crates/h3-terrain/src/ && cd ../..
```
```toml
# crates/h3-terrain/Cargo.toml
[package]
name = "h3-terrain"
version = "0.1.0"
edition = "2021"
description = "World generation, distance field, edits and baking, streaming, meshing, gravity"

[dependencies]
h3-space = { path = "../h3-space" }
rayon = "1"
```
```rust
// crates/h3-terrain/src/lib.rs
//! `h3-terrain`: the world's shape and how it is streamed, edited and meshed.
// Re-exported so `crate::lorentz` and friends keep resolving inside this crate.
pub use h3_space::{lorentz, rng, tiling};

pub mod bake;
pub mod edits;
pub mod field;
pub mod gravity;
pub mod islands;
pub mod mesh;
pub mod params;
pub mod stream;
pub mod terrain;
pub mod tree;
pub mod visibility;
pub mod voxel;
```
```rust
// core/src/lib.rs
//! `h3core`: the player, world facade and debug views on top of `h3-space` and
//! `h3-terrain`. Re-exports keep every existing `h3core::x` and `crate::x` path valid.
pub use h3_space::{frame, lorentz, rng, tiling};
pub use h3_terrain::{bake, edits, field, gravity, islands, mesh, params, stream, terrain, tree, visibility, voxel};

pub mod debugview;
pub mod player;
pub mod world;
```
```toml
# core/Cargo.toml [dependencies]
h3-space = { path = "../crates/h3-space" }
h3-terrain = { path = "../crates/h3-terrain" }
rayon = "1"
```
- **Fix-ups, if the compiler asks:**
  - `pub(crate)` items in the moved modules that `world` uses (e.g.
    `islands::tangent_basis`) become `pub`;
  - tests in moved modules that use `crate::world`: none found by grep.
- **Verify:**
  - `cargo test --release --workspace`: 47 tests in total, all passing;
  - `cargo build -p tree_of_life_gd`;
  - `./tools/screenshots.sh /tmp/claude-0/s/900293693619/scratchpad/m0`,
    then compare with the pre-split screenshots (identical).
- **Checkpoint:** commit "Split h3-terrain; core re-exports".

### T3: Position and Frame
- **Goal:** one type for "(cell, point)" and "(cell, frame)" that
  recharts itself.
- **File:** `crates/h3-space/src/frame.rs`.

```rust
//! Positions and orientations that carry their own cell.
use crate::lorentz::*;
use crate::tiling::*;

/// A point in H³: a cell and a point in that cell's chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub cell: Cell,
    pub p: V4,
}

impl Position {
    pub fn new(cell: Cell, p: V4) -> Position {
        Position { cell, p }
    }
    /// This point in the chart of cell `c`.
    pub fn in_chart(&self, c: Cell) -> V4 {
        chart_map(self.cell, c).apply(&self.p)
    }
    /// Hyperbolic distance in units of the curvature radius.
    pub fn dist(&self, o: &Position) -> f64 {
        hdist(&self.p, &o.in_chart(self.cell))
    }
    /// Move to the cell that contains the point, if it left its own.
    pub fn rechart(&mut self) {
        if let Some((c, m)) = rechart(self.cell, &self.p) {
            self.p = m.apply(&self.p);
            self.cell = c;
        }
    }
}

/// An orientation in H³: a cell and a Lorentz matrix whose last column is the origin's image.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub cell: Cell,
    pub m: M4,
}

impl Frame {
    pub fn pos(&self) -> Position {
        Position { cell: self.cell, p: self.m.col(3) }
    }
    /// A point given in this frame's local tangent coordinates (units of R).
    pub fn exp(&self, v: [f64; 3]) -> Position {
        let t = self.m.apply(&[v[0], v[1], v[2], 0.0]);
        let n = mdot(&t, &t).max(0.0).sqrt();
        let o = self.m.col(3);
        let p = if n < 1e-15 { o } else { exp_map(&o, &scale(&t, 1.0 / n), n) };
        let mut q = Position { cell: self.cell, p };
        q.rechart();
        q
    }
    /// Local tangent coordinates (units of R) of a point, the inverse of `exp`.
    pub fn log(&self, q: &Position) -> [f64; 3] {
        let o = self.m.col(3);
        let v = log_map(&o, &q.in_chart(self.cell));
        let l = self.m.linv().apply(&v);
        [l[0], l[1], l[2]]
    }
    pub fn rechart(&mut self) {
        if let Some((c, m)) = rechart(self.cell, &self.m.col(3)) {
            self.m = m.mul(&self.m);
            reorth(&mut self.m);
            self.cell = c;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exp_then_log_round_trips_and_recharts() {
        let f = Frame { cell: Cell::new(0, 0, 0), m: M4::from_cols([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], ORIGIN]) };
        for v in [[0.1, 0.0, 0.0], [0.0, 0.7, -0.3], [1.5, 1.2, 0.4]] {
            let q = f.exp(v);
            let back = f.log(&q);
            for i in 0..3 {
                assert!((back[i] - v[i]).abs() < 1e-9, "{v:?} -> {back:?}");
            }
            let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((f.pos().dist(&q) - d).abs() < 1e-9);
        }
    }
}
```
- **Already checked:**
  - `log_map` returns the tangent scaled to the distance;
  - the origin's image is column 3 (`Player::pos`);
  - `mdot(ORIGIN, ORIGIN)` = −1, which T7's check assumes.
- **Verify:** `cargo test --release -p h3-space frame`.
- **Checkpoint:** commit "Position and Frame types". Nothing uses them
  yet; M1 adopts them.

### T4: golden generator hashes
- **Goal:** any accidental change to generation fails CI.
- **File:** `crates/h3-terrain/tests/golden.rs`.

```rust
//! Fingerprints of the generator for fixed seeds. If this fails, generation changed:
//! if that was intended, add a new generator version instead of editing the old one.
use h3_terrain::field::FieldIndex;
use h3_terrain::lorentz::*;
use h3_terrain::params::WorldParams;
use h3_terrain::tree::{generate, spawn_slot, Tree};
use std::collections::HashMap;
use std::sync::Arc;

fn fnv(h: &mut u64, x: f64) {
    // 1e-6 R ≈ 1 mm: robust to last-bit libm differences between platforms
    let q = (x * 1e6).round() as i64;
    for b in q.to_le_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(0x100000001b3);
    }
}

fn fingerprint(seed: u32) -> (u64, u64) {
    let params = WorldParams { seed, ..WorldParams::default() };
    let slot = spawn_slot();
    let tree: Tree = generate(&params, slot);
    let mut hs = 0xcbf29ce484222325u64;
    for c in &tree.caps {
        for x in c.a.iter().chain(c.b.iter()) {
            fnv(&mut hs, *x);
        }
        fnv(&mut hs, c.r0);
        fnv(&mut hs, c.r1);
    }
    let mut index = FieldIndex::new(h3_terrain::stream::FIELD_MARGIN);
    index.add_tree(&tree);
    let mut trees = HashMap::new();
    trees.insert(slot, Arc::new(tree.clone()));
    let mut hf = 0xcbf29ce484222325u64;
    for c in tree.caps.iter().take(64) {
        let up = toward(&c.a, &c.b);
        // a direction at `a` perpendicular to the branch, 1.5 radii out
        let side = snorm(&orth_to(&tangent_at(&c.a, &[0.0, 0.0, 1.0, 0.0]), &up));
        let p = exp_map(&c.a, &side, c.r0 * 1.5);
        fnv(&mut hf, index.eval(&trees, slot, &p));
    }
    (hs, hf)
}

#[test]
fn generator_v1_fingerprints() {
    let got: Vec<(u64, u64)> = [7u32, 1, 12345].iter().map(|&s| fingerprint(s)).collect();
    println!("{got:?}");
    let want: Vec<(u64, u64)> = vec![/* T4 step 2: paste the printed values */];
    assert_eq!(got, want);
}
```
- **Steps:**
  1. Run `cargo test --release -p h3-terrain --test golden -- --nocapture`
     (it fails and prints the values).
  2. Paste them into `want`.
  3. Run it on Linux, then confirm the same values on Windows CI.
- **Already checked:**
  - `FieldIndex::new` takes `stream::FIELD_MARGIN`, as in `bake.rs:319`;
  - `orth_to(v, e)` removes `e` from `v`;
  - `WorldParams` implements `Default`.
- **Edge case:** a branch exactly parallel to +z gives `side` = 0. If the
  test panics or gives NaN, skip capsules where `|side| < 1e-6`.
- **Verify:** passes on both CI jobs.
- **Checkpoint:** commit "Golden generator fingerprints".

### T5: h3-cli for the probes
- **Goal:** run today's `#[ignore]` probes headless, printing numbers.
- **Move the probe bodies into `pub fn`s:**
  - `stream::probe_loading_default_settings`, `probe_edit_latency`;
  - `visibility::probe_counts`;
  - `world::probe_fast_flight_main_thread`.
  
  They go into `pub mod probes` (in h3-terrain and core respectively),
  returning a `Vec<(String, f64)>` of named numbers. The `#[ignore]`
  tests become one-line calls to them.
- **Files:** `crates/h3-cli/{Cargo.toml,src/main.rs}`.

```toml
[package]
name = "h3-cli"
version = "0.1.0"
edition = "2021"

[dependencies]
h3core = { path = "../../core" }
```
```rust
//! Headless runner: `h3-cli probe <name|all> [--workers N]` prints `name value` lines.
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let which = args.get(2).map(String::as_str).unwrap_or("all");
    if let Some(i) = args.iter().position(|a| a == "--workers") {
        std::env::set_var("H3_WORKERS", &args[i + 1]); // read by the streamer's worker pool
    }
    let probes: Vec<(&str, fn() -> Vec<(String, f64)>)> = vec![
        ("loading", h3core::stream::probes::loading_default_settings),
        ("edit", h3core::stream::probes::edit_latency),
        ("visibility", h3core::visibility::probes::counts),
        ("flight", h3core::world::probes::fast_flight_main_thread),
    ];
    for (name, f) in probes {
        if which == "all" || which == name {
            for (k, v) in f() {
                println!("{name}.{k} {v:.3}");
            }
        }
    }
}
```
- **Worker pool:** the streamer reads `H3_WORKERS`, defaulting to today's
  value. The Deck-like profile is `--workers 3`.
- **Verify:** `cargo run --release -p h3-cli -- probe all` prints the same
  numbers the ignored tests printed (±10% noise).
- **Checkpoint:** commit "h3-cli runs the probes".

### T6: CI guardrails
- **Goal:** lint, Linux build and probe numbers on every push.
- **File:** `.github/workflows/checks.yml` (new; the Windows workflow is
  unchanged except for running the whole workspace's tests).

```yaml
name: Checks
on:
  push:
    branches: ["**"]
  pull_request:
jobs:
  linux:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          components: clippy, rustfmt
      - uses: Swatinem/rust-cache@v2
      - run: cargo fmt --all -- --check
      - run: cargo clippy --workspace --all-targets -- -D warnings
      - run: cargo test --release --workspace
      - run: cargo build --release -p tree_of_life_gd
      - name: Probe numbers (Deck-like: 3 workers)
        run: cargo run --release -p h3-cli -- probe all --workers 3 | tee probes.txt
      - uses: actions/upload-artifact@v4
        with:
          name: probes
          path: probes.txt
```
- In `windows-build.yml`, change `cargo test --release -p h3core` to
  `cargo test --release --workspace`.
- **Before enabling `fmt --check`:** run `cargo fmt --all` once in its own
  commit ("rustfmt, no code change"). The code may use long lines;
  alternatively add a `rustfmt.toml` with `max_width = 200` to keep diffs
  small.
- **Verify:** both workflows are green on the branch.
- **Checkpoint:** commit "CI: Linux checks, lint, probes".

### T7: dev feature with invariant checks
- **Goal:** cheap runtime asserts in debug and dev builds.
- **Files:** `crates/h3-space/Cargo.toml` (`[features] dev = []`),
  `crates/h3-space/src/lorentz.rs`.

```rust
/// Panics if `m` is not a Lorentz matrix (dev builds only).
#[inline]
pub fn check_lorentz(m: &M4) {
    #[cfg(any(debug_assertions, feature = "dev"))]
    {
        // columns: 3 spacelike units, 1 timelike unit, mutually orthogonal
        for i in 0..4 {
            for j in 0..4 {
                let want = if i != j { 0.0 } else if i == 3 { -1.0 } else { 1.0 };
                let got = mdot(&m.col(i), &m.col(j));
                assert!((got - want).abs() < 1e-6, "not Lorentz: <c{i},c{j}> = {got}");
            }
        }
    }
    let _ = m;
}
```
- Call it at the end of `reorth` and in `Frame::rechart`.
- **Verify:** `cargo test --workspace` in debug runs with the checks on and
  passes.
- **Checkpoint:** commit "dev invariant checks".

### T8: split gd/src/lib.rs
- **Goal:** one file per system; pure moves, no logic change.
- **Files:**
  - `gd/src/lib.rs`: entry point + `HyperWorld` struct, about 120 lines;
  - `gd/src/meshes.rs`: `make_mesh`, the `Inst` table, mesh events;
  - `gd/src/api.rs`: the `#[godot_api] impl HyperWorld` methods (line
    537+);
  - `gd/src/hud_info.rs`: status strings (around line 556).
- **Method:**
  - move whole `impl` blocks or functions with `git mv`-like cut and paste;
  - add `mod meshes; mod api; mod hud_info;`;
  - widen private helpers to `pub(crate)`.
  - godot-rust allows several `impl` blocks, but only one `#[godot_api]`
    block per class unless they are marked secondary. Keep the single
    `#[godot_api]` block whole in `api.rs`.
- **Verify:** `cargo build -p tree_of_life_gd`; `./tools/screenshots.sh`
  prints `SMOKE OK` with identical pictures.
- **Checkpoint:** commit "Split the Godot bridge into files".

### M0 done when
- `cargo test --release --workspace` passes all 47 old tests + the frame and
  golden tests;
- clippy and fmt are clean;
- the Linux and Windows workflows are green;
- screenshots are identical to before T1;
- `h3-cli probe all` matches the old probe numbers within noise;
- README "How it works" lists the new crates;
- pushed to the branch; `main` updated after CI is green (as before).

## M1 tasks (zero-ambiguity)

**Goal: the minimal kernel for the spider** — tick, commands, events,
entities, spatial hash (`h3-engine`); batched terrain queries with
NotLoaded; the player as an entity via `TerrainQuery`; interest regions;
and the tools: one-cylinder and hyperplane test worlds, scenario files,
console, replay.

**Constraints:**
- Behaviour change is limited to *adding* the kernel: the 53 tests
  (47 old + frame + golden + …) keep passing, the four probe numbers
  (`loading`, `edit`, `visibility`, `flight`) stay within ±10 %, both
  workflows stay green at every commit.
- `h3-engine` depends only on `h3-space` (and `rayon` where a query
  batch benefits). No terrain, no Godot, no content in it.
- Curved maths stays in `h3-space`; the engine only calls
  `Position`/`Frame`/`hdist`/`exp_map`-style helpers.
- Commit per task on `winter-pickles-adgw3`; `main` only when CI is
  green.

**Module map** (new or changed `use`s):
- `crates/h3-engine` = `tick`, `commands`, `events`, `entities`,
  `spatial`, `interest`, `query`, `save`, `replay` → `h3-space` only.
- `h3-terrain` gains `testworld.rs` (synthetic trees) → `h3-space`;
  `params` and `stream` read the new `TestWorld` knob.
- `core` (`h3core`): `world` owns an `Engine` and implements
  `TerrainQuery`; `console.rs` is new. `h3-cli` gains `scenario` and
  `replay` subcommands. `gd` gains a console line and batched event
  signals — last, and only after everything else is green.

**Key facts already checked:**
- `Snapshot { center, fields: HashMap<Cell, Arc<CellField>>, gravity,
  ops_seen, edited }` (`stream.rs:113`) is the read-only terrain view;
  `OwnedField` (`world.rs:191`) already holds `Arc<Snapshot>` and
  implements `FieldQuery { at, gravity, max_step }`.
- `Player::trace` is the only ray query; `World::update`
  (`world.rs:694`) absorbs `Out`, steps physics on `SnapField`, then
  applies digs same-tick. Commands must not change any of this for the
  no-command case.
- `Capsule::new(a, b, r0, r1, n0, s0, rref)` builds synthetic branches;
  `Tree { slot, caps, .. }` is what `FieldIndex::add_tree` consumes, so
  a one-capsule tree *is* a cylinder world.
- `Position::dist`, `Position::rechart`, `Frame::log/exp` exist in
  `crates/h3-space/src/frame.rs`; `chart_map`, `exp_map`, `hdist`,
  `to_half` in `tiling`/`lorentz`.
- Current test count: 53 (`h3-space` 10, `h3-terrain` 29 incl. 3
  ignored, golden 1, `h3core` 13 incl. 1 ignored). New tests only add.

### T1: h3-engine skeleton — tick, commands, events
- **Goal:** the kernel crate exists with its three inert pieces, fully
  unit-tested; nothing else uses it yet.
- **Files:** `crates/h3-engine/Cargo.toml`,
  `crates/h3-engine/src/{lib.rs,tick.rs,commands.rs,events.rs}`,
  root `Cargo.toml`.

```toml
# crates/h3-engine/Cargo.toml
[package]
name = "h3-engine"
version = "0.1.0"
edition = "2021"
description = "The game kernel: tick, entities, spatial hash, commands, events, queries, saves, replay"

[dependencies]
h3-space = { path = "../h3-space" }
```

```rust
// crates/h3-engine/src/lib.rs
//! `h3-engine`: the minimal game kernel. No terrain, no Godot, no content:
//! entities live at `h3_space::frame::Position`, terrain is whatever a
//! `query::TerrainQuery` says it is.
pub mod commands;
pub mod entities;
pub mod events;
pub mod interest;
pub mod query;
pub mod replay;
pub mod save;
pub mod spatial;
pub mod tick;
```

```rust
// tick.rs — a fixed-tick accumulator. The game renders at any frame rate;
// the kernel counts whole ticks of TICK_S and flushes commands on them.
pub const TICK_S: f64 = 1.0 / 60.0;
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock { tick: u64, acc: f64 }
impl Clock {
    /// Wall-clock seconds since the last advance → whole ticks due.
    /// `acc` grows by `dt`, never exceeds `TICK_S`, so no tick is ever
    /// skipped twice or lost (at most one spare tick per slow frame:
    /// `acc` clamps at 2·TICK_S).
    pub fn advance(&mut self, dt: f64) -> u64 { … }
    pub fn tick(&self) -> u64 { self.tick }
}
```

```rust
// commands.rs — queued, applied at the next tick in a fixed order.
#[derive(Clone, Debug)]
pub enum Command {
    Dig  { at: h3_space::frame::Position, radius: f64 },
    Fill { at: h3_space::frame::Position, radius: f64 },
    Spawn   { kind: u32, at: h3_space::frame::Position },
    Despawn { e: entities::Entity },
    Damage  { e: entities::Entity, amount: f64 },
    MoveItem { item: u32, to: u32, slot: u32 },
    Cast { caster: entities::Entity, program: u64 },
    SetParam { name: String, value: f64 },
}
impl Command {
    /// Fixed application order: dig/fill, spawn/despawn, damage,
    /// MoveItem, Cast, SetParam. `priority()` returns 0..=5.
    fn priority(&self) -> u8 { … }
}
#[derive(Default)]
pub struct CommandQueue { pending: Vec<Command> }
impl CommandQueue {
    pub fn push(&mut self, c: Command);
    /// Take everything, sorted stably by priority (ties keep push order).
    pub fn drain(&mut self) -> Vec<Command>;
    pub fn len(&self) -> usize;
}
```

```rust
// events.rs — drained once per tick by whoever owns the front end.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    TerrainChanged { at: h3_space::frame::Position },
    Spawned  { e: entities::Entity },
    Died     { e: entities::Entity },
    AreaLoaded   { cell: h3_space::tiling::Cell },
    AreaUnloaded { cell: h3_space::tiling::Cell },
    ItemMoved  { item: u32 },
    CastFired  { caster: entities::Entity },
}
#[derive(Default)]
pub struct EventBus { pending: Vec<Event> }
impl EventBus {
    pub fn push(&mut self, e: Event);
    pub fn drain(&mut self) -> Vec<Event>;
}
```

- **Root `Cargo.toml`:** add `"crates/h3-engine"` to `members`, and
  `[profile.dev.package.h3-engine] opt-level = 3` next to the existing
  `h3-space`/`h3-terrain` entries.
- **Unit tests (in each module):**
  - `Clock`: `advance(0.05)` × 3 → 2 ticks then 3rd gives remainder;
    `advance(1.0)` yields ≤ 2 ticks worth (clamp); `tick()` monotonic.
  - `CommandQueue`: push in mixed order, `drain()` comes back grouped
    dig→spawn→damage→item→cast→param, stable within a group; `drain()`
    empties the queue.
  - `EventBus`: drain empties; push/drain preserves order.
- **Verify:** `cargo test --release -p h3-engine` passes;
  `cargo clippy -p h3-engine --all-targets -- -D warnings`;
  `cargo fmt --all -- --check`.
- **Checkpoint:** commit "h3-engine: tick, commands, events".

### T2: entities, registry and spatial hash
- **Goal:** spawn/despawn entities with positions and health; `nearby`
  over a hyperbolic spatial hash that is provably exact against
  brute force.
- **Files:** `crates/h3-engine/src/{entities.rs,spatial.rs}` + tests.

```rust
// entities.rs
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Entity(pub u64); // low 32 bits: slot index; high 32: generation
impl Entity {
    pub fn dead(self) -> bool; // compared against the store's generation
}
/// A velocity: a tangent vector in the chart of `cell`.
#[derive(Clone, Copy, Debug)]
pub struct Vel { pub cell: Cell, pub v: V4 }
#[derive(Default)]
pub struct Store {
    gen: Vec<u32>, alive: Vec<bool>, free: Vec<u32>,
    pos: Vec<Option<Position>>, vel: Vec<Option<Vel>>,
    health: Vec<Option<f64>>, kind: Vec<Option<u32>>,
}
impl Store {
    pub fn spawn(&mut self, kind: u32, at: Position) -> Entity;
    pub fn despawn(&mut self, e: Entity) -> bool;      // false if stale
    pub fn alive(&self, e: Entity) -> bool;
    pub fn set_pos(&mut self, e: Entity, at: Position);
    pub fn pos(&self, e: Entity) -> Option<Position>;
    pub fn damage(&mut self, e: Entity, amount: f64) -> bool; // true → died
    pub fn health(&self, e: Entity) -> Option<f64>;
    pub fn kind(&self, e: Entity) -> Option<u32>;
    pub fn set_vel(&mut self, e: Entity, v: Vel);
    pub fn vel(&self, e: Entity) -> Option<Vel>;
    /// Every alive entity, in slot order.
    pub fn each(&self, f: &mut dyn FnMut(Entity));
    pub fn count(&self) -> usize;
}
```

- A freed slot's generation increments on reuse, so a stale `Entity`
  reads `alive == false` and every accessor returns `None` — never a
  wrong entity ("no lost entities" invariant, asserted in dev).
- `spatial.rs`:

```rust
pub struct SpatialHash { buckets: HashMap<Cell, Vec<Entity>> }
impl SpatialHash {
    pub fn insert(&mut self, e: Entity, at: Position);
    pub fn remove(&mut self, e: Entity);
    pub fn move_to(&mut self, e: Entity, at: Position); // bucket by at.cell
    /// All alive entities with `store.pos(e).dist(at) <= r`. Exact: the
    /// bucket sweep may over-collect candidates but never misses one.
    pub fn nearby(&self, store: &Store, at: &Position, r: f64) -> Vec<Entity>;
}
```

- **Bucket sweep (candidate cells only — no global grid):** for a query
  at global point `q` (convert with the chart→global map):
  - radial bound: any point within hyperbolic distance `r` has global
    `z ∈ [q.z·e^(−r), q.z·e^(r)]`, so only levels `k` with
    `2^k ∈ [q.z·e^(−r)/2, q.z·e^(r)]` can contain it — at most a
    handful of levels for r ≤ 50 R;
  - at each level `k`, the horizontal index range follows from
    `|xy| ≤ (q.z + q.z·e^r)·sinh(r)` (conservative);
  - a cell whose whole extent is beyond `r` still gets exact-tested
    only through its entities: correctness never depends on the bounds,
    only completeness does, and the test below pins that down.
- **Unit tests:**
  - spawn/despawn/reuse: stale handle reads dead; generation bumps;
  - `damage` past 0 reports death once, second damage on the stale
    entity is a no-op;
  - `nearby` exactness: 300 seeded random entities scattered over
    levels `k ∈ 0..6` near the origin, random queries `r ∈ {0.5, 5, 50}`
    R, `spatial.nearby == store.each` filtered by `dist <= r`, as sets;
  - dev invariant (`debug_assertions`): after random insert/move/remove
    churn, every alive entity is in exactly one bucket.
- **Verify:** `cargo test --release -p h3-engine`; clippy/fmt clean.
- **Checkpoint:** commit "h3-engine: entities + spatial hash".

### T3: TerrainQuery and batched queries (Hit / Miss / NotLoaded)
- **Goal:** one query interface for terrain, implemented over
  `Arc<Snapshot>`, so spiders (and fake terrain in tests) ask questions
  the same way; unknown is never empty — it is `NotLoaded`.
- **Files:** `crates/h3-engine/src/query.rs`,
  `core/src/world.rs` (impl only).

```rust
// crates/h3-engine/src/query.rs
use h3_space::frame::Position;
use h3_space::lorentz::V4;
use h3_space::tiling::Cell;

/// What a ray probe answers. `material` is a content id (0 = wood-like
/// surface in M1); unknown is never `Miss`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Probe {
    Hit { point: Position, normal: [f64; 3], dist: f64, material: u32 },
    Miss,
    NotLoaded,
}

/// The world's shape, as physics and AI see it. Everything is in units
/// of the curvature radius R; `dist` in, `dist` out.
pub trait TerrainQuery {
    /// Signed distance to the surface, or `None` where the snapshot does
    /// not cover the point (→ `NotLoaded`).
    fn sample(&self, at: &Position) -> Option<f64>;
    /// Gravitational acceleration, a tangent in `at`'s chart (R/s²).
    fn gravity(&self, at: &Position) -> V4;
    /// Largest safe sphere-trace step (R).
    fn max_step(&self) -> f64;

    /// Sphere-trace a ray; `dir` is a unit tangent ([f64;3]) at `from`.
    /// Provided: steps `max_step()` at a time, returns the first
    /// `sample ≤ step` with the surface normal by central differences,
    /// `NotLoaded` if any sample is `None`, `Miss` past `max_dist`.
    fn probe(&self, from: Position, dir: [f64; 3], max_dist: f64) -> Probe { … }

    /// Batched probes for packed arrays (8 legs × N spiders, clicks).
    /// Default: sequential map of `probe`. Parallelism is a later probe.
    fn probe_batch(&self, qs: &[(Position, [f64; 3], f64)]) -> Vec<Probe> { … }
}
```

- **Ground frame, gravity, nearby — provided helpers, not more trait
  methods** (keep the trait minimal):
  - `pub fn ground_frame(q: &impl TerrainQuery, at: Position, max: f64)
    -> Option<(Probe /*the hit*/, [f64;3] /*up*/)>` — probe straight
    "down" (against local gravity), build an orthonormal frame from the
    hit normal;
  - `pub fn nearby_terrain(q: &impl TerrainQuery, cells: &[Cell]) ->
    Vec<Cell>` is *not* here — terrain streaming answers that (T4).
- **Core side:** `impl TerrainQuery for OwnedField` in `core/src/world.rs`
  mapping `FieldQuery::{at, gravity, max_step}` to
  `TerrainQuery::{sample, gravity, max_step}`. `sample` returns `None`
  exactly when the point is outside every field in `snap.fields` *and*
  beyond `snap`'s coverage — same predicate `SnapField` already uses to
  decide "no terrain" — so probe numbers cannot drift.
- **Unit tests:**
  - fake terrain: `sample(p) = p[3] − 1.5` (a plane at z = 1.5·2^k per
    chart) with `max_step = 0.5`: `probe` from above hits with
    `dist ≈ 0.5·ln`-correct value against the analytic distance
    (computed with `hdist`), from inside the plane hits immediately,
    a ray parallel to the plane gives `Miss`;
  - a fake whose `sample` returns `None` inside a disc gives `NotLoaded`
    even when the ray would have hit beyond it;
  - `probe_batch` of 1000 mixed queries equals 1000 individual `probe`s;
  - integration (in `core`): with a generated world
    (`World::new` + `wait_for_ground`), `probe` downward from the
    player hits terrain with the same `dist` as `Player::trace`
    (existing `flight` probe path), and a point 10 000 R away answers
    `NotLoaded`, not `Miss`.
- **Verify:** `cargo test --release -p h3-engine` and
  `cargo test --release -p h3core`; the four probes unchanged within
  noise (`cargo run --release -p h3-cli -- probe all --workers 3`).
- **Checkpoint:** commit "TerrainQuery: batched probes with NotLoaded".

### T4: World owns the Engine — commands, events, interest, player as entity
- **Goal:** `World` grows an `h3_engine` core; queued commands apply at
  tick boundaries in fixed order; the player is entity 0; interest
  regions emit load/unload events. No existing behaviour changes when
  the queue is empty.
- **Files:** `crates/h3-engine/src/interest.rs`, `core/src/world.rs`,
  `core/Cargo.toml` (+ `h3-engine` dep).

```rust
// crates/h3-engine/src/interest.rs — chunk tickets: one per tiling cell.
#[derive(Default)]
pub struct Interest { held: HashSet<Cell> }
impl Interest {
    /// Re-derive from every alive entity: cells within `radius` of its
    /// position. Returns (newly loaded, no-longer-needed), in stable
    /// order, as `AreaLoaded`/`AreaUnloaded` material.
    pub fn update(&mut self, store: &Store, at: &[(Entity, Position)],
                  radius: f64) -> (Vec<Cell>, Vec<Cell>);
}
```

- **Core side, all inside `World`:**
  - new field `engine: Engine` where
    `struct Engine { clock: Clock, store: Store, spatial: SpatialHash,
    interest: Interest, queue: CommandQueue, bus: EventBus,
    player: Entity }`;
  - `World::new` spawns the player entity at the spawn point;
    `respawn` moves it (`set_pos` + `spatial.move_to` + `Event::TerrainChanged`?
    no — just pos sync);
  - `World::update`, right after the `absorb` loop and before physics:
    `let due = self.engine.clock.advance(dt); if due > 0 { apply_commands(); }`
    where `apply_commands` drains the queue, applies each command in
    order — `Dig/Fill` → translate to the same `EditOp` path as
    `self.sculpt` (push to `self.edits`, send `Cmd::Edit`, push
    `Event::TerrainChanged`), `Spawn` → `store.spawn` + `Event::Spawned`,
    `Despawn` → `store.despawn` + `Event::Died`/removal, `Damage` →
    `store.damage` + `Event::Died` at ≤ 0, `SetParam` → `self.params`
    (flows to the streamer via the existing `sent_params` check),
    `MoveItem/Cast` → `Event` only in M1 (no inventory yet) — then
    `interest.update` and push `AreaLoaded/AreaUnloaded`;
  - the player's own move and dig keep applying same-tick, untouched
    (the plan's exception): after the substep loop, sync
    `store.set_pos(player)`, `spatial.move_to`, and the dig path stays
    exactly as today;
  - `pub fn drain_events(&mut self) -> Vec<Event>` for the front end;
    `pub fn query(&self) -> OwnedField` (clone of the snapshot Arc) so
    anything holding a query can `probe`/`gravity` lock-free;
  - `pub fn nearby(&self, at: &Position, r: f64) -> Vec<Entity>` =
    `spatial.nearby(&store, at, r)` excluding nothing (the player is a
    valid `nearby` answer; callers filter by kind).
- **Unit tests (core, fake-friendly):**
  - empty queue → `update` output identical to pre-M1 (run the existing
    `h3core` world tests unchanged — they are the regression net);
  - queue `Dig` + `Spawn` + `Damage` → applied in fixed order (assert
    via a recording `TerrainQuery`-shaped test double where the dig is
    observable: use the real world, assert `edits().len()` grew by the
    dig, a spawned entity exists, health dropped);
  - player entity: after `update`, `nearby(player.pos, 1.0)` contains
    the player entity;
  - interest: moving the player across a cell boundary yields exactly
    one `AreaUnloaded` + ≥ 1 `AreaLoaded`.
- **Verify:** `cargo test --release --workspace` (53 + new); probes
  within noise; `cargo build -p tree_of_life_gd`.
- **Checkpoint:** commit "World owns the engine: commands, events, interest".

### T5: saves + migrations, replay
- **Goal:** the engine state round-trips through a versioned binary
  format with a migration chain, and a recorded command stream replays
  to the identical state fingerprint.
- **Files:** `crates/h3-engine/src/{save.rs,replay.rs}` + tests.

```rust
// save.rs
pub const FORMAT: u32 = 1; // bump per change; migrations below
pub fn save(engine_state: &SavedState) -> Vec<u8>;   // magic "H3ES", u32
                                                     // format, then fields
pub fn load(bytes: &[u8]) -> Result<SavedState, LoadError>;
// SavedState { tick: u64, entities: Vec<SavedEntity> }
// SavedEntity { slot: u32, gen: u32, kind: u32, pos: Position,
//               vel: Option<Vel>, health: f64 }
// LoadError { BadMagic | Truncated | Version(u32) | UnknownVersion(u32) }
// Migration chain: `fn migrate(data: &[u8], from: u32) -> Result<Vec<u8>,
// LoadError>` with a match on `from`; format 1 → 1 is identity. M5 adds
// 3 → 4 here and tests it on a stored file (plan line 486).
```

- **Replay:**

```rust
// replay.rs
#[derive(Clone, Debug, Default)]
pub struct Replay {
    pub seed: u32,
    /// Commands to push on each tick, indexed by tick − first_tick.
    pub per_tick: Vec<Vec<Command>>,
}
impl Replay {
    /// Fingerprint of an engine state: fnv1a over tick, then per alive
    /// entity (slot, gen, kind, quantised pos at 1e-6 R, health). Same
    /// trick as the golden generator hashes (T4 of M0).
    pub fn fingerprint(tick: u64, store: &Store) -> u64;
    /// Feed a replay into a queue one tick at a time; the harness
    /// (h3-cli) owns world stepping.
    pub fn commands_for(&self, tick: u64) -> &[Command];
}
```

- **Unit tests:**
  - save/load round-trip of a store with 5 entities (one dead-slot hole)
    is byte-identical on re-save and state-identical after load;
  - `load` on bad magic / truncation / version 99 gives the matching
    `LoadError`;
  - replay determinism: fake terrain (T3's plane), a fixed seed, 600
    ticks with scripted `Spawn`/`Dig`/`SetParam` commands run twice →
    identical `fingerprint`;
  - `commands_for` past the end is empty.
- **Verify:** `cargo test --release -p h3-engine`; clippy/fmt.
- **Checkpoint:** commit "h3-engine: saves + replay".

### T6: test worlds, scenarios, `h3-cli scenario`
- **Goal:** `h3-cli scenario run <file>` builds a world — default tree,
  one cylinder, or a hyperplane — runs a scripted tick count headless,
  and prints the fingerprint and timings. This is how M3+ tests the
  spider without Godot.
- **Files:** `crates/h3-terrain/src/testworld.rs` +
  `crates/h3-terrain/src/lib.rs` (mod), `crates/h3-terrain/src/params.rs`
  (`TestWorld` knob), `crates/h3-terrain/src/stream.rs` (generation
  branch), `crates/h3-cli/src/main.rs` + `crates/h3-cli/src/scenario.rs`.

```rust
// crates/h3-terrain/src/testworld.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TestWorld { Default, Cylinder, Hyperplane }
/// A one-capsule tree: a straight branch of constant radius.
pub fn cylinder(r: f64, from: V4, to: V4, tint: f64) -> Tree;
/// A hyperplane: the surface of a huge sphere whose centre sits just
/// below z = 0, so within ~100 R of the origin it is the flat plane
/// z ≈ 1. Built as one capsule with r0 = r1 = PLANE_R (1e5 R), centred
/// at (0, 0, 1 − PLANE_R); `Capsule::new` normalises everything.
pub fn hyperplane() -> Tree;
```

- **Params/stream wiring:** `WorldParams { …, test: TestWorld }`
  (`Default` = `Default`, so every existing construction is unchanged —
  the golden test and all probes must be bit-identical); wherever the
  streamer calls `generate(&params, slot)` (grep
  `tree::generate`), branch: `params.test` → the synthetic tree instead,
  same slot, same `FieldIndex::add_tree` path, so fields, meshes,
  gravity and visibility all work untouched.
- **Scenario file format** (flat, no deps — parsed by hand in
  `h3-cli/src/scenario.rs`):

```
# scenarios/cylinder_smoke.scn
seed = 7
world = cylinder          # default | cylinder | hyperplane
ticks = 600
spawn = 1 0.0 0.0 12.0    # kind + chart coords (u v w) in the spawn cell
```

  - `#` comments; keys `seed`, `world`, `ticks`, repeated `spawn =`,
    repeated `at = <tick> command …` mapping to `Command` (`dig r`,
    `fill r`, `damage amount`); unknown key → hard error with the line
    number.
- **CLI:** `h3-cli scenario run <file> [--workers N]` → builds
  `World` (headless; `wait_for_ground`), spawns entities, feeds
  `Replay::commands_for` per tick while advancing the engine `Clock`
  from real dt, prints `scenario.tick N`,
  `scenario.fingerprint <u64>`, `scenario.ms_per_tick <f64>`;
  exit 2 on a bad file. `h3-cli scenario run` with no file lists the
  `scenarios/` directory.
- **Unit tests:**
  - `cylinder`/`hyperplane` build valid trees (`Capsule::new` invariants:
    `hnorm`, unit tangents) and `FieldIndex::eval` on the cylinder
    surface is ≈ −r;
  - the scenario parser round-trips (parse → re-serialise → parse);
  - integration: the shipped `cylinder_smoke.scn` runs headless in
    under a few seconds and its fingerprint is stable across two runs
    (this becomes the M3 foot-sliding probe's seed).
- **Verify:** `cargo test --release --workspace`; probes unchanged
  (`TestWorld::Default` path is untouched code); clippy/fmt.
- **Checkpoint:** commit "test worlds + scenarios in h3-cli".

### T7: console, time scale, Godot wiring
- **Goal:** the in-game console (teleport, spawn, set a parameter,
  toggle views, time scale) works from both `h3-cli` and the Godot HUD;
  engine events reach Godot as batched signals. Last task of M1, so
  everything it touches is already green.
- **Files:** `core/src/console.rs` + `core/src/lib.rs`,
  `core/src/world.rs` (`time_scale`, `console`), `gd/src/api.rs`,
  the HUD scene (`godot/` — find the debug HUD).

```rust
// core/src/console.rs — one line in, one line out; used by gd and CLI.
pub fn run(world: &mut World, line: &str) -> String;
// Commands (space-separated, first token dispatches):
//   teleport <u> <v> <w>   — move the player in its cell's chart
//   spawn <kind> [u v w]  — queue Command::Spawn at the player's feet
//   damage <amount>       — Damage the player entity
//   param <name> <value>  — queue SetParam (r_meters, surface_g, girth,
//                           time_scale, …); unknown name → error listing
//   fly | walk            — set the player's mode
//   respawn               — existing World::respawn
//   time <scale>          — set time_scale (0..8; 0 freezes the world, the camera keeps its mode)
//   events                — print the pending engine event count
// Every answer is one line; errors say what was wrong.
```

- **Time scale:** `World { time_scale: f64 }` (default 1.0);
  `update` scales `dt` by it *after* `clock.advance` semantics are
  decided — actually: scale at the top of `update`, before the absorb
  loop, so streaming sees scaled motion too. `dt = 0` freezes.
- **gd:** a `console(line: String) -> String` `#[godot_api]` method on
  `HyperWorld` calling `core::console::run`; a `LineEdit` + `Label`
  toggled with F9 (or the existing debug key) in the HUD scene; and one
  `_process`-time call to `world.drain_events()` forwarded as a single
  PackedStringArray signal (`events(batch: PackedStringArray)`) —
  batched because a Godot call is ~1 µs (plan line 196).
- **h3-cli:** `h3-cli console` reads lines from stdin, runs them
  against a headless world (default test world from the scenario
  default), prints answers — the same parser as the HUD.
- **Unit tests:**
  - `console::run` on a headless world: `param r_meters 30` changes the
    param and the streamer gets `SetParams` next tick; `time 4` then
    `update(0.016)` moves physics 4×; bad lines answer with an error,
    never panic;
  - gd: `cargo build -p tree_of_life_gd` + the smoke screenshots run
    (`tools/screenshots.sh`) still print `SMOKE OK`.
- **Verify:** all tests, probes within noise, both workflows green,
  `tools/build-exe.ps1` produces an exe whose console works (manual
  check, one screenshot of the console open in the PR description).
- **Checkpoint:** commit "console + time scale; events to Godot".

### M1 done when
- `cargo test --release --workspace`: every previous test plus the new
  engine, query, save, replay, scenario and console tests pass;
- `cargo clippy --workspace --all-targets -- -D warnings` and
  `cargo fmt --all -- --check` clean; both workflows green on the
  branch;
- `h3-cli probe all --workers 3` within ±10 % of the M0 numbers;
- `h3-cli scenario run scenarios/cylinder_smoke.scn` works headless
  with a stable fingerprint;
- the player is an entity: `nearby` finds it, `TerrainQuery` serves
  spiders, queued commands apply at tick boundaries in fixed order;
- the console works in-game and in `h3-cli`;
- README "How it works" lists `h3-engine`;
- pushed to `winter-pickles-adgw3`; `main` updated after CI is green.
