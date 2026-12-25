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
- **A scoop** is a ball that reaches 0.35 m into the ground: 1 m³ at first,
  about 9.5 m³ once a hole is there. Values are stored about 1 m apart, so
  counting voxels would be far too coarse, and a much shallower scoop would
  fall between them and change nothing.
- **Points on the walls between cells** are stored in both cells.
- **Branches:** half of all length has a radius under 86 m, a fifth under
  40 m. The one you start on has 440 m, the thickest there is.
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

## T1: digging on the tick (done)
- The hand's scoop moved from the frame into the tick, one every 5 ticks, as
  bolts already do. The first scoop comes at once.
- A click between two frames counts too: the front end asks whether the
  button was just pressed, not only whether it is down.
- A frozen world, a dead body and a spectator still don't dig.

**Done when.** Held for a second it digs as often at 20, 60 and 144 frames a
second.

## T2: materials (done)
- A table (`h3-terrain/materials.rs`), like that of the creatures. An entry
  has a name for saves, one for people, a colour and how many ticks a scoop
  takes:

| Material | Where | Ticks | Gives |
|---|---|---|---|
| wood | everywhere else | 5 | yes |
| bark | the outer 4% of the radius, 4 to 10 m | 5 | yes |
| heartwood | within 45% of the radius of the axis, where that radius is over 40 m | 12 | yes |
| resin | pockets 3 to 8 m across, down to 30 m deep | 7 | yes |
| packed | what you filled in | 5 | no |

- The material of generated ground is a function of the place and the branch:
  computed, never stored. It is apart from the distance, so the golden shapes
  can't move. It gets a golden hash of its own.
- **Real metres,** from the world's own scale, but never more than a share of
  the branch. Worlds under R = 700 m have no resin: a pocket would be smaller
  than a voxel.
- **Depth** is the generated field itself, not the nearest branch: where
  branches melt together the ground lies outside each of them.
- **Resin** sits on a grid of space: 128 boxes per axis of a cell, one in 18
  holds a pocket that fits inside it. Along and around the branch would be
  prettier, but that breaks at every joint. On foot you meet a pocket that
  shows about once a minute.
- What was filled in is known from what T3 remembers, only in bricks where
  something was filled in.

**Done when.** The same point has the same material from every cell; bark,
wood and heartwood follow each other in a shaft dug to the axis.

## T3: what digging gives (done)
- While an edit is baked, each grid point counts as so many whole cm³ of its
  material before and after. The difference is what was dug out. A point on a
  cell's wall counts half there and half next door.
- **Each point remembers the least it was ever full.** Only a new low pays,
  so no order of filling and digging makes wood or loses any.
- Only a new edit pays. A rebake, a load or a loaded tree doesn't. A cell that
  is out of date is brought up to date first, without pay.
- Pieces that fall off a branch are yours too: they are edits like others.
- **Who dug** travels with the edit and comes back with the pay, and the event
  says who, where, what and how much. For now there is one count, yours. It
  outlives you until M6 has a satchel to drop.
- Saving waits until every edit has been paid. "Remove all edits" puts the
  wood back, so it empties the count.
- First `probe edit` learns to hold the 24 m brush: 40 ms a scoop at most.

**Done when.** Over 20 scoops of 3 m the sum equals the hole to 2%, also
across the walls of cells; filling and digging a hundred times gives nothing;
load, stream away and come back, and the count is the same.

## T4: what it looks like (done)
- Voxel vertices take the colour of their material. Bark keeps the colour it
  has, so tubes and voxels still match and undug trees look as before, apart
  from resin on the surface.
- Coarse voxels lie metres off the true surface, so far from you bark is
  counted deeper, or it would show wood where nobody dug. Resin shows only
  where voxels are finer than 2 m, or it would flicker.
- Deep shafts are dark, and lamps are orange. So the materials differ in
  brightness, not only in hue: heartwood at most half as bright as wood,
  resin at least twice.
- Packed ground stays close to bark, so what people built keeps its look.

**Done when.** Pictures of a shaft 25 m deep, by headlamp and by lamp, show
its layers; from 1 km away nothing changes colour where voxels end.

## T5: hardness, and what you see of it (done)
- A scoop bites as deep as ever, but the next one comes later, by the
  material where it was taken. Bolts don't dig yet; when they do (M7), a
  scoop of theirs has to cost them the same.
- The narrowest brush becomes 0.9 m. At 0.6 m a scoop falls between the
  stored values: it digs nothing today.
- The HUD names the material at the crosshair while a surface is in reach,
  and shows what you have gathered, in m³.

**Done when.** Heartwood takes 2.4 times as long as wood with every brush;
bark digs exactly as before.

## T6: saves (done)
- The living part (version 5) gets the count, by name. An unknown name is
  skipped: a save never fails for it.
- The world format stays 4. Whatever is filled in is packed, so an edit has
  no material to store. That changes once you can build with what you carry
  (M6).
- A save of format 4 with digs, fills, a box and a loose piece is stored
  before anything changes, and has to load whole. (Done.)
- Holes from before M5 were never paid for, and stay so.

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
- A save keeps **places**, not regions: a point and a version, a new one each
  time you are 1 R from the last. Regions in sight would be thousands.
- A slot has the version of the oldest place within 8 R of it, else the
  newest.
- Older saves don't say where you were. They get version 1 around the start,
  home, you and everything you did or left behind. The game says once that
  other places may have grown new trees.
- An older save then no longer counts as made by other rules, and you stay
  where you stood.
- This is world format 5. A save made by a newer game is refused with a
  message.

## T9: generator 2
- The skeleton is grown with a pure-Rust maths library, so that Windows and
  Linux agree to the last bit. The golden hash of version 2 is exact.
- **A tree takes the type of its parent slot;** one in ten, by its hash,
  starts a new one. So over nine in ten trees around you are alike, and the
  next type is about 4 R away. A block of slots as a region doesn't work:
  211 trees in reach of the start lie in 210 blocks.
  - **forest**: the trees there are now;
  - **old growth**: few, thick limbs, a lot of heartwood;
  - **thicket**: thin branches close together, hardly any heartwood;
  - **amber wood**: resin everywhere, golden bark.
- A type's rules are factors on the world's own numbers, and its thickest
  limb pulls no harder than 1 g.
- You start in a forest.

**Done when.** All stored saves load whole with the trees they had; all four
types lie within 6 R of the start; the budgets of the low preset hold.

---

## Risks
| Risk | Sign | Answer |
|---|---|---|
| Baking gets slower | `probe edit` | ask for the material only where the amount changes |
| A rebake of a much-dug cell takes seconds | a probe with 5,000 scoops in one place | save the bricks beside the list |
| Layers can't be seen in the dark | pictures of a shaft with the headlamp | brighter colours inside |
| Heartwood is a chore | playing | thinner branches get some, or 10 ticks |
| A wide brush gives far too much: 24 m takes 60 times what 3 m does | the count after ten minutes | tools set the brush size (M6), or a wide scoop takes longer |
| Rules of version 1 change by accident | the new golden hashes | they come first |

## M5 done when
You can tell from the look of a branch whether it is worth digging, you know
what you got, and a save from before M5 opens to the world it was.

## Findings
- Two critics read the first version of this plan against the code. What they
  found is worked in above. The biggest: hardness as a shallower bite dug
  nothing with narrow brushes, points on cell walls would have paid up to 19%
  too much, and regions made of blocks would have mixed the types tree by
  tree.
- **A wide brush is within its budget:** at most 39 ms for a scoop of 24 m, and
  0.33 s for the first one in a place. Loading such edits again costs about
  47 ms each (`probe edit`, `wide.*`), as it did before.
- A layer thinner than about half a metre, filled in on top of bark, still
  looks like bark: the stored points are farther apart than that.
- **Slow computers didn't see what they dug.** Meshes of a chunk pushed each
  other out before they were uploaded, for as long as the button was held.
  The materials make meshes heavier, so
  `a_slow_computer_sees_what_it_digs` has to stay green.
