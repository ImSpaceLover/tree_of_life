# M4: a fight, then swarms — development plan

A plan in two parts: **M4a**, a rough slice you can lose at, and **M4b**,
forty spiders at once. M4a is a few days of work and is played before M4b
is planned in detail.

## Why a slice first
- Everything so far is a place. Nothing in it wants anything from you, and
  nothing you do matters. The order of M4–M8 is a guess until that changes.
- It joins parts that have only been tested alone: creatures, scripts,
  health, death, commands, lights, saves, HUD.
- It is rough on purpose. One creature, one spell, one place to come back
  to, all with numbers that are easy to change.

## Facts this plan builds on
- **Health** is in the store: 100 for whatever spawns, `Command::Damage`
  takes it away, and the camera has none. Only the console used it.
- **Death** exists: the camera stays, the body comes back after 3 s.
- **`Command::Cast`** exists and only reports an event.
- **A script** gets what is near and answers with a walk (`h3-script`).
- **Glows** (`World::glows`) draw what shines and moves, **sources** light
  the ground around it. The lamp in your hand uses both.
- **Home** is a point the HUD shows an arrow to. It was lost on every
  respawn and teleport.

## Non-goals
- No wand, no items, no loot: M5 and M7.
- No new creature and no attack animation.
- No difficulty curve. Spiders come at a fixed pace.

---

# M4a: the slice

## T1: it bites
- `self:bite()` in a script asks for a bite. Rust decides whether it lands:
  you are alive, within 2.8 m, no wood in between, and that creature hasn't
  bitten for a second. It takes 12 of your 100.
- You heal 5 a second once nothing has hurt you for 5 s.
- `self:health()` tells a creature how it is. One that was hurt comes for
  you from as far as it sees, for 10 s, so shooting from afar isn't free.

**Done when.** Left alone with a spider you die; one on the far side of a
branch can't bite through it; two runs agree on every bite.

## T2: a bolt
- Middle mouse or B, held: one every 0.4 s, from your eyes to where you
  look, at 60 m/s and up to 90 m. It takes 40 from the creature it hits and
  stops at the ground.
- It goes through `Command::Cast`, on the tick, so a replay repeats it.
- A bolt is not an entity. It lives for 1.5 s at most and isn't saved.

**Done when.** Three bolts kill a spider, none passes through a wall, and
the shots are the same at 30 and 144 frames a second.

## T3: a beacon home
- Home is a tall light in the world, not only an arrow.
- When you die you come back there. The respawn key takes you to the spawn
  as before; while you are dead it only ends the wait.
- Home outlives respawns, teleports and deaths, and is saved.
- Where other trees grow (a new seed or girth) home is at their start: the
  old place may be in empty space.
- The body waits in place until the ground around it is there. It used to
  fall through what hadn't loaded.
- For 3 s after you come back nothing bites.

**Done when.** You set home, go far away, die, and stand at the beacon.

## T4: they come by themselves
- Among the trees, about every 20 s, a spider appears 30–45 m from you if
  fewer than two are within 150 m. It is taken away beyond 300 m.
- **Wild spiders** in the settings turns it off and takes away those that
  are there. Test worlds have none, and neither have `bench`, probes and
  scenarios.

**Done when.** Two runs of a seed get the same spiders at the same ticks,
and a save knows which ones are wild.

## T5: you can tell
- A health bar, a red flash when you are hurt, and a death text that says
  where you will be.
- A Godot test plays it: be bitten, shoot the spider, die, come back home.

---

# M4b: swarms

Planned in detail after M4a has been played. Known already:
- **Fewer ground probes per walk.** A spider costs 45–200 µs a tick, nearly
  all of it probes. A hundred need under 20 µs: far ones step on a plane
  fitted to the ground, the farthest only slide.
- **Fewer thoughts** the farther away; a thought costs 3.6 µs.
- **Instances instead of skeletons** past some 30 m.
- **Groups:** they surround you instead of standing in a row.
- **Stats and effects** as data, once a second creature needs them.
- **Probe:** 40 spiders on the budget of the low preset, 100 on a PC.

## Findings
- **The beam was invisible.** Its faces pointed inward, so it was seen only
  by someone standing in it, whose whole screen it then filled. It starts
  4 m up now.
- **After a rebuild every death led into empty space:** home stayed where the
  old trees had been.
- **A killed spider could be replaced within half a second.** The wait now
  starts when there is room.
- **Small worlds.** The ground is known to 0.3 R. Bolts fly on past that, but
  wild spiders need known ground 30 m away, so none come at R near 20 m.
- **A spider is easy to walk away from:** it chases at 2.6 m/s, you walk at
  4 m/s. Whether that is right is for playing to tell.
- **A new default key can already be taken** by a binding someone chose.
  New actions keep off such keys.
- **Spiders still froze on heavily dug ground:** all feet planted, one leg at
  its full length, which held the body for good. 30 freezes in 72 worlds dug
  all over; none now. Such a leg lets go. Six pits in a row had not shown it.
- **A spider with no ground within 8 m** walked on through the air. It falls.
