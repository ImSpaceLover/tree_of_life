# One spell a line

Status: approved on 2026-12-29. Nothing here is built yet. See the
[plan](../plans/2026-12-29-one-spell-a-line.md). It changes
[the wand web](2026-12-28-wand-web-design.md), which holds for everything else.

"Decided" marks what the user chose. "My call" marks what was filled in while writing and
can be changed.

## Why

Today spells can stand one after another, and all are cast. So the best wand is the one with
the most spells in a row. Every further spell should be a choice: it happens where the last
one ends up (Hatch), a while later (Late Bloom), or on an arm of its own (Fork). That is how
I read the request.

## Goals

- After a spell, another one is cast only behind a Hatch or a Late Bloom (decided).
- A chain that doesn't work is clearly visible on the loom (decided).
- Bind is an effect (decided).

## Must not happen

- The loom refuses a knot or a turn. You can still build anything, in any order (decided).
- A spell that isn't cast, without the screen saying why.
- A wand from before loses a knot.

## The rule

- Any spell can still begin a line, on any button.
- **After a spell, only a Hatch, a Late Bloom or a Fork fits** (decided; that a modifier
  doesn't fit is my call). At anything else the line ends right behind the spell: another
  spell, a modifier, an empty knot. What stands there isn't cast and costs nothing.
- **A modifier goes behind the Hatch,** next to the spell it changes. Bolt → Swift → Hatch →
  Light did the same as Bolt → Hatch → Swift → Light, so nothing is lost.
- **Hatch and Late Bloom make room for one more spell.** Then the same holds again.
- **A Fork only splits** (decided). Before a spell, each arm casts its own. After one,
  only a Hatch, a Late Bloom or another Fork fits on each arm.
- Projectiles and effects follow the same rule. No spell is an exception.
- A spell that is skipped for lack of mana ends its arm too: nothing can hatch from it. The
  other arms go on.

| Line | What is cast |
| --- | --- |
| Left → Bolt → Light | Bolt |
| Left → Bolt → Swift → Light | Bolt |
| Left → Bolt → Swift → Hatch → Light | Bolt |
| Left → Bolt → Hatch → Swift → Light | Bolt, then a Light where it hits |
| Left → Fork → Bolt, Light | Both |
| Left → Bolt → Fork → Light, and Hatch → Silk | Bolt, then Silk where it hits. No Light |
| Left → Bolt → Hatch → Fork → Light, Silk | All three |

What follows from it:

- Two effects at once on Continuous, such as Light and Glide, take a Fork.
- A loop casts again only if it goes through a Hatch or a Late Bloom. It still costs twice as
  much each time.

## The loom

An arrow is there only if there is something to say (decided):

| Behind the knot | Its arrow |
| --- | --- |
| Nothing: a bare or closed cell, or the edge | None (decided) |
| Something that fits | Whole, as now |
| Something that doesn't fit | Cut, right behind the knot: dull, inside its own cell, with a bar across its end (decided) |

- **This holds for every knot,** not only for spells (my call). Behind anything but a spell,
  only a cast type doesn't fit. So a cut arrow always means a mistake.
- **You still see where a knot points while you handle it** (my call). The knot under the
  cursor, the chosen one and the one you hold show their direction as a short dull line
  without a head or a bar, also when nothing is there. Otherwise you couldn't see what the
  wheel does.
- **On a Fork after a spell,** each of its two arrows does the same.
- **The steps say why,** where the line ends: "Bolt needs Hatch, Late Bloom or Fork next".
- **It shows while you build,** also on knots that no button leads to yet (my call).
- **A Fork that two lines come to,** one straight from a button and one after a spell, has
  whole arrows where either line goes on. The steps show each line for itself (my call).

```
 Left ──▶ Bolt                              nothing behind it

 Left ──▶ Bolt ──┤  Light                    LEFT 12 MANA
                                             Bolt 12
                                             Bolt needs Hatch,
                                             Late Bloom or Fork next

 Left ──▶ Bolt ──▶ Hatch ──▶ Light
```

## Bind

- Bind is an effect, not a structure. There are two categories of spells now: projectiles
  and effects. The guides say so; the game shows no categories.
- Nothing about its bridge changes. It stays, although other effects run out, so Lasting
  still does nothing for it (my call).
- Later, the area in which Bind makes building pieces real is its cast range, as the area of
  Perception and Glide is theirs. That belongs to the building project.

## Wands from before

They load as they are. A chain on them casts its first spell only, and the loom shows where
it is cut. The first wand, the ash wand and wands from old saves have no such chains, unless
the player built them (my call: no notice when loading).

## Approaches

| How the loom shows it | Trade-off |
| --- | --- |
| **Mark only the mistake (chosen)** | Smallest change, and the loom stays calm. You learn the rule by breaking it once |
| Refuse it | Never wrong, but turning gets stuck halfway, and the order of building matters |
| Show on every arrow whether a spell can follow, and mark the mistake | Teaches the rule beforehand, but one more kind of arrow to learn |

A Fork that lets a line go on after a spell was turned down: Bolt → Fork → Bolt → Fork would
be stacking again.

## Left to the builder

- The rule is worked out in one place, for the cast, the steps and the arrows.
- The guides that say otherwise change with it: the wand web's design, `ESSENCE-PLAN.md`
  section 4, `SLICE-PLAN.md` and `VISUAL-STYLE.md`.
- Tests that chain spells today are rewritten to the new rule, not removed.
