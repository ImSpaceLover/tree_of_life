# Plan: ground, trees, currents and the wand web

What changes after the first slice. Decided with the user in December 2026.
Where this plan and an older one disagree, this one holds. The look is in the
[style guide](VISUAL-STYLE.md).

1. **Ground** (done): large patches of moss and lichen, deeper textures.
2. **Trees** (done): generator 3, half the size, with new fruits and flowers.
3. **Currents** (done): straight lines through all of space, and who lives in them.
4. **Wand:** a web of knots instead of sockets.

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

## 4. The wand is a web

The picture is the [loom](visual/Loom.png). There are no sockets. A press of a
button sends a pulse along the threads, from knot to knot, and it sets off
what it meets: spells one after another with a short pause between them. Then
the wand recharges.

**Seeds** begin a web. Each is bound to a button, and multiplies the numbers
of everything after it, the same for every spell.

| Seed | Button | Damage | Mana | Duration | Range | Time between |
| --- | --- | --- | --- | --- | --- | --- |
| Tap | Left | 1 | 1 | 1 | 1 | 1 |
| Charge | Right | 2 | 2.5 | 2 | 1.5 | 4 |
| Steady | F, stays on | 0.1 | 0.3 | 0.1 | 0.3 | 0.25 |

**Spells** are Light, Sever, Bind, Bolt, Silk, Impulse, Gravity, Perception
and Sail. Each is written once and does one thing, wherever it is.

- Light costs 5 mana for 90 s and reaches 45 m, so 13 m in Steady.
- Perception costs 20 for 8 s: currents within 1 km, living things within 60 m.
- Sail costs 4 for 10 s. Its wings catch whatever flows: a slow fall in still
  air, a longer flight from an Impulse, a ride in a current.
- Spells that last are cast again in Steady when they run out.
- Sail and Perception go to the closest creature within a small range of where
  they are cast. From the wand, that is you.

**Modifiers** multiply the numbers of the next spell. They are made from what
you find on the bark.

| Modifier | Changes |
| --- | --- |
| Swift | 2 speed, 1.5 range, 1.3 mana |
| Heavy | 2 damage, 2 time, 1.8 mana |
| Wide | 2 size, 1.6 mana |
| Lasting | 3 duration, 1.8 mana |
| Frugal | 0.5 damage, 0.4 mana |

**Paths** lead the pulse.

- **Fork** splits it.
- **Echo:** the rest of the branch happens where the last spell hits, pointing
  away from the surface.
- **Timer:** the last spell sets off the rest after that time, where it is.
- Both can be chained, cost full mana and lose no strength.
- **Loops** are allowed. Each time the pulse comes back to a spell, that costs
  twice as much as the last time: 1, 2, 4 and so on.
- **Not enough mana:** the spell is skipped and the pulse goes on.

**Wands**

- Four in the hotbar, more in the pouch. Each has its own mana, and only those
  in the hotbar refill, 3 a second.
- Every kind of wand has a trait of its own, always the same: this is a
  survival game, so nothing about it is random. For example, Charge is twice as
  strong for the same mana. Later wands mostly hold more mana and more knots.
- The **grafting station** makes knots, and can swap one spell for another.
  Only the **loom** places, turns and connects them.
- You start with Sever on Tap and Light on Steady.

---

## Order

1. Ground (done).
2. Several worlds and their saves (done).
3. Generator 3: size, distance, fruits, flowers, heat (done).
4. Currents, the place they go through, the mayfly, Sail (done). Until step 5
   Sail sits in a socket like the other spells, and Perception costs 3 mana a
   second.
5. The web.
