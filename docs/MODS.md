# Tree of Life mods, API 1

Install trusted packs under the game's user data folder. Each pack gets its own directory. Restart the game after adding, changing or removing a manifest. Scripts can also refresh while playing.

- Windows — `%APPDATA%\Godot\app_userdata\Tree of Life\mods\grove\manifest.json`
- Linux — `~/.local/share/godot/app_userdata/Tree of Life/mods/grove/manifest.json` (or use XDG_DATA_HOME)
- macOS — `~/Library/Application Support/Godot/app_userdata/Tree of Life/mods/grove/manifest.json`

## Try the example

Copy [grove](../examples/mods/grove) into `mods`. A single [manifest.json](../examples/mods/grove/manifest.json) is enough. Create a Living Tree world. Collect two fern leaves and one sap. Craft Leaf tonic by hand. Use it when injured or short of mana. The pack also sets Bolt's base cost to 9, spider toughness to 1.2 and melee damage to 6.

Put an empty file named `disabled` beside a manifest to disable that pack. The loading order is dependency first and then alphabetical among ready packs. The game logs active packs and the worlds directory. An invalid pack or conflicting override disables the whole set at startup with a warning. Fix it and restart. Missing or unsupported sound cues fall back individually.

Craft Thorn from one fibre and two wood pieces. Insert it like any other graft. Its ID is `grove:thorn`. The console command `spawn grove:briar_spider` places the new species on suitable ground ahead. Its loot is the tonic.

## Adding spells and species

Both arrays are optional. IDs in definitions are local to the pack. Reference them elsewhere as `pack:id`. See [the complete example](../examples/mods/grove/manifest.json).

- `spells` creates a collectible wand graft per entry. Supply `id`, `label`, `mana` and `base` (one built-in spell graft such as `graft_bolt` or `graft_bind`). Optional `model` and `about` change the inventory presentation. Add a recipe with the same local ID in `makes` to allow crafting. Optional multipliers `power`, `range`, `duration`, `speed` and `size` default to 1 and accept 0.1 through 4. Each effect uses the same parameters as its base. The multipliers combine with wand modifiers. For instance, Thorn with Pursuit reaches 1.25 × 1.5 times the base Bolt distance. Sounds, hit logic, projectile or field presentation and status stacking follow the base.
- `species` registers up to 128 new species across packs. Supply `id`, unique integer `kind` (10000 through 999999999) and `base` (one of spider, centipede, beetle, threadling, weaver, feeder or mayfly). Keep the number stable across saves. The base supplies the skeleton, movement, attacks, sounds and default behavior. Optional `damage` changes the bite, `toughness` divides incoming damage, `loot` names a registered item, and `script` selects a pack-relative Luau behavior. Optional `wild` gives a relative weight from 0 to 10 for the existing wild spawn system. A weight of zero (default) leaves the species available through the console. Living Tree chooses modded residents deterministically by region, leaving weight 1 to its ordinary habitat choices and preserving current outlets for mayflies. Sandbox roaming uses the same weights when wild spawning is enabled.

## Worlds

The menu keeps unmodded worlds in `user://worlds`. Modded worlds use a separate `user://mod_worlds` subfolder for each ordered set of IDs, versions, item IDs and new species IDs. Switching sets or upgrading versions may make worlds disappear from the list. Restore the exact previous set to see them again. Back up saves before editing mods. Manually loading a save with missing item IDs can discard those items. The profile does not validate the contents of individual files or migrate saves.

## Authoring

A pack requires a UTF-8 JSON object with `api` 1, a unique `id` and a string `version`. Pack and local item IDs allow 1–48 lowercase ASCII letters, digits, underscores or hyphens. The pack ID `base` is reserved. Use a short version such as `1.0.0`. Up to 128 packs and 2048 added items are supported. Each manifest is limited to 512 KiB.

Optional fields are shown below.

| Field | Meaning |
| --- | --- |
| `requires` | Array of required pack IDs. Missing dependencies and cycles are rejected. |
| `items` | Array of new items with local `id`, `label`, `about`, `model` from the [base goods table](../core/src/world/survival/goods.rs), and `stack` from 1 to 9999. Optional `health` and `mana` give consumable effects. |
| `recipes` | Array of recipes. `makes` is a local item ID. `needs` maps 1–8 stackable ingredient IDs to positive integer counts. Reference added items as `pack:item` and declare external packs in `requires`. Optional `station` is `hand` or `grafting`. One recipe per output. |
| `mana` | Map of existing graft IDs to base mana costs from 0.01 to 10000. |
| `creatures` | Map of existing species names to optional `damage` (melee), `toughness` (incoming damage divisor) and `script` (relative Luau file). See [existing behaviors](../content/creatures). |
| `sounds` | Map of [sound keys](../godot/sound.gd) to relative WAV paths. Use PCM16 WAV. Loop points for ambient and flying sounds span the whole file. |

Two packs cannot override the same graft, creature or sound. Asset files must stay within the pack and be at most 16 MiB. Install only mods you trust. API 1 uses existing models, movement rigs, spell mechanics and sound events. It does not load native extensions or GDScript from packs.

A small audio pack with a replacement file in its own folder can use this manifest.

```json
{"api":1,"id":"quiet","version":"1","sounds":{"click":"soft.wav"}}
```

## Verification

Run `cargo test -p h3core --test mods` for the craft, save, load and consume path and `cargo test -p h3core --lib mods::tests` for dependency, validation and path checks. For the Godot bridge, install only grove in a disposable user data directory, then run `godot --headless --path godot --script tests/mod_smoke.gd` after building the extension and importing the project.
