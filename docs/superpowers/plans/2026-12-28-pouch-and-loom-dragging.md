# Pouch and Hotbar Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A hotbar of four places for any item, wands that are items, and a pouch where items follow the mouse, stacks split and things can be dropped.

**Architecture:** The hotbar is a second container beside the pouch. One number, a *cell*, names a slot of either: 0 to 28 are pockets, 29 to 32 the places of the hotbar. So moving, dropping and eating work the same everywhere. A wand is a stack of one with a number of its own (`Stack::own`), and `Survival::wands` keeps what that wand holds. Mouse handling stays in `godot/ui/living.gd`, where one record, `_carry`, says what is held. An item stays in its cell until the button is let go.

**Tech Stack:** Rust (`crates/h3-game`, `core`, `gd` with godot-rust), GDScript, Godot as pinned by `tools/godot.sh`.

**Not here:** The loom's dragging is in the [wand web](2026-12-28-wand-web.md), which is built after this. Until then wands keep their four sockets and the loom stays as it is.

**Spec:** [docs/superpowers/specs/2026-12-28-pouch-and-loom-dragging-design.md](../specs/2026-12-28-pouch-and-loom-dragging-design.md)

## Global Constraints

- Four places, keys 1 to 4. Any item goes in any place. What is in the hotbar isn't in the pouch.
- A press selects a place, a press on the selected one frees the hand. Left and right button use what is selected.
- Only a selected wand casts, its always-on socket included. Wands refill in the hotbar, selected or not, and not in the pouch or on the ground.
- Nothing fills an empty place by itself. Pickups join the same item in the hotbar, then go to the pouch. Crafting pays from the pouch first, then from the hotbar.
- Dying leaves pouch, hotbar and wands as they were.
- A drag starts after more than 2.5 sheet pixels, as today. Less is a click, and a click never moves an item.
- Half an odd stack rounds up. One wheel step is one piece, from 1 to all.
- Esc while carrying only puts back. Closing the screen, dying or losing the window also puts back.
- What lands selects the cell it landed in. What goes back leaves the source selected.
- No Drop button, no confirmation. The grafting station, touch and gamepad are out.
- Stack limits, which spell fits where, what a station opens and how thrown items behave don't change.
- Old saves open. Save version 11, sandboxes stay at 8.
- Read `docs/VISUAL-STYLE.md` and `docs/FIRST-TREE-PLAN.md`, and look at `docs/visual/Pouch.png`, before changing the screen.
- Before editing a function run `node .gitnexus/run.cjs impact "<name>" --direction upstream --file <path> --repo .`; before each commit run `node .gitnexus/run.cjs detect-changes --scope all --repo .`. If `.gitnexus/run.cjs` is missing, run `npx -y gitnexus@latest analyze --index-only` first. `UNKNOWN` means: search the text for callers.
- Before each commit: `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, and `tools/smoke.sh` → `SMOKE OK`.

## Look and wording

This is one screen, and its only sibling is the menu (`godot/ui/menu.gd`).

- [ ] Draw with `Pixels` and `_icon`, and colours from `Pixels` or already in `living.gd`. No new art.
- [ ] The four wells stay where they are: middles at x 84.5, 110, 135.5 and 161, y 321, picture 17 wide, a wand 19. The number of the key goes below, at y 334. How many there are goes beside the picture at (+7, +6), only above 1.
- [ ] The selected place has a frame of `Pixels.GOLD` with a notch of 3 pixels above it, and its key in gold. The others have their key in `Pixels.SILK`. So the mark is a shape, not only a colour.
- [ ] Pictures (`_art`) lie above all text. Append the carried picture last, 21 wide, centred on the cursor, and put its number beside it at (+13, +6), not on it.
- [ ] The cell under the cursor that would accept the item gets the fill `405352` (today's colour for a move) and an outline in `Pixels.COOL`. One that would refuse gets neither.
- [ ] The source shows what stays in it. If nothing stays, its picture is dimmed with `Color(0.4, 0.35, 0.4)`, as an empty quick well is today.
- [ ] New words, for a person to read: "Drag items or the web / Shift: half", "Wheel: how many / Esc: put back", "Drop", "1-4: put it in the hotbar", "Put a wand in the hotbar", "You need a twig wand", "Twig wand", "Casts Sever and Light", "Ash wand", "Takes grafts".

## Review Focus

- The cell changes while you hold from it (eaten, or a pickup joins it): you hold no more than is there, and the carry ends if it empties. Task 5.
- A hand that shakes less than 2.5 pixels during a click: it selects, nothing moves. Task 5.
- Two wands dropped side by side: they stay two, each with its own spells and mana. Task 1 and 3.
- The selected item is moved away, eaten up or dropped while a button is down: nothing of it goes on, and nothing crashes. Task 3.
- Part of a stack is let go over a different item, or in a full pouch: it goes back and nothing is lost. Task 6.

---

### Task 1: Stacks with a number of their own, and a row of places

**Files:**
- Modify: `crates/h3-game/src/items.rs`, `crates/h3-game/src/container.rs`, `core/src/world/items.rs`, `core/src/world/fights.rs`, `core/src/world/saving.rs`
- Create: `core/tests/data/world-living10.sav`
- Test: `crates/h3-game/src/container.rs`, `core/src/world/items.rs`

**Interfaces, produced:**
- `pub struct Stack { pub kind: KindId, pub n: u64, pub own: u32 }`. `own` is 0 for everything that is like its like. `pub fn Stack::of(kind: KindId, n: u64) -> Stack` has `own: 0`; use it at the places that write `Stack { .. }` today
- `Container::row(slots: usize) -> Container`: slots without rings
- `Container::join(&mut self, kinds: &Kinds, kind: KindId, n: u64) -> u64`: only onto stacks of that kind with `own` 0; returns what didn't fit
- `Container::add_stack(&mut self, kinds: &Kinds, s: Stack) -> u64`: `add` for `own` 0, otherwise whole into the lowest free slot, or all of it back

- [ ] **Step 1: Keep a save of today's version.** Before changing anything, write a throwaway test with the helpers of `survival/tests.rs` that saves `branch()` with an ash wand, sockets Sever, Bolt, Light and Silk, 61 mana, 12 sap in pocket 3 and 3 mushrooms in pocket 9, keys 2 and 4 set to sap and mushroom, key 3 empty. Store the bytes as `core/tests/data/world-living10.sav` and delete the test
- [ ] **Step 2: Write the failing tests**

| Test | Assertion |
| --- | --- |
| `a_row_has_no_rings` | `Container::row(4)` has 4 slots, `rings()` 0; `put(3, ..)` is true, `put(4, ..)` false |
| `join_leaves_free_slots_alone` | A row with 95 wood (limit 100) and three free slots: `join` 10 returns 5, and three slots are still free |
| `what_has_a_number_keeps_it` | A stack with `own` 7 keeps it through `add_stack`, `shift` to a free slot and a swap. Two of them never merge |
| `nothing_is_lost_or_made` | Stays green with a kind of `most` 1 whose stacks have numbers, and no number appears twice |
| `two_with_numbers_stay_two` (`core/src/world/items.rs`) | Two such stacks come to rest 0.5 m apart, and with `MOST_AROUND` reached: both still lie there. Picked up, they keep their numbers |

- [ ] **Step 3: Run them and see them fail.** `cargo test -p h3-game` → does not compile: no field `own`
- [ ] **Step 4: Implement.** In `core`, `join_neighbour` and `join_oldest` pass over stacks with a number, and `pick_up` uses `add_stack`. Saves don't write `own` yet
- [ ] **Step 5: Run** `cargo test -p h3-game` and `cargo test -p h3core items` → all pass
- [ ] **Step 6: Commit** "Stacks can have a number of their own"

### Task 2: The hotbar holds items

**Files:**
- Modify: `core/src/world/items.rs`, `core/src/world/survival/mod.rs`, `core/src/world/survival/goods.rs`, `core/src/world/saving.rs`, `gd/src/lib.rs`, `godot/ui/living.gd` (`pick`)
- Test: `core/src/world/survival/tests.rs`

**Interfaces:**
- Consumes: Task 1
- Produces in `core::world::items`: `pub const HOTBAR: u32 = 2; pub const PLACES: usize = 4;`
- Produces in `goods`: `pub const POCKETS: u16 = 29;` and `pub fn slot_of(cell: u16) -> Option<(u32, u16)>`: `(SATCHEL, cell)` below 29, `(HOTBAR, cell - 29)` below 33, else None
- Produces in `World`, all by cell:
  - `pub fn pocket(&self, cell: usize) -> Option<(&str, u64)>`
  - `pub fn shift_pocket(&mut self, from: u16, to: u16, n: u64)`
  - `pub fn drop_pocket(&mut self, from: u16, n: u64) -> u64`, which returns how many left the cell
  - `pub fn eat_pocket(&mut self, cell: u16) -> bool`, which takes the piece from that cell
- Produces for GDScript: `shift_pocket(from: int, to: int, n: int)`, `drop_pocket(from: int, n: int) -> int`, `eat_pocket(cell: int) -> bool`. A negative number does nothing and returns 0 or false

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn part_of_a_pocket_moves_or_is_dropped() {
    let mut w = branch();
    alone(&mut w);
    give(&mut w, "piece_wood", 10);
    let from = (0..29).find(|&i| w.pocket(i) == Some(("piece_wood", 10))).unwrap() as u16;
    let free: Vec<u16> = (0..29).filter(|&i| w.pocket(i as usize).is_none()).collect();
    w.shift_pocket(from, free[0], 4);
    assert_eq!(w.pocket(from as usize), Some(("piece_wood", 6)));
    assert_eq!(w.pocket(free[0] as usize), Some(("piece_wood", 4)));
    give(&mut w, "silk", 1);
    let silk = (0..29).find(|&i| w.pocket(i).is_some_and(|p| p.0 == "silk")).unwrap() as u16;
    w.shift_pocket(from, silk, 2);
    assert_eq!(w.pocket(from as usize), Some(("piece_wood", 6)), "no part of a swap");
    let lay = w.items().count();
    assert_eq!(w.drop_pocket(from, 2), 2);
    assert_eq!((w.have("piece_wood"), w.items().count()), (8, lay + 1));
    assert_eq!(w.drop_pocket(from, 99), 4, "no more than there is");
    assert_eq!(w.drop_pocket(from, 1), 0, "nothing is left");
    let body = w.engine.body;
    w.engine.store.damage(body, 1e9);
    run(&mut w, 2);
    assert_eq!(w.drop_pocket(free[0], 1), 0, "the dead drop nothing by hand");
}

#[test]
fn the_hotbar_is_not_the_pouch() {
    let mut w = branch();
    alone(&mut w);
    give(&mut w, "sap", 5);
    let sap = (0..29).find(|&i| w.pocket(i).is_some_and(|p| p.0 == "sap")).unwrap();
    w.shift_pocket(sap as u16, 31, 5);
    assert_eq!((w.pocket(sap), w.pocket(31)), (None, Some(("sap", 5))));
    give(&mut w, "sap", 2);
    assert_eq!(w.pocket(31), Some(("sap", 7)), "it joins its like there first");
    give(&mut w, "silk", 1);
    let silk = (0..29).find(|&i| w.pocket(i).is_some_and(|p| p.0 == "silk")).unwrap();
    w.shift_pocket(silk as u16, 31, 1);
    assert_eq!((w.pocket(silk), w.pocket(31)), (Some(("sap", 7)), Some(("silk", 1))));
    give(&mut w, "silk", 1);
    w.shift_pocket(33, 0, 1);
    assert_eq!((w.have("silk"), w.pocket(31)), (2, Some(("silk", 2))));
    assert!(w.charm(31).is_none());
    let saved = w.save();
    w.load(&saved).unwrap();
    assert_eq!(w.pocket(31), Some(("silk", 2)));
}
```

  And `crafting_pays_from_the_pouch_first`: 3 wood in the pouch and 3 in the hotbar, `pay(&[("piece_wood", 4)])` leaves 0 and 2.

- [ ] **Step 2: Run them and see them fail.** `cargo test -p h3core survival` → does not compile
- [ ] **Step 3: Implement.** `live_here` adds the container `HOTBAR` as `Container::row(PLACES)` if it is missing. `have`, `pay`, `fits`, `World::give` and the room in `pick_up` count both: `fits` and `give` see the hotbar through `join` only. `drop_pocket` has the guard `shift_pocket` has and compares the cell before and after `throw_item`. In `pick`, pass `info["bag_n"][_moving]` as `n`
- [ ] **Step 4: Save it.** `VERSION` is 11. `write_stack` writes `own` as u32 after `n` when there is a living tree; `read_stack` reads it from 11 on. `read_items` makes `HOTBAR` a row of 4
- [ ] **Step 5: Run** `cargo test -p h3core` → all pass
- [ ] **Step 6: Commit** "A hotbar that holds items"

### Task 3: Wands are items, and a key selects

**Files:**
- Modify: `core/src/world/survival/{mod,wand,goods,currents,play,tests}.rs`, `core/src/world/saving.rs`, `gd/src/{lib,slice}.rs`, `godot/ui/living.gd`, `godot/ui/controls.gd`, `godot/main.gd`, `godot/tests/*_shot.gd` where they graft

**Interfaces:**
- Consumes: Task 1 and 2
- Produces in `goods::GOODS`: `twig_wand` ("Twig wand", "Casts Sever and Light") and `ash_wand` ("Ash wand", "Takes grafts"), `most` 1, models of the same names
- Produces in `survival::wand`: `pub struct Wand { pub mana: f64, pub sockets: [Option<Spell>; 4], pub(super) ready: [u64; 4] }` and `Wand::new(mana: f64) -> Wand` with Sever, none, Light, none
- Produces in `Survival`: `pub wands: BTreeMap<u32, Wand>` and `pub selected: Option<u8>`. Removed: `mana`, `ash`, `sockets`, `ready`, `quick`, `set_quick`, `eat`
- Produces in `World`:
  - `pub fn select_place(&mut self, place: u8)`: selects it, or frees the hand if it is selected
  - `pub fn held(&self) -> Option<Stack>`: what is in the selected place
  - `pub fn wand_in_use(&self) -> Option<(u16, u32)>`: cell and number of the held wand, else of the first in the hotbar. The mana well shows it, sap fills it and stations work on it
- Produces for GDScript: `select_place(place: int)`. In `living_info`: `bar: PackedStringArray` and `bar_n: PackedInt32Array` of 4, `place: int` (-1 for a free hand), `held: String`, `wand: String` (kind of the wand in use or ""). `mana`, `most_mana` and `sockets` are those of the wand in use, 0 and empty without one. Removed: `ash`, `quick`, `quick_n`

- [ ] **Step 1: Write the failing tests** in `survival/tests.rs`. `hold` puts the spell into the held wand and makes it an ash wand

| Test | Assertion |
| --- | --- |
| `you_start_with_a_wand_in_your_hand` | `pocket(29)` is one twig wand, `selected` is `Some(0)`, sockets Sever and Light, 100 mana |
| `only_what_you_hold_acts` | With place 2 selected and empty: a press cuts nothing, `perceives` and `lights` are false, no light comes from the wand tip. `toggle_steady` changes nothing there. Selected again, Sever cuts. `select_place(0)` twice frees the hand |
| `a_press_eats_one` | 3 mushrooms in place 2, hurt by 40, selected: holding the left button for 120 ticks eats 1, pressing again eats 1, so does the right button |
| `wands_fill_in_the_hotbar_only` | Two wands at 10 mana, one in place 1 not selected, one in the pouch: after 60 ticks 13 and 10 |
| `a_dropped_wand_keeps_what_it_is` | Ash wand with Bolt at 40 mana dropped beside another wand, both picked up: same sockets, same mana, and the numbers differ. With no wand, a press does nothing |
| `it_may_go_while_you_use_it` | The held wand is moved to the pouch while the button is down: no cast and no panic in the next 60 ticks |
| `an_ash_wand_grows_from_a_twig_wand` | Crafting replaces the wand in use if it is a twig wand, else the first twig wand you carry, and keeps sockets and mana. Without one: "You need a twig wand" and nothing is paid |
| `sap_fills_the_wand_in_use` | Sap held in place 2, wand at 30 mana in place 1: 50 after one press |
| `the_last_save_before_the_hotbar_opens` | `world-living10.sav`: ash wand in 29 with Sever, Bolt, Light, Silk and 61 mana, selected; 12 sap in 30, 3 mushrooms in 32, 31 empty, pockets 3 and 9 empty |
| `a_save_keeps_every_wand` | One wand in the hotbar, one in the pouch, one on the ground, selection None: all the same after `save` and `load` |

- [ ] **Step 2: Run them and see them fail**
- [ ] **Step 3: Implement the core.** Each tick, a wand stack whose number is 0 or unknown gets the next free number and `Wand::new`; so the console and damaged saves work. `tick` casts only from the held wand, and eats on the first tick of a press. `landed` uses the wand that last cast a bolt. `graft`, `ungraft` and `swap_sockets` work on the wand in use, or say "Put a wand in the hotbar". Dying fills every wand in the hotbar. The light at the wand tip is there only while a wand is held
- [ ] **Step 4: Save it.** In `write_survival`, the mana, the flag `ash`, the sockets and `quick` give way to: `shines`, `selected` (255 for none), then the wands with number, mana and four names. Reading version 10 puts the old wand in place 1 and moves the whole stack in the first pocket with each food of a key to that place
- [ ] **Step 5: The screen.** `living.gd`: `_id(cell)` and `_n(cell)` read `bag` below 29 and `bar` above. Keys 1 to 4 call `select_place` in the field, and in the pouch put the selected cell there with `shift_pocket(selected, 29 + i, _n(selected))`. Draw the wells and the mark from `bar` and `place`. Remove `_keep_at_hand` and the three Key buttons; Eat stays and calls `eat_pocket(selected)`. `_draw_sight` only with something held that is a wand. `main.gd`: `wick.hold(s["held"])`, which shows nothing for other items. `controls.gd`: the four hand keys read "Hotbar, first place" to "Hotbar, fourth place", with ", first digging spell" and so on after it
- [ ] **Step 6: The automatic player** (`play.rs`) reads the held wand's sockets and mana. Fix the other callers the compiler finds
- [ ] **Step 7: Run** `cargo test --release --workspace` → all pass, and `tools/smoke.sh`, `tests/settings_test.gd`, `tests/worlds_test.gd` → `SMOKE OK`
- [ ] **Step 8: Update the docs.** `README.md` (controls table: 1 to 4, left and right mouse), `SLICE-PLAN.md` (Keys, first wand)
- [ ] **Step 9: Commit** "Wands are items, and the hotbar selects what you hold"

### Task 4: A lost wand is no dead end

**Files:**
- Modify: `core/src/world/survival/{mod,wand,goods,growths,tests}.rs`, `gd/src/{lib,slice}.rs`, `godot/ui/living.gd`, `godot/ui/controls.gd`, `README.md`, `docs/SLICE-PLAN.md`

**Interfaces:**
- Consumes: Task 3
- Produces: `pub fn World::pick_up_ahead(&mut self) -> bool`, for GDScript `pick_up_ahead() -> bool`; `living_info` has `pick: String`, the label of what E would take or ""; the recipe `twig_wand`, "Twig wand", 3 wood, `At::Hand`

Stuck seeds and glowing mushrooms can be picked up from now on too. The web's spec lists them, but it is the same function.

- [ ] **Step 1: Write the failing tests**

| Test | Assertion |
| --- | --- |
| `twigs_seeds_and_small_mushrooms_need_no_wand` | With a free hand, looking at a twig, a stuck seed or a glowing mushroom within `REACH_M`: `pick_up_ahead` takes it and gives what it gives. No mana is used. Fern, resin and splinter: false |
| `three_twigs_make_a_wand` | Without any wand and with an empty pouch: pick up 3 twigs, craft `twig_wand`; a wand with Sever and Light is in the first free pocket. With a full pouch: "The pouch is full", and the wood is still there |

- [ ] **Step 2: Run them and see them fail**
- [ ] **Step 3: Implement.** `target` already finds the growth without a wand. `craft` makes a wand like any good, and the next tick gives it its number
- [ ] **Step 4: The screen.** E opens a station if there is one, else picks up. The prompt at (320, 264) reads "E  Fallen twig" when `pick` isn't empty and there is no station. In the build panel, three recipes: frame `Rect2(13, 59, 232, 222)`, 62 apart, needs in 4 columns of 42; the button of the wand says "Make it". `controls.gd`: `use` reads "Use a station, pick up"
- [ ] **Step 5: Run** `cargo test -p h3core survival` and `tools/smoke.sh`. Take the `build` picture with `tools/screenshots.sh <scratch dir> tests/living_shot.gd` and check that nothing overlaps
- [ ] **Step 6: Update the docs** and commit "Pick up twigs, and make a new wand from them"

### Task 5: Carry an item, slide the web

**Files:**
- Modify: `godot/ui/living.gd`, `docs/VISUAL-STYLE.md`, `docs/SLICE-PLAN.md`, `.github/workflows/checks.yml`
- Create: `godot/tests/drag_test.gd`

**Interfaces:**
- Consumes: `world.shift_pocket(from, to, n)`, `_id(cell)`, `_n(cell)`; cells 29 to 32 are the wells of the hotbar
- Produces, in `Living`:
  - `var _press := {}`: `{"from": Vector2, "cell": int, "button": int, "anchor": Vector2, "moved": bool}` while a button is down on the web. `cell` is -1 outside all cells
  - `var _carry := {}`: `{"kind": String, "cell": int, "id": String, "n": int}`. `kind` is `"pocket"`; the wand web will add its own
  - `func _cell_at(at: Vector2) -> int`: the pocket drawn there, or the place whose well (radius 11 around its middle) it is, or -1
  - `func _put_back() -> void`: ends press and carry, changes nothing else
  - `func _let_go(at: Vector2) -> void`: ends the carry there
  - `func _takes(cell: int) -> bool`: whether this cell would accept what is carried
- Removes: `_moving` in the pouch, `_move`, the Move button. `_drag` becomes `_press`. The loom keeps `_moving` and Swap with

- [ ] **Step 1: Write `drag_test.gd`.** It starts like `living_shot.gd` (`at_once`, wait for the ground), gives items with `world.console("give …")` and sends events to `living._gui_input`, as `_click` in `worlds_test.gd` does. Helpers: `_at(cell) -> Vector2` (`living._centers[cell]`, or the middle of the well), `_mouse(button, pressed, at, shift := false)`, `_to(at)` (motion), `_drag(a, b)`, `_all() -> Dictionary` (id to count over `bag` and `bar`). It prints `SMOKE OK` at the end. Stacks the pouch would join by itself, such as 30 and 20 of one item, are set apart with `world.shift_pocket`. Cases and what must hold:

| Case | Assertion |
| --- | --- |
| Press, move 2 px, release on an item | It is selected. The bag is unchanged |
| Drag an item to an empty pocket | Source empty, target has all of it, target selected |
| Drag onto the same item, limit 40, with 30 and 20 | Target 40, source 10 |
| Drag onto a different item | They swap |
| Pocket to an empty place, to a full place, from place to place, and from a place to a pocket | As between pockets |
| Click a place, then press 3 | Its item swaps with place 3, which is selected in the pouch |
| Drag the held wand into the pouch | `held` is "" and the wand is in the pocket |
| Left-drag from an empty pocket | `_focus` changes, the bag doesn't |
| Right-drag from a full pocket | `_focus` changes, the bag doesn't |
| Right press and release during a carry | `_carry` stays, `_focus` doesn't change |
| Esc during a carry | `_carry` empty, bag unchanged, `mode` still `POUCH`. A second Esc gives `FIELD` |
| `go(FIELD)`, and `NOTIFICATION_APPLICATION_FOCUS_OUT`, during a carry | `_carry` empty, bag unchanged |
| `world.drop_pocket(cell, 3)` during a carry of 5 of 5 | `_carry["n"]` is 2 a frame later. After dropping the rest, `_carry` is empty |
| Hold an item at 0.9 `PANE_R` for 30 frames | `_focus` moved towards the cursor's side. The bag is unchanged |
| Two clicks within 370 ms | `_focus` flies to that pocket |

  `_all()` is the same before and after every case but the one that drops.

- [ ] **Step 2: Run it and see it fail.** `tools/smoke.sh tests/drag_test.gd` → `SMOKE FAILED` at the drag to an empty pocket
- [ ] **Step 3: Implement the mouse.** Left on a full cell carries after 2.5 px; left on an empty one or the rim, and right anywhere on the web, slides with today's `focus_for`. While carrying, ignore the right button. `_process` checks the source every frame: clamp `n`, end the carry if the id changed. `key` handles Esc while carrying before anything else
- [ ] **Step 4: Implement sliding at the rim.** While carrying with the cursor between 0.8 and 1.02 `PANE_R` from the middle, each frame: `_focus = project(dir * 0.9 * delta, -_focus).limit_length(0.815)`, where `dir` is the unit vector from `_middle` to the cursor
- [ ] **Step 5: Draw it** as under Look and wording. Remove the Move button and put Centre at `Rect2(14, 187, 74, 19)` and Home at `Rect2(92, 187, 74, 19)`. A selected place has the item panel of a pocket, without Centre
- [ ] **Step 6: Run** `tools/smoke.sh tests/drag_test.gd` → `SMOKE OK`
- [ ] **Step 7: Update the docs and CI.** In the table in `VISUAL-STYLE.md`, replace "Drag to change the centre. Keep item movement a separate action." with "Drag an item to move it. Drag an empty pocket or the rim, or use the right button, to change the centre." Say the same under Pouch in `SLICE-PLAN.md`. Add a "Drag test" step for `tests/drag_test.gd` after the Items test in `checks.yml`
- [ ] **Step 8: Commit** "Drag items in the pouch"

### Task 6: Split and drop

**Files:**
- Modify: `godot/ui/living.gd`, `godot/tests/drag_test.gd`, `godot/tests/living_shot.gd`, `README.md`, `docs/SLICE-PLAN.md`

**Interfaces:**
- Consumes: `_carry`, `_let_go`, `_takes` from Task 5; `world.drop_pocket(from, n) -> int`
- Produces: `func _over_world(at: Vector2) -> bool`, true only in the pouch and only where nothing of the interface is drawn; `var _solid: Array[Rect2]`, the panels drawn this frame, cleared where `_hot` is. The wells of the hotbar are cells, not world

- [ ] **Step 1: Add the failing cases**

| Case | Assertion |
| --- | --- |
| Shift-drag 5 to an empty pocket | 2 stay, 3 arrive |
| Shift-drag 1 | It moves |
| Wheel down twice, up once, holding 5 of 5 | `_carry["n"]` is 4 |
| Wheel far past both ends | `n` stops at 1 and at all |
| Part of a stack onto a different item, then in a full pouch | It goes back, bag unchanged |
| Shift-drag 5 onto an empty place, then onto the same item in a place | 2 stay, 3 arrive |
| Let go at (120, 270) holding 3 of 5 | 2 stay in the pocket |
| Drop the held wand, then all others | It lies in the world, `held` is "", the mana well is empty |
| Let go on the leather (290, 170), the item panel (100, 120), the Home button, the health well (45, 320), the mana well (199, 324), the compass (41, 41), the hint line (434, 346) | Bag unchanged |

- [ ] **Step 2: Run it and see it fail** at the Shift-drag
- [ ] **Step 3: Implement.** Shift counts when the button goes down. `_takes` is false for a different item unless the whole stack is held. `_over_world` is false inside `PANE_R`, in any `_solid` or `_hot` rectangle, and where the picture `bag` at (267, 3), `dial` at (0, 0) or `bar` at (0, 285) has alpha above 0.5; read each `Image` once and keep it. The whole window counts, beyond the sheet too
- [ ] **Step 4: Show the hints** in the line at the bottom: the idle one, the one while carrying, and "Drop" over the world
- [ ] **Step 5: Run** `tools/smoke.sh tests/drag_test.gd` → `SMOKE OK`
- [ ] **Step 6: Look at it.** Add shots to `living_shot.gd`: carrying part of a stack over an accepting pocket, over a refusing one, over the world, and over the smallest readable pocket. Run `tools/screenshots.sh <scratch dir> tests/living_shot.gd` and check that number, outline and hint read at 1280x720 and with `RES=640x360`
- [ ] **Step 7: Update the docs.** The controls table in `README.md` gets drag, Shift + drag, the wheel and letting go over the world. `SLICE-PLAN.md` says how to split and drop
- [ ] **Step 8: Run everything:** `cargo test --release --workspace`, and `tools/smoke.sh` with no argument, `tests/settings_test.gd`, `tests/worlds_test.gd` and `tests/items_test.gd` → all pass
- [ ] **Step 9: Check the screen** against Look and wording with ui-consistency:verifying
- [ ] **Step 10: Commit** "Split stacks and drop items from the pouch"
