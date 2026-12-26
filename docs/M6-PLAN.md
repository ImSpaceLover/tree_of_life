# M6: inventory — development plan

What you dig out stops being a number. You carry it in a satchel, a small
piece of the hyperbolic plane (H²) that has far more room at its rim than it
seems to. **M6a** is the satchel itself. **M6b** gives you more to put into
it: fruits and mushrooms.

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
  the widest, 24 m, up to 7,100 m³. Items can't be single pieces of wood, and
  the widest brush makes any price a joke.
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
- No wands and no spells: M7.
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

## T3: digging fills the satchel
- `World::gathered` becomes the satchel. The HUD and the console's `gathered`
  add up what is in it.
- `MoveItem` says from which slot of which container to which other, and how
  much. Onto the same kind it adds, onto another it swaps, and what makes no
  sense does nothing.
- **When it is full** you still dig, but what doesn't fit is lost, and the HUD
  says so. Digging is how you move, so it must never stop.

**Done when.** A replay with digging and moving ends with the same satchel at
30 and 144 frames a second.

## T4: saves
- The part about you gets version 7: containers come first, each with its id,
  its rings and its stacks. Kinds are saved by name; one there no longer is
  is left out, and the rest of the satchel stays.
- **From version 6 and before** the numbers become stacks. If they don't fit,
  the last stacks are larger than allowed until you use them up: a new
  version of the game takes nothing away.
- What creatures were doing (their script's state) is saved too, as M3
  promised: numbers, text and flags. Anything else a script keeps starts anew.

**Done when.** The stored saves of all older versions open with everything
that was gathered; cutting a save short at any place never crashes and never
costs a satchel that was read before the cut.

## T5: the disk
- **I** opens it over the game, which goes on. **Esc** or **I** closes it.
- It is drawn as a disk: the middle large, everything towards the rim smaller
  and smaller. Edges are arcs. Slots under 3 pixels aren't drawn.
- **Dragging** the background moves the plane, and the point you grabbed stays
  under the cursor. The wheel turns it, a double click brings a slot to the
  middle, and **Home** brings back the start.
- **Dragging an item** moves it. With Shift it is half, with Ctrl a tenth.
  Near the rim the plane moves by itself.
- Rust works out where slots are for a view, and which one a point is in.
  Godot draws them and passes on the mouse. It decides nothing.
- **Icons** are drawn from the kind's colour and shape, in the square pixels
  that bark has.
- It must read at 1280×800.

**Done when.** A test drags items with a real mouse event at three window
sizes; the grabbed point stays within a pixel; the disk costs less than 1 ms
a frame.

## T6: the slots at hand
- The middle and the seven around it are at hand: keys **1** to **8**. The HUD
  shows them as a small flower of eight.
- **What you fill with** is the material in the chosen slot. Filling takes
  from it what the hole takes, and nothing once it is empty.
- What is filled in stays packed wood and gives nothing when dug again, as
  now. So a wall costs what it is made of.
- With **free building** in the settings it costs nothing, as today. Worlds
  from before M6 start with it on, new ones with it off.

**Done when.** Digging a hole and filling it with what it gave comes out
within 1%; no way of digging and filling gives more than was there.

## T7: a bigger satchel
- It starts with one ring around the middle: 8 slots.
- The next ring costs 10,000 m³ of heartwood, one full slot, and brings it to
  29. That is the most in M6. It is about 200 s of digging with the usual
  brush, once you have found a branch thick enough to have heartwood.
- **It also brings the wide brush.** With one ring the brush goes up to 6 m,
  with two to 24 m, else one second of digging would pay for everything. Free
  building lifts this too.
- The price is shown at the rim, on the slots you don't have yet.
- Old saves that need more than 8 slots start with 29.

**Done when.** From a new world to 29 slots takes 10 to 30 minutes, played,
not worked out.

## T8: what death costs
- When you die the satchel stays where you died, as a **stash** with a small
  light of its own colour. You come back at home with an empty one.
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

## T9: mushrooms
- **Z** picks one, and so does digging the ground away under it.
- They are items that glow. The one in the chosen slot lights your way, dimly.
- A save already knows that they are gone when the ground is. Now it also
  remembers those that were picked.

**Done when.** One you picked is gone after a load, from near and from afar,
and its light with it.

## T10: fruits
- **Z**, close to a fruit, takes a lump of its flesh, as big as your head. The
  fruit stays as it is, and so does its light: it is as large as a hill.
- **Put down** with the lamp key a lump is a lamp in the colour of fruits, and
  it reaches farther than the others.
- A slot holds 20. In the chosen slot one lights your way.

**Done when.** A lump you put down is still there after a load, and gives
itself back when you take it.

---

## Order
T1 and T2 don't depend on each other. T3 and T4 go together: no version may be
pushed that can't save what you carry. T5 to T8 can be played one by one. M6b
waits until M6a has been played.

## Decisions to check
Each is one number or one rule, and easy to change now:

- **A full satchel loses the rest** instead of stopping the digging.
- **The satchel drops when you die,** all of it, and stays there for good.
- **Filling costs material,** except in old worlds or if you turn that off.
- **Heartwood buys the second ring,** and only with it the brush goes past 6 m.
- **The game goes on** while the satchel is open.

## Risks
| Risk | Sign | Answer |
|---|---|---|
| The disk is hard to read | playing, pictures at 1280×800 | larger middle, turned the same way whenever it opens |
| Slots jump to another place after you moved the plane around | you look for things | it opens as it was left; Home brings back the start |
| Filling that costs something spoils building | playing | free building stays a setting |
| Losing the satchel is only a nuisance | playing | keep the slots at hand, or the setting |
| Prices are far off | how long the second ring takes, played | one number each, in the kind's data |
| A replay differs because the mouse moves items between ticks | the replay test | `MoveItem` names slots, never places on the screen |

## M6 done when
You dig, see it arrive in the satchel, arrange it, die, fetch it, and buy the
second ring. A save from M5 opens with everything it had.
