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
- Leaves stay drawn only. So do fruits, until you can take one (M6).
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

## T7: versions side by side (done)
- Generator 1 moves into a module of its own with its rules and numbers,
  never to be touched again. More of it is fixed by golden hashes first:
  which slots have trees, tints, leaves.
- `generate`, `grow` and `seed_of` ask which version a slot has. Nobody else
  needs to know.
- Test worlds stay on version 1.

## T8: which version a place has (done)
- A save keeps **places** (`places.rs`), not regions: a point and the newest
  version of that time, a new one wherever none is within 1 R. Regions in sight
  would be thousands.
- A slot has the version of the oldest place within 8 R of it, else the
  newest. What counts is where its tree is rooted.
- **Every version roots a slot's tree at the same point** and throws the same
  first dice for whether there is one. If the root moved, version 3 could take
  away a tree of version 2 you stood on.
- A place may be 1 R from where you were, so what is sure to stay whole is
  8 − 1 − the reach of a tree: 3 R around you now, 2 R once trees reach 5 R.
  Beyond that you can see new limbs from an old home. A wider ring would keep
  far more of the world on old rules.
- Places of the newest version change nothing. So walking never changes a tree,
  and the generator only asks the older ones, which stay the same while you
  play.
- **A look asks 200,000 slots.** Asking each for its version costs up to ten
  times as much as the look itself. So the order is: may any version grow a
  tree here, is its root near enough, do the versions differ, and only then the
  places, which lie in balls within balls.
- Older saves don't say where you were. They get version 1 around the start,
  home, you, creatures, lamps and everything you dug. The list says that it was
  guessed, so the first game with newer trees can tell you, even if you saved
  in between.
- An older save no longer counts as made by other rules, and you stay where
  you stood.
- Other rules or another seed make another world with places of its own: home,
  lamps and digs, which stay. Put the settings back and the old places are
  back too, until you load or leave.
- This is world format 5. A save made by a newer game is refused with a
  message on screen, and the autosave is kept beside the new one.
- Until there is a version 2, nothing in the game looks different. The tests
  use made-up versions; T9 repeats them with real trees.

## T9: generator 2, trunks and types
Everything in T9 and T10 is one new version: new worlds get all of it, and
places you visited in an old world keep their trees.

- **Trunks look like trunks.** They stay as thick as they are (0.22 R) and
  look longer all the same: the first fork comes later, 2 R or more up the
  trunk, they bend less and get thinner more slowly.
  - A thick trunk can't look long from the side, whatever its length: from
    outside it is at most 1 / sinh r times as long as wide, 4.5 times for
    0.22 R. Forks 0.9 R apart leave only 1.9 of that.
- **Fewer, larger trees with more branches and many more fruits.** Fruits are
  today's glowing spores; now they hang on twigs, and from T14 on they light
  the world. The numbers of a trial that looked right:

  | | Version 1 | Trial |
  |---|---|---|
  | Chance that a slot has a tree | 0.6 | 0.3 |
  | Farthest a tree reaches from its root | 4 R | 5 R |
  | Limbs in a tree | 28 | 162 |
  | Length of all its limbs | 44 R | 184 R |
  | Clumps of leaves | 143 | 849 |
  | Twigs with fruits | none | 76 |
  | Fruits | 6 | 186 |
  | Places on wood with a fruit within 1 R | 36% | 99% |

  - A tree of version 1 never follows: its limits are its own.
  - Its leaves are most of what a tree costs to draw. More branches get fewer
    clumps each, not as many as now.
- **Fruits hang on twigs, never on the limb itself.** A twig sticks out of a
  limb and curves; at its tip the fruits hang on stalks of their own.
  - Alone or in a bunch of two, three or five, each about as often, fives a
    little less. The more there are, the smaller each one is: 190 m across
    alone, 100 m in a bunch of five.
  - About three twigs on 7 R of limb, 300–540 m long. Not on the trunk and not
    on the thinnest ends.
  - A stalk droops toward the limb, because that is where down is. In a bunch
    it droops half as much: else the fruits meet, and hardly any bunch of three
    finds room.
  - A fruit touches no wood, no leaves and no other fruit of its tree. A twig
    that finds no free place after 8 tries isn't grown. Two in a hundred still
    touch the tree next to them, which nobody asks: that would grow it.
  - Tests: no fruit of a hundred trees touches its own tree, and each size of
    bunch is at least a tenth of all.
- **Bark runs along the branch.** Today's pattern is measured by the thin end
  of the trunk, which squeezes it 11 times lengthwise: that makes the rings.
  Version 2 measures by the thickest part.
- **Finer bark:** cracks in four sizes, down to a few metres, each fading out
  before it gets too small to draw. You can walk on all of it.
- You start on the trunk, not on a side branch.
- **The game goes on growing version 1 until T10 is done too.** Else saves
  would write down version 2 for places whose trees still change.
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
types lie within 6 R of the start; a trunk has 2 R without a fork; the budgets
of the low preset hold.

## T10: generator 2, things to find on a branch
- **Hollow limbs:** some thick limbs are empty inside, with a way in where a
  branch broke off.
- **Knots and knotholes:** a swelling with rings where a branch was, some of
  them open and a few metres deep.
- **Burls:** round lumps of the wood itself, with a denser grain.
- **Resin drips:** resin that ran out of a crack and set, which you can dig.
- All of these are part of the ground: you can stand on them, hook on to them
  and dig them, and creatures walk over them.
- What cuts into the wood needs nothing far away. What sticks out also needs a
  far version, or it appears out of nowhere as you come closer.

## T11: what grows on it
- **Moss and lichen:** moss on the side away from the light and in hollows,
  lichen on the sunny side. Colour only, so it costs no triangles.
- **Glowing mushrooms** in deep cracks, knotholes and hollow limbs: small
  things of their own, placed by the seed. A save remembers only those you
  took or broke. They fall when the ground under them is dug.

## T12: leaves (done)
- A clump of leaves was a lumpy ball of one colour. This is only drawing, so it
  changed in every world, old ones too.
- **The style: painted puffs.** Chosen from pictures of four, beside big green
  leaves, stained glass and copper fans. A clump stays a ball. The shader
  paints it in four tones, dark and cool in the shade, bright and warm in the
  light, all made from the clump's own colour. So a forest type (T9) only has
  to pick that colour.
- **The dabs** are a grey tile of brush strokes (`gd/src/dabs.rs`), read in
  five sizes from half a clump down to two metres. They shift the light, so the
  edges between the tones run around them. Sizes too small to see are left out,
  and the tile is half grey on average: far away nothing flickers or changes
  its tone.
- **The outline** is cut ragged and round, however few triangles the ball has.
- A clump is turned the same way in every mesh, so the paint stays where it is
  when you come closer. Up close it has 24 sides instead of 14.
- **Spores**, one ball in 25, are still plain glowing balls.

**Done when.** Pictures from next to a clump, from a clump away and from afar
each show painted leaves without cuts, and the budgets of the low preset hold.

## T13: see-through resin
Resin is one colour on the one surface around all ground. Made transparent as
it is, you would look into the hollow mesh and out at the other side. So clear
materials change how the ground is meshed, not only how it is drawn.

- **A material is clear or it isn't:** a flag in `materials.rs`, true for resin
  only. Later ones, like sap or ice, only have to set it.
- **Two surfaces from the same samples,** in chunks that hold resin:
  1. the opaque one, for which resin is air: `max(ground, -pocket)`. It gives
     the wood its wall behind the resin. It is closed by itself, so you can
     never see through the ground, even where the second one is off;
  2. the resin's own, only where it meets air. Where it meets wood, the wood's
     wall is all there is to draw.
- **A pocket gives a distance,** not only yes or no (`Makeup::in_pocket`): it
  is a ball, so its wall is smooth and the same in every chunk.
- The wall behind the resin has the colour of the wood there, and isn't dark
  like a cave.
- Skirts only on the opaque surface: through the resin they would show as
  strips.
- **The world doesn't change.** Collision, digging, gravity, creatures and
  saves know one solid ground. It works in every world, old ones too.
- **Looks like amber:** the shader takes the picture and the depth behind the
  resin and tints by the way the light has gone through it: pale gold where it
  is thin, deep amber where it is thick. The ring of the brush lies on it.
- **Limits, on purpose:** through one lump you see the wood behind it, not a
  second lump. From where voxels are coarser than 2 m resin is not clear.
- A setting turns it off, for slow computers: then resin looks as it does now.
- It comes after T10, whose resin drips and amber wood use it most. A drip is
  a clear shape on top of the ground, so it needs its distance too.
- Later, not now: things inside the resin, like a beetle.

**Done when.** A test looks from many points through dug and undug pockets, and
every ray that goes into the ground ends on an opaque triangle, also across the
walls of chunks and cells; the ground's own shape is the same as before, bit
for bit; pictures of a pocket by day and by lamp show the wood behind it; the
budgets of the low preset hold.

## T14: fruits are the light
The great light at infinity goes. It lights everything from one side, however
far apart, and no place looks different from another. Fruits take over: warm
pools of light around them, cool shade between them.

- **Worked out once per vertex, when a mesh is made,** on the threads that
  make it. Fruits don't move and neither does wood, so there is nothing to
  work out again while you look. A picture costs the same with ten fruits
  around or a thousand.
- **What a vertex keeps:** the sum over all fruits within 1.5 R of direction
  times strength, and the sum of the strengths: four small numbers. The first
  gives every bump of the bark and every dab of a leaf its light side; the
  second is what comes round corners.
- **Leaves beside a fruit stay green.** Their light has a limit, so that only
  single dabs get the brightest tone: else they look like fruits themselves.
- **The cost,** from the trial: 0.8 µs for each vertex with up to 100 fruits
  in reach. Light changes slowly over hundreds of metres, so a chunk works it
  out at 5³ points and takes the values between them.
- **Where the fruits are** is known from the trees that are already loaded.
  Growing trees again only to ask took 19 s for 60 cells.
- **The light of a fruit** falls off as spheres grow in H³, by 1 / sinh² d.
  Farther than 1.5 R it is part of an even glow from all around, the colour of
  the haze.
- **You, creatures and things you carry** move, so they add up the fruits
  around them once a frame, each as a whole.
- **Lamps, bolts and the headlamp** stay lights of the moment, as now. Caves
  stay dark: how open a place is counts for fruits too.
- **The mood is dusk or darker:** the sky is dark blue and gives little light
  of its own, so what no fruit reaches is nearly a silhouette. How dark is one
  row of colours: sky, haze and the light on wood and leaves.
- **Fruits look like fruits:** round, with a soft glow around them that fades
  with distance; far ones are points of light. That shows you where trees are.
- **The same light in every kind of mesh:** chunks, the bark tubes, and the far
  trees that share one mesh. The trial first forgot the far ones, and whole
  trees stood black beside their own fruits.
- **A fruit you take** goes out. The meshes around it work out their light
  again, a little at a time, without being made again.
- **No shadows.** A limb is dark on the side away from a fruit, but throws no
  shadow on the next limb.
- **Trees of version 1** have too few fruits: their places get more of the
  even glow, so old worlds don't go dark.
- With the great light, the key that moves it goes too (K). Trees still grow
  toward that point, and moss (T11) is where fruits don't shine.
- It comes after T9 and before T11.

**Done when.** Pictures of a trunk, a twig and a clump of leaves can be told
apart by their light alone; the light has no edge between two chunks, two
levels of detail or two cells; a frame costs no more than before; making a
chunk takes no more than a tenth longer, and a new world is ready no more than
a second later; the budgets of the low preset hold.

---

## Risks
| Risk | Sign | Answer |
|---|---|---|
| Baking gets slower | `probe edit` | ask for the material only where the amount changes |
| A rebake of a much-dug cell takes seconds | a probe with 5,000 scoops in one place | save the bricks beside the list |
| Layers can't be seen in the dark | pictures of a shaft with the headlamp | brighter colours inside |
| Heartwood is a chore | playing | thinner branches get some, or 10 ticks |
| A wide brush gives far too much: 24 m takes 60 times what 3 m does | the count after ten minutes | tools set the brush size (M6), or a wide scoop takes longer |
| Pockets nobody has dug cost triangles that nobody sees | the triangle count of a trunk | no wall for a pocket with no air near it, decided per pocket, never per chunk |
| Thin branches keep their bark tube just inside the voxels, and it shows through the resin | pictures of a pocket in a thin branch | cut the tube where a pocket is |
| Larger trees cost triangles | `cull_test` and `bench_test`; two views of the trial drew up to 0.71 million, the low preset allows 1.5 | fewer clumps on each limb, larger ones |
| Trees that reach 1 R farther make far more slots worth a look | time until you stand in a new world | keep the reach at 4 R and grow denser instead |
| Between trees it is too dark to play | playing, pictures far from any fruit | more of the even glow; you carry a lamp |
| Rules of version 1 change by accident | the new golden hashes | they come first |

## M5 done when
You can tell from the look of a branch whether it is worth digging, you know
what you got, and a save from before M5 opens to the world it was.

## Findings
- **A review of M5a** found these, all fixed, each with a test that fails
  without the fix:
  - regenerating right after digging lost the wood that was still being
    counted;
  - with the widest brush on the finest voxels the digging got seconds ahead
    of the ground, and saving or quitting waited for all of it. Now digging
    waits instead, at most 12 scoops ahead;
  - the ground where two trees meet depended on which was loaded first;
  - damage to the part of a save about creatures cost all the wood you had;
  - a mesh of the old world could stay on screen after a load;
  - changing R left the colours of the old one;
  - bark thinner than a voxel looked dug;
  - filling untouched bark gave a crumb of wood;
  - the console kept every line of a long game;
  - when meshing was slow, a hole across two chunks showed half dug for up to
    some seconds. A batch now takes scoops until its meshes are started, and
    then they are all made at once.
- **Known, not fixed:**
  - save in the half second after you cut a piece loose, and the piece hangs in
    the air when you load;
  - the first scoop into a branch removes its bark tube at once, so beyond the
    voxels the rest of it is missing until its chunks are there: seconds on a
    fast computer, half a minute on a slow one. The tube should stay until
    every chunk of `edited[(slot, piece)]` is built;
  - while you hold the button on a slow computer, only chunks you dug are
    uploaded. One upload in four could go to the nearest other one.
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
