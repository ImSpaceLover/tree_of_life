# The wand web

Status: being checked, then for the user to approve. Nothing here is built yet.

"Decided" marks what the user chose. "My call" marks what was filled in while writing and
can be changed. Numbers are starting values unless they are decided.

## Why

A wand has four slots with one spell each, and rules about what fits where. The only
combination is Bolt with something On hit. The user wants wand building as in Noita and
1 Billion Spells: no limits on which spell goes where, and wands of your own that come
from how spells are ordered and connected.

## Goals

- Any spell works anywhere on a wand (decided).
- What a wand does can be read from the loom before casting it.
- Where a spell is cast from changes it: button, range, power and cost (decided).
- Old saves keep a wand that does what it did.

## Must not happen

- A combination that is refused, or that does nothing without the screen showing why.
- Spells that join up without the player having turned them (decided).
- Chance in what a wand is or does (decided).
- A web that freezes the game or never ends.

## Not part of this

This is the first of four projects. Later, in this order:

1. **Several wands:** kinds beyond the two there are, four in the hotbar, a wand in every
   heartwood splinter, twigs in the hand, health for what grows.
2. **Building:** spectral pieces, what Bind makes real, turning, falling apart. Until
   then Bind grows its bridge as today.
3. **Base life:** hiding, spawn points, creatures that attack walls, farming.

Also not part of this: test casts at the loom, saved patterns, sounds.

## The grid

- The web is the {7,3} tiling of the loom picture: the middle, 7 cells around it and 21
  around those. `h3-space` has it. Sides are numbered 0 to 6 as in `Slot::next`.
- **A cell holds one knot:** a cast type, a spell, a modifier or a path.
- **Every knot has its own direction,** a side it points out of. The player turns it by
  hand. Nothing turns or connects by itself (decided).
- Fork points out of two sides: its own, and the one three further round (my call).
- A pulse comes into a knot from any side.
- Two knots are chained when one points at the other. Knots that only touch are not.

## Wands

A kind of wand has fixed values, the same for every wand of that kind (decided): recharge
time, mana, mana refill, open cells, cast types with their places, and what each cast type
multiplies by.

| | Twig wand | Ash wand |
| --- | --- | --- |
| Open cells | 8: middle and first ring | 15: those, and the 7 cells of the second ring that touch two of the first |
| Recharge | 0.4 s | 0.35 s |
| Mana, refill | 100, 3 a second | 100, 3 a second |
| Cast types | Left, Continuous | Left, Right, Continuous |
| At the start | Left → Sever. Continuous → Light | The twig's knots, and Right → an empty knot |

- The ash wand replaces the twig wand, as today. Charms still add to mana and refill.
- Closed cells are drawn dark and take nothing. Cast types can't be moved or taken out, but
  they are turned like any knot (my call). They sit apart, in outer cells.
- Both wands can be changed at stations. "The first wand can't be changed" goes.

| Cast type | Button | Power | Duration | Range | Mana | Recharge |
| --- | --- | --- | --- | --- | --- | --- |
| Left | Left, hold to repeat | 1 | 1 | 1 | 1 | 1 |
| Right | Right, hold to repeat | 2 | 2 | 1.5 | 2.5 | 4 |
| Continuous | F, on or off | 0.1 | 0.1 | 0.3 | 0.4 | 0.25 |

Left and Continuous are decided, but for the last column. Both wands use this table. Others
will have their own: that is what makes a wand good for Light and Glide (decided).

## The pulse

1. When a cast type is ready and its button is held, or Continuous is on, a pulse starts
   there and goes from knot to knot the way they point.
2. **A spell** is cast with everything collected so far. 0.1 s later the pulse goes on.
   Modifiers and paths take no time.
3. The pulse ends at an empty or closed cell, at a cast type, or at the edge.
4. When all its arms have ended, the cast type recharges: the wand's recharge time, times
   the cast type's. What hatches later doesn't delay that. Each cast type recharges alone,
   and all share the wand's mana.
5. **Cost** of a spell: its mana × cast type × modifiers × repeats. It is paid when the
   spell is cast, also after a hatch.
6. **Not enough mana:** the spell is skipped, its modifiers are used up and the pulse goes
   on. A notice says so, at most once a second.
7. **Loops** are allowed (decided). The second time one press casts the same knot costs
   twice as much, the third four times, and so on, hatched casts included. One press casts
   at most 64 spells.
8. In Continuous, an effect that still lasts isn't cast again, and costs nothing. The pulse
   passes it.

### Modifiers

They multiply the numbers of the next spell on their path. Several multiply together.

| Modifier | Changes |
| --- | --- |
| Swift | 2 speed, 1.5 range, 1.3 mana |
| Heavy | 2 power, 1.8 mana, and this recharge takes twice as long, once |
| Wide | 2 size, 1.6 mana |
| Lasting | 3 duration, 1.8 mana |
| Frugal | 0.5 power, 0.4 mana |

- A modifier that changes none of a spell's numbers does nothing and costs nothing. Frugal
  works on spells without power as 0.5 duration, or 0.5 range where there is no duration.
- Before a Fork, both arms get it at full strength, and each spell pays for it. After a
  Fork, only its own arm does (decided).
- Those with no spell after them do nothing.

### Paths

- **Fork** splits the pulse. Both arms go on at the same time.
- **Hatch:** the rest of the path happens where the last spell ends up.
- **Late Bloom:** the rest happens where that spell's projectile or effect is, 1 s after it
  appeared. If it ends sooner, there and then. Several in a row add up.
- The pulse in the wand ends at either. To go on in the wand too, put a Fork before it.
- "The last spell" is the last one cast on this path. After a skipped spell nothing
  hatches. With no spell before them, both do nothing and the pulse goes on.
- Modifiers waiting at a Hatch go to the first spell after it.
- What hatches costs its full mana, loses no strength and can hatch again.
- **Which way:** off a surface, straight away from it. On a creature, back the way the
  spell came. In the air, onwards.

## Spells

Categories say what happens, and never forbid anything (decided).

| Spell | Category | Mana | Numbers |
| --- | --- | --- | --- |
| Sever | Projectile | 4 | Power 25, range 3.8 m |
| Bolt | Projectile | 12 | Power 40, range 90 m, speed 60 m/s |
| Impulse | Projectile | 20 | Power 15 and a push of 9 m/s, range 26 m, size 6.5 m |
| Light | Effect | 5 | Duration 90 s, active range 45 m |
| Perception | Effect | 20 | Duration 8 s, active range 60 m for what lives and 1 km for currents, cast range 3 m |
| Glide | Effect | 4 | Duration 10 s, cast range 3 m |
| Silk | Effect | 15 | Duration 5 s, range 32 m, cast range 3 m |
| Gravity | Effect | 30 | Power 30, duration 4 s, range 45 m, cast range 3 m |
| Bind | Structure | 15 and 2 wood | Range 8 m |

- **Wide** changes size and cast range. "Range" in the tables above changes how far a spell
  is aimed, and the active and cast range.
- **Projectiles** end where they hit or at their range, and hatch there. Sever and Impulse
  end at once. Sever that cuts nothing costs nothing and still hatches at its reach.
- **Light** has only an active range. Cast from the wand it stays with you, cast from
  elsewhere it stays there. The world keeps the 16 newest.
- **Perception and Glide** go to every creature in the cast range of where they are cast,
  and to you if you are in it (decided). From the wand that is around you.
- **Silk and Gravity** are aimed. They hold or lift every creature in their cast range, but
  not you. With none there, they move you as today: a strand to glide along, or a pull.
  Where they hatch, the same happens at that place.
- **Creatures with Perception** notice you from twice as far. **With Glide,** Impulse throws
  them twice as far and falling doesn't hurt them (my call).
- **Bind** cast from elsewhere grows away from the surface, as it does today where a bolt
  lands.
- Sail is called Glide everywhere it is shown. Its name in saves stays.

With these numbers a Continuous Light costs about 0.2 mana a second, Glide 1.6 and
Perception 10. Perception is for the buttons until there is a wand that suits it.

## Stations

- **Grafting station:** makes knots. On the wand it exchanges what is in a knot, takes it
  out, or fills a knot that was left empty. It keeps every place and direction (decided:
  it swaps spells, the loom does the rest).
- **An empty knot** remembers its cell and direction. It ends the pulse. Only the loom
  makes and removes empty knots, apart from the one the ash wand comes with and what the
  grafting station empties.
- **Loom:** places, moves, turns and removes anything but cast types.

| New at the grafting station | From |
| --- | --- |
| Light | 1 glowcap, 1 sap |
| Sever | 2 chitin, 1 sap |
| Swift | 2 leaves, 1 spores, 1 sap |
| Heavy | 3 minerals, 1 sap |
| Wide | 2 moss, 1 spores, 1 sap |
| Lasting | 2 resin, 1 amber |
| Frugal | 2 lichen, 1 sap |
| Fork | 2 wood, 1 fibre, 1 amber |
| Hatch | 1 seed, 1 chitin, 1 sap |
| Late Bloom | 2 seeds, 1 glowcap, 1 sap |

Light and Sever are decided to have a recipe: nothing may be there only once. The other
recipes stay. The materials all grow back.

## The loom screen

The picture is [Loom.png](../../visual/Loom.png), in the style of
[VISUAL-STYLE.md](../../VISUAL-STYLE.md).

```
 left panel          the web                       right panel
 wand and its        cells, closed ones dark       the chosen knot: picture, name,
 mana, recharge      an arrow out of every knot    what it does, its numbers here
 list of knots       lit: it points at a knot      < Turn    Turn >    Take it out
 in the pouch        dull: it points at nothing    what each button does, step by
                                                   step, with the cost
```

- **Drag** from the list to a cell to place, from cell to cell to move or swap, off the web
  to take out. A click selects. Dragging an empty cell or with the right button slides the
  web, and holding something near the rim slides it too. This is the carrying from the
  [pouch](2026-12-28-pouch-and-loom-dragging-design.md), whose loom part this replaces.
- **Turning:** the wheel turns what you hold, or else the knot under the cursor, by one
  side. The Turn buttons turn the chosen one. Over the list the wheel scrolls.
- A new knot points at side 0, inward, until it is turned.
- A knot placed on another one swaps with it when it came from the web. From the list, the
  other goes to the pouch. With a full pouch nothing changes and a notice says so.
- **The steps** on the right show each cast type's path in order, with arms and hatches
  indented and marked by letters, modifiers beside the spell they change, the mana of each
  spell and of the whole, and where a path ends.
- Arrows and paths must be readable without colour and at the smallest readable cell.
- The grafting screen lists the wand's knots by cast type, in order. Pick one, then a graft
  from the pouch.

## Old saves

- They load. The save gets a new version for this part, tested on a stored old file.
- First slot → Left, second → Right, the one that is always on → Continuous.
- An On hit spell: every Bolt on a button becomes Bolt → Hatch → that spell. Without a Bolt
  it goes to the pouch, or lies unconnected on the web if the pouch is full.
- Grafts in the pouch stay what they are.

## Approaches

| How spells connect | Trade-off |
| --- | --- |
| **Every spell has a direction, turned by hand (chosen)** | The order is always visible, and lines can bend, loop and lie side by side. More handling than a row |
| Everything that touches connects | Quickest to build with, but lines side by side run into each other |
| A row for each cast type, as in Noita | Most familiar, but the web is decoration, and branches and loops don't fit |

The user chose the first, without the automatic joining that was proposed with it.

## Left to the builder

- How a web is worked out and kept, as long as casting costs nothing noticeable in a frame
  and the steps on the loom come from the same rules as the cast. One source for both.
- Which side the cast types point at the start, and their exact cells.
- Models and pictures for Heavy, Wide, Lasting, Frugal and Late Bloom, in the style of the
  others. Swift and Fork have theirs. Hatch uses the one called Echo.
- The order of work inside this project.

## Done when

- Tests cast each spell from the wand, after a Hatch and after a Late Bloom, and each
  modifier on each spell, and check numbers and cost.
- Tests cover: modifiers before and after a Fork, a loop, a loop through a Hatch, running
  out of mana half way, a Late Bloom on a Bolt that hits sooner, and random webs that always
  end.
- Old saves with every spell in every slot it fitted load into a wand that does the same.
- The automatic play-through still gets from the first splinter to the next tree.
- With real mouse events, a wand with Swift → Bolt → Hatch → Fork → Silk and Impulse is
  built at the loom, read back from the steps and cast.
- The loom was looked at in the running game, at the smallest readable cell too.
