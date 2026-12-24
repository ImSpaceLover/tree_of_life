# Project review: the code as a whole

A read of the whole codebase after M1 (`main` at 9b5a3d5 plus the fixes in
`docs/M1-REVIEW.md`). What holds up, what is weak, and what to do about it.
Each weak point says when it matters: **now**, **M2**, **M3** or **later**.

## Context
- About 20,000 lines: `h3-space`, `h3-terrain`, `h3-engine`, `core`,
  `h3-cli`, `gd` in Rust; the HUD, shaders and tests in Godot; the first
  WebGL prototype in `web/`.
- Read by hand; the prototype in `web/` only skimmed. Bugs in the pull
  request itself are in `docs/M1-REVIEW.md`; the plans are reviewed in
  `docs/PLAN-REVIEW.md`.

## What holds up
- **The geometry core.** Cell charts, exact integer shifts between them and
  `Position`/`Frame` keep precision anywhere in the world. Nothing outside
  `h3-space` has to know about it.
- **Edits.** Baked bricks make the thousandth scoop as cheap as the first.
- **The streamer.** Nearest first, uploads confirmed by the front end,
  edited chunks swapped together: no holes and no blinking.
- **The kernel is separate.** `h3-engine` knows no terrain and no Godot, so
  spiders can be tested headless.
- **Golden fingerprints** catch accidental changes to generation, on Linux
  and Windows.

---

## Fixed with this review

### R1: a crash while saving lost the save
**Problem.** `save_world` wrote straight over the old file. The game
autosaves on quit, the moment a crash or a shutdown is most likely.
**Fix.** It writes `<path>.tmp` and swaps at the end.

### R2: an unreadable autosave was overwritten
**Problem.** If the autosave didn't load, the game started a fresh world and
replaced the autosave with it on quit.
**Fix.** The unread file is kept as `autosave.tol.unread`.

### R3: damaged world saves loaded as garbage
**Problem.** `edits::load` took any bytes as numbers: a radius of 1e9 or a
curvature radius of 0 hung the streamer.
**Fix.** Values no world can have are refused as `LoadError::Corrupt`.

### R4: the README was out of date
**Fix.** Load is F10, not F9 (F9 is the console); charts are per-cell
materials, not instance uniforms; the smoke test has two scripts.

---

## Still weak

### R5: nothing is culled (M2)
Every mesh has a ±1e7 bounding box, so Godot draws about 5 M triangles
wherever you look. This is the biggest cost on a Steam Deck. M2 T5 fixes it.

### R6: a world save holds edits and lamps only (M3)
The player's position, home, health and the engine's entities are not
saved; loading puts you back at spawn. `h3-engine::save` can store
entities, but nothing calls it. **Do:** add an engine section to the world
save before anything worth keeping lives there.

### R7: physics doesn't run on the tick (M3)
Commands apply per tick (1/60 s), but the body moves per frame in substeps
of whatever length the frame leaves. A replay therefore can't reproduce the
player, and co-op can't predict it. **Do:** step bodies on the tick and
interpolate the camera between the last two.

### R8: far teleports land on nothing (later)
After a respawn or teleport across several R the body has no ground until
the next snapshot. `wait_for_ground` blocks the frame on load and respawn;
the console's `teleport` doesn't wait. **Do:** hold the body still while
the ground answers `NotLoaded`.

### R9: `core/src/world.rs` is over 3,000 lines (M3)
Input, physics, edits, commands, respawn, lamps, draw lists and half of the
tests live in one file. **Do:** split it by system, with moves only, before
M3 adds creatures to it. `cells_near` also exists twice (`field.rs` and
`interest.rs`); it belongs in `h3-space`.

### R10: silent limits (later)
- `cells_near` stops at 4,000 cells without a word.
- `versions` and `key_versions` in `terrain.rs` never shrink, so memory
  grows slowly with every place visited and dug.
- `schedule` and `invalidate_region` search `targets` linearly. It's fine
  at 3,000 chunks, not at 30,000.

### R11: diagnostics in shipping code (later)
`H3_SLOW_MESH_MS` slows down meshing in release builds too. Move it behind
the `dev` feature.

### R12: "loaded" and "close enough" are two different sizes (M3)
An entity is active when its cell is held by the player's interest (0.3 R)
**and** it is within 2 R. The first always wins, so the 2 R rule never
does anything. **Do:** decide one radius when M3's spiders need it; each
active entity also costs the streamer a field lookup around it.

### R13: `web/` is unmaintained (later)
1,200 lines of the first prototype, unused and untested. Fine as a
reference; nothing should be ported to it.

### R14: no measurement on real hardware (M2)
Every number so far comes from CPU probes or software rendering. Neither
says anything about a Steam Deck's GPU. **Do:** an in-game benchmark that
anyone can run and paste back (M2 T7).
