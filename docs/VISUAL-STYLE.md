# Tree of Life · Visual style guide

A small wizard walks around the underside of an enormous branch. Light from his wand catches the bark. High above him, a cluster of fruit answers with the same warm colour. Keep the traveller easy to find and the scale of the tree a little unsettling.

Use this guide when making terrain, models, materials, effects, icons and interfaces. The images are design studies. In the living tree, the supplied models of Wick, the creatures, the items and the interface are in the game; the [slice plan](SLICE-PLAN.md) says which were polished and which are new.

| Decision | Reference |
| --- | --- |
| Chosen player | [W2 Timber, earlier silhouette study](visual/Wick.png) |
| Chosen creatures | [S2 Spindle, C3 Retort and B3 Cradle](visual/Creatures.png), revised textures in the lower row |
| Chosen interface | Cinder, a rough copper Gothic frame around an [open pouch](visual/Pouch.png) and a [seven-sided loom](visual/Loom.png) |
| Current direction | [3D items and organic spell forms](visual/Collection.png). The exact graft shapes are proposals. |
| Chosen models | Sharp and low-poly. Only textures are pixelated, never the models |
| Chosen terrain look | Irregular textures in square pixels, larger with distance, on sharp low-poly shapes. See [Terrain and generation](#terrain-and-generation) |
| Chosen leaves | Painted puffs, with square pixels in their texture and a sharp outline |
| Chosen light | Night. Glowing fruits are the main light, and the ambient light is very dark |
| Chosen item detail | [F3 sap flask](visual/Sap-flask.png). Use its broad facets, selective bevels and restrained texture as the reference for new items. |

## Shape and texture

Use Valheim as a reference for coarse texels on angular surfaces, Deep Rock Galactic for strong functional shapes and Astroneer for readable equipment. Noita and YAPYAP inform the scale and mystery of the mage. The darker medieval interface takes cues from Diablo. Draw original silhouettes and surface marks.

**Models are sharp and low-poly. Pixels belong to their textures.** Outlines, facets and corners are clean straight edges at the full resolution of the screen, at every distance. Never pixelate the whole picture, cut an outline in texels, or build shapes from cubes to look pixelated. The one exception is [thin plants on the bark](#ground-cover-at-walking-height).

1. Block out the silhouette. Give each subject one feature that explains its purpose at a distance. Spend triangles on the contour, moving joints and visible gaps.
2. Apply the same high-contrast pixel treatment to the player, creatures and carryable items. Start with a broad midtone. Darken under overlapping plates, flaps, rims and cuffs. Place a lighter band on the exposed plane. Keep these changes readable with scene lighting switched off.
3. Group neighbouring texels into a few stepped marks. Follow the fold of the cloth, curve of the shell or grain of the wood. Leave quiet areas next to the focal detail. Avoid uniform speckle and repeated glitter.
4. Use nearest sampling on the base colour. Keep the world camera at display resolution. Check the imported material and any shader overrides. Terrain has its own coarser scale, described under [Terrain textures](#terrain-textures).
5. Give wand tips and luminous fruit separate emission. Use lights when the glow must reach nearby bark or cloth. Preserve shape and movement cues with bloom disabled.

The studies use roughly 33–43 texels per metre on creatures and 38 on Wick. A small item can use more texels per metre to keep a readable rim at pouch size. Judge the visible size of the marks. Atlas dimensions also include UV padding and unused space.

### Colour

Use these sRGB starting swatches before lighting. Reuse value relationships across species and reserve the full violet and red outfit for Wick.

| Role | Starting colours | Placement |
| --- | --- | --- |
| Shadow | `#17172B` | Hood interior, deep shell breaks |
| Felt | `#534593` and `#30275E` | Large coat planes, folded hat |
| Wool | `#DF4E36` and `#AE2930` | Strip under the brim |
| Leather and ash | `#633329`, `#C77034`, `#643329` | Belt, flap, crook and grips |
| Brass | `#F7AC47` | Narrow bands, studs and clasps |
| Ember | `#FF9231` and `#FFB738` | Eyes, wand tip and occasional warm cues |
| Cinder | `#160F16`, `#643B31`, `#CA8546`, `#FFD88A` | Dark wells, seams, copper and lit edges |

## Wick · W2 Timber

![Wick with the revised pixel textures from the front, side and rear](visual/Wick.png)

Keep the short bell coat, oversized cuffs, little boots and a dark hood with two amber pinlights. Leave the rest of the face blank. The broad wavy brim extends past both shoulders. Bend the felt cone sideways and suspend a small ember from its tip.

The study predates the [first tree](FIRST-TREE-PLAN.md). **Remove the scarf, lantern and back pole.** Keep a leather flap pouch with a brass stud on the wearer's left. Move the vermilion to a narrow strip under the brim or inside a cuff. Let the leading hand and the lit fork of the wand carry the eye.

Use the 1,830-triangle W2 study as a scale and density reference. Keep the outline free of armour, mechanical packs and extra tools. Show progression on the wand, in the pouch and in the places the player grows.

## Creatures and their mechanics

![Three selected creature designs with original and revised materials](visual/Creatures.png)

Start with a familiar organism and one adaptation. Let the player see the action before contact and recognise it later in a tool or interface. The species associations are a design direction. Habitat examples and encounter timing remain open.

| Species | Mechanic | Readable feature and environmental clue |
| --- | --- | --- |
| S2 Spindle spider | Magic, storage and H² {7,3} patterns. Half as large again it is the Weaver, which gives Silk | Indigo abdomen, one rust band and two pale spinnerets. Tension passes along a strand between branch forks. |
| B3 Cradle beetle | Local gravity: gives the Gravity spell | Broad steel-blue wing cases, one rust seam and an open horn. The amber mass is a balance weight. A shift in the weight and loose bark can signal a change in pull. |
| C3 Retort centipede | Impulse: gives the spell that throws things away from a point | A travelling contraction makes its segments readable. |
| Threadling | Small bolts: gives the Bolt spell | A little spider with a raised, glowing needle. It backs away, stops for breath and shoots. |
| Filter feeder | Perception: gives the spell that shows currents | A stalk with a fan of combs and one calm eye. It turns away and folds up. Near a current its combs stand across the flow. |
| Mayfly | Currents: gives the Glide spell | 1.5 m long, with two tall pale wings like sails and long threads for a tail. It sits with its head toward the current, and flees into it when hurt. |
| Ants | Farming | Tend shoots in sheltered galleries. |
| Bees | Alchemy | Gather and refine sap. A station can communicate its function without resembling a honeycomb. |

Keep dark moving parts separate from the shell and pale cutting edges clear of the background. Use a shed fork, dried secretion or abandoned web to teach a rule even when the animal is absent. Let later encounters explore mimicry, parasitism or colonies without filling every surface with ornament.

**Proportions.** The centipede has a large body and very small legs. The rhinoceros beetle can fly, and charges at you. Spiders walk on dug and filled ground as well as on bark.

**Progression.** Small spiders show a usable spell before their gland can be processed. Raw organs are inert. Refine and imbue a beetle organ before it changes local gravity. Spider looms alone edit wand programs.

## Items and spells

![Eight 3D pouch items above eight proposed living spell forms](visual/Collection.png)

**Pouch items.** Build a small 3D object first. Derive the pickup, inspection view and inventory portrait from the same model. Keep the camera and lighting consistent across a set. Angle the object to expose its identifying feature, such as a cut end, liquid line or unfurling tip. Physical equipment can have bindings, a cork, a cast collar or brass fittings.

**Stations.** The screen of a station always shows the station itself: the model that stands in the world, live in 3D and as sharp as the screen allows, never a picture of it. No light border may show around it: its empty background is black, not Godot's white `Color.TRANSPARENT`. The loom is seen straight on, centred and still, and the cells of the wand's web lie on top of it, exactly in its hoop. The grafting station sways a little behind the wand's cells. They look as on the loom, but only cells with something in them are there: no empty or closed cells, no threads and no dark ground. A cell that was just emptied stays as a ring. At either station, drag a spell to the spell inventory to remove it. Dropping on the background cancels the drag.

**Splinter wand.** A pale shard of heartwood, jagged where it broke, with bark on its foot and one live green shoot wound around it. The loom shows only the two {7,3} cells it has, in the middle of the hoop with spider threads around them. Other wands show the cells they lack as dark ones.

**Spells.** Show a living process or natural structure that performs the action. Avoid manufactured tools, nautical anchors, scissors and other human-made pictograms. The wand can appear in the equipment dock. The three cast types grow from the same seed and differ in outline. None looks stronger than another: that depends on the wand. Preserve mechanical names so the steps stay understandable.

| Action | Proposed silhouette | Meaning |
| --- | --- | --- |
| Primary | Seed with one upright green blade | Begin a pulse with the first button |
| Secondary | Seed with two ember red shoots that arch out and down. Never upright, or it looks like Branch | Begin a pulse with the second button |
| Continuous | Seed with a pale teal vine grown into a ring | Begin a pulse by itself |
| Branch | Branching coral with two bright tips | Cast one arm a little to the left, the other to the right |
| Swift | Swept moth wing | Accelerate a shot |
| Heavy | Stone cupped in roots | Double power and slow the recharge |
| Wide | Open pod with three seeds spread apart | Double size and cast range |
| Lasting | Resin drop around a flame | Triple duration |
| Frugal | Curled dry leaf with a pale vein | Trade strength for a lower mana cost |
| Late Bloom | Closed bud with one bright petal | Continue at the spell after a second, or sooner if it ends |
| Hatch | Whorled shell | Carry a continuation to impact |
| Pursuit | Two amber prongs closing on a jade bead | Steer the spell that is already there toward its target |

The ten spells. Each is a graft of its own and keeps its shape in the pouch, on the loom and, where it flies, in the air.

| Spell | Silhouette | Meaning |
| --- | --- | --- |
| Bolt | Amber Sap Dart drawn out to a bright yellow point, three films of resin at its tail | A dart from the wand tip, damage on contact |
| Silk | Teal cocoon wound with thread, paying out one strand | A line between where it left and where it struck |
| Sever | Crescent of bone, gold, ember and red, serrated along its inner edge | A cut that sweeps from right to left |
| Impulse | Three stacked rings around an ember gem | A push away from the caster |
| Perception | The filter feeder's jade eye in a ring of combs | A pulse: those in it perceive more for a while |
| Sail | Two tall veined mayfly wings on a green stalk | A pulse: slow falling and riding currents |
| Construct | Three bark posts lashed to two golden beams | Builds what was planned, mends what is damaged |
| Bind | Three roots that curl from a golden seed, hairs along them | A field: what is in it sticks to walls and ceilings |
| Float | Raised turquoise forms around a suspended amber crystal | A field: gravity turns over inside it |
| Light | Golden bud opening round its light, one leaf | Warm light where it is cast |

**How spells are painted.** `tools/slice/spell_models.py` builds them with the same `Painter` as every other item, at 90 texels per metre of the finished model in the pouch and in flight alike, so pixels never stretch and are the same size on every face. Anything smaller than a few texels (root hairs, teeth, combs, wing membranes, wound thread, strands) is not modelled: it is a card, a flat face cut out in whole texels, with both sides. The script refuses a face whose texels are stretched, and draws the portraits with `interface.py`.

Render item and spell portraits at higher resolution than their surrounding GUI. Keep the broad shapes simple. Preserve the source resolution when reducing decorative detail. The current review atlas is 1,254 × 1,254 RGBA with four rows of four. Inspect 64 px and 32 px crops and the smallest outer pockets.

### F3 · Item detail reference

[Compare the five flasks under matching light](visual/Sap-flask.png). F1 through F5 use 62, 96, 218, 410 and 1,370 exported triangles. **F3 is the selected treatment.** Its eight-sided body, flared lip, brass collar and one painted reflection still read at 32 px. F4 preserves the original study. F5 adds a cord and leaf.

For a new item, spend geometry on one identifying contour change and paint the smaller reflection or wear mark. Check it at pouch scale before adding a fitting. Match the visual density of F3 across different shapes. The 218 triangles describe this flask only. The five versions are design alternatives. Automatic distance switching remains open.

### Digging

Digging is done with spells. Each has its own shape and size, breaks the terrain and leaves items on the ground. The size depends on the spell, not on an upgrade. A full pouch leaves the rest lying there. The player can hide the blue outline of what a spell would take.

## Cinder interface

Keep the Gothic character through dark recessed wells, worn copper, leather, carved wood, shell ribs and knotted thread. Concentrate ornament at joins. Rasterise **all frame elements** on one coarse pixel grid, including lettering, needles, gems, curves, bevels, highlights and rivets. Keep the sharper item and spell portraits on their own layer. Check that the pointer, selection and active routes stay legible.

Keep the centre clear. The round red health and amber mana wells share a copper housing in the lower left. Keep the local-down compass unlabelled with no tooltip. No quest bar or persistent tutorial. The compact card shows item, count and actions. Omit the unavailable loom button. Use paired mandibles for Sever, a living thorn for Bolt and a wing for Vault. Never use scissors.

| [Rootpack · open pouch](visual/Pouch.png) | [Living Weave · spider loom](visual/Loom.png) |
| --- | --- |
| A loose leather mouth, visible lining and slack silk. Emphasise stacks, shared edges and the passive effect of moving an item. | Seven structural points follow the web. Use taut threads, visible tension and directed outputs. Webs are built only at a spider loom. The brass knobs sit on the corners with their hats toward you, square to the web, not upright as in the picture. |
| Drag an item to move it. Drag an empty pocket or the rim, or use the right button, to change the centre. | Drag a knot from the list or from cell to cell. Drag an empty cell or the rim, or use the right button, to change the centre. |

Keep each view's centre independent. Provide a way to focus a cell and return home. Neither frame carries a spider logo. The silk and the geometry identify its maker.

Both networks use the regular H² {7,3} tiling. In a Poincaré disk, three heptagons meet at 120 degrees. Geodesic edges follow diameters or circular arcs orthogonal to the boundary. The centre and first two rings contain 29 cells. Only shared edges connect. A heptagon has no directly opposite edge.

In Living Weave, an arrow leads from a knot to the next one. It is gold, and its head lies inside the next cell, so a line reads from knot to knot. Where the next knot does not fit, as a spell behind a spell or anything behind an empty knot, the arrow is cut: duller, inside its own cell right behind the knot, and it ends in a bar. Where nothing follows there is no arrow. The knot you hold, the chosen one and the one under the cursor then show their direction with a short dull line, without a head or a bar. Closed cells are darker than open ones and take nothing. The wheel turns the knot under the cursor or the one you hold. Point at a cast type or a step to light its line.

The steps on the right come from the same rules as the cast: modifiers beside the spell they change, crossed out where they change nothing but the mana, arms and hatches indented and lettered, and the mana of each spell and of the whole. A line that goes round ends in a small loop, one that is too long in three dots. A loop shows its second round with the doubled cost.

**Show the rules, don't tell them.** No sentences about what fits, why a line ends or how to drag. Names, numbers, buttons, a short line on what a spell does and passing notices are enough. Choose a cast to see what this wand multiplies by. Everything must read in grey and at the smallest readable cell. Numbers and rules are in [the wand web](superpowers/specs/2026-12-28-wand-web-design.md).

### Menu

Each page of the menu is a thing from the tree, over a dimmed view of the world, which stands still. The wells are hidden.

- **Start and Esc:** a hollow in the bark with a grown-over rim, moss, lichen and glowing mushrooms. Its buttons are wooden signs on silk threads. Point at one and it swings.
- **Worlds:** fruits on a branch, each with a window to a picture of its world. The longer you have played, the larger the fruit. The chosen one glows. A closed flower is a new world.
- **Earlier saves:** growth rings of a slice of wood, the newest at the rim. A thread leads from each ring to its line of text.
- **Everything else:** dark leather with an uneven edge, a stitched seam, copper corners with rivets, and cobwebs. No two signs beside each other have the same shape.
- Keep the ground behind text dark and calm, and keep ornament to the rims.

`tools/slice/menu.py` paints these pictures. It lights them from the upper left and uses the growths of the game. Only the pictures of your worlds are finer than the pixel grid.

## Terrain and generation

### What there is to see

Start with a single living tree. Other structures include independent spider nests, anthills and beehives with their own sources of light. Avoid requirements for large moving structures or large transparent objects.

### Trees

- **Few and giant.** At most three or four trees are in view, and about two once there are landmarks. Each is wide, with many branches and many fruits: the same amount of wood and leaves, in fewer trees.
- **Trunks look like trunks.** They are thick and long. Their ridges run along the trunk, never around it.
- **Fruits hang on twigs** that stick out of the branches, in bunches of large and small ones that almost touch. They never grow out of a branch directly. They have the shape of a mango and hang by the thick end.
- **The skin of a fruit has as much contrast as the leaves:** a few flat tones with clear, ragged edges. Light yellow, orange on the side away from the light, an orange ring near the stem, a dark brown circle inside it that is never nearly black, and one large pale highlight on one side. No dark spots and no speckles. A quarter of the fruits is unripe: smaller, green and dim, painted like the leaves in broad patches, without a highlight.
- **Some branches bloom** instead: flowers with a dark red middle and pink petals, paler at the tips, without a glow.
- **A current is never seen, only what it does.** Where one goes through the bark, seedlings grow between seeds that got stuck, and ferns, stalks and saplings lean with the flow. From afar the bark there is only a little greener. Perception shows the current itself for a while: thousands of small square specks in teal and pale mint that all drift the same way, close together in the middle, so that from afar they are one bright line. The Petrova line of *Project Hail Mary* is the model.
- **Hits on growths.** The growth shakes at its foot and sheds small pieces in the same light as the growth. More fly off as it breaks. It leans farther with each hit and straightens as it heals. Show no health bars or damage numbers.
- **The surface is never empty.** Moss, lichen, knots, knotholes, burls, drips of resin and glowing mushrooms grow on it, anchored in the ground.

### Ground cover at walking height

Follow [the first-tree landscape plan](FIRST-TREE-PLAN.md) and [what was decided since](ESSENCE-PLAN.md).

- **Large patches.** Moss and lichen cover 20–80 m at a time, with ragged edges and no small specks. The paint on the bark and the models on it have the same outlines, near and far.
- **The thinner, the barer.** Thick limbs carry the most moss and lichen, thin branches little, twigs and stems next to none.
- **Two sizes of pixels.** 15 cm on moss cushions and lichen, as on bark. 6 cm on everything else that grows or lies there.
- **Painted depth.** Undersides and edges that touch the ground are dark, upper rims are light, cracks are deep, and the contrast is strong. No large flat planes of one tone.
- **Cut-out edges, only here.** Fern leaves, fallen leaves, the fringe of moss, the rims of lichen and petals may be flat pictures that overlap, with an edge in pixels. Each pixel is solid or fully clear. Every other outline stays sharp geometry.

Moss is a walkable landscape of deep, overlapping cushions. Give it a low fringe, then stalks with bent seed heads that overtop Wick. Put small pools of mushroom light beneath the canopy. On exposed faces, lichen forms separate low, pale rosettes with lifted margins and dark undersides. Let separate lobes overlap. The bark colour is the distant layer. Close to the player these forms should show depth and parallax.

Give nearby harvestables a single identifying contour and roughly 100 triangles where possible. Paint broad, coherent blocks on padded UV islands. Keep the quiet planes, the darker overlap and a single identifying light mark. Leave large areas of bare wood between concentrated groups.

### Terrain textures

Valheim is the reference for bark, moss, lichen and leaves.

- **Every material has a texture:** bark, wood, heartwood, burl, packed wood and resin. None is one flat colour.
- **Square pixels,** a palette of few tones, and patterns lined up with the branch.
- **Pixels grow with distance,** in steps like the detail of the models. The texture of what is far away looks coarser, never smooth or blurred. Its outline stays sharp.
- **Irregular.** Cracks vary in depth and length, have frayed edges and sit between plates of different tones. Evenly spaced lines look wrong.
- **Fine detail goes away with distance.** Small dark cracks that are only drawn, not part of the shape, disappear from afar, because there they show as a repeating pattern. Ridges that are part of the shape stay.
- **Never stretched,** at any distance or thickness of branch.
- **One look at every distance.** Voxels near you and the simple meshes far away have the same colours and patterns.

| Material | What is drawn where it is cut open |
| --- | --- |
| Wood | Growth rings as wide bands, each of its own tone. Never thin lines, which break into dots |
| Heartwood | Darker, narrower bands, a few cracks |
| Burl | Broad swirls around dark eyes |
| Packed wood | Short chips in rows |
| Resin | Clouds and small bubbles |

**Resin is see-through.** Where it touches wood you see the wood behind it. There is never a gap or a hole at the border.

### Leaves

Painted puffs: low-poly clumps with clean, sharp outlines, painted with broad strokes in a few tones from cool shade to warm light. Square pixels show in the paint, not in the outline. Never one solid colour.

### Light

- **Fruits are the main light.** No strong light comes from infinitely far away, like a sun.
- **Night.** The ambient light is very dark, so that fruits, mushrooms and lit wands matter.
- **The starter wand casts Light continuously.** It is a cone of light that shows the ground nearby, not the landscape.
- A landmark without fruits needs a light of its own.

### Movement and gravity

- **Slow.** The traveller is small and moves slowly, which makes everything around them large.
- **The nearest branch always pulls hardest.** Small branches pull more than their size suggests, so that you can stand on them.
- **Orbiting a branch is hard.** You should fall back onto it.

## World and camera

Frame ordinary play in landscape, over the right shoulder, with Wick left of centre. Show the boots, the next landing and one distant mystery. Retain the warmth of a handmade shelter as the player moves into cooler forest depths and immense living structures. Use occlusion and giant limbs to show distance. The working H³ curvature radius is 2,000 m. Keep rooms visually ordinary and verify projection in engine captures. Global up and cosmology remain open.

Fruit clusters, fungal gills and cultivated sacs cast local light. Show what they illuminate. Explain a machine through visible joins, valves and material flow. For magic, show an opening pod, taut thread or roots biting into bark. Keep violet primarily in dyed cloth. Avoid generic gold particle showers and luminous purple crystals.

## Handoff checks

- For terrain, compare pictures from 3 m, 30 m, 100 m and across to the next tree. Look for smooth patches, repeating lines, stretched pixels, shimmer and visible steps between levels of detail.
- Compare front, profile and rear at full size and about 80 pixels tall. Check silhouettes against bark, bright leaves and the wand light. Compare options at matching scale and lighting.
- What stands between the camera and Wick dissolves in coarse dots. Nothing may hide the player.
- Test the smallest pouch and loom cells, panning, focus and a branched cast. Confirm that selection and flow remain legible without colour.
- Export GLB in metres, Y up, forward −Z. Place character feet at zero. Preserve procedural creature rigs in `tools/make_*.py`, bone names, rest poses, wing hinges and animation names. Check `godot/creatures/rig.gd` and the species in `content/creatures` before changing articulation.
- Preview locomotion, attacks and procedural poses. Check foot placement, wing clearance, segment gaps and collision. Verify nearest filtering in the actual game shader.
- Deliver editable source, embedded textures and review views. Label composites and prototypes. Record what was tested and what remains to be integrated.
