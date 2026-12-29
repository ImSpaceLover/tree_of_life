# The grafting station shows the wand's cells

**Why.** The grafting station listed the spells of the wand as text. On the loom you see
where each of them is. Now both stations show the wand in the same way.

**What you see.** The cells of the held wand lie over the 3D station, still in the {7,3}
tiling, with the same colours and arrows as on the loom. Only cells with something in them
are there: spells, modifiers, cast types and empty knots. Empty and closed cells are neither
drawn nor take the mouse. An empty knot stays visible as a ring, because a graft can go there.

**What you do.**

- Drag a graft from the bar onto a cell. It goes in, and what was there comes to the pouch.
- Drag a spell from its cell to the bar of grafts in the pouch. It leaves an empty knot.
  A drop outside the bar leaves it in place.
- Cast types can't be exchanged. Letting go over another cell with something in it does nothing.
- Spells can't be moved or turned here. That is the loom's work.

The recipes stay on the left. The chosen spell takes the place of the list at the bottom right.

**Approaches.** Redrawing the loom's screen for the station would copy its drawing. The list
with small cells beside it would show the same thing twice. Picked: `Grafting` is a `Loom`
that has other rules for what is hidden and where things may go, so both draw one web.

**Not in it.** Rules of the core: `World::graft` already exchanges a knot and keeps its side.
