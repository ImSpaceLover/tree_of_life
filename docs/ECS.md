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
  - the **base game is pack `base`**, with data in `content/base/`;
  - **trees are one structure type among several** (spheres, sponges,
    brain-like forms, Platonic solids…), defined as content. Gameplay reads the
    terrain only through a surface query, never through chains (track S in
    the plan);
  - **generation is hierarchical and can be queried deterministically:** coarse
    levels decide fine ones. Distant terrain is drawn from summaries, for a
    practically unlimited view distance (track S).
- **Design and phases:** [ECS-REWRITE-PLAN.md](ECS-REWRITE-PLAN.md).
- **Modding:** [MODDING-PLAN.md](MODDING-PLAN.md) and [MODS.md](MODS.md).
- **Which tasks you may take:** see [Who can do what](#who-can-do-what).

## Status

**Keep this table current.** Every change that moves this work forward updates
its row in the same commit, and ticks the task in the plan. The tasks, with
their level (L1–L4) and agent class (A–C), are in
[the plan](ECS-REWRITE-PLAN.md#phases-and-tasks).

| Phase | State | Tasks | Levels | Classes |
|---|---|---|---|---|
| Decisions: library, approach, base pack, branch | Done | | | |
| 0. Groundwork | **Next** | 0.1–0.9 | L1–L3 | A, B, C |
| 1. ECS core | Not started | 1.1–1.3 | L2–L4 | B, C |
| 2. Content registry and `base` pack | Not started | 2.1–2.9 | L1–L4 | A, B, C |
| 3. Components and content ids out of systems | Not started | 3.1–3.10 | L1–L4 | A, B, C |
| 4. Saves | Not started | 4.1–4.4 | L1–L4 | A, B, C |
| 5. Presentation, terrain content, mod API 2 | Not started | 5.1–5.6 | L1–L4 | A, B, C |
| S. Structures (trees as one type) | Not started. S.1 can start now; S.2 and S.3 before phase 3 | S.1–S.22 | L1–L4 | A, B, C |

**Open now, by class.** Update this list whenever a task finishes.

- **C:** 0.1 (scenario language, on the critical path), 0.8 (content header in saves), S.1 (structure spec) and S.16 (generation hierarchy), both with the user
- **B:** 0.4 (sort the tests), 0.7 (keep unknown item stacks), 0.9 (`mod_smoke` in CI)
- **A:** 0.5 (probe baseline), 0.6 (`h3-cli mod validate`)

## Who can do what

Every task in [the plan](ECS-REWRITE-PLAN.md#phases-and-tasks) has a
difficulty level and an agent class.

### Levels

| Level | Meaning | Typical task |
|---|---|---|
| **L1 Routine** | One or two files. Copies an existing example. A test or parity check proves it right or wrong | Move a table whose neighbour has already moved. Add a codec and its round-trip test. Add a creature from an existing template |
| **L2 Pattern** | Several files. Follows an API and an example that exist. Needs to understand one feature's flow | Port one feature onto components after the first feature has been ported. A CI job. A rig or growth table move |
| **L3 Cross-cutting** | Large files, several features, or places where determinism, replays or saves can break without a test noticing | Port creatures or combat. The save converter. The asset resolver |
| **L4 Design** | Sets an API, format or pattern that later tasks copy. Has open choices, and the user reviews the result | The ECS core. The content registry. Spell effect primitives. The save format |

### Agent classes

| Class | Who | Takes |
|---|---|---|
| **A** | A local model in a tool-using coding agent (Aider, OpenHands and similar), about 14–32B class, with a context window of 32k or more | L1 tasks, and tasks marked A–B when the user assigns them |
| **B** | A strong local model (about 70B class or a large coding model, 128k context), or a mid-tier cloud agent | L1 and L2 |
| **C** | A frontier cloud agent (Claude Code or Codex on a top model) or a person | Any level. L4 and pattern-setting tasks always need the user's review |

These size classes are rough guides for early 2027 models. What matters is
whether the agent passes the "done when" check without help. If class A
agents keep failing a task, raise it to B in the plan.

### Rules for every agent

1. **Check the task's class before starting.** If it is above yours, don't
   start. Tell the user which task is next and which class it needs. If you
   can't tell what class you are, ask the user.
2. **Check the "Needs" column.** A task whose needs aren't done is harder than
   its level says. Don't take it.
3. **Done means the "Done when" check passes.** Run it, show its output, then
   tick the task in the plan and update the status table below in the same
   commit. Never tick a task whose check you couldn't run. Say what you couldn't run.
4. **L3 and L4 tasks:** stop for the user's review before marking them done.
5. If a task turns out harder than its level, stop and say so, and suggest a
   new level for the plan. Don't push through with workarounds: no `RefCell`
   everywhere, no cloning to escape the borrow checker, no skipped tests.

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
