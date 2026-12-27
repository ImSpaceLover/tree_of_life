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
- Leaves and fruits stay drawn only.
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
- The tests use made-up versions; T9 repeats them with real trees.

## T9: generator 2, trunks and types (done)
Everything in T9 and T10 is one new version: new worlds get all of it, and
places you visited in an old world keep their trees. The game grows it since
T10 was done; from then on it never changes again, and what comes later is a
version 3 or no part of the generator.

- **Few, giant trees.** You see one or two at a time, rarely more than four,
  and what was spread over many is gathered in them. Fruits are today's glowing
  spores; from T14 on they light the world. One tree of an ordinary forest:

  | | Version 1 | Version 2 |
  |---|---|---|
  | Chance that a slot has a tree | 0.6 | 0.005 |
  | Trees you plainly see from one place | dozens | mostly 1–2, rarely over 4 |
  | Limbs | 28 | about 4,400 |
  | Length of all its limbs | 44 R | about 2,500 R |
  | Clumps of leaves | 152 | about 9,100 |
  | Fruits | 7 | about 1,460 |
  | Thickest radius | 0.22 R | 0.29 R |

  - A tree of version 1 never follows: its limits are its own.
  - The whole forest has a bit over half the wood and leaves it had, and
    twice the fruits: more would not fit the low preset.
- **Trunks look like trunks.** They stay thick, and look longer all the same:
  0.9 to 1.2 R without a fork each way from the root, they bend less and get
  thinner more slowly.
  - A thick trunk can't look long from the side, whatever its length: from
    outside it is at most 1 / sinh r times as long as wide.
- **Fruits hang on twigs, never on the limb itself.** A twig sticks out of a
  limb and curves; at its tip the fruits hang on stalks of their own.
  - Alone or in a bunch of two, three or five. The more there are, the smaller
    each one is.
  - Not on the trunk and not on the thinnest ends.
  - A stalk droops toward the limb, because that is where down is. In a bunch
    it droops half as much: else the fruits meet, and hardly any bunch of three
    finds room.
  - A fruit touches no wood, no leaves and no other fruit of its tree. A twig
    that finds no free place after 8 tries isn't grown. A few still touch the
    tree next to them, which nobody asks: that would grow it.
- **Bark runs along the branch.** Version 1 measures its pattern by the thin
  end of the trunk, which squeezes it 11 times lengthwise: that makes the
  rings. Version 2 measures by the thickest part.
- **Finer bark:** cracks in four sizes, down to a few metres, each fading out
  before it gets too small to draw. Small ones fade out inside large ones, else
  they add up to walls. You can walk on all of it.
- You start on the trunk, not on a side branch.
- Skeletons are grown with a pure-Rust maths library, so that Windows and
  Linux agree to the last bit. The golden hashes of version 2 are exact.
- **A tree takes the type of its parent slot;** one in three, by its hash,
  starts a new one. So four in five neighbours are alike, and from half of all
  places you see two types. A block of slots as a region doesn't work: nearly
  every tree in reach lies in a block of its own.
  - **forest**: a thick trunk under a wide crown;
  - **old growth**: fewer, thicker limbs, a lot of heartwood;
  - **thicket**: thin branches close together, hardly any heartwood;
  - **amber wood**: resin everywhere, golden bark.
- You start in a forest.
- **What giant trees asked of the rest:**
  - far trees are grown and meshed on threads of their own, and the terrain
    doesn't wait for them. A world waits for its threads when it goes
    (`helpers.rs`), else quitting the game can crash;
  - a dug limb loses only the patch of its tube around the hole, and that patch
    is real ground for as long as the hole can be seen (`cuts.rs`). Before,
    the first scoop turned hundreds of limbs into ground;
  - a creature that sets off plans its first step for the speed it wants, else
    it outruns its feet on rough bark. `probe gait` allows it to wait for its
    feet for a tenth of a second now, not only never.

**Done when.** All stored saves load whole with the trees they had; all four
types lie within 9 R of the start; the budgets of the low preset hold, with
holes in the trees too.

## T10: generator 2, things to find on a branch (done)
- **Hollow limbs:** about one in eight pieces of a limb 80 to 240 m in radius,
  more in old growth. A hall beside the core, 200 to 300 m long and a quarter
  of the limb wide, with one sloping way in where a branch broke off.
  - Down is toward the axis, so the core is the floor. That is why it runs
    beside the core and not through the middle: there you would float.
  - It is dark, and a headlamp reaches 80 m. Mushrooms (T11) light most of
    them.
- **Knots and knotholes:** a swelling with a ring where a branch was, some of
  them open and up to three quarters of the radius deep.
- **Burls:** heaps of round lumps, up to 90 m in radius, of a wood of their
  own. It takes nearly twice as long to dig as plain wood.
- **Resin drips:** one to three runs along the bark, thick where they stopped.
  Amber wood is full of them.
- All of these are part of the ground: you can stand on them, hook on to them
  and dig them, and creatures walk over them.
- **What a tree keeps free:** finds keep away from each other, from every
  other limb and from where you start. No hole comes nearer to the axis of any
  limb than a fifth of its radius, so nothing hangs in the air.
- Holes are only cut into limbs so thick that you see their terrain wherever
  there is terrain. What sticks out also has a far version, balls in the colour
  of the bark or the resin, which goes when you dig it away.
- **What it costs:** a forest tree has about 1,100 holes, 1,400 lumps and 4,100
  parts of resin. The first full view takes 6.9 s instead of 5.8, but 8.4 with
  the trees of version 1. The worst view of the low preset grows from 1.34 to
  1.36 million triangles, of 1.5.

## T11: what grows on it (done)
Only version 2 trees have any of it. None of it is ground: nothing collides
with it, and the shape of a tree and its fixed test values stay the same.

- **Moss and lichen:** moss where little light falls on the bark, lichen where
  a fruit shines on it. Colour only, so it costs no triangles.
  - Patches of five sizes, from a third of the way round a trunk down to a few
    metres. Each fades out before it is too small to see. T15 redrew them in
    pixels, with two smaller sizes.
  - Which of the two grows is up to the light a place has anyway. Nothing has
    to be stored for it.
  - What you fill in or build has none, nor has dug wood. In a hole in bark it
    ends a few metres down.
- **Glowing mushrooms** in hollow limbs and knotholes (`mushrooms.rs`), placed
  by the seed with dice of their own.
  - 7 of 10 hollow limbs have five to nine clusters of them, on the floor and
    part of the way up the walls; 4 of 10 knotholes have one.
  - Not in the cracks of the bark, as was planned: those are open to the sky.
- **Their light** is worked out per vertex like that of fruits, reaches 80 m
  and is pale blue.
  - It counts only as far as a place is shut off from the sky. So it never
    shines through bark, and tubes and far trees need not know of it.
  - What moves in there is lit by it too.
- **A save remembers nothing new.** A mushroom stands as long as there is
  ground under it and air above. Dig or bury that and it is gone, and the
  walls it lit are made again. It doesn't fall: things you can pick up come
  with M6, and taking mushrooms with them.
- **No leaves inside limbs with holes.** Thick limbs run through clumps of
  leaves, which filled hollows and knotholes as well. Leaf triangles there are
  cut along the limb, and those inside left out. The worst view of the low
  preset, holes included, now has 1.41 million triangles of 1.5.
- **Found on the way:**
  - A creature in a hollow limb was as bright as outside. The walls and what
    moves now share one rule for how dark it is.
  - A pause of 5 s while a hole was being made showed it half done. Now only
    time counts in which there was a chance to finish it.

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
- **The outline** is the ball itself, sharp and low-poly. (It was cut ragged at
  first.)
- A clump is turned the same way in every mesh, so the paint stays where it is
  when you come closer. Up close it has 24 sides instead of 14.
- **Spores**, one ball in 25, are still plain glowing balls.

**Done when.** Pictures from next to a clump, from a clump away and from afar
each show painted leaves without cuts, and the budgets of the low preset hold.

## T13: see-through resin (done)
Resin was one colour on the one surface around all ground. Made transparent as
it was, you would have looked into the hollow mesh and out at the other side.
So clear materials change how the ground is meshed, not only how it is drawn.

- **A material is clear or it isn't:** a flag in `materials.rs`, true for resin
  only. Another, like sap or ice, sets it and says how far it is to it
  (`CellField::clear`).
- **Two surfaces from the same samples,** in chunks that hold resin
  (`mesh_node` in `voxel.rs`):
  1. the opaque one, for which resin is air like any other. It gives the wood
     its wall behind the resin;
  2. the resin's own, only where it meets air. Where it meets wood, the wood's
     wall is all there is to draw.
- **A pocket gives a distance,** not only yes or no (`Makeup::pocket`): it is a
  ball, so its wall is smooth and the same in every chunk. So do drips.
- **A chunk that is all ground may hold a wall.** It used to be skipped. Now it
  is made if a pocket lies across its faces, also one that nobody can see yet:
  digging in the next chunk may open it, and would not make this one anew.
- **A closed pocket gets no wall.** Most are buried, and nobody would see it.
  It is closed if it touches neither the air nor the faces of its chunk:
  whoever opens it changes that chunk, which is then made anew.
- The wall behind the resin has the colour of the wood there and the light of
  the surface: it isn't dark like a cave. No moss grows on it.
- Skirts only on the opaque surface: through the resin they would show as
  strips.
- **The world doesn't change.** Collision, digging, gravity, creatures and
  saves know one solid ground. It works in every world, old ones too.
- **Looks like amber** (`hyper_clear.gdshader`): the shader takes the picture
  and the depth behind the resin and tints by the way the light has gone
  through it: pale gold where it is thin, deep amber where it is thick. Fruits
  shine on it. The ring of the brush lies on it.
- **Limits, on purpose:** through one lump you see the wood behind it, not a
  second lump. From where voxels are coarser than 2 m, 120 m and more away,
  resin is not clear.
- **"See through resin" in the settings turns it off.** The preset for slower
  PCs does so too. Then resin looks as it did before.
- Later, not now: things inside the resin, like a beetle.

**Tested.** 800 rays from around 42 places with resin, dug and undug, also
across the walls of chunks and cells: before the wood behind it, each meets an
opaque triangle. Chunks that are all ground are left out only if no wall
reaches their faces. Turned off, 13.6 million triangles of ground are the same
as before, bit for bit; turned on, those of the ground are still all there. The
first load takes as long as before, 8.2 s in `probe edit`.

## T14: fruits are the light (done)
The great light at infinity is gone. It lit everything from one side, however
far apart, and no place looked different from another. Fruits took over: warm
pools of light around them, night between them.

- **Worked out once per vertex, when a mesh is made,** on the threads that
  make it. Fruits don't move and neither does wood, so there is nothing to
  work out again while you look. A picture costs the same with ten fruits
  around or a thousand.
- **What a vertex keeps:** the sum over all fruits within 1.5 R of direction
  times strength, and the sum of the strengths: four small numbers
  (`shine.rs`). The first gives every bump of the bark and every dab of a leaf
  its light side; the second is what comes round corners.
- **A tree is lit by its own fruits only.** Measured, those of all others add
  3 % on average. So every mesh of a tree has the same light, whatever else is
  loaded, and no edge shows between chunks, levels of detail or cells. Only
  where two trees grow through each other can you notice.
  - What you fill in is lit by the tree it lies on. Far from any wood it gets
    no light but that of lamps.
- **The light of a fruit** falls off as spheres grow in H³, by 1 / sinh² d,
  and ends at 1.5 R without an edge.
- **Leaves beside a fruit stay green.** Their light has a limit, so that only
  single dabs get the brightest tone: else they look like fruits themselves.
- **You, creatures and things you carry** move, so they add up the fruits
  around them once a frame, each as a whole.
- **Lamps, bolts and the headlamp** stay lights of the moment. Caves stay
  dark: how open a place is counts for fruits too.
- **It is night.** Chosen from pictures of dusk, a darker dusk and night: the
  sky is nearly black blue and gives hardly any light of its own, so what no
  fruit reaches is a silhouette. One row of colours sets it
  (`hyper_common.gdshaderinc`, and `sky.gdshader` for the sky):

  | | Colour |
  |---|---|
  | Sky toward the old light | 0.14, 0.18, 0.26 |
  | Sky and haze | 0.085, 0.13, 0.21 |
  | Sky away from it | 0.045, 0.07, 0.15 |
  | Even glow on wood and leaves | 0.075, 0.10, 0.17 |

- **Fruits look like fruits:** round from near and far, hot in the middle,
  with a soft glow around them. That shows you where trees are.
- **The same colours in both renderers.** Forward+, the one the game uses,
  takes what a shader gives for linear light and makes it brighter. Every
  picture the colours were chosen from came from the other one, so the game
  was paler than those. The last step of every shader evens that out.
  - Pictures for choosing are taken with Forward+ from now on.
  - A single broken pixel at an outline becomes a white blob with the glow.
    Colours are kept above 0 for that.
- **Far trees nobody has been near** keep their fruits unknown until they
  would be seen. Till then an even light stands in for them.
- **No shadows.** A limb is dark on the side away from a fruit, but throws no
  shadow on the next limb.
- **Trees of version 1** have too few fruits, and test worlds none: there the
  light from infinity stays, at 0.3 of a fruit, so old worlds don't go dark.
- The key that moves the great light (K) only moves the paler side of the sky
  now. Trees still grow toward the old point, and moss (T11) is where fruits
  don't shine.
- **Left for M6:** a fruit you take goes out, and the meshes around it work
  out their light again.

**Done when.** Pictures of a trunk, a twig and a clump of leaves can be told
apart by their light alone; the light is the same in chunks of every size and
in far trees (tested point by point); a new world is ready no more than a
second later (6.96 s, 6.90 s before); the budgets of the low preset hold
(1.39 of 1.5 million triangles at worst).

## T15: bark and leaves in pixels (done)
The bark near you was blurred, because voxels kept its colour only at their
corners, 0.7 m apart at best. Now the shader draws it, in the coarse square
pixels of old games, and moss and lichen with it.

- **Every corner knows its place on the branch:** how far along, how far
  around and how thick it is there. Near ground and far limbs are drawn by the
  same code, so nothing changes where one takes over from the other.
- **Pixels of about 15 cm**, lined up with the grain. 25 cm looked good from
  the air, but was too coarse to stand on. They fit around the branch without
  a seam. Where it gets so thin that their number halves, the edges still
  meet.
- **The light stays soft.** Only what is painted on the bark has pixels: few
  tones, streaks along the grain, tufts in the moss. Which pixel is moss is
  decided once for all of it, so patches have blocky edges.
- **Nothing is stretched on thin limbs.** The pattern was measured by the
  thickest part of a branch, so it got longer as the branch got thinner. Now
  each stretch is measured by how thick the branch is there. Only cracks that
  are in the shape of the ground keep the old measure, or they would be drawn
  beside themselves.
- **Three finer sizes of cracks**, down to less than a metre. They are only
  drawn, so the ground to walk on is the same.
- **Far away they fade out** before they are as small as a pixel of the
  screen, or they would flicker.
- **Triangles between two branches**, or where the way around begins again,
  get corners of their own. Otherwise the whole pattern would be squeezed into
  one triangle.
- **Leaves have pixels of about 1.6 m**, in all worlds: clumps are 100 m wide
  and more, and mostly seen from afar. They keep their dabs and four tones,
  but a pixel is all of one tone. The outline stays sharp.
  They lie on the six sides of a cube around the clump.
- **Pixels double in size with distance,** like the voxels: bark from 14 m on.
- **Wood, heartwood, burl, packed wood and resin** have textures of their own
  where they are cut open. Trees of version 1 keep their plates.

**Done when.** Bark, moss and lichen are sharp in pictures from 12 m away; in
those from 120 m the pixels have given way to cracks and patches; nearly no
triangle has bark that is stretched over it (tested: fewer than 2 in 1,000).

---

## Risks
| Risk | Sign | Answer |
|---|---|---|
| Baking gets slower | `probe edit` | ask for the material only where the amount changes |
| A rebake of a much-dug cell takes seconds | a probe with 5,000 scoops in one place | save the bricks beside the list |
| Layers can't be seen in the dark | pictures of a shaft with the headlamp | brighter colours inside |
| Heartwood is a chore | playing | thinner branches get some, or 10 ticks |
| A wide brush gives far too much: 24 m takes 60 times what 3 m does | the count after ten minutes | tools set the brush size (M6), or a wide scoop takes longer |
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
  - while you hold the button on a slow computer, only chunks you dug are
    uploaded. One upload in four could go to the nearest other one.
- **Fixed with T9:** the first scoop into a branch used to remove its bark
  tube at once, so beyond the voxels the rest of it was missing until its
  chunks were there. Now a tube is only cut once the ground is on screen.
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
