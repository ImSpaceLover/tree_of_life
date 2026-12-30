# The splinter wand

Status: decided on 2026-12-29. It is the first of the several wands in
[the plan](../../ESSENCE-PLAN.md), and changes [the wand web](2026-12-28-wand-web-design.md)
where they disagree.

"Decided" marks what the user chose. "My call" marks what was filled in.

## What it is

- A wand with **two cells** (decided): one holds Primary, the other Bind.
- **Bind can be taken out** (decided), at the loom and at the grafting station. Any other knot
  fits in its place, so it never holds more than one spell. Primary stays, as on every wand.
- It **doesn't stack** (decided). Each has its own knots and mana, like the others.
- It can't be made. You find it.

## Where it comes from

- The first successful heartwood harvest in a world **always gives a wand**.
  Every later harvest gives a wand **15 %** of the time and heartwood the other
  85 %. Losing the wand or reloading the world never renews the guarantee.
- Make Bind at the grafting station with 2 heartwood, 1 seed and 2 sap.
- If the pouch has no room for it, the splinter stays (my call).

## Numbers

All my call. It is weak, so that a Bind in a better wand is worth making.

| | Splinter wand | Twig wand |
| --- | --- | --- |
| Open cells | 2 | 8 |
| Recharge | 1 s | 0.4 s |
| Mana, refill | 30, 1 a second | 100, 3 a second |
| Cast types | Primary | Primary, Continuous |
| Primary: power, duration, range | 0.5 each | 1 each |

- Bind costs 15 mana and 2 wood as always, and grows 4 m instead of 8 m.
- **Each kind now really has its own mana and refill.** Until now all wands shared one number.
  A Sap heart adds 40 % of the wand's own mana. For the twig and the ash wand that is the same 40.

## On the screens

- **At the loom, cells the splinter wand doesn't have aren't drawn** (decided). The two that it
  has are cells of the same {7,3} tiling (decided), with the threads of the web around them.
  They lie in the middle of the hoop, at their usual size (my call).
- Hidden cells don't take the mouse: a knot let go there is taken out, as outside the web.
- The grafting station lists only knots that are there, so there is nothing to hide.
- Other wands still show their closed cells dark (my call).

## Approaches

| | | |
| --- | --- | --- |
| Bind fixed, splinters stack | Every splinter a wand and a material at once | Turned down: Bind can be taken out |
| Every splinter a wand | One pocket each | Turned down: heartwood is a material |
| **A rare find** | A good of its own, one more kind in the table of wands | Chosen |

## Not now

The build menu, health for what grows, and picking things up without a wand.
