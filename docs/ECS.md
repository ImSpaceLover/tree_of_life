# ECS: status, where to continue, and how to add to it

**Read this before any gameplay, save, content or mod change.** `CLAUDE.md` and
`AGENTS.md` point here.

- **Branch:** all ECS work happens on **`ecs`**. If you are on another branch,
  switch to `ecs` (`git fetch origin ecs && git checkout ecs`) unless the user
  says otherwise. `main` gets hotfixes only, and each hotfix is merged into
  `ecs` right away.
- **Decided with the user (January 2027):**
  - the game simulation moves to **our own ECS inside `h3-engine`** (not
    `bevy_ecs`);
  - it is migrated **in place** on `ecs`;
  - the **base game is pack `base`**, with data in `content/base/`.
- **Design and phases:** [ECS-REWRITE-PLAN.md](ECS-REWRITE-PLAN.md).
- **Modding:** [MODDING-PLAN.md](MODDING-PLAN.md) and [MODS.md](MODS.md).

## Status

**Keep this table current.** Every change that moves this work forward updates
its row in the same commit. The next agent continues from the first row that
isn't done.

| Phase | State | Notes |
|---|---|---|
| Decisions: library, approach, base pack, branch | Done | See the plan's decision table |
| 0. Reference replays, test sort, probe baseline, API 1 gaps | **Next** | Start with the reference replays |
| 1. ECS core in `h3-engine/src/ecs/`, `Store` columns as components, `World::tick` as a schedule | Not started | Exit: tests and replays unchanged bit for bit |
| 2. `h3-content`, the `base` pack, tables into `content/base/` | Not started | One table per commit, each with a parity test |
| 3. Entity state to components, content ids out of systems | Not started | Creatures → combat → items → magic → survival |
| 4. New save format and converter | Not started | |
| 5. Presentation from content, terrain content, mod API 2 | Not started | |

## Working rules on `ecs`

1. **End every phase green and playable:**
   - `cargo test --release --workspace`
   - the reference replays
   - `tools/smoke.sh`

   Inside a phase, keep each commit building.
2. **Refactors keep behaviour.** If a replay fingerprint changes, either fix
   it or say in the commit why the change is intended, and record the new
   fingerprint.
3. **Systems never name content.** No `"piece_wood"`, `KIND_SPIDER` or
   `Spell::Bolt` in system code. Read a component or property instead. During
   phase 3, remove such branches as you port each feature.
4. **Don't add another entity framework or ECS crate.** Extend
   `h3-engine/src/ecs/`.
5. **New content goes in `content/base/`** once its table has moved there
   (phase 2). Before that, add it to the Rust table and note it in the phase
   2 row.
6. When the user revises a decision here, update this file and the plan in
   the same commit.

## How to add ECS elements

Phase 1 defines the exact API. Until then these are the rules it must
satisfy. When phase 1 lands, replace this paragraph with the real signatures
and one short example each.

### Where things go

```
crates/h3-engine/src/ecs/     the ECS core: storage, joins, resources, schedule, save codecs
crates/h3-content/            content registry, keys and ids, pack loading, templates
content/base/                 the base pack: JSON definitions, Luau behaviour
core/src/world/components/    gameplay components, one file per area
core/src/world/systems/       gameplay systems, one file per system, grouped by set
core/src/world/schedule.rs    the system order, in one list
core/src/world/extract.rs     FrameSnapshot for the Godot bridge
```

### A component

A component is data only, with no logic. Use one when the data belongs to an
entity. Keep the data in a resource if it is per region, per chunk or global.

1. Define the struct in `core/src/world/components/<area>.rs`.
2. Register it:
   - a **stable key** such as `"base:bite"`. Never rename it; add an alias.
   - a **save codec and version**, or mark it **transient** if it is rebuilt
     after loading.
   - a **content reader**, if templates may set it.
3. **Timed states** such as statuses are components with an `until` tick.
   The status system removes them when they expire. Don't keep a map of them.
4. **Tests:** a save round trip if it is saved, and a template load if content
   sets it. The lifetime test picks up new components automatically.

### A system

1. Write one function in `core/src/world/systems/<set>/<name>.rs`. The sets
   are commands, activation, minds, movement, combat, magic, survival and
   cleanup, plus extract in the frame schedule.
2. Add it to the list in `schedule.rs`, at the place its inputs are ready. The
   order is explicit, and a test prints it and checks it.
3. **Keep it deterministic:**
   - Iterate in the store's `Entity` order.
   - Take randomness from `hash_n(seed, [entity or region, tick, purpose])`.
   - Use only the tick clock. No wall-clock time, no `rand`.
4. **Tests:** a unit test on a small world built in the test, plus the replays.

### A resource

Use a resource for global, region or chunk state: terrain, growths, homes,
currents, places, input, content. Register it. If it is saved, give it a key
and a codec as for a component.

### Content: a new creature, item, spell, growth…

1. Add a definition to the right file in `content/base/`. Give it a key
   `base:<name>`; keys are never renamed once released.
2. If it is spawned as an entity, it is a **template**: list its components and
   parameters. Look at an existing template of the same kind first.
3. Add any Luau behaviour under `content/base/`, and any model or icon as the
   art direction in `CLAUDE.md` requires.
4. Add a test that loads it, and one that exercises it where it has behaviour.
5. **If no component covers the behaviour,** add a component and a system in
   Rust (see above), then use it from the template. Mods get it too.

### The Godot side

Godot only reads `FrameSnapshot` and sends commands. To show something new,
add it to the snapshot in `extract.rs`. Don't reach into the ECS from `gd/src`.

### Before committing

- `cargo test --release --workspace`, plus the reference replays once phase 0
  has recorded them.
- `cargo run --release -p h3-cli -- probe all` if movement, creatures or
  terrain changed.
- The GitNexus impact and detect-changes steps from `CLAUDE.md`.
- Update the **Status** table and the porting table below.

## Porting table

Per-entity state in the old code and the component it becomes. When a row is
done, put the component's file in the last column.

| Old location | Becomes | Done in |
|---|---|---|
| `Store` pos / vel / health / kind / active | `Pos`, `Vel`, `Health`, `Template`, `Active` | |
| `creatures.rs` `walkers`, `lift`, `waiting` | `Walker`, `Lift`, `WaitingForGround` | |
| `minds.rs` `orders`, memory | `Order`, `ScriptState` | |
| `fights.rs` `next_bite`, `wild` | `BiteCooldown`, `Wild` | |
| `survival/mod.rs` `tied`, `shoved`, `keen`, `gliding` | `Tied`, `Shoved`, `Keen`, `Gliding` | |
| `items.rs` `lying` | `Lying`, `Stack` | |
| `Survival.wands`, `Web` | `Wand`, `Web`, `Charge`, `HeldBy` | |
| `Fights.bolts`, `flashes`; `Survival.lit`, `strands`, `bursts` | projectile, light and visual entities with `Lifetime` | |
| `World.bridges`, `bridge_caps` | `Bridge`, `Capsule` entities | |
| `Survival.stations` | `Station` entities | |

## Content table

Rust statics and where they go in the `base` pack (phase 2). When a row is
done, put the data file in the last column.

| Static | Goes to | Done in |
|---|---|---|
| `goods::GOODS`, `RECIPES`, `CHARMS` | `content/base/items.json`, `recipes.json`, `charms.json` | |
| `web::KINDS`, `Knot`, `EXTRA_GRAFTS`, `Modifier` numbers | `content/base/wands.json`, `knots.json`, `modifiers.json` | |
| `StationKind` | `content/base/stations.json` | |
| `kinds::KINDS`, `content/creatures/*.luau` | `content/base/species/*.json` + `.luau` | |
| `h3-sim` `walker/gaits.rs` | `content/base/rigs/*.json` | |
| `growths::PREFABS`, `MODELS` | `content/base/growths.json` | |
| `wand::Spell` table, `content/spells/*.luau` | `content/base/spells/` (phase 3, magic) | |
| `h3-terrain` `materials::ALL`, tree kinds | `content/base/materials.json`, `trees/` (phase 5) | |
