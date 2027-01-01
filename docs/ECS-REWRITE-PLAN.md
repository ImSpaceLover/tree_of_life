# Plan: move the game onto an ECS of our own, with the base game as a pack

Written 1 January 2027. Decided with the user the same day. **All of this work
happens on the branch `ecs`**, started from `codex/mod-support` (`636f711`).
`main` gets only hotfixes until `ecs` merges. Progress is tracked in the status
table in [ECS.md](ECS.md), not here. That file is also the how-to for adding
components, systems, resources and templates.

## Decisions

| Question | Decision | Why |
|---|---|---|
| ECS library | **Our own, grown inside `h3-engine`.** Not `bevy_ecs` | A few hundred entities at most. The game depends on deterministic replays, golden tests and saves. Bevy's iteration order, entity ids that don't survive saves, and API churn all work against that, and its parallelism isn't needed. `h3-engine` already has handles that survive saves, dormancy, ordered commands, events and replay |
| Approach | **Migrate in place** on one long-lived branch. No second world beside the old one | No other branch is worked on meanwhile, so there is nothing to keep in step and no reason to write the game twice |
| Base content | **The base game is pack `base`**, loaded through the same loader as mods, with data in `content/base/` built into the binary | The user's goal: adding base content later should be data plus a test. Mods get the same power |
| Playability | Every **phase** ends with tests passing and the game playable. Between phases the branch may be rough | The user accepts a slower stretch on its own branch |
| World generation | **Trees are one structure type among several** (spheres, sponges, brain-like forms, Platonic solids…), each with its own shape, materials, LODs, boolean operations and noise, defined as content | The user's direction. See track S |
| Mod API 1 (`codex/mod-support`) | Kept. Its loader becomes the base-pack loader. API 1 manifests are translated into templates | Its pack ids, dependency order, path checks and save profiles are sound |

## What exists and what changes

**Today:**
- `h3-engine::entities::Store` has fixed columns: position, velocity,
  health, kind, active.
- All other per-entity state lives in about 15 `BTreeMap<Entity, _>` tables
  spread across `core/src/world/**`: creatures (`walkers`, `lift`, `waiting`),
  minds (`orders`), fights (`next_bite`, `wild`), survival (`tied`, `shoved`,
  `keen`, `gliding`), items (`lying`).
- Each of those tables is cleaned up and saved by hand.
- Systems are method calls in a fixed order in `World::tick`
  (`core/src/world.rs:1566`).
- Content is Rust statics: `GOODS`, `RECIPES`, `KINDS`, `PREFABS`,
  `web::KINDS`, `CHARMS`, and `enum Spell`, `Knot`, `Modifier`. Systems branch
  on content ids.

**After:**
- Components in typed storage, removed automatically with their entity and
  saved through one codec each.
- Systems registered in an explicit order.
- Every definition comes from the content registry, and entities are spawned
  from templates.
- Systems never name content.

**Stays unchanged:** `h3-space` (maths), `h3-terrain` (field, voxels,
streaming, tree generators), `h3-sim` (walker physics, called from systems),
`h3-script` (Luau), and the Godot front end apart from where it reads content.

## Design

### The ECS core (`crates/h3-engine/src/ecs/`)

Requirements, not a fixed API. Phase 1 settles the API and records it in
[ECS.md](ECS.md).

- **Entities** stay `h3_engine::entities::Entity` (slot plus generation).
  Saves already restore the same handles (`Store::restore`, `save.rs`
  `SavedEntity`), so **an `Entity` is its own save id**. No `StableId`
  mapping is needed.
- **Component storage:** one typed store per component type, iterated in
  `Entity` order. That is the order the `BTreeMap<Entity, _>` tables give today,
  so moving a table changes no iteration order and no replay. Start with a
  `BTreeMap<Entity, T>` behind the store's API. A slot-indexed vector can
  replace it later if profiling asks, with the same ordering guarantee.
- **Lifetime:** despawning an entity removes it from every store. A test spawns
  one with every registered component, despawns it, and checks nothing is left.
- **Access:** get and get_mut per type; iterate one type; join two or three
  types (iterate the smallest, look up the rest). Borrow several stores at once
  by splitting the registry, not with `RefCell` everywhere. Keep the API small
  enough that an agent can learn it from `ECS.md`.
- **Resources:** typed singletons for global, region or chunk state (clock,
  params, content, terrain snapshot, growths, homes, currents, RNG seed).
- **Systems:** plain functions registered in a `Schedule` as an ordered list,
  each with a name and a set. The order is data, printed by a console command
  and checked by a test. No automatic reordering, and single-threaded.
- **Events:** the existing `EventBus` and `CommandQueue` stay. Systems read
  and write them.
- **Save codecs:** each saved component and resource registers a stable key
  (`"base:bite"`), a version, and encode/decode functions. Transient ones are
  marked so and rebuilt after a load.
- **Dormancy** stays as today: an `Active` flag that systems filter on.

### Content and the `base` pack (`crates/h3-content/`)

- The **content registry** holds one typed table per kind of definition (items,
  recipes, charms, stations, spells, modifiers, knots, wands, species, rigs,
  habitats, growths, materials, sounds, models, strings).
- **Keys and ids:** keys are `pack:name` strings. Each gets a dense `Id<T>`
  when loaded. The registry is frozen into an `Arc<Content>` with a content
  hash. `World` owns it, replacing the global `OnceLock` in `mods.rs`.
- **`content/base/`** holds JSON for definitions and Luau for behaviour
  (`content/creatures/*.luau` and `content/spells/*.luau` move under it).
  `core/build.rs`, which already embeds `content/spells`, embeds all of
  `content/base/`, so the export needs no loose files and players can't break
  it. In development the files on disk are read and hot-reloaded, as creature
  scripts are today.
- **Packs** load in the order `base` → mods, by dependency. Each pack may add
  definitions, or `patch` and `remove` earlier ones. Conflicts are detected as
  `mods.rs` does today.
- **Templates:** a species, item entity, projectile or field definition lists
  components and their parameters. Spawning a template inserts those components.
  ```json
  {"id":"spider", "components":{
     "Health":{"max":100}, "Toughness":{"value":1},
     "Walker":{"rig":"base:spider"}, "Mind":{"script":"creatures/spider.luau"},
     "Bite":{"damage":8,"reach":1.2,"every":40,"push":3},
     "Loot":{"item":"base:spider_silk"}, "Model":{"key":"base:spider"}}}
  ```
- **Parity tests:** each static table that moves into `content/base/` gets a
  test proving the loaded data equals the old static. Only then is the static
  deleted.
- **Adding base content later** means a data file in `content/base/`, plus a
  Luau script or model if needed, plus a test. A new *mechanic* is a new
  component and system in Rust.

### What becomes an entity, and what stays a resource

| Entity (components, first draft) |
|---|
| **Player body:** `Pos`, `Vel`, `Health`, `Walker`, `Inventory`, `Mana`, `Boons`, `Player` |
| **Camera:** `Pos`, `CameraRig`, invulnerable |
| **Creature:** `Pos`, `Vel`, `Health`, `Toughness`, `Walker`, `Mind`, `Order`, `ScriptState`, `Bite`, `Shot`, `Loot`, `Home`, `Wild`, `Template` |
| **Item on the ground:** `Pos`, `Vel`, `Lying`, `Stack` |
| **Wand:** `Wand`, `Web`, `Charge`, `HeldBy` |
| **Bolt or projectile:** `Pos`, `Vel`, `Projectile`, `Damage`, `Caster`, `Lifetime` |
| **Spell field, light, strand, burst, flash:** `Pos`, the effect component, `Lifetime` |
| **Bridge:** `Bridge`, `Capsule` |
| **Station:** `Pos`, `Station` |
| **Statuses** (components with an `until` tick): `Tied`, `Shoved`, `Keen`, `Gliding`, `BiteCooldown`, `Lift`, `WaitingForGround` |

**Resources:** terrain snapshot and streamer, edit layer, growths (by spot),
homes (by region), currents, places, clock, params, content, input, frame
snapshot.

Growths and homes are generated procedurally, in large numbers, and queried by
space, so they stay data. A home spawns its creature entity when it wakes, as
today.

### System order

The schedule reproduces `World::tick`: commands, activation, minds, movement
(walkers, the body's substeps, projectiles, items, currents), combat, magic,
survival (heat, healing, hunger, regrowth, stations), cleanup (lifetimes,
despawns). A frame schedule runs interpolation, the camera and **Extract**.
Extract writes a `FrameSnapshot`, which is all the Godot bridge reads.

### Determinism rules

- Iterate in `Entity` order, which is what the store gives.
- Randomness comes from `hash_n(seed, [entity or region, tick, purpose])`.
  No shared RNG state and no wall-clock time.
- The single-threaded schedule runs in its registered order.
- Replays and fingerprints from phase 0 must match after every refactor that
  should not change behaviour. When behaviour is meant to change, the commit
  says so and records the new fingerprints.

### Saves

- **During phases 1–3**, the existing formats keep working. Each moved
  component gets a codec, but `saving.rs` still writes the old layout through
  them.
- **Phase 4** introduces the new format:
  - a header with the content set (packs, versions, hash);
  - resources;
  - entities as `Entity`, template key, and component records (key, version,
    bytes).

  Unknown keys stay as opaque records, so removing a mod doesn't destroy data.
  A converter reads survival VERSION ≤ 14 and sandbox ≤ 8, maps kind numbers
  2–9 to `base:` templates, and writes the new format.

## Phases and tasks

Every task has a **difficulty level (L1–L4)** and the **class of agent (A, B, C)**
that can do it. Both are defined in [ECS.md](ECS.md#who-can-do-what). In short:

- **L1:** routine, one pattern to copy, checked by a test.
- **L2:** several files on an established pattern.
- **L3:** cross-cutting, or where determinism and saves are at stake.
- **L4:** design that other work builds on.
- **Class A:** a local model agent.
- **Class B:** a strong local model or a mid-tier cloud agent.
- **Class C:** a frontier cloud agent or a person.

A level holds only once the task's **needs** are done. Before that, the task
is harder than it says. A task marked **sets the pattern** gives later tasks
their example. It always needs class C, and the user reviews it.

Every phase ends with `tools/ecs-check.sh` (tests, reference replays,
content-id check; written in phase 0), `tools/smoke.sh` and a playable game.

### Phase 0: groundwork

| # | Task | Level | Agent | Needs | Done when |
|---|---|---|---|---|---|
| 0.1 | Extend the `h3-cli` scenario language and replay harness, so fights, each spell, crafting, death and respawn, and save and reload can be scripted. Record fingerprints and event logs | L3 | C | | A sample scenario of each kind runs twice with the same fingerprint |
| 0.2 | Write the 10–20 reference scenarios, including a modded run with `grove`, and commit their fingerprints | L2 | B | 0.1 | All run green in `tools/ecs-check.sh` |
| 0.3 | `tools/ecs-check.sh`: workspace tests, reference replays, and (from phase 3) the content-id check, failing loudly | L1 | A | 0.1 | The script exits non-zero on a deliberately broken replay |
| 0.4 | Sort the 571 Rust tests into *behaviour* and *internals* in `docs/ECS-TESTS.md` | L2 | B | | Every test file is listed with a reason per group |
| 0.5 | Record the `h3-cli probe all` baseline in `docs/ECS-TESTS.md` | L1 | A | | Numbers and machine noted |
| 0.6 | `h3-cli mod validate <dir>` over the existing loader | L1 | A | | Prints errors for a broken copy of `grove`, nothing for `grove` |
| 0.7 | Keep unknown item stacks as placeholders that survive save and reload | L2 | B | | Round-trip test with an item id no pack defines |
| 0.8 | Content header in saves (packs, versions, hash), read and reported on load | L3 | C | | Old saves still load. The header round-trips. A test loads a save with a missing pack |
| 0.9 | Run `godot/tests/mod_smoke.gd` in CI with `grove` in a temporary user directory | L2 | B | | The CI job is green and fails when `grove` is broken |

### Phase 1: the ECS core

| # | Task | Level | Agent | Needs | Done when |
|---|---|---|---|---|---|
| 1.1 | **Sets the pattern.** Design and build `h3-engine/src/ecs/`: component storage in `Entity` order, cleanup on despawn, joins, split borrows, resources, the schedule, the save-codec registry. Unit tests. Write the real API, with one short example each, into `ECS.md` | L4 | C + user review | Phase 0 | Unit tests pass, including the lifetime test. `ECS.md` shows working code |
| 1.2 | Move `Store`'s columns (pos, vel, health, kind, active) onto components behind the existing `Store` methods | L3 | C | 1.1 | `ecs-check.sh` passes with unchanged fingerprints |
| 1.3 | Register today's `World::tick` steps as systems in the same order, wrapping the existing methods. Add a test that prints the order | L2 | B | 1.1 | Unchanged fingerprints. The order test matches `World::tick` |

### Phase 2: content registry and the `base` pack

| # | Task | Level | Agent | Needs | Done when |
|---|---|---|---|---|---|
| 2.1 | **Sets the pattern.** `h3-content`: keys, `Id<T>`, the frozen `Arc<Content>` and hash. Make the `mods.rs` loader general so it loads `base` and then mods. `World` owns the content; remove the `OnceLock`. Embed `content/base/` through `core/build.rs` | L4 | C + user review | Phase 1 | `grove` loads the same. Tests pass. A parity-test helper exists |
| 2.2 | **Sets the pattern.** Move `GOODS` to `content/base/items.json` with a parity test, and delete the static | L3 | C | 2.1 | Parity test passes, static gone, fingerprints unchanged |
| 2.3 | Move `RECIPES` and `CHARMS` the same way | L1 | A | 2.2 | As 2.2 |
| 2.4 | Move wand kinds, knots, `EXTRA_GRAFTS` and modifier numbers | L2 | B | 2.2 | As 2.2 |
| 2.5 | Move `StationKind` to station definitions | L2 | B | 2.2 | As 2.2 |
| 2.6 | **Sets the pattern.** Template format. Species stats and scripts become templates in `content/base/species/`, and `content/creatures/*.luau` moves under `content/base/` | L3 | C | 2.2 | Parity test for all seven species. Hot reload still works |
| 2.7 | Move the seven `walker/gaits.rs` constructors to `content/base/rigs/*.json` | L2 | B | 2.6 | Parity test per rig. The gait probe is unchanged |
| 2.8 | Move growth prefabs and models to `content/base/growths.json`, keeping generation order | L2 | B | 2.2 | Parity test. Growth and golden tests are unchanged |
| 2.9 | Translate API 1 manifests into patches and templates | L2 | B | 2.6 | `grove` and the mod tests pass unchanged |

### Phase 3: entity state becomes components, and content ids leave systems

Gameplay reads the terrain only through S.2's surface query, never through
tree chains, rings or capsules, so every port works on all structure types.
S.2 must be done before 3.1 starts.

| # | Task | Level | Agent | Needs | Done when |
|---|---|---|---|---|---|
| 3.1 | **Sets the pattern.** Creatures: walkers, lift, waiting, minds and orders, activation, homes and wild spawning as components and systems. Remove their content-id branches | L3 | C + user review | Phase 2, S.2 | `ecs-check.sh` passes. Creature Godot tests run. Porting-table rows filled |
| 3.2 | Combat: bites, shots, bolts, flashes, damage, deaths and loot | L3 | C | 3.1 | As 3.1, plus the fight tests |
| 3.3 | Items: lying items, inventory, crafting, stations | L2 | B | 3.1 | As 3.1, plus the item, loom and drag tests |
| 3.4 | **Sets the pattern.** Spell effect primitives. Spells become templates that spawn effect entities. Modifiers become parameter changes. Wands and webs become entities | L4 | C + user review | 3.2 | Survival and splinter tests pass, or changes are recorded. Each spell has a scenario |
| 3.5 | Fields, lights, bridges, silk and pulses on the 3.4 primitives | L2 | B | 3.4 | As 3.1 |
| 3.6 | Statuses (`Tied`, `Shoved`, `Keen`, `Gliding`, cooldowns), heat, healing, hunger, boons | L2 | B | 3.1 | As 3.1, plus the health tests |
| 3.7 | Currents, gliding, regrowth, the wake-up start | L3 | C | 3.6 | As 3.1, plus the `play.rs` bot |
| 3.8 | Replace each remaining content-id branch with a property, one per commit (the table in [MODDING-PLAN.md](MODDING-PLAN.md), phase 3) | L1–L2 | A–B | The feature's port | The content-id check finds none |
| 3.9 | Turn on the content-id check in `ecs-check.sh` | L1 | A | 3.8 | It fails on a planted `"piece_wood"` |
| 3.10 | Review the Godot tests and screenshot scripts against the art direction at close and gameplay distances | L2 | B with screenshots, or the user | 3.1–3.7 | Differences listed and approved |

### Phase 4: saves

| # | Task | Level | Agent | Needs | Done when |
|---|---|---|---|---|---|
| 4.1 | **Sets the pattern.** New save format: content header, resources, entities with component records. Opaque records for unknown keys | L4 | C + user review | Phase 3 | Round trip of a full world. Unknown records survive |
| 4.2 | One codec and round-trip test per component, one per commit | L1 | A | 4.1 | Each round-trip test passes |
| 4.3 | Converter from survival ≤ 14 and sandbox ≤ 8 | L3 | C | 4.1 | Real old saves convert and play: same player, items, wands, cuts and creatures |
| 4.4 | Remove `saving.rs`'s version branches, and the `mod_worlds` split if the user agrees | L2 | B | 4.3 | Tests pass. Worlds list correctly |

### Merge

When phase 4 is done, `ecs` can merge into `main` (user decision). Phase 5
can continue on either branch.

### Phase 5: presentation, terrain content, mods

| # | Task | Level | Agent | Needs | Done when |
|---|---|---|---|---|---|
| 5.1 | **Sets the pattern.** Asset resolver: `gd/src` asks content for a model, icon or sound key. Load `.glb`, PNG and WAV from packs with size checks | L3 | C | Phase 4 | A test pack with its own model, icon and sound shows in game |
| 5.2 | Replace one GDScript content list per commit (`FEEDS`, `WANDS`, `HUES`, `VIEWS`, station names, loom tables, `sound.gd` tables) with bridge data | L1–L2 | A–B | 5.1 | That script's Godot test passes |
| 5.3 | Moved to track S (S.8) | | | | |
| 5.4 | Tree kinds as data: the tree structure type reads its kinds from content through S.7, keyed by a hash. v1–v3 stay frozen | L3 | C | S.7, S.10 | v1–v3 golden tests unchanged. The data-driven tree type has its own golden test |
| 5.5 | Mod API 2 (templates, parameters, Luau hooks, `ScriptState`) and `docs/MODS.md` | L3 | C | 5.1 | Example packs load. Docs match |
| 5.6 | More example packs and docs | L2 | B | 5.5 | `mod validate` passes. Each works in game |

### After the base pack exists (ongoing)

| Task | Level | Agent | Needs |
|---|---|---|---|
| New creature, item, recipe, growth or spell from existing components and templates | L1 | A | 2.x for that kind, 3.x for spells |
| The same, with a new Luau behaviour | L2 | B | As above |
| A new mechanic: a new component and system | L3 | C | Phase 3 |
| A new model or icon for base content | L2 | B, reviewed against the art direction | 5.1 for packs; base assets any time |

### How the work splits

- **Class A (local model):** 8 of the 41 numbered tasks, two of them shared
  with B. The check script, the probe baseline, `mod validate`, the recipe and
  charm move, per-component codecs, content-id removals, GDScript lists, the
  content-id check. Plus routine content once the base pack exists.
- **Class B:** 16 tasks, mostly following a pattern in several files.
- **Class C:** 17 tasks, 8 of them pattern-setting, which the user reviews.
- **Critical path:** 0.1 → 1.1 → 2.1 → 2.2 / 2.6 → 3.1 → 3.4 → 4.1 → 4.3.
  These are class C tasks. Work for class A and B agents opens up after each of them.

## Track S: structures, with trees as one type among several

**Decided with the user:** generation can be queried deterministically, and
the view distance is practically unlimited (see "Deterministic queries" below).
Trees are not *the* world generator. They are one
*structure type* among others, such as spheres, sponge-like and brain-like
forms, and Platonic solids. Each type has:
- its own main shape;
- its own materials and levels of detail;
- generation-time boolean operations (add, remove, intersect with other
  shapes) and noise.

Structure types are content, so packs can add them.

**Today this isn't possible without engine work.** The voxel core is general:
it samples any signed distance field (SDF) per cell, meshes it with marching
cubes in LOD chunks, streams it, and applies digging and filling as boolean
edits. But everything that feeds it assumes trees:

| Part | Why it assumes trees | File |
|---|---|---|
| The field | A smooth union of tapered capsules from chains, plus knots, burls, holes and resin | `field.rs`, `solid.rs`, `features.rs` |
| One solid per slot | Slots and lattices belong to the tree generators (v1–v3, frozen for old worlds) | `tree.rs`, `visibility.rs` |
| Gravity | Pulls toward the nearest chain's *axis* (Gauss's law on a tube) | `gravity.rs` |
| Materials | Bark, heartwood and resin come from depth relative to the capsule radius | `materials.rs` |
| Far level of detail | Beyond the voxel range, trees are drawn as tubes of their chains | `tubes.rs`, `lod.rs` |
| Surface coordinates | Bark shading, growth spots (`chain, ring, side`), homes, the wake-up site and moss and lichen coverage by branch radius | `shaders/hyper.gdshader`, `growths.rs`, `homes.rs`, `start.rs` |
| Currents | Lines from tree to tree | `tree/v3/lines.rs`, `currents.rs` |

Two primitives exist already (`Capsule::ball`, `Capsule::half_space`). There
is no noise and no general boolean operators at generation time.

### Design in short

- **A `Structure` interface** in `h3-terrain`. For a point it answers: distance
  (SDF), bounds, material and depth, gravity, and a *surface* record. It also
  provides a far-LOD mesh. Trees become the first implementation, and their
  output is unchanged, which the golden tests prove.
- **A shape graph from content** (`content/base/structures/*.json`):
  - **primitives:** sphere, capsule, plane sets (boxes, Platonic solids),
    torus, triply periodic surfaces for sponges (gyroid, Schwarz P);
  - **operators:** union, subtract, intersect, smooth and hard;
  - **noise displacement:** brain-like folds come from ridged noise on a
    sphere;
  - per-node material layers.

  All of it is evaluated geodesically in H³, in the structure's own chart.
  Fields that aren't exact distances carry a Lipschitz bound, so meshing and
  culling stay correct.
- **Gravity per type:** toward chain axes (trees), toward a centre, or along
  the surface normal (the SDF gradient). Blended between neighbours as today.
  Concave shapes such as sponge interiors need a rule chosen with the user.
- **Layout:** a new generator version chooses a structure type per slot from
  content weights. Worlds saved with v1–v3 keep their trees.
- **Gameplay is surface-agnostic.** Growths, homes, the wake-up site and
  coverage rules read a surface record:
  - "up"
  - material and depth
  - a stable region id
  - size and curvature
  - tags

  They never read chain coordinates. Trees provide region ids from their
  chains, and other types from a hash of surface position.
- **Far LOD for non-tree types:** a coarse mesh baked from the SDF per
  structure, cached. This is the main performance risk, so probe it early.
- **Look:** chains keep bark shading. Other materials get pixel textures per
  the art direction, reviewed in the running shader.

### Deterministic queries and unlimited view distance

**Decided with the user:** generation is deterministic and can be *queried*.
For any point, the game can say what terrain, biome and structure is there, to
a chosen level of detail, without generating the surroundings. Distant terrain
is drawn as low-quality LODs, so the view distance is practically unlimited.

**Today:**
- Slots are already queryable without growing anything:
  - `tree::seed_of(params, slot)` gives a tree's root and whether it grows;
  - `visibility::rooted_within` finds slots by distance;
  - no solid reaches farther than `SOLID_REACH` (5 R) from its root.
- Exact shape at a point needs the whole tree grown, because trees grow limb
  by limb.
- There are no biomes and no level above slots.
- The view ends at `VIEW` = 5 R (10 km at the default `r_meters` of 2000),
  with haze.

**What hyperbolic space means for "unlimited":**
- The number of slots within distance *d* grows like e^(2d). Going from 5 R to
  10 R means about 20 000 times as many.
- But each one looks e^(−d) times smaller, so every distance shell fills about
  the same share of the view.
- Far structures therefore can't be drawn one by one at any LOD. Beyond some
  distance the view has to be drawn from *summaries* of whole regions. At the
  horizon it becomes a backdrop that matches the world's statistics.

**Principles:**
1. **Coarse decides fine.** Generation is a hierarchy of nested regions. Each
   level is a pure function of (seed, generator version, region, the parent's
   result). Never of children or finer neighbours.
   - The binary tiling's blocks nest when their orders divide: an order-2m block
     is an order-m block plus order-m blocks below it. So slots are order 7, and
     the levels above are order 14 ("zones") and 28 ("regions"). This follows
     from the block definition in `h3-space/src/tiling.rs`; S.16 confirms it with
     a test.
   - A block's diameter grows linearly with its order while its volume grows
     exponentially, just as distance and volume do in H³.
2. **Fields without global coordinates.** Biome and climate fields and noise
   are defined on the block hierarchy (value noise per block, blended across
   neighbours). They give the same value from every chart.
3. **Every level publishes a summary for drawing and queries:**

   | Level | Summary |
   |---|---|
   | Region | Biome weights, palette, density |
   | Zone | Structure-type mix and density |
   | Slot | A structure *descriptor*: type, root, size, orientation, main-shape parameters, palette. Enough for a low-resolution stand-in |
   | Structure | The full SDF, evaluated only near the player |

4. **Bounded influence.** A structure, its boolean operations and its noise
   stay within a reach of its root. A point query then only looks at a few
   nearby slots.
5. **Local evaluation.** A new structure type must be evaluable at a point
   from its descriptor, without building the whole structure (a shape graph
   does this). Trees are the exception: grown whole, with bounded cost.
6. **Consistency tests.**
   - A summary agrees with what full generation produces at the level below:
     type, position, size, and palette within a tolerance.
   - Queries give the same answer in any order and from any chart.
7. **Versioned like the tree generators.** The hierarchy belongs to a
   generator version. Places generated under v1–v3 keep their trees (`places.rs`).

**Drawing by distance:**
- near: voxels;
- middle: per-structure LOD meshes, then descriptor stand-ins;
- far: zone and region impostors built from summaries;
- horizon: a direction-based backdrop.

Each step hands over within a colour and size tolerance, so nothing pops.
Very far regions are drawn in directions from the viewer, not chart positions,
because the charts' floating-point precision runs out at large distances.

### Tasks

| # | Task | Level | Agent | Needs | Done when |
|---|---|---|---|---|---|
| S.1 | **Sets the pattern.** Write the structure spec: the `Structure` interface, the surface record, the shape-graph format, and the gravity, material and far-LOD contracts. Decide the concave-gravity rule with the user. Include the descriptor a structure type must derive locally (see "Deterministic queries") | L4 | C + user review | | Spec in `docs/STRUCTURES.md`, approved |
| S.2 | A surface query for gameplay. Trees implement it from chains; growth spots and homes key on its region ids | L3 | C | S.1 | Growth and home tests pass. No fingerprints change. **Lands before 3.1**, so phase 3 ports use it |
| S.3 | The `Structure` interface in `h3-terrain`, with trees wrapped as the first type | L3 | C | S.1 | v1–v3 golden tests unchanged |
| S.4 | H³ SDF primitives and operators with Lipschitz bounds: sphere, plane sets, capsule, union, subtract, intersect, smooth versions | L3 | C | S.3 | Tests for sign, bounds, and agreement across neighbouring charts |
| S.5 | More primitives on the S.4 pattern (torus, gyroid and Schwarz sponges, each Platonic solid) | L2 | B | S.4 | The same tests per primitive |
| S.6 | Deterministic noise in H³ and noise displacement, with bounds | L3 | C | S.4 | Same value from every chart. Meshing finds no cracks |
| S.7 | The shape graph read from content, and checked by `mod validate` | L3 | C | S.4, 2.1 | An example structure loads from JSON and meshes |
| S.8 | Materials as a registry (plan task 5.3, moved here) and material layers per structure | L3 | C | 2.1 | v1–v3 golden tests unchanged. A layered sphere shows its bands |
| S.9 | Gravity models per type, and blending between types | L3 | C | S.3 | You can walk all the way around a sphere and a cube. Trees are unchanged |
| S.10 | **Sets the pattern.** Layout: structure type per slot from zone and biome weights (S.16–S.18), as a new generator version | L4 | C + user review | S.3, S.7, S.16 | Old worlds are unchanged. A new world mixes types deterministically |
| S.11 | Far LOD for non-tree types: cached coarse meshes baked from the SDF, with culling bounds. This is the per-structure level below S.21 | L4 | C | S.3 | `h3-cli probe all` within budget with a mixed world in view |
| S.12 | Gameplay on any structure: placement rules for growths, homes, the wake-up site and moss and lichen read the surface record; currents between any structures | L3 | C | S.2, 3.1 | A non-tree world is playable from waking to crafting |
| S.13 | Shading: generic pixel-texture materials for non-tree surfaces, per the art direction | L3 | C + art review | S.8 | Reviewed in the running shader at close and gameplay distances |
| S.14 | Base structure types: sphere cluster, sponge, brain-like, Platonic solids | L2 | B (brain-like: C) | S.7, S.9, S.13 | Each loads, meshes, can be walked on, and passes review |
| S.15 | A new structure type from existing primitives and operators, once S.7 exists | L1 | A | S.7 | Loads, and passes `mod validate` and its mesh test |
| S.16 | **Sets the pattern.** The generation hierarchy: nested blocks (slot, zone, region), the pure-function rule, summaries and their formats, and the query API `what_at(point, detail)` | L4 | C + user review | S.1 | In `docs/STRUCTURES.md`, approved |
| S.17 | Hierarchical fields: value noise and biome and climate fields on nested blocks, the same from every chart | L3 | C | S.16 | Chart-agreement, determinism and continuity tests |
| S.18 | Biomes as content: each picks structure-type weights, palettes and materials from the fields | L3 | C | S.17, S.7 | A world shows distinct biomes, queryable at a point |
| S.19 | Summaries per level, with consistency tests against full generation | L3 | C | S.16, S.10 | Summaries match full generation within set tolerances |
| S.20 | The query API for gameplay, tools and the map: `what_at` at region, zone, slot and structure detail | L2 | B | S.19 | Answers agree with generation. Cost is measured per detail level |
| S.21 | Far rendering, part 1: descriptor stand-ins, and zone and region impostors built from summaries, with matching hand-over tolerances | L4 | C | S.19, S.11 | View distance well beyond 5 R, within the probe budget, with no visible pops at hand-overs |
| S.22 | Far rendering, part 2: a direction-based horizon backdrop that matches the world's statistics | L3 | C + art review | S.21 | Seamless with S.21. Reviewed in the running shader |

**Order:** S.1 and S.16 can start now, since they are design only. S.2 and S.3 come
before phase 3. S.4–S.11 run beside phase 3: terrain is its own crate, and
gameplay only uses S.2's query. S.12 belongs with phase 3's ports. S.13–S.15
come after. S.17–S.20 follow S.16 beside phase 3. S.21 and S.22 come last.

## Risks

| Risk | Handling |
|---|---|
| Behaviour drifts without anyone noticing | Reference replays and the sorted behaviour tests from phase 0, checked at every step |
| `main` and `ecs` drift apart | `main` gets hotfixes only. Each hotfix is merged into `ecs` right away |
| A task is given to an agent below its class | Each task names its level and class. Agents check it before starting and stop if it is above them (ECS.md) |
| Our own ECS grows into an engine project | The requirements above are the scope. Anything more (parallelism, change detection) waits for a measured need |
| Old saves break | Old formats keep working until phase 4. Then the converter, with tests on real saves |
| Performance | `h3-cli probe all` against the baseline at the end of every phase |
