# Plan review: M2 and the whole plan

The weak points of `docs/M2-PLAN.md` and `docs/PLAN.md`, checked against the
code and against Godot 4.7.2, and what was changed because of them. Both
plans have been amended; this file keeps the reasons.

## Context
- Reviewed after M1 landed. Facts about Godot were tried on the pinned
  build, not taken from memory.
- "Changed" means the plan now says so. "Open" needs a decision from you.

---

# M2

### P1: two tasks were already done
**Weak.** T1 (`LocalFrame`) repeats `Frame::exp`, `log` and `move_to`. T6
steps 3 and 4 plan a per-cell capsule cache and "solid nodes as one value".
`CellField` *is* that cache, and nodes never stored voxels: a skipped node
costs nothing already.
**Changed.** T1 only adds metres and "upright". T6 keeps the counters, the
margin and its proof; steps 3 and 4 are gone.

### P2: `mat4` instance uniforms don't exist
**Weak.** The plan left it open. On 4.7.2 the shader fails to compile:
"The 'SCOPE_INSTANCE' qualifier is not supported for matrix types".
**Changed.** Four `vec4`. The buffer for them is shared and fixed in size
(terrain overflowed it once), so models may use it and terrain may not.

### P3: the normals were a guess
**Weak.** "Push it forward with the same map" is right for tangents and
wrong for normals.
**Changed.** Both maps have a short exact answer:
- Klein (`bend = 0`) takes planes to planes. The plane `n·x = c` has the
  Minkowski normal `(n, n·x)`; normalise and done.
- Exp map (`bend = 1`): split `n` along and across the ray. The part along
  it goes to `(cosh s · u, sinh s)`, the part across is scaled by
  `s / sinh s`.

### P4: a cone is the wrong shape for culling
**Weak.** A cone around the view's diagonal covers about half as much again
as a wide screen shows, and needs `log_map` and `acos` per mesh.
**Changed.** Use the frustum itself. Its side planes pass through the
camera, so in H³ each is a plane with normal `n = (n, 0)`, and the signed
distance of `c` to it is `asinh⟨n, c⟩`. A ball is outside when
`⟨n, c⟩ < −sinh r`. That is one dot product, exact, and it has no NaNs to
guard against.

### P5: bounds came from three sources
**Weak.** Node boxes, capsule lists and model boxes, each with its own way
to be wrong. Node boxes don't include skirts.
**Changed.** One function: the ball around the mesh's own vertices.
Triangles are geodesic and balls are convex, so it covers the whole mesh.

### P6: the test cylinder is flat to a spider
**Weak.** Its radius is 0.22 R = 220 m. A spider with feet 1 m apart sees
under a millimetre of curvature, so IK would pass there and fail on twigs.
M3's "loop around a cylinder" would take minutes.
**Changed.** The test cylinder's radius is a parameter; the prototypes use
2–5 m.

### P7: a budget in milliseconds as pass or fail
**Weak.** `probe deck` failed above 4 ms, against ground rule 11 ("never
wall time as pass/fail"). CI machines vary by a factor of two.
**Changed.** Triangle counts pass or fail. Times are printed.

### P8: nobody measures a GPU
**Weak.** "Deck numbers" can't come from CI, which draws nothing.
**Changed.** T7 adds a `bench` that plays a fixed camera path in the real
game and prints CPU and GPU frame times. **Open:** someone has to run it on
a Deck.

### P9: small ones
- **Missing: terrain around entities.** M2 and M3 assumed it; it's now in
  (`docs/M1-REVIEW.md` B3 and B4).
- **The camera's cell, not the body's**, decides every chart. While
  spectating they differ.
- **IK classes** exist: `TwoBoneIK3D`, `ChainIK3D`, `FABRIK3D`, `CCDIK3D`
  and `JacobianIK3D`. One node solves many legs (`setting_count`), so our
  own solver isn't needed.

---

# The whole plan

### W1: the first playable slice is the last thing to come (open)
**Weak.** M9 is the first point where the game is a game. At one slice of
two weeks per milestone, part-time, that is half a year of systems before
anyone can say whether digging, wands and spiders are fun together.
**Suggested.** After M3, make a rough slice in a few days: one spider that
can hurt you, one hard-coded bolt, a beacon home. Then order M4–M8 by what
felt missing.

### W2: M3 and M4 are each several milestones
**Weak.** M3 has gait, footholds, IK, Luau with a sandbox, behaviour, debug
views and a probe. M4 has nine systems.
**Changed.** M3 is split:
- **M3a:** bodies on the tick, footholds and gait, all in Rust and testable
  headless;
- **M3b:** Luau and the spider's behaviour.

M4 should be split the same way when it comes: damage first, then numbers.

### W3: Godot can't instance skinned meshes
**Weak.** "Instanced models with GPU skinning" isn't something Godot
offers: `MultiMesh` draws rigid meshes only. 100 skeletons with 8 legs of
IK each is main-thread work on a Deck.
**Changed.** Spiders in the distance are drawn as rigid parts: one
`MultiMesh` per kind of leg segment, posed from the gait in Rust. Only the
nearest few get a skeleton. M4's probe decides how many.

### W4: "terrain is free" in co-op needs identical trees
**Weak.** Ground rule 8 says floats differ between machines. Co-op assumes
every machine grows the same tree from the seed. A branch ends when its
radius drops below a limit, so one last-bit difference in `sin` can add or
remove a branch. Fingerprints agree today on Linux and Windows for three
seeds, which is luck, not a guarantee.
**Changed.** Generation moves to a pure-Rust maths library together with
the next generator version (M6), so the same code runs everywhere.

### W5: generator versions come too late
**Weak.** "Old saves always load" needs the old generator, but versions per
region arrive in M6. Any change to generation before that breaks the
terrain under old edits; the game only shows a warning.
**Changed.** Until M6, generation is frozen: the golden fingerprints may
not change.

### W6: two save formats, both called 3
**Weak.** World saves (`TOL1`: edits, lamps) and entity saves (`H3ES`)
each have a format 3, and M5 speaks of "format 4". Entities aren't in world
saves at all.
**Changed.** The world save gets an engine section in M3a. M5 names the
file it migrates.

### W7: nothing for a gamepad
**Weak.** The floor is a Steam Deck. The game reads keyboard and mouse keys
directly, and no milestone mentions a controller, rebinding or text sizes.
**Changed.** M9 gets input actions, gamepad and a readable HUD at 800p.
**Open:** if you play-test on a Deck earlier, move it to right after M3.

### W8: no milestone owns sound
**Weak.** Audio is in the systems list and nowhere in the order of work.
**Changed.** M9 gets footsteps, digging and wind.

### W9: finished tasks fill the plan
**Weak.** Two thirds of `docs/PLAN.md` were M0's and M1's step-by-step
tasks, with facts that are no longer true. An agent reading the plan to
learn the design reads old instructions instead.
**Changed.** They moved to `docs/M0-M1-TASKS.md`, unchanged.
