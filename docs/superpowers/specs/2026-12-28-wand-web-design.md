# The wand web

Status: approved on 2026-12-28. Built. See the
[plan](../plans/2026-12-28-wand-web.md). Since 2026-12-29 only a path follows a spell, and
Bind is an effect: see [one spell a line](2026-12-29-one-spell-a-line-design.md). The text
below is brought up to date with it, and with [a loom that needs few
words](2026-12-29-quiet-loom-design.md).

"Decided" marks what the user chose. "My call" marks what was filled in while writing and
can be changed. Numbers are starting values unless they are decided.

## Why

A wand has four slots with one spell each, and rules about what fits where. The only
combination is Bolt with something On hit. The user wants wand building as in Noita and
1 Billion Spells: no limits on which spell goes where, and wands of your own that come
from how spells are ordered and connected.

## Goals

- Any spell can begin a line, on any button (decided).
- What a wand does can be read from the loom before casting it.
- Where a spell is cast from changes it: button, range, power and cost (decided).
- Old saves keep the same spells on the same buttons. Their numbers follow the new rules.

## Must not happen

- A knot that is refused, or a combination that does nothing without the screen showing why.
- Spells that join up without the player having turned them (decided).
- Chance in what a wand is or does (decided).
- A web that freezes the game or never ends.

## Not part of this

This is the first of four projects. Later, in this order:

1. **Several wands:** kinds beyond the two there are, four in the hotbar, a wand in every
   heartwood splinter, health for what grows.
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
| Cast types | Primary, Continuous | Primary, Secondary, Continuous |
| At the start | Primary → Sever. Continuous → Light | The twig's knots, and Secondary → an empty knot |

- The ash wand replaces the twig wand, as today. Charms still add to mana and refill.
- Everything on the twig wand keeps its cell and direction. If the cell for Secondary's empty
  knot is taken, that knot isn't added and Secondary points outward, at nothing. So nothing is
  lost and no line changes.
- Closed cells are drawn dark and take nothing. Cast types can't be moved or taken out, but
  they are turned like any knot (my call). They sit apart, in outer cells.
- Both wands can be changed at stations. "The first wand can't be changed" goes.

| Cast type | Button | Power | Duration | Range | Mana | Recharge |
| --- | --- | --- | --- | --- | --- | --- |
| Primary | Left, hold to repeat | 1 | 1 | 1 | 1 | 1 |
| Secondary | Right, hold to repeat | 2 | 2 | 1.5 | 2.5 | 4 |
| Continuous | None: while the wand is selected | 0.1 | 0.1 | 0.3 | 0.4 | 0.25 |

**Continuous has no switch** (decided). It casts for as long as the wand is selected in the
hotbar, and never otherwise (decided). That is its price: whatever is on it takes mana before
the buttons get any. The F switch goes. A wand lying on the loom's screen casts nothing (my
call).

**The hotbar** comes with the [pouch](2026-12-28-pouch-and-loom-dragging-design.md), which is
built first: any item in any of four places, a key selects one, both buttons use it.

- With the wand put away it casts nothing. It refills in the hotbar, not in the pouch.
- What it cast before runs out normally. From Continuous that is a fraction of a second, and
  the wand's own weak glow goes out just as fast.
- Selected again, Continuous starts at once.

Primary and Continuous are decided, but for the last column. Both wands use this table. Others
will have their own: that is what makes a wand good for Light and Glide (decided).

## The pulse

1. When a cast type is ready and its button is held, or it is Continuous, a pulse starts
   there and goes from knot to knot the way they point.
2. **A spell** is cast with everything collected so far. After it only a path goes on, and
   the next spell needs a Hatch or a Late Bloom before it. Modifiers and paths take no time.
3. The pulse ends at an empty or closed cell, at a cast type, at the edge, or behind a
   spell at anything but a path.
4. When all its arms have ended, the cast type recharges: the wand's recharge time, times
   the cast type's. What hatches later doesn't delay that. Each cast type recharges alone,
   and all share the wand's mana.
5. **Cost** of a spell: its mana × cast type × modifiers × repeats. It is paid when the
   spell is cast, also after a hatch.
6. **A spell that achieves nothing costs its full mana** (decided): Silk or Gravity at open
   sky, Sever that cuts nothing or finds the pouch full, Bind without wood or a foothold. It
   counts as cast, and hatches at the end of its range. Bind takes no wood then.
   **Only too little mana skips a spell.** Its modifiers are used up, nothing hatches from
   it, and the other arms go on. A notice says so, at most once a second. Continuous gives no
   notice, as it would never stop: the mana well shows it. The same goes for what else it
   can't do, such as Bind without wood or Sever with a full pouch.
7. **One pulse** is one start of a cast type, with everything that hatches from it. Holding
   a button starts a new one after each recharge.
8. **Loops** are allowed (decided). The second time one pulse casts the same knot costs
   twice as much, the third four times, and so on, hatched casts included.
9. **Every pulse ends.** An arm ends when it comes back to a knot without having cast
   anything or hatched since it was last there. One pulse casts at most 64 spells and passes
   at most 256 knots, all arms together. The steps on the loom show where a loop closes.

### Continuous

Decided: it casts the whole line again after every recharge, effects included, and each cast
costs mana. A line comes round about 5 times a second.

- **An effect never fades while its line goes on** (decided). It stays at full strength until
  its knot is cast again. The new cast takes the place of the
  old one, so nothing flickers and nothing adds up.
- **It fades only when that stops:** the wand is put away, dropped or on the loom, you die,
  the web is changed, or the mana doesn't reach (decided). Then it lasts its own duration,
  growing weaker: Light 0.5 s. Lasting makes that longer.
- **After running dry it rests** until the wand holds 10 mana, or what the skipped spell
  costs if that is more, at most a full wand. Otherwise an empty wand would blink (my call).
- What hatches in Continuous isn't held. It runs out normally at its place.
- For Late Bloom a held effect has only its own duration.
- Two effects at once, such as Light and Glide, take a Fork.

### Modifiers

They multiply the numbers of the next spell on their path. Several multiply together.

| Modifier | Changes |
| --- | --- |
| Swift | 2 speed and 1.5 range of what flies or is aimed, 1.3 mana |
| Heavy | 2 power, 1.8 mana, and this recharge takes twice as long, once |
| Wide | 2 size, 1.6 mana |
| Lasting | 3 duration, 1.8 mana |
| Frugal | 0.5 power, 0.4 mana |

- **Every modifier changes the mana of its spell, also where it changes nothing else**
  (decided). Swift on Light only makes it dearer. The steps on the loom show that. Frugal
  works on spells without power as 0.5 duration, or 0.5 range where there is no duration.
- Before a Fork, both arms get it at full strength, and each spell pays for it. After a
  Fork, only its own arm does (decided).
- Those with no spell after them do nothing.

### Paths

- **Fork** splits the pulse. Both arms go on at the same time.
- **Hatch:** the rest of the path happens where the last spell ends up.
- **Late Bloom:** the rest happens where that spell's projectile or effect is, 1 s after it
  appeared. If it ends sooner, there and then. Several in a row add up.
- The pulse in the wand ends at either.
- "The last spell" is the last one on this path. If it was skipped, nothing
  hatches and that path ends. With no spell before them, both do nothing and the pulse goes
  on.
- **Where, and when it hatches:**

| Last spell | Hatch | Late Bloom, 1 s later |
| --- | --- | --- |
| Bolt | Where it hits or its range ends | Where it is by then |
| Sever, Impulse | Where it strikes, at once | The same: it has already ended |
| Light | Where it is lit, at once | Where the light is by then |
| Perception, Glide | On whoever has it nearest to the middle, at once | Where they are by then |
| Silk, Gravity | At the place it was aimed at, at once and only once | The same place, by then |
| Bind | At the far end of the branch, at once | The same place, by then |

- Modifiers waiting at a Hatch go to the first spell after it.
- What hatches costs its full mana, loses no strength and can hatch again.
- **Which way:** off a surface, straight away from it. On a creature, back the way the
  spell came. In the air, onwards.

## Spells

Categories say what happens. The same rules hold for both.

| Spell | Category | Mana | Numbers |
| --- | --- | --- | --- |
| Sever | Projectile | 4 | Power 25, range 3.8 m, size 2.2 m where it hatches |
| Bolt | Projectile | 12 | Power 40, range 90 m, speed 60 m/s |
| Impulse | Projectile | 20 | Power 15 and a push of 9 m/s, range 26 m, size 6.5 m |
| Light | Effect | 0.3 | Duration 5 s, active range 45 m |
| Perception | Effect | 5 | Duration 5 s, active range 60 m for what lives and 1 km for currents, cast range 3 m |
| Glide | Effect | 1 | Duration 4 s, cast range 3 m |
| Silk | Effect | 15 | Duration 5 s on creatures and 7 s for your ride, range 32 m, cast range 3 m |
| Gravity | Effect | 30 | Power 30, duration 4 s on creatures and 10 s for your pull, range 45 m, cast range 3 m |
| Bind | Effect | 15 and 2 wood | Range 8 m |

- **Wide** changes size and cast range. "Range" in the tables above changes how far a spell
  is aimed, and the active and cast range.
- **Projectiles** end where they hit or at their range. Bolt flies on from wherever it is
  cast. Sever and Impulse are aimed only from the wand. Where they hatch they act right
  there: Sever on everything in its size, Impulse all around.
- Sever from the wand cuts the one thing you point at, as today, so Wide changes it only
  where it hatches.
- Impulse with nothing in range bursts at the end of it. Power changes its push too, on you
  as well.
- **Light** has only an active range. Cast from the wand it stays with you, cast from
  elsewhere it stays there. The world keeps the 16 newest.
- **Perception and Glide** go to every creature in the cast range of where they are cast,
  and to you if you are in it (decided). From the wand that is around you.
- **Silk and Gravity** are aimed. They hold or lift every creature in their cast range, but
  not you. With none there, they move you as today: a strand to glide along, or a pull.
  Where they hatch, the same happens at that place.
- **Creatures with Perception** notice you from twice as far and pursue you twice as
  far. **With Glide,** Impulse throws them twice as far and falling doesn't hurt them (my
  call).
- **Bind** cast from elsewhere grows away from the surface, as it does today where a bolt
  lands.
- Sail is called Glide everywhere it is shown. Its name in saves stays.

Light's 5 s are decided. The others got shorter and cheaper to go with it (my call). Alone on
Continuous, Light costs about 0.6 mana a second, Glide 2 and Perception 10. Perception is for the buttons until there is a wand that suits it.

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

A twig wand made by hand has two empty knots, on Primary and on Continuous, so the grafting
station can fill it without a loom (my call, added with the plan).

Light and Sever are decided to have a recipe: nothing may be there only once. The other
recipes stay. The materials all grow back.

### Never without Sever

Everything Sever is made of has to be cut first, so a wand without it would be a dead end.
The user's answer is a fallen twig, which therefore belongs here (how is my call):

- Fallen twigs, stuck seeds and small glowing mushrooms are picked up with E, without mana.
- A twig gives wood, as today. Wood that is selected in the hotbar strikes with either
  button: power 10, reach 2.2 m, twice a second, no mana, and the wood isn't used up.
- What grows has no health until the next project, so a strike cuts it like Sever does.

## The loom screen

The picture is [Loom.png](../../visual/Loom.png), in the style of
[VISUAL-STYLE.md](../../VISUAL-STYLE.md).

```
 left panel          the web                       right panel
 wand and its        cells, closed ones dark       the chosen knot: picture, name,
 mana, recharge      an arrow to the next knot     what it does, its numbers here
 list of knots       cut: the next doesn't fit     < Turn    Turn >
 in the pouch        none: nothing is there        what each button does, step by
                                                   step, with the cost
```

- **Drag** from the list to a cell to place, from cell to cell to move or swap, and back
  to the list to take out. A drop on the background cancels. A click selects. Dragging an empty cell or with the right button slides the
  web, and holding something near the rim slides it too. This is the carrying from the
  [pouch](2026-12-28-pouch-and-loom-dragging-design.md), whose loom part this replaces.
- **Turning:** the wheel turns what you hold, or else the knot under the cursor, by one
  side. The Turn buttons turn the chosen one. Over the list the wheel scrolls.
- A new knot points at side 0, inward, until it is turned.
- A knot placed on another one swaps with it when it came from the web. From the list, the
  other goes to the pouch. With a full pouch nothing changes and a notice says so.
- **The steps** on the right show each cast type's path in order, with arms and hatches
  indented and marked by letters, modifiers beside the spell they change, the mana of each
  spell and of the whole.
- Arrows and paths must be readable without colour and at the smallest readable cell.
- The grafting screen lists the wand's knots by cast type, in order. Pick one, then a graft
  from the pouch.

## Old saves

- They load. The save gets a new version for this part, tested on a stored old file.
- The same spells end up on the same buttons. Cost, power and pace change with the cast
  types: a Bolt on Secondary costs 30 instead of 12 and hits twice as hard.
- Perception on Continuous would drain the wand in 14 s, over and over. An old wand that has
  it there loads with Continuous turned away from it, so it stays on the web but isn't cast
  until the player turns Continuous back (my call).
- A wand whose light was switched off with F has it on after loading.
- First slot → Primary, second → Secondary, the one that is always on → Continuous.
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
- Tests show that Continuous casts nothing while another place or a free hand is
  selected, and starts again with the wand.
- A test follows the strength of Light on Continuous tick by tick, with a line of one spell
  and with the longest one that fits: it never drops while the wand is selected and has mana,
  and is gone 0.5 s after the wand is put away. With an empty wand it doesn't blink.
- Tests show that a spell that achieves nothing costs its full mana, as does a modifier that
  changes nothing.
- Tests show that a loop without spells, one of skipped spells and a Fork into itself end.
- Old saves with every spell in every slot it fitted load with the same spells on the same
  buttons, but for Perception on Continuous, On hit spells after a Hatch, and nothing lost.
- With an empty wand and an empty pouch, a player gets to a grafting station and a new Sever.
- The automatic play-through that exists still passes. Its player may put spells on other
  buttons than before.
- With real mouse events, a wand with Swift → Bolt → Hatch → Fork → Silk and Impulse is
  built at the loom, read back from the steps and cast.
- The loom was looked at in the running game, at the smallest readable cell too.
