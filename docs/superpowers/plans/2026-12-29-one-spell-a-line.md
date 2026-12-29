# One Spell a Line Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** After a spell only Hatch, Late Bloom or a Fork goes on, and the loom's arrows show it.

**Architecture:** One function in `core/src/world/survival/web.rs`, `fits`, holds the rule. The walk that casts and lists the steps uses it, and so does a new `Web::arrows`, which tells the screens where each knot leads. GDScript only draws what it is told.

**Tech Stack:** Rust (`core`, `gd` with godot-rust), GDScript, Godot as pinned by `tools/godot.sh`.

**Spec:** [docs/superpowers/specs/2026-12-29-one-spell-a-line-design.md](../specs/2026-12-29-one-spell-a-line-design.md)

## Global Constraints

- The loom refuses no knot and no turn. Wands from before load as they are and keep every knot. The save version stays 12.
- What isn't cast costs nothing. Every pulse still ends: at most 64 casts and 256 knots.
- Bind's bridge stays as it is.
- Read `docs/VISUAL-STYLE.md` and look at `docs/visual/Loom.png` before changing the loom. Arrows must read in grey and at the smallest readable cell.
- GitNexus: `impact` before editing a function (`UNKNOWN` means a text search), `detect-changes` before each commit.
- Before each commit: `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
- Push only to `claude/adoring-heisenberg-es85wd`. No pull request.

## Review Focus

- A wand built before this with a chain on it: it loads with every knot, casts the first spell only, and nothing crashes. Task 1.
- Two effects on Continuous behind a Fork: both stay at full strength, no flicker. Task 1.
- A Fork that one line reaches fresh and another after a spell: its arrow to a spell is whole. Task 2.
- A knot carried over a closed cell, a cast type or off the web: no direction line, no error. Task 2.
- A spell behind a cut arrow at the grafting station: it is listed under "Not in a line" and can still be exchanged. Task 2.

---

### Task 1: The rule

**Files:**
- Modify: `core/src/world/survival/web.rs`, `core/src/world/survival/pulse.rs`, `gd/src/slice.rs` (`steps`)
- Test: the test modules in `web.rs` and `pulse.rs`

**Interfaces, produced:**
- `fn fits(after_spell: bool, knot: Knot) -> bool` in `web.rs`: a cast type never fits; Fork, Hatch and Late Bloom always do; everything else only if not `after_spell`
- `Why::Unfit(Spell)`: the line ends because the next knot doesn't fit behind that spell
- `Arm.last: Option<(Spell, bool)>`: the last spell on this arm and whether it was cast. `Arm::cast(done)` keeps its signature

- [ ] **Step 1: Write the failing tests in `web.rs`.** `line` puts knots on cells 2, 3, 4 … behind Left

| Test | Assertion |
| --- | --- |
| `one_spell_a_line` | Casts and ends of: `[Bolt, Light]` → Bolt, `[Unfit(Bolt)]`; `[Bolt, Swift, Light]` → the same; `[Bolt, Swift, Hatch, Light]` → the same; `[Bolt, Empty]` → the same; `[Bolt, Hatch, Swift, Light]` → Bolt, Light with mana 0.39; `[Bolt, LateBloom, Light]` → Bolt, Light |
| `a_fork_only_splits` | Left → Fork → Bolt, Light: both cast. Left → Bolt → Fork → Light and Hatch → Silk: casts Bolt, Silk, and one end is `Unfit(Bolt)`. Left → Bolt → Hatch → Fork → Light, Silk: all three |
| `what_is_not_cast_does_nothing` | `[Bolt, Heavy, Silk]`: `slow` is 1, trace mana is 12 |

- [ ] **Step 2: Change the tests that chain spells today**

| Test | Now |
| --- | --- |
| `it_goes_where_knots_point`, `modifiers_multiply_the_next_spell_only` | A Hatch between the two spells, the same assertions on the casts |
| `loops_double` | Only the web with the Hatch is left |
| `everything_ends` | The pair `(Sever, Bolt)` becomes `(Sever, Hatch)` and must end with `NothingToHatch`, as nothing is paid there. The other two still end in `Loop` or `Limit` |
| `heavy_slows_once` | `[Heavy, Bolt, Hatch, Heavy, Silk]`: `slow` 2, `every` 54 (48 recharge and one pause of 6) |
| `pulse.rs` `a_line_is_cast_in_order` | Renamed to `the_second_spell_is_not_cast`. Bolt → Impulse, one press: one bolt flies, mana 88; 60 ticks later no burst, mana 88 + 60 × 0.05 |
| `pulse.rs` `too_little_mana_skips` | Bolt → Hatch → Light with 10 mana: a notice, nothing lit after 90 ticks, no mana taken. Then on an ash wand Left → Fork → Bolt, Sever with 5 mana: Sever is paid, Bolt is not |
| `pulse.rs` `continuous_never_flickers`, case 0 | Continuous → Fork → Light, Light: `(5, Cast(Steady), 0), (0, Fork, 3), (4, Light, 3), (7, Light, 3)`. Both are at strength 1 in each of the 3600 ticks, and gone 30 ticks after another place is selected |

- [ ] **Step 3: Write `a_chain_from_before_stays` in `pulse.rs`.** Bolt → Light → Silk on a wand, `save`, `load`: all cells are the same. One press costs 12 mana and lights nothing
- [ ] **Step 4: Run** `cargo test --release -p h3core --lib -- web:: pulse::` → the new and changed ones fail, the others pass
- [ ] **Step 5: Implement in `web.rs`.** In `walk_to_event`, after the checks for limit, edge, closed and bare cells and before the one for loops: a cast type ends with `CastType` as today; otherwise a knot for which `fits(arm.last.is_some(), knot)` is false ends with `Unfit`. Hatch and Late Bloom clear `last`, as they do now. In `trace`, a line that ends with `Unfit` has `cell: EDGE` and `knot: Empty`, so the loom lights no cell for it
- [ ] **Step 6: Simplify `Pulses::run`.** Another cast can't follow a cast any more, so the trial walk with a cloned `Shot` and the pause before the next spell go. After a cast the arm goes on in the same tick, paid or not. `p.finish` stays, so a wand recharges exactly as now
- [ ] **Step 7: The step's text in `slice.rs`:** `Unfit(spell)` → `"{label} needs Hatch, Late Bloom or Fork next"`, with `spell.about().label`
- [ ] **Step 8: Check `the_worst_web_stays_quick`.** Note its peak before and after. If it fell below half, put in the web with the highest peak among 2000 random ones at 600 ticks each. Its limits stay
- [ ] **Step 9: Run** `cargo test --release --workspace` → all pass, with `the_slice_can_be_played`
- [ ] **Step 10: Commit** "After a spell only Hatch, Late Bloom or a Fork goes on"

### Task 2: The arrows

**Files:**
- Modify: `core/src/world/survival/web.rs`, `gd/src/slice.rs` (`info`), `godot/ui/loom.gd`, `docs/VISUAL-STYLE.md`
- Test: `web.rs`, `godot/tests/loom_test.gd`, `godot/tests/living_shot.gd`

**Interfaces:**
- Consumes: `fits`, `Why::Unfit`
- Produces, Rust: `pub enum Arrow { None, Whole(u16), Cut }` and `Web::arrows(&self, kind: &WandKind) -> [Arrow; 58]`, two for each cell, the second only for a Fork
- Produces, `living_info`: `aims` keeps its shape but holds a cell only for a whole arrow, otherwise -1. New: `cuts`, a `PackedByteArray` of 58, 1 where an arrow is cut. The lit line at the loom and the list at the grafting station follow `aims`, so both stop at a cut without a change of their own
- Produces, GDScript: `Loom.arrow(cell, arm)` also has `"cut": bool`. `Loom.pointing() -> Array` of `[cell, side]`: where a short line shows the direction

**How `arrows` knows what comes before a knot:** a line leaves a spell "after a spell", and a Fork as it came in. It leaves everything else fresh. First follow the lines from the cast types, entering only knots that fit. Then do the same from every knot that wasn't reached, as if a fresh line came there, but leave the knots reached before as they are, and start with those that aren't Forks. A Fork nobody leads to counts as fresh. An arrow is `Whole` if its target fits for any line that comes through its knot, `Cut` if there is a knot that fits for none, and `None` at a bare or closed cell and at the edge.

- [ ] **Step 1: Write the failing tests in `web.rs`**

| Test | Assertion |
| --- | --- |
| `arrows_show_what_fits` | Bolt pointing at: nothing, a closed cell, the edge → `None`; Light, Swift, Empty, Left → `Cut`; Hatch, Late Bloom, Fork → `Whole`. Swift pointing at Light → `Whole`, at Left → `Cut` |
| `arrows_of_a_fork` | Behind a Bolt: to Light `Cut`, to Hatch `Whole`. Behind Left: both `Whole`. With both leading to it: to Light `Whole`. Behind a Bolt that no button leads to: as behind a Bolt |
| `arrows_agree_with_the_walk` | On the `random` webs: every step the walk makes from knot to knot goes along a `Whole` arrow, never along a `Cut` one |

- [ ] **Step 2: Run** `cargo test --release -p h3core --lib -- arrows` → they fail
- [ ] **Step 3: Implement** `Web::arrows` and `aims` and `cuts` in `slice.rs`. Run again → pass
- [ ] **Step 4: Write the failing cases in `loom_test.gd`,** after the line is built, with Left → 11 Swift → 2 Bolt → 3 Hatch → 0 Fork → 4 Silk and 7 Impulse

| Case | Assertion |
| --- | --- |
| Hatch taken out of 3 | `arrow(2, 0)`: `to` -1, `cut` false |
| Impulse dragged from 7 to 3 | `cut` true, its tip lies in cell 2, and the last line of `wand_steps()[0]` has `end` "Bolt needs Hatch, Late Bloom or Fork next". 3 isn't lit while Left is pointed at |
| Impulse back to 7, Hatch back to 3 | `to` 3, `cut` false. `_cast` still passes |
| Cursor on Silk in 4, which points at nothing | `pointing()` has `[4, 3]`. With the cursor away and 2 chosen: not |
| Cursor on Bolt, with a whole or a cut arrow | `pointing()` doesn't have cell 2 |
| Heavy from the list held over bare cell 8 and the wheel turned up twice | `pointing()` is `[[8, 2]]`. Over a closed cell, over Left, off the web: `[]` |
| At the grafting station, Impulse behind Bolt | `_wand_knots()` has it after the row "Not in a line" |

- [ ] **Step 5: Run** `tools/smoke.sh tests/loom_test.gd` → fails
- [ ] **Step 6: Implement in `loom.gd`**
  - Whole: as now. Cut: as the arrow that leads nowhere looks now, in `OFF` with a bar. None: nothing
  - `pointing()`: while a knot is carried, only the cell under the cursor if it is open and no cast type, with the side the knot will have there. Otherwise the knot under the cursor and the chosen one, for each arm whose arrow is `None`
  - The short line: one pixel of `OFF` over three of `Pixels.DEEP`, from the arrow's tail to 3 pixels before the side, without a head or a bar. Only in cells where arrows are drawn (radius 6.9 and more)
- [ ] **Step 7: Run** `tools/smoke.sh tests/loom_test.gd` and `tests/drag_test.gd` → `SMOKE OK`
- [ ] **Step 8: Look at it.** In `living_shot.gd --loom` add three pictures: `cut` (Bolt → Light), `cut_fork` (Bolt → Fork → Light and Hatch → Silk) and `turning` (a knot held over a bare cell). Look at all pictures at 1280x720 and `RES=640x360`, and at a grey copy of `cut`: a cut arrow must not be taken for a whole one, also at radius 7
- [ ] **Step 9: `VISUAL-STYLE.md`,** the paragraph on Living Weave: no arrow where nothing follows, a cut one behind the knot where the next doesn't fit, the short line on the knot you handle
- [ ] **Step 10: Commit** "The loom shows where a line is cut"

### Task 3: The guides, and all of it together

**Files:**
- Modify: `docs/ESSENCE-PLAN.md` (section 4), `docs/SLICE-PLAN.md` (Wand and spells), both designs of the wand web, `godot/ui/loom.gd` and `goods.rs` only if a text there says otherwise

- [ ] **Step 1: The guides.** Any spell can begin a line; after one, only Hatch, Late Bloom or Fork. Categories: projectiles and effects, with Bind among the effects and no structures. Modifiers behind the Hatch. In `2026-12-28-wand-web-design.md`, change the sentences that no longer hold (goals, the pulse 2, 6 and 9, a longer line on Continuous, categories, the arrows) and link the new design. Set the new design's status to built. Search all docs and strings for "one after another", "anywhere", "Structure" and "never forbid"
- [ ] **Step 2: Run everything:** `cargo test --release --workspace`, `SEED=2 cargo test --release -p h3core another_slice -- --ignored`, clippy, fmt, every script and probe that `checks.yml` runs, `tests/life_shot.gd` and `tests/living_shot.gd --web`
- [ ] **Step 3: Commit** "Guides: one spell a line", push, and wait until GitHub's checks on that commit are done
- [ ] **Step 4: Report** what was decided along the way and what couldn't be checked, such as how it feels in the hand
