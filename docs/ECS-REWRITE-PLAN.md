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

## Phases

Each phase ends with `cargo test --release --workspace`, the reference
replays, `tools/smoke.sh` and a playable game.

### Phase 0: groundwork

- [ ] Record 10–20 reference scenario replays with fingerprints and event logs:
      walking, digging, fights, each spell, crafting, a death and respawn, a save
      and reload, a modded run with `grove`. Extend the `h3-cli` scenario
      language where something can't be driven yet.
- [ ] Sort the 571 Rust tests into *behaviour* and *internals*. Write the list
      in `docs/ECS-TESTS.md`.
- [ ] Record the `h3-cli probe all` baseline.
- [ ] Finish mod API 1 gaps that the base pack needs anyway:
      - a content header in saves;
      - keep unknown item stacks;
      - `h3-cli mod validate`;
      - run `mod_smoke.gd` in CI.

### Phase 1: the ECS core

- [ ] `h3-engine/src/ecs/`: component storage, lifetime, joins, resources,
      schedule and the save-codec registry, with unit tests. One short spike
      first to settle the access API. Write the API into `ECS.md`.
- [ ] Move `Store`'s fixed columns (pos, vel, health, kind, active) onto
      components behind the existing `Store` methods, so callers don't change yet.
- [ ] Register today's `World::tick` steps as systems in the same order,
      wrapping the existing methods.
- [ ] **Exit:** every test and replay is unchanged, bit for bit.

### Phase 2: content registry and the `base` pack

Each table moves in its own commit, with its parity test.

- [ ] Add `h3-content` with keys, `Id`s, the frozen `Arc<Content>` and its hash.
      Load `base` and then mods through the `mods.rs` loader, made general.
      `World` owns the content, and the `OnceLock` goes.
- [ ] Move tables to `content/base/` in this order: items, recipes and
      charms; wand kinds, knots and modifier numbers; stations; species stats,
      templates and scripts; rigs (the `walker/gaits.rs` constructors); growth
      prefabs and models.
- [ ] Translate API 1 manifests into patches and templates. `grove` loads the
      same.
- [ ] **Exit:** no content tables left as Rust statics, except terrain
      materials and tree kinds (phase 5). Every test, replay and parity test
      passes.

### Phase 3: entity state becomes components, and content ids leave systems

One feature per step. Each step moves its tables to components and its code
into systems, and replaces its content-id branches with properties (see the
table in [MODDING-PLAN.md](MODDING-PLAN.md), phase 3).

- [ ] Creatures: walkers, lift, waiting, minds and orders, activation, homes
      and wild spawning.
- [ ] Combat: bites, shots, bolts, flashes, damage, deaths and loot.
- [ ] Items: lying items, inventory, crafting and stations.
- [ ] Magic: wands and webs. Spells become templates that spawn effect entities
      (modding plan phase 4). Fields, lights, bridges, silk and pulses.
- [ ] Survival: statuses, heat, healing, hunger, boons, currents, gliding,
      regrowth and the wake-up start.
- [ ] A test fails on quoted content ids or `KIND_*` constants in
      `core/src/world/**` outside the loader and save migration.
- [ ] **Exit:** `World` is a thin owner of the ECS world, its resources and the
      schedule. All tests and replays pass, or changes are recorded where
      behaviour changed on purpose. All Godot tests and screenshot scripts run,
      with screenshots reviewed against the art direction at close and gameplay
      distances.

### Phase 4: saves

- [ ] The new save format and the old-save converter. Round-trip tests for
      every codec. Convert real saves collected from the old versions.
- [ ] Remove `saving.rs`'s version branches, and the `mod_worlds` folder split
      if the user agrees.

### Phase 5: presentation, terrain content, mods

- [ ] Godot reads models, icons, sounds and content lists from content
      (modding plan phase 6). Remove the duplicated tables in GDScript.
- [ ] Terrain materials as a registry; tree kinds as data through a new tree
      generator v4, keyed by a hash (modding plan phase 7).
- [ ] Mod API 2: templates, component parameters, Luau hooks (`on_hit`,
      `on_hurt`, `on_cast`, `on_use`) and `ScriptState`. Update `docs/MODS.md`.

### Merge

When phase 4 is done, `ecs` can merge into `main`. Phase 5 can continue on
`main` or on `ecs`, as the user chooses.

## Risks

| Risk | Handling |
|---|---|
| Behaviour drifts without anyone noticing | Reference replays and the sorted behaviour tests from phase 0, checked at every step |
| `main` and `ecs` drift apart | `main` gets hotfixes only. Each hotfix is merged into `ecs` right away |
| Our own ECS grows into an engine project | The requirements above are the scope. Anything more (parallelism, change detection) waits for a measured need |
| Old saves break | Old formats keep working until phase 4. Then the converter, with tests on real saves |
| Performance | `h3-cli probe all` against the baseline at the end of every phase |
