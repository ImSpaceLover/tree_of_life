# Tree of Life visual guide

Read this before making a character, creature, prop, texture, effect or interface. The reference character is Wick v2, the travelling lantern mage. His design is established in the concept art. The procedural avatar in the game is still a placeholder. The enemy and interface advice below extends that direction and remains open to playtesting.

## Art direction from Diver Down

These decisions come from the Diver Down visual guide, revision 1.0, and the Wick v2 character study.

**Established.** Third-person fantasy survival, grappling and gravity, staff combat, modular building, an ornate interface and organic alchemy. Use coarse texture maps on clean angular geometry. Keep edges, atmosphere and UI at display resolution. The emotional arc moves from the warmth of a handmade shelter through curious encounters to immense, unsettling living structures. Retain the same small wizard throughout.

**Working direction.** Frame gameplay in landscape from behind and slightly above. Show the boots, the next landing and one distant mystery. Light cool, layered forest depths locally with fruit clusters, fungal gills or cultivated sacs. Show what each light touches. Reserve warm metal for physical fittings. Show casting through a pod opening, tension in silk or a root gripping bark. Avoid gold energy showers and glowing purple crystals. Keep violet in dyed cloth.

**Open.** Costume dyes, specific interface layouts, final ecology, cosmology, global up and the distant light model. The project name does not imply a literal ocean. Numerical asset settings below describe a study, not a budget.

### Equipment and ecology

Keep the lantern crook separate from the forked casting staff. Show its binding, replaceable core and active organ. Fit a small ribbed Rootpack and harness spool around the existing pouch, keeping the hat and staff clear. Show loose silk settling toward local down. Use chitin guards and living grafts sparingly as the traveller progresses.

Build each creature around a familiar organism and one adaptation. Show the action before contact and leave an environmental clue, such as a sheared bark edge. Early insects should feel at home on a branch. Later encounters can use parasitism, mimicry and colonial bodies. Ground machines in visible joins, valves and material flow.

### Camera, interface and geometry

Use a single H³ curvature radius of 2,000 m. Show distance through giant limbs and occlusion. Keep rooms visually ordinary. Use engine captures to judge projection. Mark composited HUDs as studies.

Frame controls with carved wood, shell ribs, paper, ink and knotted cord. Keep ornament at joins. Group health, staff reserve and stamina, with tools low and local orientation near an edge. Show anchor and line during travel, cast readiness in combat, and connection and cost when building. Prototype fuel and proposed staff reserve are distinct.

Rootpack and Living Weave both use regular H² {7,3} tilings. In a Poincaré disk use heptagons with three meeting at 120 degrees and geodesic edges orthogonal to the boundary. The first two rings plus centre contain 29 cells. Only shared edges connect. There is no opposite edge.

- Rootpack uses passive adjacency. Highlight neighbours, item counts and the effect of a move.
- Living Weave uses directed outputs. Trace a pulse from Root through sequential modifiers. Fork copies pending modifiers. Echo carries a continuation to impact. Mark consumed modifiers, branch identity and termination. Do not imply four fixed spell slots. Costs and loop rules remain open.

## The world in one image

A tiny figure in a bent hat walks around an enormous branch at night. A brass lantern catches the grain in the bark. High above it, luminous fruit repeats the same warm point of light. Keep the sense of scale, the darkness between lights and the traveller's slightly comic proportions.

Use Valheim for the relationship between coarse pixels and angular planes, Deep Rock Galactic for chunky shapes that communicate function, and Astroneer for the clarity of silhouettes and equipment. Noita and YAPYAP inform the mysterious little mage. Design original shapes and paint original textures.

## Wick v2

- Start with a short bell-shaped coat, two small boots, oversized cuffs and a dark hood containing two amber pinlights. Leave the face otherwise blank.
- Give the broad brim a wave. Bend the tall felt cone to one side and hang a tiny ember from its tip. Keep the hat larger than the shoulders.
- Wrap a vermilion scarf high under the eyes. Two unequal tails reach towards the ankles, with paired gold stripes and cut fringe. Keep the tails clear of the legs and visible from behind.
- A leather belt holds a flap pouch with a brass stud on the wearer's left hip. A bound wooden crook rises from the back and carries a warm caged lantern clear of the brim. Let the scarf sweep away from the pole.
- In the chase camera, preserve the gap between hat and lantern. Use third person for ordinary gameplay views. Movement should follow acceleration and local gravity, which can change around a branch.

## Swatches and surfaces

These are sRGB starting colours from the concept, before lighting. Reuse the contrast relationships across species. Reserve the complete violet and red outfit for Wick.

| Role | Hex | Use |
| --- | --- | --- |
| Shadow | #17172B | Hood interior, deep shell breaks |
| Felt | #534593 / #30275E | Coat planes and shaded folds |
| Wool | #DF4E36 / #AE2930 | Scarf and hat ribbon |
| Leather | #633329 / #C77034 | Belt, flap and worn edges |
| Ash wood | #643329 | Crook, grips |
| Brass | #F7AC47 | Narrow bands, studs and clasps |
| Ember | #FF9231 / #FFB738 | Eyes, lantern glass and tiny magical cues |

Model the outline first. Use broad flat faces, a few tapered bevels and irregular edges. Give each piece a job. Resolve a buckle or horn in geometry and a stitch or patch of wear in pixels. Keep large matte areas quiet around a focal point.

Wick uses repeating 64 × 64 colour maps at roughly 54 texels per metre. Start there for handheld and character assets. Group neighbouring pixels by value, follow grain and seams, and draw a few deliberate stepped motifs. Use nearest sampling and inspect the actual game shader for filtering. Avoid photographic grain, smooth gradients on cloth and uniform glitter. Terrain has its own much coarser scale in godot/shaders/hyper.gdshader.

Fruit, fungi, resin and lamps motivate colour in darkness. Separate emissive parts from ordinary albedo. A glowing mesh alone will not illuminate bark. Test a pale rim or light-catching plane before increasing emission.

## Creatures and interface

- Read behaviour in silhouette. Emphasise the spider's biting face and bent knees, the beetle's forward horn and opening wing cases, and the centipede's leading jaws and repeating segments. Use shell, wood grain and sap to relate them to the tree. Leave the brightest small marks near the dangerous end.
- Preserve the procedural rigs in tools/make_*.py, including bone names, rest positions, wing hinges, feet and animation names. Export GLB in metres, Y up, forward −Z, feet at zero. Inspect godot/creatures/rig.gd and the species in content/creatures before changing articulation.
- Keep the centre available for aiming, the hook and landing cues. Leave the lower centre clear for the avatar. Group health and fuel near an edge, give both distinct shapes and labels, and keep diagnostic text separate. Use high contrast text over both dark bark and lit fruit. The frame is ornate. The exact layout is open.

## Review before handoff

1. Compare front, side and rear at full size and about 80 pixels tall. Check that the silhouette and direction survive without colour.
2. Check the asset against dark bark, bright leaves and the headlamp. Compare alternatives in the same position. Verify visible pixels, small highlights and clear joints.
3. For creatures, preview locomotion and attacks, including procedural poses. Check feet, wing clearance, segment gaps and agreement with collision.
4. Save editable source, embedded textures and a preview. Record what was actually tested, outstanding integration work and any deliberate deviation from this guide.
