# M3: one spider — development plan

A step-by-step plan for an implementing agent, in two parts: **M3a**, a
spider that walks, and **M3b**, a spider that decides where to. Do the
tasks in order, one commit each.

## Why M3
- It is the first thing in the world that isn't you. Everything M4 needs a
  hundred of has to work once: a creature on the tick, on any ground, saved,
  drawn and told what to do.
- M2's spider only looks alive. It is moved by the front end, a script puts
  its feet under their rest points every frame, and they slide.

## Facts this plan builds on
- **The tick** (`h3-engine/tick.rs`) is 1/60 s. Commands, activation and
  interest run on it. The body doesn't: `World::update` steps it once per
  frame in substeps of at most 1/120 s, so two frame rates give two paths.
- **Active entities** keep the ground around them loaded, up to 2 R from
  you; dormant ones don't tick.
- **Queries** answer Hit, Miss or NotLoaded (`h3-engine/query.rs`), and
  `World::query()` gives the drawn surface, edits included.
- **`LocalFrame`** (`h3-space/local.rs`): metres, y up, −z ahead.
- **Gravity pulls toward the axis** of a branch, so under a branch is as
  good a place to walk as the top.
- **IK in Godot:** `TwoBoneIK3D` pulls eight feet to eight markers and
  needs a pole node per leg (`godot/creatures/spider.gd`).
- **Saves:** the world's (`TOL1`, format 3) holds edits and lamps; the
  engine's (`H3ES`) holds entities. The world doesn't use the second one.

## Non-goals
- No damage, no hunger, no nests: M4 and the slice after M3.
- No swarm LOD: one skeleton per spider.
- No jumping between branches.

---

# M3a: it walks

## T1: split `world.rs`
**Goal.** Room to work. The file has 3,165 lines, 1,300 of them tests.

**Change.** The physics field goes to `world/field.rs`, the tests to
`world/tests.rs`. Nothing else changes.

**Done when.** The same tests pass, and no line of code differs but `use`
and visibility.

## T2: the body steps on the tick
**Goal.** Ground rule 2 for the player too: what happens doesn't depend on
the frame rate.

**Current code.** `World::update` steps the body by the frame's `dt`; third
person takes gravity's turns of "up" out of the camera step by step.

**Change.**
1. Each due tick: commands, creatures, then the body, in two substeps.
2. Between ticks the body is shown part of the way from its last place to
   this one (`World::shown`). The camera, the avatar and the brush use that.
3. Looking around is still immediate: the mouse turns the last place, this
   one and the shown one together.
4. Keys that act once (jump, hook, flight) wait for the next tick if the
   frame has none.
5. How far gravity turned the view comes from comparing shown frames.
6. A frame may now yield 3 ticks, not 2: the front end caps a frame at
   0.05 s, and 20 fps must not mean slow motion.

**Tests.**
- The same walk at 30, 60 and 144 fps ends in the same place, to the bit.
- At 144 fps the shown body moves every frame and never backwards.
- A jump pressed in a frame without a tick still happens.

**Done when.** The existing camera, death and freeze tests pass.

## T3: a walker (Rust, headless)
**Goal.** Feet that stay where they are put, on any ground, for any number
of legs.

**Change.** New crate `crates/h3-sim` (needs `h3-space`, `h3-engine`),
`walker.rs`:

```rust
pub struct Leg { pub rest: [f64; 3], pub group: usize }
pub struct Gait {              // data: one per kind of creature, metres, seconds
    pub legs: Vec<Leg>,
    pub drift: f64,            // a leg further than this from its rest point steps
    pub reach: f64,            // and the body waits rather than pull it past this
    pub step_time: (f64, f64), // shortest, longest
    pub lift: f64,
    pub accel: f64, pub turn_accel: f64,
    pub settle: f64,           // how fast (1/s) the body follows its feet
}
pub struct Walker { pub frame: LocalFrame, /* feet, speeds */ }
```

1. *Footholds.* From the rest point where the body will be when the foot
   lands, look straight down; if there is nothing, look inwards, so feet
   hold on to a twig thinner than the spider. NotLoaded: the foot stays.
2. *Groups.* Legs step in groups (two of four for a spider) and one group at
   a time. A group starts when one of its legs has drifted too far.
3. *Speed.* As the worst foot nears its reach the body slows, and it stops
   there. A body never leaves its feet behind.
4. *Body.* "Up" is the plane of the feet blended with gravity, height is
   the ground's under the body. Both ease in.
5. *Where the body will be* follows the ground too: 0.3 m straight ahead on
   a thin twig is in mid-air.

**Tests**, on analytic ground (a plane and cylinders of 0.2 to 220 m):
- a planted foot never moves, and is on the surface;
- no leg is ever longer than it is;
- two groups are never in the air together;
- it walks round and under a cylinder and comes back to where it began;
- unknown ground stops it, without NaNs, and it goes on when it is known;
- every direction, turning, at 1, 2 and 4 m/s: it never gets stuck;
- a six-legged gait works by changing data only.

## T4: creatures in the world
**Change.** `core/src/world/creatures.rs`:
- kind 2 is a spider; the console and scenarios say `spawn spider`;
- an active one ticks: a walker is made when its ground is loaded, kept
  while it sleeps, and dropped with the entity;
- the store and the spatial hash follow the walker;
- `order <ahead> <turn>` orders every spider about, until M3b (`walk` is
  already the player's).

**Tests.** A spawned spider stands; ordered to, it walks; it sleeps past
2.2 R and walks on after; removing it removes everything; the fingerprint is
the same at two frame rates.

## T5: saves hold creatures and you
**Goal.** Quit under a branch, come back under the same branch.

**Change.** `TOL1` format 4 ends with an engine section: its length, the
`H3ES` bytes, your frame, pitch, mode, home and velocity, and each
creature's frame. A length of 0 is allowed, and formats 1–3 have none: those
start you at the spawn, as now.

**Tests.** Round trip with creatures; a stored format-3 file loads; every
truncation of a format-4 file is an error and none a panic; a corrupt frame
is refused.

## T6: the spider on screen
**Change.**
- The bridge makes a model for each spider in view range and removes it when
  the entity goes. It places the model by the walker's shown frame.
- `HyperWorld.creatures()` returns packed arrays: ids, speeds, feet in
  metres. `spider.gd` moves the markers to the feet, and nothing else.
- Debug view (`gait on|off`): foot targets coloured by group, body axes.

**Tests.** `spider_test.gd`: one spider walks round a 3 m branch and its
planted feet, as Godot poses them, stay within 2 cm of one place.

## T7: probe
**Change.** `h3-cli probe gait`: a spider walks round, under and along
cylinders of 1, 3 and 220 m and the default world's trunk. It prints the
worst slide, the worst reach and µs per tick, and fails on a slide or a
stretched leg. CI runs it.

---

# M3b: it decides

## T8: Luau
**Goal.** Behaviour as content (ground rule 6): files, reloaded while the
game runs, unable to break the game.

**Change.** New crate `crates/h3-script` on `mlua` (Luau, vendored).
- *Sandbox:* no files, no `require`, no clock; globals are read-only.
- *Budget:* a script that runs too long is stopped by counting Luau's
  interrupts, not by the clock, so a replay agrees.
- *A failing script* is reported once with its file and line, and its
  creature stands still.
- *API*, in metres in the creature's own frame, no Lorentz matrices:
  `self:pos_of(target)`, `self:walk(speed, turn)`, `self:speed()`,
  `self.memory`, `world.tick`, `world.random()` (seeded by entity and tick),
  `world.nearby(radius)`.

**Tests.** The sandbox refuses `io`, `os`, `require`; an endless loop stops;
an error names its line; the same seed gives the same walk.

## T9: wander and chase
**Change.** `content/creatures/spider.luau`: wanders; within 25 m of you it
comes, and stops at arm's length; past 40 m it gives up. `h3-cli` and the
game read the same file.

**Tests.** Headless: it finds you from the other side of a branch; it gives
up; the fingerprint repeats.

---

## Risks
| Risk | Sign | Answer |
|---|---|---|
| mlua's Luau doesn't build on Windows | the Windows workflow is red | build it in T8's first commit, before anything uses it |
| Ticked body feels a frame late | walking feels soft | show the body ahead by its velocity instead |
| Curvature under a thin branch | feet miss | the second, inward look |

## M3 done when
- A spider walks round and under a thin branch with no foot sliding
  (`probe gait`), saves and loads there, and comes for you.
- Both workflows are green; golden hashes are unchanged.
- Findings are filled in below.

## Findings
- **Numbers** (`probe gait`, cylinders of 1, 3 and 220 m and the trunk): no
  foot slides more than the 0.1 mm that distances are good to; the longest
  leg is at 97% of its length; the worst walk makes 81% of the ordered way.
- **Cost:** 45–200 µs per spider and tick on a busy cloud machine, so 100
  of them would not fit a frame. It is nearly all ground probes. It was
  250 µs until hits stopped being bisected 48 times. M4 needs far spiders
  to walk with fewer probes. A thought costs 3.6 µs, ten times a second.
- **"Up" is square to the ground** (corrected after M3). Steps were planned
  with up against gravity, and the body stood by the plane of its feet. The
  two agree on a grown branch and nowhere else, so on dug or filled ground
  every foot always looked out of place and the spider stood still for good.
  Both now take the slope of the field 0.7 m around the body.
- **The mind forgets on a save.** `self.memory` isn't stored, so a loaded
  spider notices you again. Script state is saved with M5's format.
- **Straight below you there is no "towards".** Walking at the target's
  projection stops above it. The script goes on while that brings it
  closer, and tries a quarter turn when it doesn't.
- **"Told once"** is per script and message. The creature a script failed
  for stands still until the file changes; others go on.
- **`order`** is the console command (`walk` was the player's), `order off`
  gives the creatures their minds back.
- **T4 and T5** went in as one commit, T6 and T7 as another.
