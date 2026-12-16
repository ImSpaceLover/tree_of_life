# M1 fixes on `winter-pickles-adgw3`

A step-by-step plan for an implementing agent. Each task lists its goal, the
current code (with paths), the exact change, its tests and when it's done.
Do the tasks in order and commit each one separately on
`winter-pickles-adgw3`.

## Context
- A review of the branch at 419a7a5 (M1, tasks T3–T7, on top of `main` at
  f9d9a45) found these problems:
  1. **Gravity no longer depends on branch size** (commit c864a7f). Every
     chain pulls with the same declared surface gravity, so twigs pull as
     hard as main limbs. The world test was loosened from `9.8 ± 3` to
     `4..20 m/s²` to pass.
  2. **`surface_g` and `r_meters` are baked into capsules at generation.**
     `Capsule.g = surface_g / r_meters` (`crates/h3-terrain/src/tree.rs`,
     `testworld.rs`). `Cmd::SetParams` doesn't regenerate, so console
     `param surface_g` / `param r_meters` silently do nothing until the next
     regenerate.
  3. **The player is one entity that can die**, with nothing that handles
     death. Console `damage` kills entity 0: it leaves the spatial hash, but
     the body keeps playing, and `respawn` doesn't revive it. The camera is
     a plain field (`World.cam: M4`) tied to the body.
  4. **Interest regions are held only by the player.** `apply_commands`
     passes `&[(player, at)]`; the M1 spec says every alive entity.
- The user decided:
  - **Gravity depends on branch size** (thicker branches pull harder), as on
    `main` before c864a7f.
  - **The player is two entities:**
    1. the **body**: hitbox, health, can die;
    2. the **camera**: unkillable, follows the body by rules. It keeps
       rendering when the body is dead, and **teleports to the body on
       respawn**.
  - **Keep GitNexus** (`CLAUDE.md`, `AGENTS.md`, `.claude/skills/gitnexus-*`).
    Per those files, run its impact analysis before each edit and
    `detect-changes` before each commit.

## Ground rules for this work
- Behaviour on the default world returns to `main`'s, except for what is
  listed here.
- The golden fingerprints (`crates/h3-terrain/tests/golden.rs`) must not
  change: gravity isn't hashed, and nothing here touches generation
  geometry.
- `h3-engine` still depends only on `h3-space`.
- Every task:
  - `cargo test --release --workspace`;
  - `cargo clippy --workspace --all-targets -- -D warnings`;
  - `cargo fmt --all -- --check`;
  - `cargo build -p tree_of_life_gd`.
- Probes (`cargo run --release -p h3-cli -- probe all --workers 3`) stay
  within ±10% of `main`.

---

## F1: gravity depends on branch size again, read live
**Goal.**
- Each chain's surface gravity is `surface_g · tanh(r) / tanh(girth)`, where
  `r` is the chain's radius at its closest point. That is `main`'s rule:
  `surface_scale` in `gravity.rs` before c864a7f.
- `surface_g`, `r_meters` and `girth` are read **live** at query time, not
  baked.
- The per-solid declared value stays, but as a **dimensionless multiplier**.

**Current code.**
- `crates/h3-terrain/src/gravity.rs`:
  - `axis_gravity(caps: &[Capsule], p: &V4) -> V4` uses `g0 = c.g` (R/s²)
    and `profile(d, r)`;
  - `GravityModifier { scale }` and `apply_mod`.
- `crates/h3-terrain/src/solid.rs`: `Solid.g` (line ~61), `Capsule.g` (line
  ~167), copied in `c.g = solid.g` (line ~257).
- `tree.rs:199` and `testworld.rs:110,142`: `g: params.surface_g /
  params.r_meters`.
- `core/src/world.rs`: `SnapField`/`OwnedField` carry `grav:
  GravityModifier`; `TerrainQuery::gravity` and `FieldQuery::gravity` call
  `axis_gravity(&snap.gravity, …)` then `apply_mod`.
- To see `main`'s formula: `git show f9d9a45:crates/h3-terrain/src/gravity.rs`.

**Change.**
1. **Rename** `Solid.g` → `Solid.g_rel` and `Capsule.g` → `Capsule.g_rel`.
   - Dimensionless; 1.0 = this world's standard pull.
   - Generator A (`tree.rs`) sets `g_rel: 1.0`.
   - Test worlds (`testworld.rs`) set `g_rel: 1.0`; their callers can
     override it.
   - `solid.rs` keeps copying it to each capsule.
2. **Restore** `pub fn surface_scale(r: f64, girth: f64) -> f64 { r.tanh() /
   girth.tanh().max(1e-12) }`.
3. **New signature:**

   ```rust
   /// Gravity at `p` (a tangent, R/s²) from chains listed contiguously in `caps`.
   /// `g_main` is a main limb's surface gravity in R/s² (`surface_g / r_meters`);
   /// a chain of radius r pulls with `g_main · g_rel · surface_scale(r, girth)` at
   /// its surface.
   pub fn axis_gravity(caps: &[Capsule], p: &V4, girth: f64, g_main: f64) -> V4
   ```

   Inside: `let g = g_main * g_rel * surface_scale(r, girth) * profile(d,
   r);`, where `g_rel` comes from the closest capsule (as `g0` does now).
4. **Live parameters through the snapshot fields.**
   - `SnapField` and `OwnedField` (`core/src/world.rs`) get back `girth:
     f64, g_main: f64`, next to `grav: GravityModifier`.
   - Fill them from `self.params.rules.girth` and `self.params.surface_g /
     self.params.r_meters` everywhere they are built:
     - `World::field()`;
     - `World::query()`;
     - the physics substep loop;
     - the debug mesher.
   - Grep for `grav: self.grav_mod` to find every place.
   - Every `axis_gravity(...)` call passes them. `apply_mod` stays after it.
5. **Remove the baking:**
   - drop `surface_g`/`r_meters` from `Solid` construction;
   - remove the `SetParams` gap. Nothing needs regenerating now, because
     gravity reads params live.
6. **Docs:**
   - `gravity.rs` module doc: put back "surface gravity grows with width",
     keeping the modifier paragraph;
   - `params.rs`: the `surface_g` doc says "of a main limb (radius
     `girth`); thinner chains pull less".

**Tests.**
- In `gravity.rs`:
  - `surface_scale(girth, girth) == 1`;
  - a capsule twice as thick (radius 2·girth) pulls with `tanh(2·girth) /
    tanh(girth)` times the pull at the same `profile` position;
  - `g_rel = 0` pulls nothing;
  - `apply_mod` scale 0.5 halves the pull (keep the existing test).
- `core/src/world.rs`:
  - restore the main-limb assertion to `(w.player.gravity_ms2 -
    9.8).abs() < 3.0`, as on `main`;
  - new test: a world, then `World::set_param("surface_g", 19.6)` (or
    console `param surface_g 19.6`), then the next `update` doubles
    `player.gravity_ms2` within 5%, **without** a regenerate.
- The golden test is unchanged and passes.

**Done when** all checks pass and the HUD's gravity readout on spawn shows
about 9.8 m/s² again.

---

## F2: interest regions from every alive entity
**Goal.** Every alive entity (body, camera, spawned creatures) holds the
cells within `AREA_RADIUS` of it, as the M1 spec says.

**Current code.** `core/src/world.rs`, `apply_commands`:
`self.engine.interest.update(&self.engine.store, &[(self.engine.player,
at)], AREA_RADIUS)`.

**Change.**
- Collect `Vec<(Entity, Position)>` with `store.each(&mut |e| if let
  Some(p) = store.pos(e) { v.push((e, p)) })`, then call
  `interest.update(&store, &v, AREA_RADIUS)`.
- Iteration order is the store's slot order, which is deterministic. The
  result is already sorted.

**Tests.** `core`: spawn an entity 2 R away from the player, then `update`:
`AreaLoaded` events include a cell near the spawned entity. Despawn it, then
`update`: `AreaUnloaded` for that cell.

---

## F3: body and camera as two entities
### Data model
- **Kinds** (`core/src/world.rs`): `KIND_BODY: u32 = 0`, which replaces
  `KIND_PLAYER`, and `KIND_CAMERA: u32 = 1`.
- **`h3-engine` store** (`crates/h3-engine/src/entities.rs`):
  - **Invulnerable entities have `health: None`.** Change `Store::damage`
    to return `false` and change nothing when `health[s]` is `None`. Today
    `None` becomes `0 − amount`, which kills.
  - Add `pub fn spawn_with(&mut self, kind: u32, at: Position, health:
    Option<f64>) -> Entity`. `spawn` calls it with `Some(SPAWN_HEALTH)`.
  - Save/replay already store `health: f64`. Change `SavedEntity.health` to
    `Option<f64>` in `save.rs`: bump `FORMAT` to 2 and add migration step
    1 → 2 (every v1 health `h` becomes `Some(h)`), with a test that loads a
    v1 byte blob. `Replay::fingerprint` hashes `None` as a fixed sentinel
    (e.g. `f64::NAN.to_bits()`, quantised as the constant
    `0x7ff8_0000_0000_0001`).
- **`Engine`** (in `world.rs`): replace `player: Entity` with `body: Entity`
  and `camera: Entity`.
  - `World::new` spawns the camera first (`spawn_with(KIND_CAMERA, at,
    None)`), then the body (`spawn(KIND_BODY, at)`).
  - Keep the old accessor `player_entity()`, returning `body`, plus add
    `camera_entity()`.
- **Life state:**

  ```rust
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub enum Life {
      Alive,
      /// Died at `tick`; `at` is where the body was. Respawns when the timer runs out
      /// or the player presses the respawn key.
      Dead { tick: u64, at: Position },
  }
  pub const RESPAWN_DELAY_S: f64 = 3.0;
  ```

  `World.life: Life`, starting as `Alive`.

### Camera rules (pure function, unit-testable)
New module `core/src/camera.rs`:

```rust
//! The camera is its own entity: it follows the body by rules, and keeps
//! rendering while the body is dead.
pub enum CamMode {
    /// Eyes (first person) or behind and above (third person): today's update_camera.
    Follow,
    /// The body is dead: hold the last view, drift up and back slowly
    /// (DEATH_RISE_M, DEATH_BACK_M over DEATH_EASE_S), looking at the death point.
    Spectate { at: Position },
    /// One frame: jump to the body's view with no easing (respawn, teleport).
    Snap,
}
pub struct Camera {
    pub frame: Frame,      // h3_space::frame::Frame: its own cell + matrix
    pub lag: M4,           // was World.cam_lag
    pub boom: f64,         // was World.boom
    pub mode: CamMode,
}
```

- **Move** the bodies of `World::update_camera` (`world.rs` ~1072–1110) into
  `Camera::follow(&mut self, body: &Player, dt, gravity_turn,
  third_person, clear: impl Fn(V4, V4, f64) -> f64) -> f64` (returns
  `unfelt_turn`).
  - The logic is unchanged, except the result is stored as `frame = Frame
    { cell: body.cell, m: c }` instead of `World.cam`.
  - `World.cam`, `cam_lag` and `boom` are removed; their uses point at
    `self.camera`.
- **`Camera::spectate(&mut self, at, dt)`:**
  - ease the frame back and up from its current pose (boosts in its own
    frame), keeping the view direction aimed at `at`;
  - recharts (`Frame::rechart`) as it moves;
  - never touches terrain (no collision needed; it only rises above the
    death point).
- **`Camera::snap(&mut self, body: &Player, third_person)`:**
  - `lag = IDENTITY`;
  - `boom` = the full third-person distance, or 0;
  - `frame` = the body's view, as `Follow` with `dt` → ∞;
  - `mode = Follow`.
- **The view is the camera's, in the camera's cell:**
  - `World::view()` returns `self.camera.frame.m.linv()` re-expressed in
    the **render cell**;
  - add `pub fn render_cell(&self) -> Cell { self.camera.frame.cell }`;
  - every `chart_map(x, self.player.cell)` used **for drawing** uses
    `render_cell()`:
    - `World::chart_of` (`world.rs` ~1277);
    - lights (~760);
    - `home_in_camera`, `grapple_in_camera`, `gravity_camera` (~1183–1306);
    - `gd/src/meshes.rs:267` (`charts_of`) reads
      `self.world.render_cell()`.
  - While alive this equals `player.cell`, so nothing visible changes.

### Death and respawn flow (in `World::update`)
1. **Death.**
   - In `apply_command`, after `Damage`/`Despawn` kills
     `self.engine.body`:
     - set `life = Dead { tick, at: body position }`;
     - `camera.mode = Spectate { at }`;
     - `spatial.remove(body)`;
     - push `Event::Died { e: body }`.
   - Hide the avatar: `World::avatar()` returns `None` while `Dead`.
2. **While dead.**
   - Skip the player's physics and dig input entirely: no `step`, no
     `sculpt`, no grapple.
   - Still run, every frame:
     - the streamer position (`send_pos`), which follows the **camera** so
       its surroundings stay loaded;
     - `update_camera` → `Camera::spectate`;
     - lights, comfort, HUD.
   - The HUD gets `"life": "dead"` and `"respawn_in": seconds` in its info
     dict (`gd/src/hud_info.rs`); `godot/ui/hud.gd` shows "Respawning in N
     s — press R".
3. **Respawn,** when `RESPAWN_DELAY_S` of engine ticks have passed, or on
   console `respawn` / a new `FrameInput.respawn` flag (HUD key R):
   - call the existing `World::respawn()` (body placed on the spawn chain);
   - `self.engine.body = store.spawn(KIND_BODY, at)`: a **new** handle (the
     old one stays dead, so stale handles can't touch the new body);
   - `spatial.insert`;
   - `Event::Spawned { e: body }`;
   - `life = Alive`;
   - `camera.snap(&player, third_person)`, which teleports the camera to
     the body.
   - `send_pos` now follows the body again.
4. **Which entity `send_pos` follows:**
   - `Alive` → the body;
   - `Dead` → the camera frame's position.
   - The camera entity's `store.set_pos` / `spatial.move_to` are synced
     every frame from `camera.frame.pos()`.
5. **Console** (`core/src/console.rs`):
   - `damage <amount>` targets the body (unchanged);
   - new `kill` (damage = body health);
   - `respawn` works while dead and while alive;
   - `teleport` while dead moves the camera only and answers "dead:
     camera moved".
   - The answer for a lethal `damage` is "body died; respawning in 3 s".

### Tests (`core/src/world.rs` and `core/src/camera.rs`)
- `camera_is_unkillable`: `Damage { e: camera, amount: 1e9 }`, then
  `update`: the camera is alive, no `Died` event.
- `death_keeps_rendering`:
  - `kill`, then 30 `update`s;
  - `life` is `Dead`;
  - `view()` changes each frame (spectate drift) and stays finite;
  - `render_cell()` stays valid;
  - the snapshot keeps fields (the streamer follows the camera);
  - `avatar()` is `None`.
- `respawn_snaps_camera`:
  - `kill`, then advance past `RESPAWN_DELAY_S`;
  - `life == Alive`;
  - a new body handle ≠ the old one;
  - the old handle isn't alive;
  - `camera.frame.pos().dist(body pos)` < 3 m in third person / 0.1 m in
    first person, **in the same frame** (no easing).
- `stale_body_handle_is_inert`: after respawn, `Damage { e: old_body }`
  does nothing.
- `nearby_finds_body_and_camera` while alive (replaces the existing
  `nearby` assertion, which used `KIND_PLAYER`).
- `save.rs`: v1 → v2 migration test; round-trip with an invulnerable
  entity.
- The scenario fingerprint changes (a second entity now exists): update
  any stored expected value, and keep the "two runs agree" check.

### Godot
- `gd/src/api.rs`: `respawn()` already exists; add `is_dead() -> bool` and
  `respawn_in() -> f64`.
- `godot/ui/hud.gd`:
  - a death overlay (fade 30% to black, centred text);
  - R calls `world.respawn()` while dead.
- `gd/src/meshes.rs:267`: use `render_cell()`.
- **Smoke test** (`godot/tests/smoke_test.gd`): `console("kill")`, wait 1
  s, screenshot `dead.png`; `console("respawn")`, wait 1 s, screenshot
  `respawned.png`. Both must show terrain (not black). `SMOKE OK` still
  printed.

---

## F4: housekeeping
- Commands apply once per frame when ≥1 tick is due. Change `World::update`
  to call `apply_commands` once **per due tick** (loop `for _ in 0..due`),
  so a replay of N ticks applies the same commands whatever the frame rate.
  Test: the same scenario at frame dt 1/30 and 1/120 gives the same
  fingerprint.
- `time_scale`: allow 0 (pause): clamp to `0.0..=8.0`; at 0 skip physics
  but keep rendering and the camera.
- Leave the 4d929a1 commit message about `Probe::Unreachable` alone
  (history isn't rewritten).
- Compare CI's probe artifact with M0's numbers and note the result in the
  merge PR.
- README "How it works": one sentence each on the camera entity and on
  death/respawn.
- `docs/PLAN.md` "Gravity and potential": state the decision. "Surface
  gravity scales with chain radius (`tanh r / tanh girth`), times a
  per-solid `g_rel` and the global `GravityModifier`; params are read
  live."

## Order and commits
1. "Gravity scales with branch size again, read live" (F1).
2. "Interest from every alive entity" (F2).
3. "Unkillable health: None; save format 2" (the store and save parts of
   F3).
4. "Camera entity and render cell" (the camera module and render cell, no
   death yet; nothing visible changes).
5. "Death and respawn: spectate, then snap the camera to the body" (the
   rest of F3, plus Godot).
6. "Docs: gravity decision, camera and death" (F4).

## Done when
- All checks are green locally and in both workflows.
- Probes are within ±10%; golden fingerprints are unchanged.
- In-game:
  - spawn gravity reads about 9.8 m/s²; a twig pulls less;
  - `param surface_g 20` takes effect at once;
  - `kill` shows the death overlay with terrain still drawn, the camera
    drifting;
  - after 3 s, or on R, the body respawns and the camera is at it in the
    same frame.
