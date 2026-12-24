# M1 review: the pull request that landed the kernel

What a review of [pull request 4](https://github.com/ImSpaceLover/tree_of_life/pull/4)
("M1: spider kernel, terrain queries, console + fixes") found on `main` at
9b5a3d5, and how each problem was fixed.

## Context
- The pull request brought M1 (tasks T3–T7) and all of `docs/M1-FIXES.md`
  (F1–F4) to `main`.
- **The Windows build on `main` was red.** `time_zero_freezes_the_world_but
  _not_the_camera` failed there: the frozen body moved. It passed on Linux
  by luck of rounding (B1).
- Each finding B1–B16 has a test of the same name in
  `core/src/world/m1_review_tests.rs`. All of them failed before the fixes and
  pass now.
- The golden fingerprints didn't change, so no world changed shape.

---

## The frozen world and the spectator

### B1: a frozen world still acted on input
**Problem.** With `time 0` the body was still stepped with `dt = 0`, which
runs the push-out passes and moves it by rounding errors. Dig, fill and lamp
buttons worked too.
**Fix.** A frozen world takes only the look from the body's input; nothing
is stepped.

### B2: the spectator's buttons dug from the body
**Problem.** While flying the spectator camera (or dead), the dig button dug
wherever the body had last aimed.
**Fix.** `World::update` gates dig, fill and lamps on the body being the one
in control.

### B3: the body lost its ground
**Problem.** Streaming followed the camera only. With the spectator 1 R away
the snapshot no longer covered the body, and it fell through the bark.
**Fix.** `Cmd::Pos` carries `others`: the body and every active entity. The
streamer puts the fields and gravity sources around them into the snapshot.

### B4: active entities had no terrain
**Problem.** The same gap for entities: a probe from an active entity away
from the player answered `NotLoaded`. M3's spider would have stood still.
**Fix.** Same as B3.

### B8: the death camera never stopped
**Problem.** The drift above the body added up every frame, so the camera
rose for as long as the body was dead.
**Fix.** It eases to its place (`drift_s`) and stays there.

### B13: the vignette stuck
**Problem.** Freezing while moving left the screen edges dark.
**Fix.** The vignette fades on real time when the world is frozen.

### B15: the spectator could look past straight down
**Problem.** Pitch started at 0 whatever the camera's real pitch was, so the
clamp was off by that angle, and turning rolled the view.
**Fix.** `pitch_from` reads the pitch at the start; turning keeps the
horizon level.

---

## Geometry

### B6: moving a frame broke it
**Problem.** Teleports and the spectator's leash replaced the position
column of a frame and kept its axes. The matrix was no longer a Lorentz
matrix; the view sheared, more with distance.
**Fix.** `Frame::move_to` carries the axes along the geodesic (parallel
transport), then re-orthonormalises and recharts.

### B7: things were drawn in the wrong chart
**Problem.** The avatar, lamps, brush and tube hiding used the *body's*
cell. The renderer uses the *camera's*. Whenever the two cells differed,
these were drawn in the wrong place.
**Fix.** All of it goes through the camera's chart.

---

## Kernel

### B5: the camera entity could go dormant
**Fix.** The camera is always active, whatever teleports.

### B9: "unkillable" covered damage only
**Problem.** `Despawn` on the camera entity worked.
**Fix.** It is refused with `RejectReason::Unkillable`.

### B10: parameters had no limits
**Problem.** `param view 1000` or `param voxel_m 0` hung the streamer.
**Fix.** `PARAM_RANGES` lists every parameter with its range. The console
answers with the range; a queued command raises `ParamRejected`.

### B11: generation settings leaked into a built world
**Problem.** Moving the girth slider changed gravity at once, while the
trees kept their old thickness until "regenerate".
**Fix.** The world keeps the parameters it was built with
(`WorldParams::with_generation_of`) until it is regenerated.

### B12: a sped-up world lost time
**Problem.** The clock allows two ticks per frame. At `time 8` most ticks
were dropped, and physics ran in long steps that could tunnel.
**Fix.** Both the tick limit and the substeps scale with the time scale.

### B14: digging by hand raised no event
**Fix.** The dig button emits `TerrainChanged`, as a queued dig does.

---

## Found on the way
- **A new world could stand on the old one's ground (B16).** Loading a save,
  regenerating or clearing edits left the streamer's unread messages in the
  queue; the first old snapshot was taken for the new terrain, and the body
  fell through where the ground should have been. Small digs still on their
  way could even end up in the new world's edit list. Messages now carry an
  epoch, and those from before the restart are dropped.
- **Saves forgot freed slots.** After loading, a slot freed before the save
  could be handed out with its old generation, so an old handle pointed at
  a new entity. Save format 3 stores the freed slots; formats 1 and 2 still
  load.
- **Damaged entity saves** could ask for gigabytes (one huge slot number) or
  hold duplicates. They are refused as `Corrupt`.
- **Probes stopped short.** A sphere trace ended up to one step above the
  surface, so feet would have hovered. It now steps through and bisects.
- **Probes said "miss" while trees were still streaming in.** They say
  `NotLoaded` until the snapshot is complete.
- **`nearby` lost precision** at indices past 2^53; it uses cell distances
  now.
- **Scenarios ignored `seed`.** Every scenario ran in seed 1's world.
- **The smoke test didn't run.** It had two parse errors, and its asserts
  only stopped the script. It now parses, fails with exit code 1, and runs
  in CI without drawing (`tools/smoke.sh`, about a minute).

## Not done
- **GitNexus.** `CLAUDE.md` asks for its impact analysis before edits. The
  index isn't in the repository and building it was refused in the session
  that made these fixes, so callers were checked by reading instead.
