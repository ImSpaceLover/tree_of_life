# Pouch and Loom Dragging Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Items follow the mouse in the pouch and at the loom, stacks can be split, and items can be dropped into the world.

**Architecture:** The core gets two small calls: move part of a pocket, and throw part of one. All mouse handling stays in `godot/ui/living.gd`, where one record, `_carry`, says what is held. The item stays in its pocket or knot until the button is let go, so ending a carry early changes nothing. `_carry` names its source by kind, so the planned wand web can add its own.

**Tech Stack:** Rust (`core`, `gd` with godot-rust), GDScript, Godot as pinned by `tools/godot.sh`.

**Spec:** [docs/superpowers/specs/2026-12-28-pouch-and-loom-dragging-design.md](../specs/2026-12-28-pouch-and-loom-dragging-design.md)

## Global Constraints

- A drag starts after more than 2.5 sheet pixels, as today. Less is a click, and a click never moves an item.
- Half an odd stack rounds up. One wheel step is one piece, from 1 to all.
- Esc while carrying only puts back. Closing the screen, dying or losing the window also puts back.
- What lands selects the pocket or knot it landed in. What goes back leaves the source selected.
- No Drop button, no confirmation. The grafting station, keys 2 to 4 by dragging, touch and gamepad are out.
- Stack limits, which spell fits where, what a station opens and how thrown items behave don't change.
- Read `docs/VISUAL-STYLE.md` and `docs/FIRST-TREE-PLAN.md`, and look at `docs/visual/Pouch.png` and `Loom.png`, before changing the screen.
- Before editing a function run `node .gitnexus/run.cjs impact "<name>" --direction upstream --file <path> --repo .`; before each commit run `node .gitnexus/run.cjs detect-changes --scope all --repo .`. If `.gitnexus/run.cjs` is missing, run `npx -y gitnexus@latest analyze --index-only` first. `UNKNOWN` means: search the text for callers.
- The callers found while planning: `shift_pocket` is called only by `pick` in `living.gd`; `living_shot.gd` uses `go`, `selected`, `_build` and `_grafts`; `worlds_test.gd` uses `_had`; `hud.gd` calls `go`, `key` and `is_open`.

## Look and wording

This is one screen, and its only sibling is the menu (`godot/ui/menu.gd`).

- [ ] Draw with `Pixels` and `_icon`, and colours from `Pixels` or already in `living.gd`. No new art.
- [ ] Pictures (`_art`) lie above all text. Append the carried picture last, 21 wide, centred on the cursor, and put its number beside it at (+13, +6), not on it.
- [ ] The pocket or knot under the cursor that would accept the item gets the fill `405352` (today's colour for a move) and an outline in `Pixels.COOL`. One that would refuse gets neither.
- [ ] The source pocket shows what stays in it. If nothing stays, its picture is dimmed with `Color(0.4, 0.35, 0.4)`, as an empty quick well is.
- [ ] The wheel moves a list by one row, clamped, as `_first` does in the menu.
- [ ] New words, for a person to read: "Drag items or the web / Shift: half", "Wheel: how many / Esc: put back", "Drop", "Drag a graft to a knot / Drag the web", "Let go on a lit knot / Esc: put back", "Grafts 1-7 / 9".

## Review Focus

- The pocket changes while you hold from it (eaten, or a pickup joins it): you hold no more than is there, and the carry ends if it empties. Task 2.
- A hand that shakes less than 2.5 pixels during a click: it selects, nothing moves. Task 2.
- The right button is pressed or released in the middle of a carry: the carry goes on. Task 2.
- Part of a stack is let go over a different item, or in a full pouch: it goes back and nothing is lost. Task 3.
- A graft in the list moves to another pocket while you hold it: the graft you see is the one that goes in. Task 4.

---

### Task 1: Move and throw part of a pocket

**Files:**
- Modify: `core/src/world/survival/mod.rs` (`shift_pocket`), `gd/src/lib.rs` (`shift_pocket`), `godot/ui/living.gd` (`pick`)
- Test: `core/src/world/survival/tests.rs`

**Interfaces:**
- Consumes: `World::move_item`, `World::throw_item`, `World::pocket(usize) -> Option<(&str, u64)>`
- Produces, in `World`: `pub fn shift_pocket(&mut self, from: u16, to: u16, n: u64)` and `pub fn drop_pocket(&mut self, from: u16, n: u64) -> u64`, which returns how many left the pocket
- Produces, for GDScript: `shift_pocket(from: int, to: int, n: int)` and `drop_pocket(from: int, n: int) -> int`. A negative number does nothing and returns 0

- [ ] **Step 1: Write the failing test**

```rust
#[test]
fn part_of_a_pocket_moves_or_is_dropped() {
    let mut w = branch();
    alone(&mut w);
    give(&mut w, "piece_wood", 10);
    let from = (0..29).find(|&i| w.pocket(i).is_some()).unwrap() as u16;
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
```

- [ ] **Step 2: Run it and see it fail.** `cargo test -p h3core part_of_a_pocket` → does not compile: `shift_pocket` takes 2 arguments, no `drop_pocket`
- [ ] **Step 3: Implement both in the core and the bridge.** `drop_pocket` has the guard `shift_pocket` has and compares the pocket before and after `throw_item`. In `pick`, pass `info["bag_n"][_moving]` as `n`
- [ ] **Step 4: Run** `cargo test -p h3core survival` → all pass, and `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all -- --check` → clean
- [ ] **Step 5: Commit** "Move or drop part of a pocket"

### Task 2: Carry an item, slide the web

**Files:**
- Modify: `godot/ui/living.gd`, `docs/VISUAL-STYLE.md`, `docs/SLICE-PLAN.md`, `.github/workflows/checks.yml`
- Create: `godot/tests/drag_test.gd`

**Interfaces:**
- Consumes: `world.shift_pocket(from, to, n)`
- Produces, in `Living`:
  - `var _press := {}`: `{"from": Vector2, "cell": int, "button": int, "anchor": Vector2, "moved": bool}` while a button is down on the web. `cell` is -1 outside all pockets
  - `var _carry := {}`: `{"kind": String, "cell": int, "id": String, "n": int}`. `kind` is `"pocket"` here; Task 4 adds `"knot"` and `"list"`
  - `func _cell_at(at: Vector2) -> int`: the pocket drawn there, or -1
  - `func _put_back() -> void`: ends press and carry, changes nothing else
  - `func _let_go(at: Vector2) -> void`: ends the carry there
  - `func _takes(cell: int) -> bool`: whether this cell would accept what is carried
- Removes: `_moving` in the pouch, `_move`, the Move button. `_drag` becomes `_press`. The loom keeps `_moving` and Swap with until Task 4

- [ ] **Step 1: Write `drag_test.gd`.** It starts like `living_shot.gd` (`at_once`, wait for the ground), gives items with `world.console("give …")` and sends events to `living._gui_input`, as `_click` in `worlds_test.gd` does. Helpers: `_at(cell) -> Vector2` (`living._centers[cell]`), `_mouse(button, pressed, at, shift := false)`, `_to(at)` (motion), `_drag(a, b)`, `_all() -> Dictionary` (id to count over `info["bag"]`). It prints `SMOKE OK` at the end. Stacks the pouch would join by itself, such as 30 and 20 of one item, are set apart with `world.shift_pocket`. Cases and what must hold:

| Case | Assertion |
| --- | --- |
| Press, move 2 px, release on an item | It is selected. The bag is unchanged |
| Drag an item to an empty pocket | Source empty, target has all of it, target selected |
| Drag onto the same item, limit 40, with 30 and 20 | Target 40, source 10 |
| Drag onto a different item | They swap |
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
- [ ] **Step 3: Implement the mouse.** Left on a full pocket carries after 2.5 px; left on an empty one or the rim, and right anywhere on the web, slides with today's `focus_for`. While carrying, ignore the right button. `_process` checks the source every frame: clamp `n`, end the carry if the id changed. `key` handles Esc while carrying before anything else
- [ ] **Step 4: Implement sliding at the rim.** While carrying with the cursor between 0.8 and 1.02 `PANE_R` from the middle, each frame: `_focus = project(dir * 0.9 * delta, -_focus).limit_length(0.815)`, where `dir` is the unit vector from `_middle` to the cursor
- [ ] **Step 5: Draw it** as under Look and wording. Remove the Move button and put Centre at `Rect2(14, 187, 74, 19)` and Home at `Rect2(92, 187, 74, 19)`
- [ ] **Step 6: Run** `tools/smoke.sh tests/drag_test.gd` → `SMOKE OK`
- [ ] **Step 7: Update the docs and CI.** In the table in `VISUAL-STYLE.md`, replace "Drag to change the centre. Keep item movement a separate action." with "Drag an item to move it. Drag an empty pocket or the rim, or use the right button, to change the centre." Say the same under Pouch in `SLICE-PLAN.md`. Add a "Drag test" step for `tests/drag_test.gd` after the Items test in `checks.yml`
- [ ] **Step 8: Commit** "Drag items in the pouch"

### Task 3: Split and drop

**Files:**
- Modify: `godot/ui/living.gd`, `godot/tests/drag_test.gd`, `godot/tests/living_shot.gd`, `README.md`, `docs/SLICE-PLAN.md`

**Interfaces:**
- Consumes: `_carry`, `_let_go`, `_takes` from Task 2; `world.drop_pocket(from, n) -> int`
- Produces: `func _over_world(at: Vector2) -> bool`, true only in the pouch and only where nothing of the interface is drawn; `var _solid: Array[Rect2]`, the panels drawn this frame, cleared where `_hot` is

- [ ] **Step 1: Add the failing cases**

| Case | Assertion |
| --- | --- |
| Shift-drag 5 to an empty pocket | 2 stay, 3 arrive |
| Shift-drag 1 | It moves |
| Wheel down twice, up once, holding 5 of 5 | `_carry["n"]` is 4 |
| Wheel far past both ends | `n` stops at 1 and at all |
| Part of a stack onto a different item, then in a full pouch | It goes back, bag unchanged |
| Let go at (120, 270) holding 3 of 5 | 2 stay in the pocket |
| Let go on the leather (290, 170), the item panel (100, 120), the Home button, a well (45, 320), the compass (41, 41), the hint line (434, 346) | Bag unchanged |

- [ ] **Step 2: Run it and see it fail** at the Shift-drag
- [ ] **Step 3: Implement.** Shift counts when the button goes down. `_takes` is false for a different item unless the whole stack is held. `_over_world` is false inside `PANE_R`, in any `_solid` or `_hot` rectangle, and where the picture `bag` at (267, 3), `dial` at (0, 0) or `bar` at (0, 285) has alpha above 0.5; read each `Image` once and keep it. The whole window counts, beyond the sheet too
- [ ] **Step 4: Show the hints** in the line at the bottom: the idle one, the one while carrying, and "Drop" over the world
- [ ] **Step 5: Run** `tools/smoke.sh tests/drag_test.gd` → `SMOKE OK`
- [ ] **Step 6: Look at it.** Add shots to `living_shot.gd`: carrying part of a stack over an accepting pocket, over a refusing one, over the world, and over the smallest readable pocket. Run `tools/screenshots.sh <scratch dir> tests/living_shot.gd` and check that number, outline and hint read at 1280x720 and with `RES=640x360`
- [ ] **Step 7: Update the docs.** The controls table in `README.md` gets drag, Shift + drag, the wheel and letting go over the world. `SLICE-PLAN.md` says how to split and drop
- [ ] **Step 8: Commit** "Split stacks and drop items from the pouch"

### Task 4: Drag grafts at the loom

**Files:**
- Modify: `godot/ui/living.gd`, `godot/tests/drag_test.gd`, `godot/tests/living_shot.gd`, `docs/VISUAL-STYLE.md`, `docs/SLICE-PLAN.md`

**Interfaces:**
- Consumes: `_press`, `_carry`, `_let_go`, `_takes`, `_put_back`; `world.graft(socket, pocket)`, `world.ungraft(socket)`, `world.swap_sockets(a, b)`, `_grafts()`, `_socket_at(cell)`
- Produces: `_carry["kind"]` `"knot"` (`cell` is its cell) and `"list"` (`cell` is its pocket); `var _rows: Array`, the drawn list rows as `[Rect2, pocket, id]`; `var _first_graft := 0`
- Removes: `_moving`, the Swap with button

- [ ] **Step 1: Add the failing cases.** Set up a loom and an ash wand as `living_shot.gd` does, and give all nine `graft_…` items

| Case | Assertion |
| --- | --- |
| Drag Bolt from the list to the second knot | `info["sockets"][1]` is `graft_bolt`, one fewer in the pouch, that knot selected |
| Move that graft to another pocket during the drag | Bolt still goes in |
| Drag the second knot to the first | They swap |
| Drag Bolt to the third knot | Nothing changes, `info["notice"]` is "It doesn't fit there" |
| Drag a knot off the web | Its socket is empty, the graft is in the pouch |
| The same with a full pouch | The graft stays, the notice is "The pouch is full" |
| Drag a graft from the list, let go off the web or on a cell without a knot | Nothing changes |
| Drag from the middle, or from an empty knot | `_focus` changes, the sockets don't |
| Click a graft in the list | It goes into the selected knot |
| Wheel down 5 over the list, then up 9 | `_first_graft` is 2, then 0 |
| Let go anywhere outside the frames | `world.hud()["items"]` is unchanged after 5 frames |

- [ ] **Step 2: Run it and see it fail** at the first drag
- [ ] **Step 3: Implement.** List rows leave `_hot` for `_rows`: a press there carries after 2.5 px and grafts on release without one. On release, find a `"list"` graft by its id through `_grafts()`. `_takes` reads `goods[id]["fits"][socket]`, for a swap in both directions, and is false without an ash wand. The refusals and their notices come from the core
- [ ] **Step 4: Draw it.** While carrying, every knot that `_takes` gets the fill and outline from Look and wording. The list draws 7 rows from `_first_graft`, and with more than 7 its heading reads like "Grafts 1-7 / 9". Take it out stays where it is
- [ ] **Step 5: Run** `tools/smoke.sh tests/drag_test.gd` → `SMOKE OK`
- [ ] **Step 6: Look at it.** Add a shot carrying a graft with lit knots, and one of the scrolled list. Check them as in Task 3
- [ ] **Step 7: Update the docs.** In the loom column of the same table in `VISUAL-STYLE.md`: "Drag a graft to a knot. Drag anything else to change the centre without editing the spell. Retain the wand and selection while inspecting a branch." Say the same under Wand and spells in `SLICE-PLAN.md`
- [ ] **Step 8: Run everything:** `cargo test --release --workspace`, and `tools/smoke.sh` with no argument, `tests/settings_test.gd`, `tests/worlds_test.gd` and `tests/items_test.gd` → all pass
- [ ] **Step 9: Check the screens** against Look and wording with ui-consistency:verifying
- [ ] **Step 10: Commit** "Drag grafts at the loom"
