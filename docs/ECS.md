# ECS: status, where to continue, and how to add to it

**Read this before any gameplay change.** `CLAUDE.md` and `AGENTS.md` point here.

- **The direction is decided:** the game simulation moves to an ECS. The user
  chose it.
- **The design and phases:** [ECS-REWRITE-PLAN.md](ECS-REWRITE-PLAN.md). This
  file is the short operational guide to it.
- **Modding** builds on the ECS through templates. See
  [MODDING-PLAN.md](MODDING-PLAN.md), whose phases 1, 3 and 5 are replaced by
  the ECS plan.

## Status

**Keep this table current.** Every change that moves ECS work forward updates
its row in the same commit. This table is how the next agent knows where to
continue.

| Phase | State | Branch / notes |
|---|---|---|
| Decision: ECS direction | Done (user, January 2027) | |
| Decision: library | **Open.** `bevy_ecs` is recommended; the alternative is growing `h3-engine`. Ask the user before phase 1 | |
| Phase 0: reference replays, test sort, probe baseline | Not started | |
| Phase 1: `h3-world` skeleton, schedules, commands, replay | Not started. Begins with a one-day `bevy_ecs` spike (compile time, deterministic replay) | |
| Phase 2: body, camera, terrain, sandbox behind `--ecs` | Not started | |
| Phase 3: creatures and combat from templates | Not started | |
| Phase 4: items, inventory, crafting | Not started | |
| Phase 5: magic and the living tree | Not started | |
| Phase 6: saves, converter, switch-over, old world deleted | Not started | |
| Phase 7: mod API 2 on templates | Not started | |

**Next step:** phase 0. Record the reference scenario replays with
`h3-cli scenario`, and write the list that sorts the 571 Rust tests into
*behaviour* and *internals*.

## Rules until the switch-over (phase 6)

The old `World` in `core/src/world/**` still ships. Until it is deleted:

1. **Small fixes** to the old world are fine.
2. **Don't start a new gameplay feature in the old world** if its area's phase
   has started. Write it in `h3-world`. Otherwise it gets written twice.
3. If a feature must land in the old world first, make it easy to port:
   - keep its per-entity state in **one** `BTreeMap<Entity, YourStruct>`, not
     several fields;
   - don't branch on content ids (`"piece_wood"`, `KIND_SPIDER`); read a
     property instead;
   - add a row to the porting table at the end of this file.
4. Don't add another entity framework, or another store beside
   `h3_engine::entities::Store`.

## How to add ECS elements

This applies once `h3-world` exists (phase 1). Until the library decision,
the examples use `bevy_ecs` names. If the user picks otherwise, update this
section in the same change.

### Where things go

```
crates/h3-world/src/
  components/<area>.rs   components, one file per area (body, creature, item, magic, status)
  resources/<name>.rs    resources (terrain, growths, homes, clock, rng…)
  systems/<set>/<name>.rs one system per file, in the set it runs in
  schedule.rs            the set order and every system's registration
  templates.rs           content template → spawn
  save/                  component codecs and the file format
  extract.rs             FrameSnapshot for the Godot bridge
```

### A component

A component is data only, with no logic. Use one when the data belongs to an
entity. Keep the data in a resource if it is per region, per chunk or global.

1. **Define it:** `#[derive(Component, Reflect, Clone, Debug)]` in
   `components/<area>.rs`.
2. **Register it in `components::register`** with:
   - its **stable key** (`"base:bite"`). Never rename a key; add an alias
     instead.
   - a **save codec and version**, *or* `transient`. Transient components are
     caches and state rebuilt after a load.
   - a **content deserialiser**, if templates may set it.
3. **Timed states** such as statuses are components with an `until` tick. A
   status system removes them when they expire. Don't keep a map of them.
4. **Tests:** a save round trip, if it is saved, and a template load, if
   content sets it.

### A system

1. Write one function in `systems/<set>/<name>.rs`. The sets are `Input`,
   `Commands`, `Activation`, `Minds`, `Movement`, `Combat`, `Magic`,
   `Survival`, `Cleanup`, and `Extract` in the frame schedule.
2. Register it in `schedule.rs`, **ordered explicitly** against the systems
   whose results it reads or writes (`.after(…)`). Never leave an order to
   chance.
3. **Keep it deterministic:**
   - Where order can change the result (RNG, damage, spawns, Luau calls,
     anything that writes shared state), iterate with
     `iter_sorted()` by `StableId`.
   - Take randomness from `hash_n(seed, [stable_id, tick, purpose])`. Never
     `rand`, never shared RNG state.
   - Use only `Clock` and tick counts. No wall-clock time.
4. **Never name content in a system.** A system reads a component or property:
   `Bite.damage`, `Tool::Melee`. It never checks `template == "base:spider"`.
5. **Tests:** a unit test on a small world built in the test, plus the phase's
   acceptance tests and replays.

### A resource

Use a resource for state that is global, per region or per chunk: terrain,
growths, homes, currents, places, input. Register it in `schedule.rs`. If it
is saved, give it a key and a codec as for a component.

### A template (a new kind of thing)

- **No Rust:** add a definition to `content/base/` that lists components and
  parameters:
  `{"id":"spider","components":{"Walker":{"rig":"base:spider"},"Bite":{…}}}`.
- **If the thing needs behaviour no component has:**
  - add a component and a system for it in Rust; or
  - for mods, use a Luau hook (`on_think`, `on_hit`, `on_hurt`, `on_cast`,
    `on_use`) with its data in `ScriptState`.

### The Godot side

Godot only reads `FrameSnapshot` (through `extract.rs`) and sends commands.
If the front end needs to show something new, add it to the snapshot in
`Extract`. Don't read the ECS from `gd/src` directly.

### Checks before committing ECS work

- `cargo test --release --workspace`
- The phase's reference replays (see the plan). Any fingerprint change must be
  explained in the commit message.
- `cargo run --release -p h3-cli -- probe all` when the change touches
  movement, creatures or terrain.
- The GitNexus impact and detect-changes steps from `CLAUDE.md`.
- Update the **Status** table above.

## Porting table

Per-entity state in the old world and the component it becomes. When the
component exists in `h3-world`, put its file in the last column.

| Old location | Becomes | Done in |
|---|---|---|
| `Store` pos / vel / health / kind / active | `Pos`, `Vel`, `Health`, `Template`, `Active` | |
| `creatures.rs` `walkers`, `lift`, `waiting` | `Walker`, `Lift`, `WaitingForGround` | |
| `minds.rs` `orders`, memory | `Mind`, `Order`, `ScriptState` | |
| `fights.rs` `next_bite`, `wild` | `BiteCooldown`, `Wild` | |
| `survival/mod.rs` `tied`, `shoved`, `keen`, `gliding` | `Tied`, `Shoved`, `Keen`, `Gliding` | |
| `items.rs` `lying` | `Lying`, `Stack` | |
| `Survival.wands`, `Web` | `Wand`, `Web`, `Charge`, `HeldBy` | |
| `Fights.bolts`, `flashes`; `Survival.lit`, `strands`, `bursts` | projectile, light and visual entities with `Lifetime` | |
| `World.bridges`, `bridge_caps` | `Bridge`, `Capsule` entities | |
| `Survival.stations` | `Station` entities | |
