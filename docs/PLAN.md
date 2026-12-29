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
  global grid or "up". Objects under ~50 m are flat to 0.04% (R = 1 km; the default is 2 km since M3):
  author and simulate them in a local flat frame, place them
  hyperbolically.

## Decisions (user answers)
- **A persistent world per save.**
- **Old saves always load:**
  - generator versions per place you have been to, kept forever;
  - chained save migrations, each tested on a stored old save.
- **Co-op likely:** keep the deterministic tick and commands from M1;
  networking after the first slice.
- **Preferred specs:** 30–60 fps at 1280×800 on a 4-core Zen 2 CPU and a GPU
  of ~1.6 TFLOPS.
  - A low preset with a 4 R view (PC: 5 R) and coarser far trees.
  - CI checks its triangle budget.
- **Death:** the satchel drops as a stash with a beacon; respawn at base;
  wands kept.
- **Logic: Rust core + Luau (mlua).**
  - Sandboxed, with a step budget per tick and the World API only.
  - Script state is saved.
- **Swarms:** 100 creatures on PC, ~40 on the preferred specs. Gameplay
  never depends on the exact count.
- **Solo, part-time.**
  - Minimal tools first; milestone slices of ~2 weeks.
  - Deferred until after the slice: liquids, giants, multiplayer, mod
    loading, inspectors, hot reload, Tracy.
- **First goal:** M0, then one spider walking around a branch.
- **Gravity depends on branch size:** thin branches hold you tighter, so you
  don't end up circling them: `surface_g · g_rel · (girth / r)^¼`, at most
  three times `surface_g`, params read live.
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
- **Detailed plans.** Finished: `docs/M0-M1-TASKS.md`, `docs/M1-FIXES.md`,
  `docs/M2-PLAN.md` (models + culling), `docs/M3-PLAN.md` (one spider),
  `docs/M4-PLAN.md` (a fight), `docs/CREATURES-PLAN.md` and
  `docs/M5-PLAN.md` (terrain and materials). Now: `docs/M6-PLAN.md`
  (inventory), then `docs/ESSENCE-PLAN.md` (ground, trees, currents, wands).
- **Generation is frozen until M5:** the golden fingerprints may not change
  before old generator versions can be kept.

- **You can go in any direction from the start,** as in Valheim. No gates: what
  is farther out is harder.
- **Finding what is far away:** the user has an idea for it. Nothing is planned
  until it is told.

**Risks:**
- 40 creatures with IK on the preferred specs (decided by M10's probe;
  fallback: fewer far IK legs).
- Every generator version kept forever (guarded by golden hashes).

**Known weak points,** not in any milestone yet:
- The console's `teleport` doesn't wait for the ground. Hold the body still
  while the ground answers NotLoaded.
- `cells_near` stops at 4,000 cells without a word, and exists twice
  (`field.rs`, `interest.rs`); it belongs in `h3-space`.
- `versions` and `key_versions` in `terrain.rs` never shrink while you play,
  and `invalidate_region` searches every chunk.
- A sleeping creature wakes only within 0.3 R (the interest region), so the
  2 R rule decides only when it sleeps again.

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
9. Versioned: `GEN_VERSION` per place, save format, mod hash, wand-program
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
  - the branch with the closest surface pulls, toward its axis; others
    share only while they are nearly as close (15% of the distance);
  - as hard as all pull together, by Gauss's law in H³, and never less than
    the strongest alone;
  - zero on the axis, peak at the surface, fades outside; `CUTOFF` 2.5;
  - surface g 9.8 m/s² at a main limb (radius = girth 0.22); thinner
    chains pull harder (`(girth / r)^¼`, at most 3 times), times a
    per-solid `g_rel` and the global `GravityModifier`.
- **Sources:** axes, balls (Sleeper, sphere regions), biome multipliers,
  anomalies, zero-g pockets, spell anchors.
- **Responses:**
  - follow (player, items);
  - stick to the surface normal (spiders, done);
  - ignore (flyers);
  - platform (riding).
- **Potential:** inside `Φ ∝ ln cosh d`; outside `Φ ∝ ½ sinh 2r · ln tanh
  d`; matched at the surface; summed. Used by liquids and the
  equipotential debug view. The pull of the closest branch has no exact
  potential: liquids need one that follows it closely enough.

### Terrain
- **Pipeline per tree slot:** skeleton → biome → structures → decoration →
  spawns. Seeded by `hash_n(seed, [slot, GEN_VERSION])`.
- **Field order:**
  1. wood;
  2. structure carve/fill (indexed per cell);
  3. edits baked into sparse 8³ bricks at the finest grid (4 m band, 2 m
     safe step, lazy rebakes).
- **Materials,** for colour, hardness, yields and liquids. That of generated
  wood is computed; only what you filled in is stored (`docs/M5-PLAN.md`).
- **Generic `Shape` trait** (with M8's structures, its first second user;
  tubes, balls and planes are a `CapsuleKind` today): SDF in a chart, bounding ball, material,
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
  - the save records the places you have been to, each with its generator
    version (done, M5b); everywhere else the newest one holds.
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
  - the nearest few have a skeleton; the rest are rigid leg segments in one
    `MultiMesh` per segment kind, posed by the gait in Rust (Godot can't
    instance skinned meshes).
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
- **Wand rules** (replaced by
  [the wand web](superpowers/specs/2026-12-28-wand-web-design.md)):
  - spell + rotation 0–6; edge arrows: Next, On hit/timer, On expire;
  - the root is the centre;
  - modifiers apply to the subtree they feed;
  - each spell fires once; first arrival in breadth-first order wins;
    echo spells re-enter with a cap;
  - **compiled on edit** to a cast program + hash, which drives both the
    cast and the preview;
  - mana balances splitter trees.

### Rendering and performance
**Measured after M2:** 15 ms per 32³ chunk; first full view in 8 s (13 s
before); 1.1 M triangles drawn on average and 4.4 M in the worst view, out of
7.7 M loaded; 0.2 ms core time on the main thread. With the low preset the
worst view is 0.87 M; its frame times have not been measured on a slower
machine.

**Measured with level of detail for trees** (`lod.rs`, `tubes.rs`): the view
is 5.5 R instead of 4 R; 2.8 M triangles loaded, 0.6 M drawn on average and
2.5 M in the worst view; first full view in 8.4 s. The low preset sees 4 R
instead of 2 R and draws 1.0 M in its worst view (budget 1.5 M).

**With the giant trees of generator 2** (M5): the view is 5 R; the low preset
draws 1.36 M in its worst view; first full view in 6.9 s.

**Models** (found in M2): Godot skins and solves inverse kinematics before our
vertex shader, so creatures are ordinary Godot scenes in metres.
`TwoBoneIK3D` needs a pole node per leg, and its result can only be read in
`Skeleton3D.skeleton_updated`.

**Hot spots, worst first:**
1. **Field and meshing.**
   - Bounds-based skipping of empty or full chunks (done in M2).
   - Per-cell parameter caches.
   - Capsule BVH; SIMD.
   - GPU meshing.
2. **Too many triangles far away.** Culling (M2) and trees by screen size are
   done. Not yet: coarser terrain than one cell, for spheres, planes and other
   shapes that have no tubes (they end at 4 R).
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
  - terrain (seed, settings, versions, mod hash), once generation uses a
    pure-Rust maths library (M5): one differing bit can add a branch;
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
- **M0 (done):** workspace + guardrails (no behaviour change).
- **M1 (done): minimal kernel for the spider.**
  - Tick, commands, events, entities, spatial hash.
  - Queries: `probe` (batched), `ground_frame`, `gravity`, `nearby`, with
    NotLoaded; interest regions.
  - The player as an entity via `TerrainQuery`.
  - Tools: one-cylinder and hyperplane worlds, scenarios, console,
    replay.
- **M2 (done): models + culling** (details: `docs/M2-PLAN.md`).
  - Local frame service; `hyper_model`.
  - Prototypes: a rigged glTF spider (does skinning run before our
    shader?) and IK from code on 4.7.2.
  - Culling bounds; chunk skipping with bounds.
- **M3a (done): one spider walks** (details: `docs/M3-PLAN.md`).
  - Bodies step on the tick; the camera interpolates.
  - Footholds, data-driven gait and body posture in Rust; IK in Godot.
  - The world save gets an engine section (entities, player).
  - Debug views: feet, groups.
  - Probe: a replayed loop around a thin cylinder and under it, with no
    foot sliding.
- **M3b (done): the spider decides.**
  - `h3-script` with Luau; the spider's wander/chase behaviour in Luau.
- **M4a (done): a rough slice** (details: `docs/M4-PLAN.md`). The spider can
  hurt you, one hard-coded bolt, a beacon home. After it the order was
  changed: more creatures, terrain, inventory and wands before swarms.
- **M4b (done): a centipede and a beetle that flies** (details:
  `docs/CREATURES-PLAN.md`). Creatures become data.
- **M5 (done): terrain and materials** (details: `docs/M5-PLAN.md`).
  - M5a: materials and what digging gives you, on the terrain there is.
  - M5b: generator versions side by side, regions with trees of their own,
    and generation on a pure-Rust maths library with the first new version.
    Trees are fewer and larger, and their glowing fruits are the main light.
    Painted leaves and see-through resin, which every world gets.
- **M6: H² inventory** (details: `docs/M6-PLAN.md`).
  - Geometry and tests, Control, rules, `MoveItem`, death stash.
  - Digging spells (data) leave items on the ground, which you pick up.
  - The world save (`TOL1`) gets the inventory and script state, with a
    migration from the format before it, tested on a stored file.
- **M7: wands.**
  - Rules, compiler, preview.
  - Spells (Luau + data): dig and fill bolts, splitter, light, trigger.
  - Edit-storm budget.
- **M8: landmarks.** Trees stop being the main point of interest.
  - **Places of their own:** beehives, anthills and spider nests stand
    without any tree. What grows on a plot is asked first; a tree is one
    answer among several.
  - **How much is in view:** about two trees and one or two landmarks.
  - Each brings its own shape (the `Shape` trait), gravity (the closest
    source wins, as now), light and far mesh.
  - Order: that frame, anthill, beehive, spider nest, regions, then hollow
    spheres and terrain like sponges or brains.
  - New ground only: a new generator version, so places you have been to stay
    as they are.
  - Structures inside trees, such as a chamber with a nest, use the same
    parts.
- **M9:** first playable slice, with a HUD that reads at 1280×800 and the
  first sounds (steps, digging, wind).
- **M10: swarms.**
  - Effects, controller.
  - AI LOD, instancing, group agents, nav graph.
  - Presets 100/40.
  - Probe: 40 spiders on the budget of the low preset, 100 on a PC.
- **After the slice:**
  - liquids;
  - giants;
  - multiplayer;
  - mod loading;
  - biomes, building, crafting;
  - the deferred tools.
