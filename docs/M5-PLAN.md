# M5: terrain and materials — development plan

Where you dig starts to matter. **M5a** gives the wood you walk on an inside:
bark, wood, heartwood and pockets of resin, each with its own look, hardness
and yield. **M5b** makes the world vary from place to place, without changing
a single branch of the worlds people already have.

## Why now
- All ground is the same stuff. A hole is only a hole, and digging gives you
  nothing.
- The inventory (M6) needs something to put in it, and wands (M7) are carved
  from heartwood.
- Two halves, because they carry different risks. The first can't break an
  old save. The second could.

## Facts this plan builds on
- **The field** (`field.rs`) is a smooth union of tapered capsules with bark
  relief. At any point the winning capsule, the distance to its axis and the
  place along it are known, and thrown away.
- **Edits** are baked into bricks of 8³ distances per cell (`bake.rs`). When
  an edit is baked, the value before and after is at hand for every point it
  changes, on the streamer's thread. No other place knows both for free.
- **Bricks are rebuilt** by replaying the edit list whenever a tree streams
  in. Whatever is paid out must not be paid again then.
- **A scoop** is a ball that reaches 0.35 m into the ground, about 1 m³ with
  the usual brush, so only a few voxels. Counting voxels would give 0 or 3.
- **Digging by hand** happens once a frame, not on the tick: 12 scoops a
  second at 60 frames, 10 at 30.
- **Filling** is free and has no limit.
- **Far branches** are tubes that show bark. Near ones are voxels, coloured
  by the nearest branch, so the inside of a hole looks like bark too.
- **The golden test** fixes the shape of generator 1, not its colours.
- **Saves** hold one generator version and write the current one over it.
  With a second version that would ruin old worlds.

## Non-goals
- No inventory, no items, no crafting: M6 and M7. M5 only keeps count.
- No `Shape` trait. Tubes, balls and planes are a `CapsuleKind`; the trait
  comes with the structures that need it (M8).
- No slippery, burning or rotting ground, no liquids.
- Leaves and spores stay drawn only.
- Creatures and scripts don't sense materials.

---

# M5a: what the wood is made of

## T1: digging on the tick
- The hand's scoop moves from the frame into the tick, one every 5 ticks, as
  bolts already do. A short press is never lost, and the first scoop comes at
  once.
- A frozen world, a dead body and a spectator still don't dig.

**Done when.** Held for a second it digs as often at 20, 60 and 144 frames a
second.

## T2: materials
- A table (`h3-terrain/materials.rs`), like that of the creatures. An entry
  has a name for saves, one for people, a colour, how deep a scoop bites and
  whether it gives anything:

| Material | Where | Bite | Gives |
|---|---|---|---|
| wood | everywhere else | 1.0 | yes |
| bark | the outer 4% of the radius, 4 to 10 m | 1.0 | yes |
| heartwood | within 45% of the radius of the axis, in branches thicker than 40 m | 0.4 | yes |
| resin | pockets 3 to 8 m across, from the bark down to about 30 m | 0.7 | yes |
| packed | what you filled in | 1.0 | no |

- The material of generated ground is a function of the place and the branch:
  computed, never stored. It is apart from the distance, so the golden shapes
  can't move. It gets a golden hash of its own.
- Sizes are shares of the radius or of R, never metres: generation doesn't
  know metres.
- Resin pockets sit on a grid along and around the branch, one place in three
  filled, in the branch's own coordinates, so they don't break at cell
  borders. Some touch the surface: that is how you find them.
- Filled ground stores its material beside the distance, only in bricks where
  something was filled in.

**Done when.** The same point has the same material from every cell and at
every level of detail; bark, wood and heartwood follow each other in a shaft
dug to the axis.

## T3: what digging gives
- While an edit is baked, each grid point counts as so many whole cm³ of its
  material before and after. The difference is what was dug out.
- The amount depends on the field alone. Digging the same place twice gives
  nothing the second time, and overlapping scoops share nothing.
- Filling never makes more wood: a point that wasn't full before and is
  filled counts as packed from then on.
- Only a new edit pays. A rebake, a load or a loaded tree doesn't.
- Pieces that fall off a branch are yours too: they are edits like others.
- `World` keeps the count per material, saves it and reports it as an event.

**Done when.** The sum over many overlapping scoops equals the volume of the
hole to 2%; fill and dig a hundred times over gives nothing; load, stream
away and come back, and the count is the same.

## T4: what it looks like
- Voxel vertices take the colour of their material. Bark keeps the colour it
  has, so tubes and voxels still match and undug trees look as before, apart
  from resin on the surface.
- Coarse voxels lie metres off the true surface, so far from you bark is
  counted deeper, or it would show wood where nobody dug.

**Done when.** A shaft shows its layers; from 1 km away nothing changes
colour where voxels end.

## T5: hardness, and what you see of it
- A scoop bites as deep as the material at the crosshair allows. The outline
  of the brush shows the bite it will take.
- The HUD names the material at the crosshair while a surface is in reach,
  and shows what you have gathered, in m³.

**Done when.** Heartwood takes 2.5 times as long as wood; bark digs exactly
as before.

## T6: saves
- World format 5: a table of material names, and the number of its material in
  each edit. The living part gets the count, by name.
- Edits of older saves that filled something in are packed. An unknown name
  is packed too: a save never fails for it.
- A save of format 4 with digs, fills, a box and a loose piece is stored
  before anything changes, and has to load whole.

**Done when.** Every stored save loads whole, and what you gathered is there.

---

# M5b: a world that varies

## T7: versions side by side
- Generator 1 moves into a module of its own with its rules and numbers,
  never to be touched again. More of it is fixed by golden hashes first:
  which slots have trees, tints, leaves.
- `generate`, `grow` and `seed_of` ask which version a slot has. Nobody else
  needs to know.
- Test worlds stay on version 1.

## T8: which version a place has
- A region is a block of 16,385 slots (order 14), about 10 R high.
- A save keeps the version of every region you have come within sight of. One
  it doesn't list gets the newest.
- Older saves don't say where you were. They get version 1 within 8 R of the
  start, home, you and everything you did or left behind.
- A save made by a newer game is refused with a message, like one of a newer
  format.

## T9: generator 2
- The skeleton is grown with a pure-Rust maths library, so that Windows and
  Linux agree to the last bit. The golden hash of version 2 is exact.
- A region has a type, picked by its hash, with rules of its own:
  - **forest**: the trees there are now;
  - **old growth**: few, thick limbs, a lot of heartwood;
  - **thicket**: thin branches close together, hardly any heartwood;
  - **amber wood**: resin everywhere, golden bark.
- You start in a forest.

**Done when.** All stored saves load whole with the trees they had; a new
world has all four types within reach; the budgets of the low preset hold.

---

## Risks
| Risk | Sign | Answer |
|---|---|---|
| Baking gets slower | `probe edit` | ask for the material only where the amount changes |
| A rebake of a much-dug cell takes seconds | a probe with 5,000 scoops in one place | save the bricks beside the list |
| Layers can't be seen in the dark | pictures of a shaft with the headlamp | brighter colours inside |
| Heartwood is a chore | playing | thinner branches get some, or bite 0.5 |
| Rules of version 1 change by accident | the new golden hashes | they come first |

## M5 done when
You can tell from the look of a branch whether it is worth digging, you know
what you got, and a save from before M5 opens to the world it was.

## Findings
