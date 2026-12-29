# Health for What Grows: Implementation Plan

> **For agentic workers:** Work through the tasks in order and tick the steps (`- [ ]`). If you have the superpowers skills, use superpowers:executing-plans. Otherwise follow the steps as written: test first, see it fail, make it pass.

**Goal:** Growths take several hits, and you see every hit on them.

**Architecture:** The rules live in Rust (`core/src/world/survival`). Growths are worked out from the seed; only what is hurt is remembered, beside what is cut. `gd/src/slice.rs` draws all growths of a model as one MultiMesh. A hurt one is moved by the shader, so nothing is laid out again for a hit. Flying pieces are a second, small MultiMesh for each litter model.

**Tech Stack:** Rust (`core` = `h3core`, `gd` = `tree_of_life_gd` with godot-rust), GDScript, Godot as pinned by `tools/godot.sh`.

**Spec:** [docs/superpowers/specs/2026-12-29-growth-health-design.md](../specs/2026-12-29-growth-health-design.md). The user approved the idea: hits by kind, Sever best, Bolt and Impulse less, shaking and chips instead of bars, healing, and E for loose things. The exact numbers, the lean, and bolts stopping at hard growths are the author's calls. Name them in your report.

## Where it stands

The commit that adds this plan holds the rules and is **unfinished on purpose: 11 Rust tests fail.** Nothing is drawn yet.

Done:

- `growths.rs`: `Prefab.health`; `Growths.hurt: BTreeMap<(Spot, u8), Hurt>`; `Growths.hits: Vec<Hit>` (the last second, at most 48); `Hurt { taken, at }` with `left(now)`; `Hit { spot, index, at, broke }`; `lost`, `wound`, `show`, `hard_near`
- `wand.rs`: `Survival::hit(w, spot, index, amount, quiet) -> bool` replaces direct cuts in `strike`, Sever, `reap` and `blast`; `bolt_lands`
- `fights.rs`, `tick_bolts`: your bolts stop at growths with `hard > 0`, and hurt what is within 1.2 m of where they land
- `health_tests.rs`: 7 tests, 5 pass

Last run, `cargo test --release -p h3core survival:: -- --skip played`: 106 passed, 11 failed. Format and clippy are clean. **Not run since the change:** the other Rust tests, the play-through tests (`played`), and every Godot test.

## Global Constraints

- Read `CLAUDE.md`, `docs/VISUAL-STYLE.md` and `docs/FIRST-TREE-PLAN.md` before Tasks 2 and 3. No health bars, no numbers and no new text on the screen.
- E still picks up fallen twigs, stuck seeds and glowing mushrooms at once (`pick_up_ahead` calls `cut`; leave it).
- What breaks gives its things straight into the pouch, as before. Damage isn't saved, and the save version stays 12.
- Never weaken or skip a test to get green. A test that expected one hit gets the right number of hits, and keeps what it was about.
- GitNexus: `node .gitnexus/run.cjs impact <symbol> --direction upstream --file <file> --repo .` before editing a function. `UNKNOWN` means a text search. `node .gitnexus/run.cjs detect-changes --scope all --repo .` before each commit. It doesn't index GDScript.
- Before each commit: `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`.
- Push only to `claude/adoring-heisenberg-es85wd`. No force push, no pull request. Every push cancels GitHub's running checks and Windows build, so push once at the end.
- Leave `git stash@{0}` and the worktree under `.claude/worktrees` alone. They aren't yours.
- Say what you didn't check.

## Review Focus

- The pouch is full at the last hit: the growth stands with the same damage, and shakes. Tasks 1 and 2.
- Sever on Continuous takes 2.5 a hit, several times a second: no flood of pieces, no stutter. Task 3.
- An Impulse hurts dozens at once: more than the shader has room for. The latest 16 of each model move, nothing breaks. Task 2.
- You walk more than 30 m, so growths get a new anchor, while one is hurt: the right one leans. Task 2.
- A growth is hurt, you leave until its patch is forgotten, and come back: no crash, and it has healed. Task 1.

---

### Task 1: All Rust tests green

**Files:** `core/src/world/survival/health_tests.rs`, `tests.rs`, `pulse.rs`, `play.rs` only if needed

**Interfaces, consumed:** `w.with_survival(|s, w| s.hit(w, spot, i, 25.0, false))`, `growths.lost(spot, i, now)`, `growths.cut_down(spot, i, now)`

At the start of every test world three splinters, a sapling and a beetle shell stand close together (patch `START`). They now stop bolts and can be nearer to your aim than what a test means.

- [x] **Step 1: Add a helper in `tests.rs`:** `pub(super) fn clear_but(w: &mut World, keep: Option<(Spot, u8)>)`. It calls `cut_down` with `u64::MAX / 2` for every standing growth but `keep`.
- [x] **Step 2: Fix the tests**

| Test | Cause | Change |
| --- | --- | --- |
| `health_tests::a_bolt_hurts_it_less` | Measured: another of the three splinters is hit first, 0.82 m from the target | `clear_but` the target before aiming. Keep all assertions |
| `health_tests::wood_takes_longer` | Measured: growth 1 of `START` took all 40 damage, not the twig | `clear_but` the twig |
| `pulse::a_hatch_happens_where_it_ends`, `a_late_bloom_waits_or_not`, `the_wand_goes_on_with_a_fork` | Measured: the bolt stops at the shell, 3.75 m before the target | `clear_but(w, None)` in `pulse.rs`' `fresh()` |
| `tests::numbered_spells::numbers_change_what_they_should` | `close` fails. Probably the bolt at the spider is stopped the same way, not measured | Clear the growths before that bolt. The last part needs a twig: pick it before clearing. There, size 1 leaves `lost == 0`, and size 2 gives `lost == 25` |
| `tests::sever_takes_a_growth_once_and_a_save_keeps_it`, `only_what_you_hold_acts`, `each_spell_from_the_wand_and_from_a_place` | A twig takes two hits | Take 25 off with `hit` first, then keep the test's one cast. In the save test `press` still costs mana once |
| `tests::continuous_never_complains` | The first hit no longer needs room | Take 39.9 off the twig with `wound` before each cast, as Continuous takes little |
| `tests::never_without_sever` | Wood takes 10 a hit, every 30 ticks | Press until it gives something, at most 400 ticks |

- [x] **Step 3: Add `it_is_forgotten_with_its_patch` to `health_tests.rs`:** hurt a twig, call `growths.forget()`, then `hit` returns false and doesn't panic. After 3000 ticks and `growths_and_homes`, `hurt` is empty.
- [x] **Step 4: Run** `cargo test --release --workspace`. Expected: 0 failed. This includes `the_slice_can_be_played`, a bot that gathers everything with Sever. It tries each growth for 240 ticks. If it runs out of time or mana, find out why before you change a number: it plays as a person would.
- [x] **Step 5: Commit** "What grows has health"

### Task 2: A hurt growth shakes and leans

**Files:**
- Modify: `core/src/world/survival/growths.rs`, `gd/src/slice.rs`, `godot/shaders/hyper_model.gdshader`
- Test: `health_tests.rs`, new `godot/tests/growth_test.gd`, `.github/workflows/checks.yml`

**Interfaces, produced:**
- `Growths::wounds(&self, now: u64) -> Vec<Wound>`, the latest hit first, with `Wound { spot: Spot, index: u8, model: u8, share: f32, since: f32 }`. `share` is lost health over health, `since` is seconds since the last hit. Growths whose patch isn't loaded are left out
- `HyperWorld::update_wounds()` in `slice.rs`, called right after `update_growths()` in `lib.rs`
- Shader uniforms: `int struck_n = 0`, `vec4 struck[16]` (place in the frame of all, seconds since), `float struck_share[16]`
- `#[func] fn growth_wounds(&self) -> PackedVector4Array` in `lib.rs`: what was last sent to the shader, for the test

- [x] **Step 1: Failing test in `health_tests.rs`,** `wounds_are_listed_latest_first`: hit a splinter with 30, 60 ticks later a twig with 10. Two wounds: the twig with share 0.25 and since 0, then the splinter with share 0.25 and since 1. 600 ticks later the twig is gone from the list.
- [x] **Step 2: Implement `wounds`,** run, pass.
- [x] **Step 3: Failing Godot test.** Copy the start of `godot/tests/drag_test.gd` (waiting for the ground). Walk or aim until `living_info().target` is true, send `inject_input({"dig": true})`, and wait up to 60 frames for `growth_wounds()` to have an entry with `w < 1.0`. End with `SMOKE OK`. Add it to `checks.yml` like the others.
- [x] **Step 4: Send the wounds.** Keep the `ShaderMaterial` in `Many`. Take each place from the floats 3, 7 and 11 in `slice.laid[spot]`, not from a new sum: then it equals `MODEL_MATRIX[3].xyz` exactly. Set the uniforms of a model only while it has wounds, and once more when the last is gone.
- [x] **Step 5: Move them in the shader,** after the sway, only if `many && struck_n > 0`. The matching entry has its place within 0.02 m of `MODEL_MATRIX[3].xyz`. Turn `at` and the normal around the foot, in the plane of the instance's up and x axes, by

```glsl
float a = 0.22 * share + 0.25 * exp(-6.0 * since) * sin(38.0 * since);
```

- [x] **Step 6: Let it vanish at once.** `update_growths` waits up to 12 frames (`EVERY`) before it lays out anew. Don't wait when the newest entry in `growths.hits` has `broke`.
- [x] **Step 7: Run** `tools/smoke.sh tests/growth_test.gd`, then the Rust tests. **Commit** "A hit growth shakes and leans"

### Task 3: Pieces fly off

**Files:**
- Create: `core/src/world/survival/pieces.rs`
- Modify: `core/src/world/survival/mod.rs`, `gd/src/slice.rs`, `gd/src/lib.rs`
- Test: in `pieces.rs`, and `godot/tests/growth_test.gd`

**Interfaces, produced:**
- `pub struct Piece { pub spot: Spot, pub model: u8, pub at: LocalFrame, pub spin: f64, pub size: f32 }`
- `World::pieces(&self) -> Vec<Piece>`: all that fly now, worked out from `growths.hits` alone. Nothing new is remembered

| Rule | Value |
| --- | --- |
| Pieces | 4 for a hit, 9 when it breaks, at most 96 in all, the newest first |
| Life | 0.7 s. `size` shrinks to 0 in the last 0.25 s |
| Start | The growth's middle (`prefab().middle * size` above its foot) |
| Flight | In metres in the frame of the growth's foot: 1.2 to 2.4 m/s aside, 2 to 3.5 m/s up, 9 m/s² down, never below the foot |
| Chance | `h3_space::rng::hash_n` of spot, index, tick of the hit and number of the piece. The same hit always looks the same |
| Model | Heartwood, twigs, bark flakes, bast, saplings: `d_splinters`. Ferns, seedlings, moss, stalks, lichen: `d_leaf`. Mushrooms, shelves, glowcaps: `d_mushrooms`. All else (resin, amber, minerals, sap, shells, silk, seeds): its own model |
| Size | 0.35 times the growth's size for litter models, 0.18 for its own |

- [ ] **Step 1: Failing tests in `pieces.rs`:** `a_hit_throws_four_and_a_break_nine`; `they_rise_fall_and_end` (above the start after 0.1 s, never below the foot, none after 0.75 s); `the_same_hit_looks_the_same`; `never_too_many` (an Impulse with 48 hits gives at most 96).
- [ ] **Step 2: Implement,** run, pass.
- [ ] **Step 3: Draw them.** Split what `many()` in `slice.rs` does to make a MultiMesh into a function, and use it for a second list, `slice.chips`. Split `instance()` so that it also takes a frame, a spin and a size. Light and openness come from the piece's patch. Fill the chips' buffers each frame while there are pieces, and once with 0 when the last is gone. They share the anchor of the growths.
- [ ] **Step 4: Extend `growth_test.gd`:** after the hit, `growth_pieces()` (a new `#[func]`, the number drawn) is above 0, and 0 again one second later.
- [ ] **Step 5: Look at it.** Copy `_webs` in `godot/tests/living_shot.gd` into a `--growths` option: a splinter before the hit, 3 frames after it, 20 frames after it, after four hits, and as it breaks. Run `tools/screenshots.sh shots tests/living_shot.gd --growths`, once also with `RES=640x360`. Check that pieces look like parts of the growth, aren't brighter than it in the dark, and that the lean is visible but doesn't look like a fault. Don't commit the pictures.
- [ ] **Step 6: Commit** "Pieces fly off what you hit"

### Task 4: Guides, all checks, push

- [ ] **Step 1: Guides.** `docs/SLICE-PLAN.md`: the row for Sever, "Never without Sever" (wood takes 10 a hit), and the two tables of the spec next to the table of growths. `docs/ESSENCE-PLAN.md`: mark "What grows has health" as done, and "health for what grows" in item 6 of the order. `docs/VISUAL-STYLE.md`: a hit shows as shaking, pieces and a lean, never as a bar.
- [ ] **Step 2: Everything once more.** `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --release --workspace`; `cargo run --release -p h3-cli -- probe budget`; every `godot/tests/*_test.gd` with `tools/smoke.sh`. Run `view_test.gd` alone, because load makes it flaky.
- [ ] **Step 3: Commit, push once,** and check that both workflows for that commit succeed: `gh api repos/ImSpaceLover/tree_of_life/commits/<sha>/check-runs`.
- [ ] **Step 4: Report** in plain words: how many hits things take, what you see, which numbers are guesses, what you didn't check, and a picture. Give the link to the Windows build of that commit.

## After this

In this order, each with a design the user approves first: more kinds of wands, building, base life. Without a place yet: double to sextuple Branch, and modifiers for its arc. See `docs/ESSENCE-PLAN.md`.
