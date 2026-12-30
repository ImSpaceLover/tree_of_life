# First playable slice: the living tree

What will be built, from the decisions document of 28 December and the three
model files that came with it (Grove, Material study, Pouch and Loom).

---

## The idea

You are a small wizard on a tree too large to see whole. **The landscape is
made of the tree's own parts**: a crack is a ravine, moss is a forest, a fruit
on another limb is a patch of sky. You start with a wand that shines and cuts.
Everything else comes from what grows and lives here: you gather it, change it
at stations you root into the bark, and carry it in a pouch where neighbours
matter. In the end you leave the tree.

**Three systems, no other tools.** The wand does, the pouch gives, the
stations change.

---

## What changes for the player

- **A new world starts in the slice.** No flying, grapple, jets, digging or
  lamps there. Old saves and the test worlds stay as they are: a sandbox.
- **New living tree** in the settings leaves an old world for a new one. The
  old one is kept in a file and can be picked again.
- **Digging is not in the slice.** The three digging spells stay in the
  sandbox until they have a creature and a graft of their own.
- **Lantern and scarf are gone,** as are clothing charms and the lantern item.
- **The bolt no longer comes for free,** and neither do lamps.

---

## Choices left to me

| Question | Choice | Why |
| --- | --- | --- |
| How you get Construct | Grafted from the tree itself: heartwood, a seed and sap at the grafting station | It builds with living wood, and it must come before any fight, because bridges lead to the first Weaver |
| Amber gives | Amber | Binds charms and the better wand |
| A small fern gives | Leaf | Patches wounds a little, and feeds charms |
| A glowing mushroom gives | Glowcap | Needed to extract a spell. It grows back, so the path stays lit |
| Spindle is | The Weaver, half as large again | Its spinnerets and band read as a maker of silk. The Threadling gets a small model of its own with a raised needle |
| Which branch | `claude/adoring-heisenberg-es85wd`, with the three commits of `codex/living-tree-first-slice` merged in | The request says so. `main` and the codex branch stay untouched |

---

## The place

- **The start is searched for, not built.** On the first tree the game looks
  for a spot with bare bark, dense moss 8–30 m ahead and a fruit beyond it
  that lights another limb. It works for every seed.
- **At your feet** a small arranged group: pale splinters in a crack with a
  fern between them, three pieces of amber in a groove, a beetle shell under a
  fallen leaf.
- **Growths.** Every patch of bark, about 4 m wide, has growths of its own,
  worked out from its branch and the seed. They need no memory. Only what you
  cut is saved, and it grows back after 20 minutes.
- **What grows where** follows the moss and lichen that the bark already
  shows, the light of the fruits, resin and thickness. Density varies between
  patches, and some stay open.
- **Moss** is a carpet of overlapping cushions with stalks above your head and
  glowing mushrooms under them. **Lichen** is low, pale fans on the lit, dry
  faces.
- **Homes.** Weaver: on another limb across a small gap. Beetle: up the steep
  side. Centipede: on the underside. Filter feeders: by the nearest fruit.
  Threadlings: in cracks, everywhere.

| Growth | Gives | Where |
| --- | --- | --- |
| Fallen twig | Wood | Bare bark |
| Small sapling | Wood and a seed | Bare bark |
| Bark flake | Bark | Bare bark |
| Exposed bast | Fibre | Bare bark |
| Resin droplet, amber piece | Resin, amber | By resin and in cracks |
| Moss tuft, moss stalk | Moss, spores | Moss |
| Mushroom cluster, shelf fungus | Mushroom | Moss, shade |
| Glowing mushroom | Glowcap | Moss |
| Small fern | Leaf | Edge of the moss |
| Sap blister | Sap | Lit bark |
| Mineral nodule, lichen cluster | Minerals, lichen | Lichen |
| Shed beetle shell | Chitin | Open bark, rare |
| Spider silk bundle | Silk | Around the Weaver, rare elsewhere |
| Heartwood splinter | Heartwood or a [splinter wand](superpowers/specs/2026-12-29-splinter-wand-design.md) | Cracks |

Decoration without use or collision: splinters, fallen leaves, dirt clumps,
bark fragments, dried roots, insect legs, tiny mushrooms.

The first heartwood splinter you harvest in each world always gives a splinter
wand. Every later splinter has a 15% chance, even after losing every wand.
You can make Construct separately at the grafting station with 2 heartwood, 1 seed
and 2 sap.

### What grows has health

Only the last hit gives you the harvest. If the pouch has no room, the growth
keeps its remaining health. Five seconds after a hit, it starts to heal by
2 a second. Damage clears on reload. E still picks up fallen twigs, stuck
seeds and glowing mushrooms in one go.

| Health | What | Hits of Sever at normal power |
| --- | --- | --- |
| 20 | Moss, stalks, mushrooms, ferns, lichen, seedlings, bark flakes, sap blisters | 1 |
| 40 | Twigs, stuck seeds, bast, resin, amber | 2 |
| 60 | Shelf fungus, beetle shells, silk bundles | 3 |
| 90 | Saplings, mineral nodules | 4 |
| 120 | Heartwood splinters | 5 |

| Hit | Takes at normal power | Where |
| --- | --- | --- |
| Sever | 25 | What you aim at, or 2.2 m around the place where it hatches |
| Wood in the hand | 10 | What you aim at |
| Bolt | 12 (40 from creatures) | 1.2 m around where it lands. What you can't walk through stops it |
| Impulse | 7.5 (15 from creatures) | All its reach |

---

## You

- **Health and mana, nothing else.** Food heals, sap refills the wand. Wands refill only in the hotbar. An empty wand glows weakly while held.
- **Moving:** walk, run, a short jump, and steps over small ledges, on any
  side of a branch.
- **Keys.** Press 1–4 to select a place, or press the selected key again to free your hand. Left and right cast what the held wand has on them, again and again while you hold the button. Either button eats or drinks one piece per press. With wood in your hand, the left button strikes. E uses a nearby station first. Otherwise it picks up a fallen twig, stuck seed or glowing mushroom in reach. I opens the pouch.
- **Hotbar.** All four places accept any item. Select a stack in the pouch and press 1–4 to move it. Pickups top up hotbar stacks before filling pockets. Crafting spends from pockets first. Charms only work in pockets. Death leaves both containers intact.


---

## Wand and spells

You start with a twig wand selected in place 1: Sever on the left button, Light on Continuous. Each wand keeps its own spells and mana even when dropped. Only a held wand casts. Sap and stations use the held wand or the first wand in the hotbar.

**A wand is a web of knots.** Every knot has a direction, and you turn it by hand to point at the next one. A press sends a pulse from the button's knot along the arrows. Any spell can begin a line. The whole design is [the wand web](superpowers/specs/2026-12-28-wand-web-design.md).

**One spell a line.** After a spell only a Hatch, a Late Bloom or a Branch goes on. Hatch and Late Bloom make room for one more spell, a Branch only splits. Two effects at once on Continuous, such as Light and Sail, take a Branch before them. A modifier goes right before the spell it changes, so behind the Hatch. At anything else the line ends, what stands there isn't cast and costs nothing. The loom refuses nothing: it cuts the arrow behind the spell. See [one spell a line](superpowers/specs/2026-12-29-one-spell-a-line-design.md).

| Cast type | When | What it does to the spells after it |
| --- | --- | --- |
| Primary | Left mouse, hold to repeat | Nothing |
| Secondary (ash wand) | Right mouse, hold to repeat | Double power and duration, 1.5 times the range, 2.5 times the mana, 4 times the recharge |
| Continuous | Always, while the wand is held | A tenth of the power and duration, 0.3 of the range, 0.4 of the mana, a quarter of the recharge |

The twig wand has 8 open cells, the **ash wand** 15, and the **splinter wand** 2, with Construct on it when you find it. A splinter wand is weak: 30 mana, half the range and no Continuous. The grafting station shows the cells that have something in them and exchanges it: drag a graft onto a cell, or a spell off it. **Only the spider loom** places, moves and turns them.

| Spell | From | What it does | Mana |
| --- | --- | --- | --- |
| Light | First wand | Shows the ground around you, or where it is cast, for 5 s | 0.3 |
| Sever | First wand | Takes 25 health from a growth at normal power. Also hurts creatures up close | 4 |
| Construct | The tree | Builds the bridges planned near where it is cast, 2 wood each, and mends damaged ones for 1 wood. Never builds unasked | 15 |
| Bolt | Threadling | A Sap Dart from the wand tip. Hurts what it touches, without splash | 12 |
| Silk | Weaver | Flies, and ties where it left to where it struck with a strand that tightens. The lighter end is pulled in, for 5 s | 15 |
| Impulse | Centipede | At once, throws everything near the cast origin away from it, you too. Does no harm by itself | 20 |
| Perception | Filter feeder | A pulse: those inside it at that moment see currents, and living things in the dark, for 5 s | 5 |
| Float | Cradle beetle | A field where gravity turns over, for 4 s, you too. Leave it and it is over | 30 |
| Sail | Mayfly | A pulse: those inside it at that moment fall slowly, and a current carries them, for 4 s | 1 |
| Bind | Fibre and resin | A field for 4 s: inside it you stick to what you touch, walls and ceilings too. You walk and cast but cannot jump | 15 |

Sever sweeps a crescent from right to left and hits each thing in its way once; Light stays where one cast left it, and follows you while you cast it continuously. Only Hatch, Late Bloom and other triggers move where the next spell starts. **Pursuit**, a modifier, steers the spell after it toward what you aim at once it exists: a Bind or Float field appears at the wand tip and then moves, holding everything it passes over. Pulses (Impulse, Perception, Sail) happen at once where they are cast and do not travel.

| Other knot | What it does |
| --- | --- |
| Swift, Heavy, Wide, Lasting, Frugal, Pursuit | Change the numbers of the next spell; Pursuit also steers it |
| Branch | Splits the pulse in two. The first arm casts 8° to the left, the second 8° to the right. See [Branch](superpowers/specs/2026-12-29-branch-design.md) |
| Hatch | The rest happens where the last spell hits |
| Late Bloom | The rest happens a second later, where the last spell is then |
| Empty knot | Ends the line, so its own arrow is always cut. Holds a place that the grafting station can fill |

**Never without Sever:** wood in the hand strikes. Each strike takes 10 health from the growth you aim at within 2.2 m. You can strike every half second without mana. Wood also hurts creatures. If you lose your wand, make a new one by hand from three wood. It has no spells, and Sever takes 2 chitin and 1 sap.

**Currents** lead to other trees, and riding one out with Sail is how you leave
yours. You can only see them with Perception. How they run is in
[the plan for trees and currents](ESSENCE-PLAN.md).

---

## Stations

Both are handmade things of wood, sinew, horn and glass. Neither looks like an
animal.

- **Grafting station:** 4 wood, 3 fibre, 2 resin. Grafting, extracting and
  imbuing in one.
- **Spider loom:** 6 wood, 2 heartwood, 6 silk and a Weaver's silk gland.

| Made at the grafting station | From |
| --- | --- |
| Ash wand | Twig wand, 3 heartwood, 2 fibre, 1 amber |
| Construct | 2 heartwood, 1 seed, 2 sap |
| Bind; Pursuit | 2 resin, 2 fibre, 1 sap; 1 sieve organ, 1 seed, 1 sap |
| Bolt, Silk, Impulse, Perception, Float, Sail | The organ of its creature, 1 sap, 1 glowcap |
| Light; Sever | 1 glowcap, 1 sap; 2 chitin, 1 sap |
| Swift; Wide | 2 leaves, 1 spores, 1 sap; 2 moss, 1 spores, 1 sap |
| Heavy; Frugal; Lasting | 3 minerals, 1 sap; 2 lichen, 1 sap; 2 resin, 1 amber |
| Branch; Hatch | 2 wood, 1 fibre, 1 amber; 1 seed, 1 chitin, 1 sap |
| Late Bloom | 2 seeds, 1 glowcap, 1 sap |
| Sap flask | 2 sap, 1 resin |
| Ember seed | 2 seeds, 2 fruit, 1 resin |
| Sap heart | 3 sap, 1 amber, 2 moss |
| Quick knot | Pulse organ, 3 fibre, 1 resin |
| Clear lens | Sieve organ, 1 amber, 2 minerals |
| Refined stone, then feather stone | Float organ, 3 minerals; then 2 sap, 2 spores, 1 lichen |

**Organs do nothing by themselves,** neither in the pouch nor in the wand.

---

## Pouch

Click a pocket to select it and double-click to centre it. Drag an item between pockets or hotbar places. An empty cell takes the stack, matching stacks merge to their limit and different items swap. Drag an empty pocket or the rim to slide the web. Right-drag also slides it. Holding an item near the edge brings distant pockets closer.

Shift-drag takes half, rounded up. Turn the wheel to add or remove a piece. A partial stack can only go into an empty place or onto a matching stack with room. Release over the world when the hint says **Drop** to throw it. Esc, a release over the interface, closing the pouch, death or losing focus returns it. Walk at least 4.5 m away from a thrown item before coming back to pick it up.

The pouch has 29 seven-sided pockets on the hyperbolic plane. Raw materials and organs give
nothing. A charm works from any pocket, and half as strongly again for every
neighbour that feeds it:

| Charm | Gives | Fed by |
| --- | --- | --- |
| Ember seed | Heals slowly | Silk |
| Sap heart | More mana | Moss |
| Quick knot | Faster steps | Fibre |
| Clear lens | The wand shines farther | Glowcap |
| Feather stone | Less weight, higher jumps | Heartwood |

Two charms of a kind count as the better one.

---

## Creatures

| Creature | Model | What it does | Health | Hurts |
| --- | --- | --- | --- | --- |
| Threadling | New: 0.6 m, raised needle | Keeps its distance and shoots small bolts | 60 | 6 |
| Weaver | Spindle, 2.8 m wide | Hunts you, binds you with silk, bites | 220 | 14 |
| Centipede | Retort | Runs past and bites in passing | 130 | 9 |
| Cradle beetle | Cradle | Flies up and charges, throws you | 200 | 25 |
| Filter feeder | New: a stalk with a fan of combs | Harmless. Sifts the currents, folds up when you come close | 50 | – |

Each leaves its organ when it dies. A home fills again after 20 minutes.

Playing it through added these rules:

- **The Threadling runs out of breath** and stands still for two seconds.
  Without that nobody could catch it.
- **At most four creatures that hurt are out at a time,** so that they don't
  gang up.
- **Nobody waits within 24 m of where you wake up.** Who followed you there
  goes home when you die.

---

## Models and looks

- **The supplied models go in with their own shapes and textures.** An
  importer reads them from the HTML files.
- **Polished where they need it:** Wick without scarf, lantern and staff gets
  a closed neck and a wand in the hand. The creatures get bones for the
  existing gaits, and Cradle gets wings under its cases. Items scattered in
  numbers get simpler versions.
- **Everything new** is made by scripts in the same style: flat facets,
  hand-painted looking pixels of 31–39 a metre, shadows toward plum, one warm
  accent.
- **Nothing hides Wick:** what stands between the camera and Wick dissolves in
  coarse dots.
- **Interface:** the supplied bag, loom frame, compass, wells and letters, on
  a 640 × 360 grid with sharper item pictures on top.

---

## Steps

1. (done) **Models.** Importer, Wick, items, grafts, creature bones, the maker
   of new models, all growths.
2. (done) **Growths.** Patches, zones, drawing in batches, cutting, growing
   back, saving, the search for the start.
3. (done) **Wand, health and mana.** All eight spells, food and sap. Later the
   sockets became [a web](superpowers/specs/2026-12-28-wand-web-design.md).
4. (done) **Stations and pouch.** Recipes, organs, charms and neighbours.
5. (done) **Creatures.** Five kinds, homes, organs.
6. (done) **Interface.** Wells, compass, pouch, grafting station, loom.
7. (done) **The way out.** Currents, the next tree.
8. (done) **Check.** The whole way from the first splinter to the next tree as
   a test, cost on bare and dense bark, pictures against the references.

---

## Done when

- The whole progression can be played, and a test plays it without a screen.
- A save made at any point of it loads again, and all older saves still load.
- Growths cost less than 1 ms a frame on the processor and fewer than 60 draw
  calls.
- All 19 prefabs, 7 decorations, 5 creatures and 2 stations are in the game
  and match the references side by side.

---

## Not in the slice

A greater loom with free programming, further stations, further wands to carry,
nests and hives, digging, what is dropped at death, multiplayer, swarms.
