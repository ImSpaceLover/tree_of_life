# Plan: rebuild the game simulation on an ECS

Written 1 January 2027. **Baseline:** `codex/mod-support` (`636f711`), the
newest branch.

**Status:** the user has chosen the ECS direction. The library and the other
questions at the end are still open. Progress is tracked in the status table of
[docs/ECS.md](ECS.md), not here. That file is also the how-to for adding
components, systems and templates. Read it together with
[the modding plan](MODDING-PLAN.md): this plan replaces that plan's phases 1, 3
and 5 with a deeper change, and keeps the rest.

## Short version

- **Rewrite the simulation only.** That is the gameplay layer in
  `core/src/world/**`, about 23 k lines. Keep the H³ maths (`h3-space`), terrain
  generation and streaming (`h3-terrain`, about 20 k lines), the Luau runtime
  (`h3-script`), the walker physics (`h3-sim`) and the Godot front end. None of
  these hold entity state, and all of them work.
- **Use `bevy_ecs` as a library, without the Bevy engine,** with its
  single-threaded executor to start with.
- **Build the new world beside the old one, in a new crate.** Port one feature
  at a time and check it against the old world's tests. Switch the Godot bridge
  over when the two match. Then delete the old code.
- **Entities are built from content.** A species, item or projectile
  definition is a *template*: a list of components with parameters. This is the
  reason for the rewrite: mods then build new things by combining components
  instead of copying a built-in kind.

## Why, and why not a full rewrite

**What is there today** (see the answer in the session for details):

- `h3-engine` has a sound entity kernel: handles with generations, a
  fixed-column store (position, velocity, health, kind, active), a spatial hash,
  commands applied in a fixed order, events, and replay with fingerprints.
- Everything else hangs off one large struct. `World` has about 50 fields and
  `Survival` about 40. Per-entity state lives in about 15 `BTreeMap<Entity, _>`
  tables spread over features: `walkers`, `lift`, `waiting`, `orders`,
  `next_bite`, `wild`, `tied`, `shoved`, `keen`, `gliding`, `lying` and more.
- Systems are method calls in a fixed order in `World::tick`
  (`world.rs:1566`). What an entity is follows from its `kind: u32` and the
  code path that spawned it. Each table is cleaned up and saved by hand.

**What an ECS fixes:**

1. **Combining behaviour.** A "spider that shoots silk and lives in currents"
   is a set of components, not a new `Kind` in Rust.
2. **One place for entity lifetime.** Despawning removes every component. No
   table can keep a dead entity.
3. **Saving per component.** Each component has a stable key and its own
   version, so a new feature doesn't mean a new block in `saving.rs`.
4. **Systems as units.** They can be tested, ordered, turned off, and added by
   mods through script hooks.

**What an ECS does not fix, and what not to expect:**

- **Speed.** The target is 100 creatures on PC and about 40 on the preferred
  specs (`PLAN.md`). At that scale archetype storage changes little. Cost is in
  walkers, terrain queries and Luau. Measure with `h3-cli probe`, and don't
  promise faster frames.
- **Terrain, growths and habitats.** These are generated procedurally per
  region, in large numbers, and queried by space. They stay chunked *resources*,
  not entities (see "What becomes an entity").
- **Determinism for free.** The ECS has to be configured for it (see "Determinism").

**Why not a from-scratch rewrite:**

- The game is playable, has 571 Rust tests and about 25 Godot test and
  screenshot scripts, and has saves in the wild.
- A separate rewrite would spend months with nothing playable, then have to
  catch up with the features added in the meantime.
- Building beside the old world keeps `main` shippable. The old code is the
  reference for behaviour until the day it is deleted.

## Choosing the ECS

| Option | For | Against |
|---|---|---|
| **`bevy_ecs`** (recommended) | The most used Rust ECS: schedules, system sets with explicit order, resources, events, change detection, commands. `bevy_reflect` gives serialisation and runtime type data for saves and mods. Works without the rest of Bevy | Heavy compile times. Its API breaks every few months (pin a version and upgrade on purpose). Default iteration order is by archetype, not entity (see "Determinism") |
| `hecs` | Small, simple, fast to compile | No scheduler, events, change detection or reflection. We'd write those ourselves |
| `flecs` (Rust bindings) | Components defined at run time, queries and relations. Very good for mods | C library and FFI, less used from Rust, another build dependency for the Windows export |
| Grow `h3-engine` into an ECS | No dependency. It already does determinism and replay | We'd write and maintain storage, queries, scheduling and reflection: months of engine work, not game work |

**Decision needed from the user:** `bevy_ecs`, or growing `h3-engine`. The rest
of the plan assumes `bevy_ecs` but holds for either.

## The target architecture

### Crates

```
h3-space    (unchanged)  maths
h3-terrain  (unchanged)  field, voxels, streaming; tree generators
h3-sim      (unchanged)  Walker / Gait physics, now called from systems
h3-script   (unchanged)  sandboxed Luau
h3-engine   (reduced)    clock, commands, replay, spatial hash; the entity Store goes away
h3-content  (new)        content registry, templates, packs (modding plan phase 1)
h3-world    (new)        the ECS world: components, resources, systems, schedules, saves
core        (reduced)    old World until switch-over, then only player/camera helpers
gd          (changed)    reads an extracted frame snapshot from h3-world
```

### What becomes an entity

| Entity | Components (first draft) |
|---|---|
| Player body | `Body`, `Pos`, `Vel`, `Health`, `Walker`(player rig), `Inventory`, `Mana`, `Boons`, `Player` |
| Camera | `Pos`, `CameraRig`, `Invulnerable` |
| Creature | `Pos`, `Vel`, `Health`, `Toughness`, `Walker`, `Mind`, `Bite`, `Shot?`, `Loot`, `Home?`, `Wild?`, `Template` |
| Item on the ground | `Pos`, `Vel`, `Lying`, `Stack` |
| Wand | `Wand`, `Web` (knots), `Charge`, `HeldBy` |
| Bolt / projectile | `Pos`, `Vel`, `Projectile`, `Damage`, `Caster`, `Lifetime` |
| Spell field (Float, Bind, Perception…) | `Pos`, `Field`, `Lifetime`, `Caster` |
| Light left by a bolt or Light spell | `Pos`, `Light`, `Lifetime` |
| Built bridge | `Bridge`, `Capsule` |
| Silk strand, burst, flash | `Pos`, `Visual`, `Lifetime` |
| Station | `Pos`, `Station` |

Status effects that are maps today become components, added and removed:
`Tied { until }`, `Shoved`, `Keen { until }`, `Gliding { until }`,
`BiteCooldown { ready_at }`, `Lift`, `WaitingForGround { frames }`.

### What stays a resource

- **Resources:**
  - `Clock`, `Params`, `Arc<Content>`, `Rng` (seeded)
  - `SpatialHash`, `Interest`
  - `TerrainSnapshot` and the streamer channels (`snap`, `tx`, `rx`, `epoch`,
    `edit_gen`)
  - `EditLayer`
  - `Growths` (chunked by spot, with cuts and damage), `Homes` (by region),
    `Currents`
  - `Places` (where you have been), `Input`, `FrameSnapshot`
- **Growths stay data.** There can be thousands of growths near the player.
  They are regenerated from the seed and only their cuts are saved. As entities
  they would cost memory and save space for no gain. A growth becomes an entity
  only if it needs behaviour, which is none today.
- **Homes stay data, and spawn entities.** A home is a region with a tenant
  template. It spawns a creature entity when it wakes, and puts it back into the
  region's data when it goes dormant, as today.

### Schedules

**Fixed tick schedule** (60 Hz, `TICK_S`). Sets run in this order, matching
`World::tick` today, and each set is ordered explicitly:

1. `Input`: turn pressed keys and front-end commands into events.
2. `Commands`: apply queued commands (dig/fill, spawn/despawn, damage, items,
   cast, params) in `Command::priority` order.
3. `Activation`: mark entities near the player in loaded cells `Active`, the
   rest `Dormant`. Homes wake and sleep.
4. `Minds`: run Luau `think` for active `Mind` entities and write `Order`.
5. `Movement`: walkers, body physics (the 8 substeps of `step_body`),
   projectiles, lying items, currents and gliding.
6. `Combat`: bites, shots, bolt hits, damage, deaths, loot.
7. `Magic`: casting, fields, lights, bridges, pulses and the wand web.
8. `Survival`: heat, healing, hunger and boons, growth regrowth, stations.
9. `Cleanup`: `Lifetime` expiry, despawns, event flush.

**Frame schedule** (variable rate): interpolation (`last` and `shown`),
camera, vignette, and **Extract**. Extract writes a `FrameSnapshot`: creatures
with model key and pose, items, bolts, fields, lights, HUD values and sound
events. The Godot bridge only reads this snapshot, so it never holds an ECS
borrow.

### Content and templates

- A template is a content definition that lists components and their
  parameters, for example:
  ```json
  {"id":"spider", "components":{
     "Health":{"max":100}, "Toughness":{"value":1},
     "Walker":{"rig":"base:spider"}, "Mind":{"script":"creatures/spider.luau"},
     "Bite":{"damage":8,"reach":1.2,"every":40,"push":3},
     "Loot":{"item":"base:spider_silk"}, "Model":{"key":"base:spider"},
     "Sounds":{"attack":"attack/spider"}}}
  ```
- Each component type registers a key, a deserialiser from content JSON and a
  save codec, all through `bevy_reflect`. The component set is closed to
  *Rust* (mods don't add Rust types) but open to *composition*.
- **Mod data of its own** goes in one `ScriptState` component: a Luau table
  saved as bytes, like creature memory today. Mod behaviour comes from Luau
  hooks run by generic systems (`on_think`, `on_hit`, `on_hurt`, `on_cast`,
  `on_use`), under the budget and clamps minds already have.
- Spells follow the modding plan's phase 4: each spell is a template that
  spawns an effect entity (a projectile, field or light) with parameters.
  Modifiers change those parameters before the spawn.

### Determinism

The game depends on determinism: replays with fingerprints, `golden.rs`,
seeded spawns and frame-rate-independent tests such as
`creatures_walk_the_same_at_every_frame_rate`. To keep it:

- **Single-threaded executor**, at first. Parallel systems can come later,
  where a system provably doesn't depend on order (Bevy can report ambiguous
  ordering).
- **A `StableId(u64)` component** on every saved entity, handed out in
  order by a counter resource. It is saved, and it is what scripts and the
  front end see. `bevy_ecs::Entity` stays internal.
- **Sort by `StableId` wherever order changes the result:** RNG draws, damage
  order, spawning, Luau calls. Iteration order by archetype changes when a
  component is added, so don't rely on it. Add a helper `query.iter_sorted()`.
  For the 40–100 creatures involved, the cost is negligible.
- **RNG is explicit:** `hash_n(seed, [stable_id, tick, purpose])`, as the
  code already does in most places. No RNG state is shared in iteration order.
- **The replay fingerprint becomes a digest over (StableId, template, pos,
  health)**, sorted. Scenario scripts keep working through the command queue.

### Saves

- **New format `TOL-ECS 1`:**
  - a header with the content set (packs, versions, hash);
  - resources (clock, params, edits, growth cuts, places);
  - entities as `StableId`, template key, then one record per component:
    key, version and bytes.
- Each component saves only what can't be recomputed. `Active`, interpolation
  and caches are rebuilt after loading.
- Unknown component keys or templates are **kept as opaque records**, so
  removing a mod doesn't destroy data.
- **Importing old saves:** a one-way converter reads survival VERSION ≤ 14 and
  sandbox ≤ 8 with the existing code and writes the new format. It maps kind
  numbers 2–9 to `base:` templates and tables to components. Keep it until
  there are no old saves to bring forward. It replaces `saving.rs`'s version
  branches.

## Phases

Every phase ends in a state that builds, passes tests and plays. The old
`World` keeps shipping until phase 6.

### Phase 0: prepare the old code

- [ ] Land or settle `codex/mod-support` (question 1 below).
- [ ] **Freeze the reference:** record 10–20 scenario replays (walking,
      digging, fights, each spell, crafting, a death and respawn, a save and
      reload) and their fingerprints and event logs, with `h3-cli scenario`.
      Extend the scenario language where a feature can't be driven yet.
- [ ] Sort the 571 Rust tests by what they check: behaviour (ported as
      acceptance tests for the new world) or internals (dropped with the old
      code). Write the list down.
- [ ] `h3-cli probe all` baseline numbers for frame time, creature tick and
      loading.

### Phase 1: skeleton and kernel

- [ ] Add the `h3-world` crate with `bevy_ecs` (pinned), schedules, the set
      order, the `StableId` counter, `Clock`, `Params` and `Rng`.
- [ ] Port the command queue and events. Connect `h3-engine::replay` so
      scenarios can drive the new world.
- [ ] Add `Pos`, `Vel`, `Health`, `Active` and the spatial hash as a resource
      kept in sync by a system.
- [ ] Extract → `FrameSnapshot` with only the body and camera.
- [ ] **Exit:** a headless scenario runs on `h3-world` with an empty world and
      gives a stable fingerprint at 30, 60 and 144 frames a second.

### Phase 2: body, camera and terrain (the sandbox)

- [ ] Resources for the terrain snapshot, streamer and edit layer. Port
      `step_body`, gravity, jumping, the jetpack, the grappling hook, digging and
      filling, and dig spells.
- [ ] Port the camera rules, spectating, death and respawn.
- [ ] Add a Godot bridge behind a switch (`--ecs`, or a setting) that runs the
      sandbox on `h3-world`. Both worlds stay selectable.
- [ ] **Exit:** `tools/smoke.sh` passes on the ECS sandbox. The sandbox
      replays match the old world's events (landing, digging, death) within set
      tolerances. Not bit-identical: floating-point order may change.

### Phase 3: creatures

- [ ] Components `Walker`, `Mind`, `Bite`, `Shot`, `Toughness`, `Loot`, plus
      the status components. Port activation and dormancy, minds (Luau), walking
      and flying, waiting for ground, wild spawning and homes.
- [ ] The content registry (`h3-content`, modding plan phase 1) gives species
      templates. The seven built-in species are templates in `content/base/`.
- [ ] Port combat: bites, shots, damage, deaths and loot.
- [ ] **Exit:** the ported creature, fight and spider tests pass, and so do
      the Godot `creature_test` / `fight_test` / `spider_test` runs on the ECS
      bridge. Creature tick cost is within 10 % of the baseline.

### Phase 4: items, inventory, crafting

- [ ] `Lying` and `Stack` entities: pickup, throw, joining and physics.
      `Inventory` with the pouch, rings and hotbar on the body.
- [ ] Recipes, stations, charms and boons from content (modding plan phase 3's
      properties replace the id branches).
- [ ] **Exit:** the item, pouch, loom and growth tests pass. So do
      `items_test`, `drag_test`, `loom_test` and `growth_test` on the ECS bridge.

### Phase 5: magic and the living tree

- [ ] Wands and webs as entities. Spells as templates that spawn effect
      entities, with modifiers as parameter changes (modding plan phase 4).
- [ ] Fields, lights, bridges, silk, currents and sailing, gliding, heat,
      healing, hunger, regrowth, and the wake-up start.
- [ ] **Exit:** the survival, health and splinter tests and the `play.rs` bot
      pass on the ECS world. All Godot tests and screenshot scripts run on the
      ECS bridge, and screenshots compare by eye with the old ones at close and
      gameplay distances.

### Phase 6: saves and switch-over

- [ ] Write `TOL-ECS 1` and the old-save converter. Test round trips for
      every component, and convert a set of real saves collected from the old
      versions.
- [ ] Make the ECS world the default. Keep the old world behind the switch
      for one release, as a fallback and a reference.
- [ ] Then delete the old `World`, `Survival`, the entity `Store` in
      `h3-engine` and `saving.rs`'s version branches. Update `README.md`,
      `docs/PLAN.md` and `docs/MODS.md`.
- [ ] **Exit:** one world implementation, all acceptance tests green, probe
      numbers within budget, and old saves load through the converter.

### Phase 7: mods on the ECS (after the switch)

- [ ] Mod API 2: templates, component parameters, Luau hooks, `ScriptState`
      and assets (modding plan phases 6–8). API 1 packs are translated into
      templates.
- [ ] Optional: parallel systems where profiling shows a gain and ordering is
      proven free of ambiguity.

## Risks and how each is handled

| Risk | Handling |
|---|---|
| Behaviour drifts without anyone noticing | Frozen replays, event logs and ported acceptance tests in phase 0. Each phase has an exit check against them |
| Features keep landing on the old world during the rewrite | Agree a freeze per area when its phase starts. Otherwise every feature is written twice. Put this on the roadmap |
| Determinism is lost through archetype order | `StableId`, sorted iteration wherever order matters, single-threaded executor, RNG from hashes. Frame-rate tests on every phase |
| `bevy_ecs` upgrades break the build | Pin the version and upgrade on purpose, in its own change |
| Compile times get worse | `h3-world` as its own crate. Measure in CI. Keep `opt-level` settings like the other maths crates |
| Old saves break | Converter with tests on real saves. Opaque records keep unknown data |
| Godot bridge churn (60 `#[func]` endpoints) | The bridge reads only `FrameSnapshot`. Port endpoint by endpoint behind the switch |
| The rewrite never finishes | Each phase is usable on its own. If it stops after phase 3, the sandbox and creatures still run on the ECS and the old world covers the rest behind the switch |

## Questions for the user

1. Should `codex/mod-support` merge first, with API 1 translated later? Or
   should mods wait for the ECS world?
2. `bevy_ecs`, or grow `h3-engine` into an ECS ourselves?
3. Is freezing features per area acceptable while that area is being ported?
4. Must an old save load bit-identically, or is "same player, items, wands,
   cuts and creatures, nearby positions within centimetres" enough?
5. Should the switch-over release ship both worlds (larger build, a fallback
   for players), or only the ECS world?

## Checks behind this plan

- **Read:**
  - `h3-engine` (`entities.rs`, `commands.rs`, `tick.rs`, `events.rs`, `replay.rs`)
  - the `World` and `Engine` structs in `core/src/world.rs:220-330` and `World::tick` at `:1566`
  - `Survival` in `survival/mod.rs:129-200`, `Creatures` in `creatures.rs:17-40`,
    `Fights` in `fights.rs:86-106`, `Growths` in `growths.rs:344`
- **Confirmed:**
  - no branch uses an ECS library;
  - the Godot bridge has 60 `#[func]` endpoints, all in `gd/src/lib.rs`;
  - `cargo` test count 571 (by `#[test]` attribute);
  - about 23 k lines in `core/src/world/**`.
- **Not run:** builds, tests, probes, and a `bevy_ecs` spike. Phase 1 should
  start with a one-day spike that measures compile time and checks
  deterministic replay with `bevy_ecs`.
