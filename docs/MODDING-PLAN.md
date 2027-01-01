# Plan: separate systems from content, and make the game moddable

Written 1 January 2027 after a read-through of the code. **Baseline:** branch
`codex/mod-support` (HEAD `636f711`), the newest branch. It adds mod packs on top
of `main` (`e25e838`). Nothing here is built yet. This is a plan, not a record.

**Superseded in part:** the game moves to our own ECS with the base game as the
pack `base`, on the branch `ecs` ([ECS-REWRITE-PLAN.md](ECS-REWRITE-PLAN.md),
status in [ECS.md](ECS.md)). Phases 1–3 and 5 below happen as part of that
work. Phase 4 comes with phase 3 there, and phases 6–8 with phase 5. Phase 0
still holds: its save and tooling items are that plan's phase 0, and the rest
can land on `ecs` at any time. The findings and the content-id table below still hold.

## Where we are

`codex/mod-support` adds **mod API 1**: JSON manifests in `user://mods/<pack>/`
([docs/MODS.md](MODS.md), [`core/src/world/mods.rs`](../core/src/world/mods.rs)).
A pack can:

- add items, recipes, spells, species and sounds;
- change mana costs, creature damage, toughness and scripts.

This is a good start. It settles pack ids, `pack:id` names, dependency order,
asset path checks, all-or-nothing loading and separate save folders per mod set.

But it **puts mods on top of the built-in tables instead of replacing them.**
The content is still Rust code, and each system still names specific content:

| Area | Where the content lives today | What API 1 cannot do |
|---|---|---|
| Items, recipes | `static GOODS` (53), `RECIPES` (30), `CHARMS` (5) in `survival/goods.rs` | New models or icons; charms, wands or stations; change or remove a built-in recipe |
| Spells | `enum Spell` (10) + `Added(GraftIndex)`; effects in one `match` in `wand.rs:549-625`; numbers repeated in `pulse.rs`, `magic.rs`, `currents.rs`, `loom.gd` | New effects. Every mod spell copies a built-in and can only scale it |
| Wand web | `enum Modifier` (6), `enum Knot` (7), `web::KINDS` (3 wands), `EXTRA_GRAFTS` | New modifiers, knots or wands |
| Species | `static KINDS: [Kind; 7]`; `gait: fn() -> Gait` pointers to `h3-sim/walker/gaits.rs`; scripts embedded with `include_str!` | New skeletons, models, sounds or attacks. A mod species looks, moves and sounds like its base |
| Habitats | `Limbs::home()` cascade in `homes.rs:113-160` | Conditions for mod species. `Registry::tenant` is one flat roll before the cascade, whatever the light, currents or branch size |
| Growths | `prefabs!` macro (29, `u8` ids), `MODELS[36]`, probabilities as code in `grow()` / `nursery()` / `litter()` | Everything |
| Terrain | `materials::ALL: [Material; 6]`, `Tally = [u64; 6]`; tree kinds, fruits, mushrooms and finds in `h3-terrain` | Everything |
| Presentation | `res://models/...` built from names in `gd/src`; `sound.gd` preload tables; `FEEDS`, `WANDS`, `HUES`, `VIEWS`, loom stat and rule tables in GDScript; shader palettes | New `.glb`, PNG or shaders. Sounds can only replace existing keys |
| Text | About 217 English literals inline in `godot/ui/*.gd`; uppercase-only bitmap font | Translation |

Four pieces of structure limit everything else:

1. **One global registry per process.** `mods::ACTIVE` is a `OnceLock`. Strings
   are made `&'static` with `Box::leak`. Packs can't be reloaded, set per world or
   kept apart in tests.
2. **Lookups check the mods first, then the built-ins.** `all_goods()`,
   `Kind::all()`, `Spell::about()` and `Spell::of_graft()` each ask the mod
   registry before the static table. That works for a few tables. It won't scale
   to all of them.
3. **Saves are only partly keyed by name.** Items, knots, stations and
   materials are saved by string. Entities are saved by numeric `kind`, which is
   why mod authors must pick a number by hand. Growth cuts are saved by
   generation-order `u8` patch index, so changing a growth table moves saved cuts
   onto other growths. Home tenants aren't saved, so adding a species moves them.
   The save holds no list of the content it was made with. Unknown items are
   silently dropped.
4. **Code branches on content ids**, for example:
   - `"piece_wood"` in hand means melee (`survival/mod.rs:337`);
   - the `"ash_wand"` recipe upgrades a `"twig_wand"` (`:692`);
   - `SPLINTER` drops a wand (`wand.rs:691`);
   - only TWIG, STUCK and GLOWCAP can be picked up by hand (`survival/mod.rs:594`);
   - a weaver's home changes the growths around it (`growths.rs:868`);
   - spawn-site scoring asks for named species (`start.rs:200`);
   - `boons()` matches charm ids (`goods.rs:666`);
   - `StationKind` is an enum.

## Goal and principles

**The base game is pack `base`, loaded through the same path as any mod.** When
every table the game uses comes through the loader, systems and content are
separate by construction. Mod authors then get the same power the base game has.

- **Systems own mechanics, content owns numbers and names.** A system reads
  definitions and properties, and never names a definition. Content-specific
  behaviour becomes a property, a tag or a script hook.
- **Strings on disk, dense indices in memory.** Saves and manifests use
  `pack:name` keys. At load time each key gets a `u32`, so hot paths never
  compare strings.
- **One immutable content snapshot per world.** It is built at load time,
  shared with `Arc`, and hashed. It replaces the process-global `OnceLock`.
- **Unmodded worlds stay bit-identical.** Tree generators v2 and v3, `golden.rs`
  and the survival tests must pass unchanged at every step. A *parity test*
  proves each table moved to data equals the static table it replaces, before
  the static is deleted.
- **API 1 keeps working.** It is translated into the new schema. `grove` stays
  in the test suite.
- **No native code or GDScript from packs.** Behaviour comes from Luau in the
  existing sandbox. Assets are data files that pass a validator.

## Phases

Each phase can ship on its own and leaves the game playable. Phase 0 can start
now. Phases 1–3 are the core of the separation. Phases 4–8 widen what mods can
do and can be reordered by priority.

### Phase 0: finish API 1 (small, do first)

Fix what the current branch leaves open, before more depends on it.

- [ ] **Save the content set in the save.** Write a header block listing packs,
      versions and a content hash, beside survival VERSION 14. On load, show
      what is missing instead of silently dropping unknown items.
- [ ] **Make the save-profile hash cover everything that changes play.**
      Today's signature (`gd/src/lib.rs:525`) leaves out mana, creature and
      sound overrides and file contents. Hash the normalised registry instead.
- [ ] **Keep unknown item stacks** as placeholders that survive a save and
      reload (id plus count), instead of dropping them in `read_stack`.
- [ ] **Place mod species by habitat conditions.** Give `species` an optional
      `habitat` with the same conditions the cascade uses (light, distance to a
      current, branch radius, facing). Evaluate it inside the cascade, instead of
      the flat roll in `Registry::tenant`.
- [ ] **Sound fallback chains.** Look up `attack/grove:briar_spider`, then
      `attack/spider`. Let packs *add* cue keys, not only replace them
      (`sound.gd:139`).
- [ ] **Take spell stats and modifier rules for the loom from Rust.** Add one
      bridge call that returns a line's computed numbers. Delete the
      duplicated tables in `loom.gd:336-358` and `:461-476`.
- [ ] **`h3-cli mod validate <dir>`.** Run `mods::load` on a folder and print
      the errors. Also let `scenario run --mods <dir>` run scenarios with packs
      installed.
- [ ] Run `godot/tests/mod_smoke.gd` in CI with `grove` in a temporary user
      directory.

### Phase 1: the content registry

Add the structure everything else moves into. It holds no new content yet.

- [ ] Add a `Content` type (a new crate `h3-content`, or `core/src/content/`)
      with one typed registry per kind of definition: items, recipes,
      charms, stations, spells, modifiers, knots, wands, species, rigs,
      habitats, growths, materials, sounds, models, strings.
- [ ] Define `Key` (`pack:name`, interned) and `Id<T>(u32)` (a dense index for
      each registry). Replace the `&'static str` fields in `Good`, `Recipe`,
      `Kind` and `About` with `Id`s. Delete `intern` / `Box::leak`.
- [ ] Load into a **staging** registry and check cross-references. Freeze it into
      `Arc<Content>` with a stable hash: packs in order, then each
      definition's normalised form.
- [ ] `World` owns an `Arc<Content>`. While the code moves over, a
      `content::current()` shim gives old callers the same snapshot, so the
      `OnceLock` can go table by table.
- [ ] **Overrides and removal.** A pack can `patch` any field of an existing
      key or `remove` it, with conflicts detected as today. API 1's `mana` and
      `creatures` become patches.
- [ ] Translate API 1 manifests into the new schema. `grove` must load the same.

### Phase 2: move the built-in tables into `content/base/`

Move one table at a time, in order of risk. Each move is one change with its
parity test.

1. [ ] Items, recipes, charms → `content/base/items.json`, `recipes.json`.
2. [ ] Wand kinds, knots, `EXTRA_GRAFTS`, modifier numbers, stations.
3. [ ] Species stats (toughness, bite, shot, loot, wild weight) and script paths.
4. [ ] Growth prefabs and their models (`PREFABS`, `MODELS`).
5. [ ] Habitat rules (after phase 3 turns them into data).
6. [ ] Terrain materials (after phase 7 turns `Tally` into a `Vec`).

- Extend `core/build.rs`, which already embeds `content/spells`, to embed
  `content/base/**`. The Windows build then needs no loose files.
  `content/creatures` hot reload keeps working in development.
- One format: **JSON for definitions, Luau for behaviour.** nanoserde is
  already in use, and `h3_script::read_data` stays for the existing digging
  spells until they move.
- Keep the existing consistency tests as validators that run on every load,
  not only in `cargo test`. Examples: every recipe input can be obtained
  (`goods.rs:728`), and every model file exists.

### Phase 3: remove content ids from systems

Replace each branch on a content id with a property or tag, so a system never
names a definition. One change per row. Each row is a behaviour-preserving
refactor with its existing test.

| Today | Becomes |
|---|---|
| `"piece_wood"` in hand means melee; Construct pays `piece_wood` | Item `tool: { melee: … }`; spell parameter `cost: { item, count }` |
| `ash_wand` recipe upgrades `twig_wand` in place | Recipe `upgrades: "base:twig_wand"` |
| Starting `twig_wand`, the wake-up `GROUP` (`start.rs:341`) | A `start` definition: kit, nearby props |
| `SPLINTER` drops a wand (`WAND_LATER`) | Growth `drops: [{ item, chance }]` |
| Only TWIG, STUCK, GLOWCAP can be picked up by hand; GLOWCAP gather sound and light | Prefab flags `by_hand`, `light`, `gather_sound` |
| Weaver homes add shells, cocoons and litter | Habitat `decor: [{ growth, share }]` on the species |
| Spawn-site scoring asks for named species | Species tags (`start_neighbour`) |
| `boons()` matches charm ids | Charm `boon: { stat, strength }` over a closed set of stats |
| `StationKind {Grafting, Loom}`; recipe `At` | Station definitions; recipes name a station key |
| `Limbs::home()` cascade | Habitat rules: condition, weight, ordered list, in data |
| Durations repeated in `pulse.rs`, `magic.rs`, `currents.rs` | Read from the spell definition |
| Console usage lists "spider \| centipede \| beetle" | Generated from the registry |

After this phase, a test greps `core/src/world/**` for quoted content ids and
`KIND_*` constants outside the `content` loader and save-migration code, and
fails on new ones.

### Phase 4: spells built from effects

- [ ] Split `cast_spell`'s `match` into **effect primitives** with parameters:
      projectile, field (radius, life, pulls or holds), light, impulse, construct
      (bridge), sever (cut), sail (current). A spell definition is a primitive
      plus parameters, mana, `has_power` and presentation (colour, sound
      cue, model, field shape).
- [ ] `Spell` becomes `Id<SpellDef>`. `GraftIndex`, `effect()` and the
      `unreachable!` arm go away. Saves already use graft names.
- [ ] Modifiers become data: multipliers for each number a primitive reads, and
      which primitives they apply to. This is the rule table `loom.gd` keeps today.
- [ ] Optional Luau hooks `on_hit` and `on_cast` for effects the primitives don't
      cover. They run with the same budget and clamps as creature minds.
- [ ] Digging spells (`content/spells/*.luau`) join the same registry. Take
      `FIRST="gnaw"` from the `start` definition.

### Phase 5: species, rigs and habitats

- [ ] **Rigs as data.** `Gait` is already a data struct. Move the seven
      constructors in `walker/gaits.rs` into `content/base/rigs/*.json` and
      replace `gait: fn() -> Gait` with `rig: Id<Rig>`. A rig also names its
      model, bone names (`rig.gd:53-77`), clips and wing loop.
- [ ] A species names its own rig, model, sound set, bite, shot and mind script.
      `base` becomes an inherit-from-key shortcut, not a requirement.
      `Kind::template()` goes away.
- [ ] **Entities are saved by key.** `h3-engine/save.rs` FORMAT 4 writes a
      table of kind keys and stores indices into it, with a migration from the
      fixed numbers (2–9 map to `base:spider`…). Mod authors no longer pick a
      `kind` number. API 1 numbers are still accepted and mapped once.
- [ ] Widen the mind API only as needed (events such as `on_hurt` and
      `on_home`), and keep the sandbox in `h3-script` as it is.

### Phase 6: assets and presentation

- [ ] **Asset resolver.** Presentation names a `Key`, never a path.
      `gd/src` asks Rust for a resolved asset (`res://…` for `base`, an absolute
      path in a pack otherwise). Replace the `format!("res://models/…")` sites
      (`gd/src/creatures.rs:29`, `items.rs:216`, `slice.rs:121`, `models.rs`) and
      `sheet.gd:58`.
- [ ] **Load from packs at run time:** `.glb` with `GLTFDocument`, PNG with
      `Image.load_from_file`, WAV as today. Keep the 16 MiB limit. Add
      checks on vertex, bone and texture size. glTF from packs is untrusted input.
- [ ] **Write down the model contract** now kept only by the generators in
      `tools/slice/*.py`: the `painted` material, the `made_of` / `pith`
      metadata, bone names. Check it in `mod validate`. Base models keep
      following [the art direction](VISUAL-STYLE.md) (pixel textures with
      nearest sampling, low-poly silhouettes), and `mod validate` warns about
      filtered or oversized textures.
- [ ] **Generate `sound.gd`'s tables from the sound registry** instead of
      `preload` constants, with the fallback chain from phase 0.
- [ ] **Take the GDScript content lists from the bridge:** `FEEDS`
      (`living.gd:13`), `WANDS` (`wick.gd:14`), `HUES` and the field shape
      (`threads.gd:108-130`), `VIEWS` (`stage.gd:12`), station names.
- [ ] **Shader palettes.** Move the material colours and the `made_of` grain
      selection into uniform arrays filled from the material registry, with a
      fixed maximum such as 32 materials. Keep per-biome palettes as data.
- [ ] **Strings.** Each pack supplies `strings/<locale>.json`. UI literals
      become keys (`tr()`). The bitmap font in `pixels.gd` needs more glyphs
      before any non-ASCII locale. English stays the only shipped locale until then.

### Phase 7: world generation and terrain

**Replaced** by track S in [ECS-REWRITE-PLAN.md](ECS-REWRITE-PLAN.md): trees
become one structure type among several. The notes below are kept for
background.

This phase carries the most risk and is the least needed for typical mods, so
it comes last.

- [ ] **Split `h3-terrain`** into an engine (field, voxel, bake, edits, islands,
      stream, LOD, mesh) and `h3-worldgen` (tree/*, finds, fruits, mushrooms,
      shine, bark). The engine takes a generator trait object.
- [ ] **Materials as a registry:** `Tally` becomes a `Vec` indexed by
      `Id<Material>`, and the 24 `materials::` call sites in core and gd read
      hardness, colour and drops from definitions. Saves already use material names.
- [ ] **Tree generator v4 reads tree kinds from data** (`FOREST`,
      `OLD_GROWTH`, …, finds shares, fruit tables). Its output depends on the
      kind definitions, so their hash joins `GEN_VERSION` in the save. v2 and v3
      stay frozen for existing worlds.
- [ ] **Growth placement rules as data** (probability, size range, conditions),
      under the same hash.
- [ ] **Stable growth-cut keys.** Save cuts by spot, prefab key and a local
      hash instead of the generation-order `u8` index. Then adding a growth
      doesn't move saved cuts.

### Phase 8: per-world content, tools and docs

- [ ] **Per-world content.** The menu builds a `Content` when a world loads, so
      enabling or disabling packs no longer needs a restart. Worlds remember their
      pack set. Loading a world with missing packs offers "load anyway"
      (placeholders keep the data) or "cancel". `user://mod_worlds/<hash>`
      folders can then become optional.
- [ ] **Per-pack migrations:** `renames: { old: new }` and removed ids, applied
      on load, like `graft_name` does for the base game.
- [ ] **Tools:**
      - `h3-cli content dump` writes the merged registry, as a reference for
        authors.
      - `h3-cli mod new <id>` creates a pack skeleton.
      - A JSON Schema generated from the Rust types gives editor completion.
- [ ] **API 2 docs** in `docs/MODS.md`: every definition type, properties, tags,
      hooks, the asset contract and the save rules. Add examples: a new species
      with its own model and habitat, a new spell effect, and a translation pack.

## Risks

- **Determinism.** Habitat and growth order, spawn rolls and tree generation
  feed saves and golden tests. Any table moved to data must keep the iteration
  order and the RNG draws. The parity tests and `golden.rs` guard this.
  Content-dependent generation (phase 7) is hashed and versioned, never changed
  in place.
- **Performance.** Content lookups are in hot paths (creature ticks, recipe
  checks, the loom). Dense `Id` indexing must replace every linear `find` over
  strings. The `h3-cli probe all` numbers before and after each phase are the
  check.
- **Security.** Luau stays sandboxed (no `require`, 16 MiB, instruction budget).
  glTF and PNG parsing in Godot sees untrusted files, so keep size limits, path
  canonicalisation (as `mods::asset` does) and the "install only trusted
  mods" warning.
- **Scope creep.** Phases 4–7 each double what mods can do. Ship phases 0–3
  first. They separate systems from content even with no new mod features.

## Questions for the user

1. Should `codex/mod-support` merge as it is, and this plan build on top? Or
   should API 1 be reshaped by phase 1 before release?
2. JSON for definitions, or Luau data tables for everything (one language,
   comments allowed)?
3. Keep separate `mod_worlds` folders long-term, or move to one folder with a
   pack list in each save (phase 8)?
4. Should mod content be held to the art direction (validator errors), or only
   warned?
5. Priority among phases 4–7: new spell effects, new creatures, new assets, or
   worldgen?

## Checks behind this plan

- Read `core/src/world/mods.rs`, `docs/MODS.md`, the `grove` example and the
  `main...codex/mod-support` diff.
- Surveyed `core/src/world/**`, `crates/*`, `gd/src` and `godot/**`. The line
  numbers above refer to `636f711`.
- Spot-checked `homes.rs:113-160`, `gd/src/lib.rs:521-540`,
  `materials.rs:14-92`, `kinds.rs:67` and `loom.gd:336-340`.
- **Not run:** the build, tests, the Godot smoke test and GitNexus impact
  queries. This change adds a document only and edits no symbols.
