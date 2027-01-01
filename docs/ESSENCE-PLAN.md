# Plan: ground, trees, currents and the wand web

What changes after the first slice. Decided with the user in December 2026.
Where this plan and an older one disagree, this one holds. The look is in the
[style guide](VISUAL-STYLE.md).

1. **Ground** (done): large patches of moss and lichen, deeper textures.
2. **Trees** (done): generator 3, half the size, with new fruits and flowers.
3. **Currents** (done): straight lines through all of space, and who lives in them.
4. **Wand** (done): a web of knots instead of sockets.

---

## 1. Ground (done)

- **Patches** of moss and lichen are 20–80 m across, with ragged edges and no
  small specks. On a thick limb about 45 % is moss, 20 % lichen and the rest
  bare.
- **The thinner the branch, the less of both:** about 30 % moss at a radius of
  40 m, 10 % at 10 m and next to none on twigs and stems.
- **One map** for the paint on the bark and for the models on it: the shader
  and the game work out the same sums, and a test compares them. On paths the
  moss is trodden: paint without cushions. Steep walls have paint only.
- **Pixels:** 15 cm on moss cushions and lichen, as on bark. 6 cm on all else
  that grows or lies there, stalks, ferns and glowing mushrooms included.
- **Half as many** things to gather and as much debris. Moss, lichen, the
  glowing mushrooms along paths and the group where you wake up stay.
- **No fallen fruit.** Fruits are as large as houses. Seeds come from small
  saplings, and the Ember seed takes sap instead of fruit.

---

## 2. Trees: generator 3 (done)

- **Half the size:** trunks about 570 m across, trees about 8 km long, and
  limbs, leaves, fruits and flowers to match. The curvature, the pixels, the
  moss, the creatures and you stay as they are.
- **8–9 km apart.**
- **Places you have been** keep their old trees.
- **Fruits** have the shape of a mango: 1.5 times as long as wide, thicker at
  the stem, a little bent, with a blunt tip. They hang by the thick end, in
  bunches of 3–9 that almost touch. Large and small ones hang together, 15 to
  135 m long.
- **Their texture:** as much contrast as the leaves, without dark spots: a few
  flat tones with ragged edges. A narrow ring of orange a tenth of the way
  down, a dark brown circle inside it at the stem, never nearly black, and
  light yellow below, orange on the shaded side. One large pale highlight on
  one side, which stays where it is on the fruit. Pixels as on bark, larger
  with distance. Unripe ones are painted like leaves and have no highlight.
- **A quarter is unripe:** smaller, greenish, a quarter as bright.
- **Flowers:** one branch in six blooms, with flowers instead of ripe fruits
  and a few unripe ones. Dark red in the middle, pink petals, 5–20 m,
  no glow. They give nothing for now.
- **All of these are solid.** Ripe fruits burn you and creatures from 15 m
  away: 3 health a second there, 25 at a touch. Unripe ones and flowers don't.

---

## 3. Currents (done)

> **Revised by the user (January 2027), not built yet:** there is no pale
> side of the sky. Currents are random straight lines through the whole of
> space, each with its own direction of flow, and no common source. Giant
> regions (trees among them) sit on them, and you travel between regions along
> them. Light comes from the regions themselves and from the currents: each
> current glows along its whole length and lights what is near it, but the
> line itself is never seen.
> them. Worlds already generated keep the current lines and light they have.
> The work is task S.16 in [the ECS plan](ECS-REWRITE-PLAN.md). The text
> below describes what is built today.

A current is an essence that gives life. It came first: trees grow from seeds
that were caught in it.

- **Perfectly straight lines** through all of space that never cross. All come
  from the pale side of the sky and flow away from it. They spread apart, and
  new ones spring up between them.
- **Trees sit on them like beads.** The trunk grows across, and the current
  goes through its thickest part. So currents lead to other trees, and later
  to other things. The old ones from fruit to fruit are gone.
- **Never seen by eye.** Perception shows them for a short time.
- **They move nothing.** Only the spell Sail lets you ride: a rail while it
  lasts, 110 m/s with the flow and half of that against it. Wood blocks you:
  you land, and walk around it.
- **Where one goes through the bark**, seeds that drifted in it got stuck and
  sprouted: many seedlings within 34 m. Ferns, stalks and saplings within 60 m
  lean with the flow. From afar it is only a little greener.
- **The mayfly** lives there: 1.5 m long, wings like tall sails, long threads
  for a tail. It sits facing the current, is shy, and flees into the stream
  when hurt. Its organ gives Sail.
- **Filter feeders** live there too, with their combs turned into the flow,
  as well as near fruits.
- **You wake up** 500–1,000 m from where the current leaves the trunk, and at
  least 150 m from any current: the place is for you to find.

---

## 4. The wand is a web (done)

The full design is [the wand web](superpowers/specs/2026-12-28-wand-web-design.md)
and, for what can follow a spell, [one spell a line](superpowers/specs/2026-12-29-one-spell-a-line-design.md).
The picture is the [loom](visual/Loom.png). There are no sockets. Every spell has
a direction of its own. You turn spells by hand to chain them; nothing joins by
itself. A press of a
button sends a pulse along the threads, from knot to knot, and it sets off
what it meets. Then the wand recharges.

**One spell a line.** Any spell can begin a line. After it only a Hatch, a Late
Bloom or a Branch goes on, and the first two make room for one more spell. A Branch
only splits: behind a spell, each arm needs its own Hatch or Late Bloom. At
anything else the line ends, what stands there costs nothing, and the loom shows
the arrow cut. The loom never refuses a knot.

**Cast types** begin a line. Each is bound to a button, and multiplies the
numbers of everything after it. They have fixed places on a wand's grid, and
their numbers depend on the kind of wand: one with a better Continuous suits
Light and Sail. As an example:

| Cast type | Button | Power | Duration | Range | Mana | Time between |
| --- | --- | --- | --- | --- | --- | --- |
| Primary | Left | 1 | 1 | 1 | 1 | 1 |
| Secondary | Right | 2 | 2 | 1.5 | 2.5 | 4 |
| Continuous | None: always, while the wand is selected in the hotbar | 0.1 | 0.1 | 0.3 | 0.4 | 0.25 |

**Spells** are exactly ten: Bolt, Silk, Sever, Impulse, Perception, Sail,
Construct, Bind, Float and Light. Each is written once and does one thing,
wherever it is. A spell begins at its cast origin and does what it does at once;
a modifier changes a property every spell has, never one pair of spells. Only
Hatch, Late Bloom and other triggers decide when and where the next spell
begins. Gravity is no longer a spell, and Bind no longer builds.

**Categories** say how spells work together. The same rules hold for both.

- **Projectiles:** Bolt and Silk fly from the wand tip. Bolt hurts what it
  touches, without splash. Silk ties where it left to where it struck with a
  strand that tightens; both ends follow the same rules, and the lighter one is
  pulled in.
- **Sweep:** Sever cuts a crescent from right to left and hits each thing in it
  once. Its pivot can move.
- **Pulses:** Impulse, Perception and Sail happen at once, at their origin, and
  never travel. Impulse throws you and everything near away and does no harm by
  itself. Perception and Sail go to whoever is inside at that moment; whoever
  comes later gets nothing.
- **Fields:** Bind and Float are spheres that last. Inside Bind you stick to
  whatever you touch, walls and ceilings too, and walk and cast but cannot jump.
  Inside Float gravity turns over, for you as for creatures. Leaving a field
  ends it for you.
- **Light** stays where one cast left it; cast continuously, it follows you.
- **Construct** builds the bridges planned beforehand near where it is cast and
  mends damaged ones. It never builds one by itself. What it builds is in
  [Building](#5-building-being-designed).
- **Pursuit** is a modifier: it steers a spell that already exists toward its
  target. A field appears at the wand tip and then moves, holding everything it
  passes over; it is never an invisible shot that makes the field where it
  lands.
- Modifiers, paths and cast types are the others.

- Light costs 0.3 mana for 5 s and reaches 45 m, so 13 m in Continuous.
- Perception costs 5 for 5 s: currents within 1 km, living things within 60 m.
- Sail costs 1 for 4 s. Its wings catch whatever flows: a slow fall in still
  air, a longer flight from an Impulse, a ride in a current.
- Continuous casts its whole line again after every recharge and pays each time.
  An effect stays at full strength until it is cast again. It fades only when
  you put the wand away or its mana runs out.

**Modifiers** multiply the numbers of the next spell. They stand before it, so
behind the Hatch and not before it. They are made from what you find on the bark.

| Modifier | Changes |
| --- | --- |
| Swift | 2 speed and 1.5 range of what flies or is aimed, 1.3 mana |
| Heavy | 2 damage, 2 time, 1.8 mana |
| Wide | 2 size, 1.6 mana |
| Lasting | 3 duration, 1.8 mana |
| Frugal | 0.5 damage, 0.4 mana |

A modifier costs its mana also on a spell it can't change, such as Swift on Light.

**Paths** lead the pulse.

- **Branch** splits it and spreads the arms in an arc: the first a little to the left,
  the second to the right ([design](superpowers/specs/2026-12-29-branch-design.md)).
  A modifier before it goes to both arms, at full strength, and each spell pays for
  it. One after it changes only its own arm.
- **Hatch:** the rest of the line happens where the last spell hits, pointing
  away from the surface.
- **Late Bloom:** the rest happens where the projectile or effect is once it has
  existed for that time. If it ends sooner, the rest happens there and then.
- Both can be chained, cost full mana and lose no strength.
- **Loops** are allowed. Each time the pulse comes back to a spell, that costs
  twice as much as the last time: 1, 2, 4 and so on.
- **Not enough mana:** the spell is skipped, nothing hatches from it, and the
  other arms go on. A spell that
  achieves nothing, such as Silk at open sky, costs its full mana.

**Wands**

- The hotbar has four places for any item, wands or not. A key selects one, both
  buttons use it, and the same key again frees your hand.
- Only the selected wand casts. What its Continuous does ends a moment after you
  put it away.
- Up to four wands in the hotbar, more in the pouch. Each has its own mana, and only those
  in the hotbar refill, about 3 a second with an ordinary wand.
- Every kind of wand has its own recharge time (until a line is cast again while
  you hold the button, or by itself in Continuous), mana, mana refill, number of
  spells, and cast types with their places and numbers. They are always the same
  for that kind: this is a survival game, so nothing about them is random.
- The **grafting station** makes knots, and can swap one spell for another. It
  [shows the wand's cells](superpowers/specs/2026-12-29-grafting-cells-design.md) that
  have something in them.
  Only the **loom** places, turns and connects them.
- You start with Sever on the left button and Light on Continuous.
- **You always keep your wands** when you die.

---

## 4a. Sound system

Rust reports game events with their position, source and lifetime. Godot
selects and plays the sounds. Track asset preparation separately from in-game
integration. The Sound section in Tab saves five levels in comfort.cfg.

### Spell sounds (approved playback rules)

Use the same events for all spells, including those cast by a trigger. A
cast starts at the wand tip or the explicit trigger point. Use the selected
general wand sound (cast 1) as a fallback. Avoid doubling it with a dedicated
launch sound.

| Spell | Start | While active | Contact or end |
| --- | --- | --- | --- |
| Bolt | Sap dart launch | Flight loop follows the dart | Impact at contact |
| Silk | Thread release | Unspooling loop follows the projectile | Sticky impact and cord catching |
| Sever | One sound covers cast and short sweep | No separate loop | Cut at contact |
| Bind | Roots tightening | Follow the live field | Shared field end |
| Float | Rising rush of air | Follow the live field | Shared field end |
| Light | Glow kindling | Follow the light source | Shared field end |
| Impulse | One pressure wave at the origin | — | — |
| Perception | One revealing ping at the origin | — | Shared effect cue on recipients |
| Sail | One gust opening a sail at the origin | — | Shared effect cue on recipients |
| Construct | Timber fitting together on successful build or repair | — | — |

- Start the flight loop with the projectile. Stop it on contact, expiry or
  removal. Play the impact once at the contact point. A miss has no impact
  sound. Group simultaneous hits from one sweep.
- Play creation once, even when Continuous refreshes an existing effect.
  Pursuit moves an already active source. Play the shared end once at its last
  position when it expires. A field needs no travelling projectile sound.
- Play the shared application sound at the recipient's position when a
  creature or the player gains a status. Suppress repeats on refresh and group nearby simultaneous cues.
  Instant pulses only select recipients at cast time.

### Other events and assets

- Footfalls use bark or moss at foot contact and avoid immediate repeats.
  Stone recordings are ready for a future surface.
- Opening the pouch uses the equipped bag material (canvas or leather).
  Use the parchment click (GUI 3) for button presses.
- Creature movement, bites, charge, projectile hits and receiving damage.
  Loop flight only in the air. Match wing sounds to animation. The mayfly
  has nine beats per second. Keep its audio in phase without changing the rig.
- Hand gathering uses a pluck for glowcaps and a pouch sound for seeds and
  twigs. Loose stacks sound only when at least one unit enters the inventory.
  Damage and destruction have separate cues for all 20 harvestable growths.
- Sandbox digging uses bark, resin, packed fill or wood. Heartwood and burl
  share wood. Rapid edits share a 100 ms sound cooldown. Filling uses the
  packed material sound. The cooldown never limits the tool.
- A station makes a wooden assembly sound after placement. Magical bridge
  building keeps the Construct cue. Add structural damage and demolition
  cues when player-built walls have an actual destruction event.
- In the living tree, a breeze and a stronger rush use the Ambience bus.
  Sample the local current ten times per second using the same falloff as
  plant lean. Fade between layers and stop both on pause.
- Remaining work includes music and a listening pass in a crowded scene.

### Playback and checks

- Use positional AudioStreamPlayer3D sources with listener-relative placement
  and hyperbolic distance attenuation. Keep interface sounds non-positional.
- Separate volume controls for master, UI, effects, ambience and music.
  Allow small gain and pitch variations on repeated one-shots. Keep synced
  loops at their authored speed.
- Limit concurrent voices per event and overall. Prioritise nearby cues,
  cap bursts and release loops on despawn, world change or interruption.
- Check rapid casts, crowds, overlapping fields, off-screen sources, loop
  seams, bag selection, volume settings and save/reload in Godot.

---

## 5. Building (being designed)

It should feel familiar to players of Valheim and Rust: walls, floors and
crafting stations that you place. There is no hammer or other item for it.

- **Spectral pieces** are free. You place them where you want them and nothing is
  used up.
- **Construct** makes the spectral pieces in an area real, and mends damaged ones. That takes mana, and what
  they are made of from the pouch.
- **Some heartwood splinters are a wand** (done) with two cells: Primary, and Construct,
  which you can drag back to the spell inventory. The first harvest in each
  world guarantees a wand. All later chances are 15%, even after loss. You can
  craft Construct at the grafting station. See
  [the splinter wand](superpowers/specs/2026-12-29-splinter-wand-design.md). Finding
  the first is like the first tree in Minecraft, and will unlock the build menu.
- **Nothing drops only the first time,** and nothing you can lose is needed to get
  it back. Should you ever be without Sever, a fallen twig does what it does. This
  only prevents dead ends.
- **What grows has health** (done) and heals if left alone. Only fallen twigs, stuck seeds
  and small glowing mushrooms are simply picked up.
- **No piece is another one turned.** There is no single direction of gravity, so
  a wall and a floor are the same piece, and every piece can be turned any way.
- **Turning to gravity:** a piece can turn by itself so that it is parallel or
  perpendicular to the strongest gravity where it is.
- **Overlapping walls in the same plane.** Let players close gaps without a grid.
  Earlier walls keep their shape. Show only the uncovered part of the new wall
  in the spectral preview and build that same shape. Reject a fully covered
  wall. Edges that merely touch are fine.
  - Subtract the union of earlier coplanar footprints in the new wall's local
    2D Klein coordinates. Allow for numerical error when comparing planes.
    Leave angled intersections alone.
  - Give the remaining regions thickness. Use the same cut for the mesh and
    collision, omit duplicate faces to prevent z-fighting, and keep the original
    texture coordinates so the grain stays in place and retains its scale.
  - Save each wall's full outline and placement order. Each keeps its own
    health, material and owner even if the cut splits it into several parts.
    On removal or destruction, restore only the portions no longer covered.
    Rebuild affected walls in placement order on edits and load, never per frame.
- **Creatures attack walls.** Pieces have health.
- **Pieces that nothing connects to the bark** fall apart.
- **A base** is where you hide from creatures, wake up again, place crafting
  stations, which will be connected later, and farm.

---

## Order

1. Ground (done).
2. Several worlds and their saves (done).
3. Generator 3: size, distance, fruits, flowers, heat (done).
4. Currents, the place they go through, the mayfly, Sail (done).
5. The web (done).
6. Splinter wand and health for what grows (done). Then other wands.
7. Sound system, starting with individual spell effects.
8. Building.
9. Base life: hiding, spawn points, creatures that attack walls, farming.

No place in the order yet, and each needs a design first:

- More kinds of Branch: double, triple and so on, up to sextuple.
- Modifiers for the arc of a Branch: one widens it, one narrows it, one takes it away.
