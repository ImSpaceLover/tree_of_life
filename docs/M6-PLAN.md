# M6: inventory — development plan

What you dig out stops being a number. Digging spells break the terrain and
leave items on the ground. You carry them in a satchel, the **Rootpack**: a
small piece of the hyperbolic plane (H²) that has far more room at its rim
than it seems to. **M6a** is items, digging and the satchel. **M6b** gives you
more to put into it: fruits and mushrooms.

How all of it looks is in `docs/VISUAL-STYLE.md`. This plan says what it does.

## Why now
- Digging pays in materials nobody can use. Wands (M7) are carved from
  heartwood, so they need a place where heartwood is.
- A wand is the same kind of thing as a satchel: items on the slots of a
  piece of H², with rules about which slots touch. What M6 builds, M7 uses.
- Dying costs nothing yet but the way back.

## Facts this plan builds on
- **What you gathered** is one number per material, in cm³
  (`World::gathered`). It is saved, and it outlives your death.
- **Digging gives a lot** (measured). A second with the usual brush of 3 m is
  115 m³ of wood or 49 m³ of heartwood; with one of 0.9 m it is 10 m³, with
  the widest, 24 m, up to 7,100 m³. An item can't be a single piece of wood,
  and there can't be one for every scoop: twelve scoops a second would bury
  you.
- **`Command::MoveItem`** exists and does nothing yet. Commands are applied on
  the tick in a fixed order, so a replay repeats them.
- **The part of a save about you** has its own version, 6. What you gathered
  comes first in it, so that damage further on doesn't cost it.
- **Home** has a beacon, and lamps can stand anywhere. A stash needs both.
- **Fruits** are the light, and they are 90 to 270 m across. Nobody carries
  one away. They are drawn only: you fly through them.
- **Mushrooms** vanish when the ground under them goes. That test runs
  already; what is missing is that you get something.
- **Nothing about H²** is in the code. H³ is, and the same formulas hold with
  one number less.

## Non-goals
- No crafting, no recipes from neighbouring slots, no set bonuses. They need
  more kinds of items than there will be.
- No chest, bed, workbench or door: those come with building. But a chest
  will be a container like the satchel, so nothing here may assume that there
  is only one.
- No wands, no spells to build yourself and no loom: M7. The digging spells
  of M6 are ready-made.
- No loot from creatures.
- No search and no sorting: 29 slots can be seen at once.

---

# M6a: the satchel

## T1: a piece of H² (done)
- `h3-space` gets the tiling {7,3}: heptagons, three at each corner. Points
  are vectors of three numbers, moves are 3×3 Lorentz matrices.
- **A slot** is a number. They count outwards ring by ring, 1, 7, 21, 56, so
  a larger satchel keeps the numbers of a smaller one.
- Each slot knows its middle, its corners and its seven neighbours, in order
  around it. M7 needs that order for its arrows.
- Which slots touch is worked out once, exactly, and kept in a table. No two
  slots are ever told apart by comparing floats while you play.

**Done when.** The rings have 1, 7, 21, 56 and 147 slots; to be a neighbour
goes both ways; every inner slot has seven different ones; the numbers of the
first 232 slots are fixed by a test.

## T2: items and containers (done)
- A new crate `h3-game`, without Godot and without terrain.
- **A kind of item** is data: a name for saves, a name to show, a colour and
  shape for its icon, and how much of it fits in one slot. The first are the
  materials.
- **A stack** is a kind and an amount. Materials are counted in cm³ as
  before, and a slot holds 10,000 m³: a minute and a half with the usual brush.
- **A container** is a number of rings and what is in each slot. It has an id
  of its own: yours, a stash, later a chest or a wand.
- **Adding** fills stacks of the same kind first, then the free slot with the
  lowest number. It says how much didn't fit.

**Done when.** Any order of adding, moving and splitting keeps the total of
every kind (random tests); no stack is ever over its limit or empty.

## T3: items on the ground (done)
- **An item on the ground** is a stack and a place, with a small model that
  lies on the bark. It is an entity like any other, but it has no script and
  no hit points.
- It falls the way you would and comes to rest. Then it costs nothing until
  the ground under it changes.
- **Digging collects first.** What the scoops give adds up at the place where
  you dig, and one item drops for every 50 m³, and one for the rest when you
  stop. Nothing is rounded away.
- **Items of the same kind** closer than 2 m become one. There are at most 200
  around you; past that the oldest two of a kind join, wherever they lie.
- **Picking up:** what lies within 3 m flies to you, as long as there is room.
  What doesn't fit stays where it is, and the HUD says so. Nothing is lost.
- **Dropping:** from the satchel an item can be thrown on the ground. You
  don't pick up again what you just threw until you have gone away from it.
- `World::gathered` becomes the satchel. The HUD and the console's `gathered`
  add up what is in it.
- `MoveItem` says from which slot of which container to which other, and how
  much. Onto the same kind it adds, onto another it swaps, and what makes no
  sense does nothing.

**Done when.** What was dug is always what lies on the ground plus what you
carry, to the cm³ (random tests); a replay with digging, picking up and moving
ends the same at 30 and 144 frames a second; 200 items cost less than 0.2 ms
a tick. (0.01 ms at rest; 0.4 ms while all 200 fall at once.)

## T4: saves (done)
- The part about you gets version 7: containers come first, each with its id,
  its rings and its stacks. Kinds are saved by name; one there no longer is
  is left out, and the rest of the satchel stays.
- Items on the ground are saved with their places, after the containers.
- **From version 6 and before** the numbers become stacks. If they don't fit,
  the last stacks are larger than allowed until you use them up: a new
  version of the game takes nothing away.
- What creatures were doing (their script's state) is saved too, as M3
  promised: numbers, text and flags. Anything else a script keeps starts anew.

**Done when.** The stored saves of all older versions open with everything
that was gathered; cutting a save short at any place never crashes and never
costs a satchel that was read before the cut.

## T5: digging spells (done)
- **A digging spell is data:** the shape and size it takes, how fast, how far
  it reaches, and what share of the terrain it leaves as items. New ones need
  no new code, like creatures.
- **How much you dig depends on the spell,** not on a wheel or an upgrade. The
  first three are what the brush can do today:

  | Spell | Takes | For |
  | --- | --- | --- |
  | Nibble | a ball of 0.9 m | shaping, stairs |
  | Gnaw | a ball of 3 m, the usual brush | tunnels |
  | Hollow | a ball of 12 m, slowly | rooms |

- Harder materials take longer with each, as now.
- **What it leaves** is everything for the first three. A quick, wide one may
  leave less: it breaks more than it cuts.
- You start with Nibble and Gnaw. Hollow is found; where is open until there
  are things to find. M7 lets you build your own from the same parts.
- With **free building** in the settings the wheel sets the size, as today.
- Their pictures are living things that gnaw, not tools (style guide, Items
  and spells). They come with the slots at hand (T7); until then the HUD names
  the spell, and keys 1 to 4 or the wheel change it.

**Done when.** A fourth spell can be added with a file alone; what the usual
brush dug in a second it still digs with Gnaw.

## T6: the open pouch
- **I** opens it over the game, which goes on. **Esc** or **I** closes it.
- It is the Rootpack of the style guide: a loose leather mouth in a Cinder
  frame. Inside it is a disk: the middle large, everything towards the rim
  smaller and smaller. Edges are arcs. Slots under 3 pixels aren't drawn.
- **Dragging** the background moves the plane, and the point you grabbed stays
  under the cursor. The wheel turns it, **F** brings the chosen slot to the
  middle, and **Home** brings back the start.
- **Moving an item** is a separate action: click it, then the slot it goes to.
  With Shift it is half, with Ctrl a tenth. Outside the pouch it is thrown on
  the ground.
- Rust works out where slots are for a view, and which one a point is in.
  Godot draws them and passes on the mouse. It decides nothing.
- **Icons** are pictures of the same small model that lies on the ground, in
  higher resolution than the frame. Until a kind has a model, its colour and
  shape stand in for it.
- It must read at 1280×800.

**Done when.** A test moves items with real mouse events at three window
sizes; the grabbed point stays within a pixel; the disk costs less than 1 ms
a frame.

## T7: the slots at hand
- Four slots are at hand: keys **1** to **4**, the middle and the first three
  around it. The HUD shows them low on the screen, where they hide neither
  you nor where you land.
- In one of them can be a digging spell, a material or a lamp. The left button
  uses what is chosen: a spell digs, a material fills.
- **What you fill with** is the material in the chosen slot. Filling takes
  from it what the hole takes, and nothing once it is empty.
- What is filled in stays packed wood and gives nothing when dug again, as
  now. So a wall costs what it is made of.
- With **free building** in the settings it costs nothing, as today. Worlds
  from before M6 start with it on, new ones with it off.

**Done when.** Digging a hole and filling it with what it gave comes out
within 1%; no way of digging and filling gives more than was there.

## T8: a bigger satchel
- It starts with one ring around the middle: 8 slots.
- The next ring costs 10,000 m³ of heartwood, one full slot, and brings it to
  29. That is the most in M6. It is about 200 s of digging with the usual
  brush, once you have found a branch thick enough to have heartwood.
- It has nothing to do with how much you dig at once: that is up to the spell.
- The price is shown at the rim, on the slots you don't have yet.
- Old saves that need more than 8 slots start with 29.

**Done when.** From a new world to 29 slots takes 10 to 30 minutes, played,
not worked out.

## T9: what death costs
- When you die the whole satchel stays where you died, as a **stash** with a
  small light of its own colour. You come back at home with an empty one, but
  with your digging spells: without them you couldn't start again.
- **Z**, close to it, takes everything back. What doesn't fit stays there.
- The HUD's arrow for home gets a second one for the newest stash.
- Every death leaves one, and none ever goes away by itself. Dying with
  nothing leaves none.
- It hangs where you were, even in the air: you may have died falling, and it
  must never be out of reach below.
- A new world, or another seed, leaves the stashes with the old one.
- **Keep the satchel** in the settings turns all this off.

**Done when.** You die far away, come back and have everything again, also
after saving and loading in between.

---

# M6b: things that grow

## T10: mushrooms
- **Z** picks one, and so does digging the ground away under it.
- They are items that glow. The one in the chosen slot lights your way, dimly.
- A save already knows that they are gone when the ground is. Now it also
  remembers those that were picked.

**Done when.** One you picked is gone after a load, from near and from afar,
and its light with it.

## T11: fruits
- **Z**, close to a fruit, takes a lump of its flesh, as big as your head. The
  fruit stays as it is, and so does its light: it is as large as a hill.
- **Put down** with the lamp key a lump is a lamp in the colour of fruits, and
  it reaches farther than the others.
- A slot holds 20. In the chosen slot one lights your way.

**Done when.** A lump you put down is still there after a load, and gives
itself back when you take it.

---

## Order
T1 to T5 are done. T6 to T9 can be played one by one. M6b waits until M6a has been played.

## Decided
- **Nothing is lost when the satchel is full:** it stays on the ground.
- **The whole satchel drops when you die,** and stays there for good.
- **Filling costs material,** except in old worlds or with free building.
- **How much you dig depends on the spell,** not on the satchel.

## Decisions to check
Each is one number or one rule, and easy to change now:

- **Items fly to you** within 3 m, instead of asking for a key.
- **Digging spells stay with you** when you die.
- **Four slots at hand,** as the style guide has it, instead of eight.
- **Heartwood buys the second ring.**
- **The game goes on** while the satchel is open.

## Risks
| Risk | Sign | Answer |
|---|---|---|
| The disk is hard to read | playing, pictures at 1280×800 | larger middle, turned the same way whenever it opens |
| Slots jump to another place after you moved the plane around | you look for things | it opens as it was left; Home brings back the start |
| Filling that costs something spoils building | playing | free building stays a setting |
| Losing the satchel is only a nuisance | playing | keep the slots at hand, or the setting |
| The ground is covered in items | 200 of them after a minute of digging | larger lumps; join them from farther away |
| A wide spell pays for everything at once | the second ring within a minute | it leaves less, or costs more to cast (M7) |
| Prices are far off | how long the second ring takes, played | one number each, in the kind's data |
| A replay differs because the mouse moves items between ticks | the replay test | `MoveItem` names slots, never places on the screen |

## M6 done when
You dig with a spell, pick up what it left, arrange it, die, fetch it, and buy
the second ring. A save from M5 opens with everything it had.
