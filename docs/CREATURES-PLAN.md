# M4b: a centipede and a beetle that flies — development plan

Two more creatures before anything else, each of which can do something the
spider can't: one has a long body, one flies. Swarms wait until after the
wands.

## Why now
- One kind of enemy is one kind of fight. The spider comes at you and bites.
- What a creature is was written for the spider alone, in eight files. The
  second one pays for that, and every later one is cheap.

## Facts this plan builds on
- **The walker** (`h3-sim/walker.rs`) is driven by a `Gait`: legs with hips
  and rest points, in groups that step in turn. A six-legged gait is tested.
- **Up** for a creature is away from the ground around it, so it walks round
  and under branches, and over what you dug.
- **Models** are glTF files made by a script in `tools/`, posed by Godot with
  the feet from the walker.
- **A mind** is a Luau file: it senses in metres in the creature's own frame.
- **Health** is 100 for whatever spawns, and saved.

## Non-goals
- No loot, no nests, no sounds.
- No group tactics and no cheaper far creatures: that is swarms.
- Creatures don't push each other or you apart. The beetle's horn does.

---

## T1: a table of kinds
- One entry per creature: name, gait, toughness, bite (damage, reach, how
  often, push), what a bolt can hit, how common it is, its script.
- Spawning, saving, minds, fights and drawing go through it. Nothing outside
  the table names a spider, except the spider's tests.
- **Toughness** divides damage, so health stays 0–100 in saves and scripts.

**Done when.** The spider behaves as before to the last digit (fingerprints),
and a save of the version before loads.

## T2: a body in segments
- A gait may have a tail: so many segments, so far apart. Segments follow the
  way the head went, so they pass where it passed. Only the head looks for
  ground; now and then a segment checks that its own is still there.
- A leg belongs to a segment, and its hip and rest point are in that
  segment's frame. Groups run along the body as a wave.
- Such a body can't turn on the spot: the tightest bend is part of the gait.
- The save holds the segments, or a loaded one would snap straight.

**Done when.** It walks along, round and under branches and over ground dug
all over, no foot slides, neighbours stay a segment apart, and it never
freezes.

## T3: the centipede
- About 4.5 m, broad and low, twelve segments, 24 short legs. 3.2 m/s:
  faster than the spider, a little slower than your walk.
- It rushes in, bites in passing, runs on and comes round again.

**Done when.** It finds you round a branch and bites you, from anywhere the
spider does.

## T4: flight
- A gait may have wings. In the air a creature is told how fast to go, turn
  and climb. Its up still turns to be away from the nearest ground, slowly, so
  it can cross to another branch and be the right way up there.
- It keeps off the ground by itself: a script can't fly it into wood.
- Told to walk, it comes down, puts its feet out and lands on whatever side
  it is over.
- Scripts get `self:fly(ahead, turn, climb)`, `self:height()` and
  `self:flies()`.

**Done when.** It takes off, crosses to another branch, lands on top, on a
side and underneath, and is never inside wood.

## T5: the rhinoceros beetle
- About 1.7 m, six legs, a horn, wing cases that open. It takes five bolts.
- On foot it is slow. When you come close it takes off, lines up and charges;
  the horn hurts more than a bite and throws you. Then it lands and rests,
  and that is when to shoot it.

**Done when.** The throw is felt but can't push you into wood, and a player
who steps aside is missed.

## T6: all of it in the game
- They come by themselves too: half spiders, a quarter each of the others.
  The setting is now called **Wild creatures**.
- A Godot test spawns each kind, checks feet, segments and wings, and takes
  pictures. The gait probe walks the centipede as well.

## Findings
- **Short steps at speed stutter.** A step lasts whole ticks; at 3.4 m/s and
  three groups the rounding ate the reserve, and the first centipede ran at
  0.2 to 3.4 m/s in turns. Two groups and a longer reach run evenly at every
  speed. The beetle had the same fault at 1.6 m/s.
- **The centipede was all legs.** It is broad and low now, on legs of 0.56 m
  instead of 0.9 m. It is wider than a 1 m twig and slow on one.
- **A long body costs** 0.35 to 0.45 ms a tick, four to eight times a spider,
  nearly all of it probes. Fine for the two or three there are; swarms need
  the cheaper walk planned for them.
- **Folded wings showed** behind the cases. They are folded to half their
  length, as real ones are.

An independent review of the finished work found these, all fixed, each with a
test that failed before:
- **A narrow hole under a long body** left it hanging. The remembered way slid
  to the walls of the hole and the body spanned the gap. The way is strewn
  anew now wherever it moved, and all of it moves together: before, parts
  jumped half a metre a tick while you dug.
- **The beetle could be outwalked.** It stopped to aim, and whoever walked on
  was out of range before it was done. It keeps up now while it aims.
- **It never rested** after a hit high above the ground: the rest ran out on
  the way down. It counts from the landing now.
- **Its throw** sent you 40 m up from a 1 m branch, whose pull is soon behind
  you. It is weaker where the pull is.
- **In a tunnel narrower than 1.6 m** it was thrown from wall to wall. It
  keeps to the middle.
- **A save under a reused handle** showed a spider with the centipede's model,
  and one made in the moment of a kill lost where everybody was.
