# Dragging items in the pouch and at the loom

Status: approved on 2026-12-28. See the [plan](../plans/2026-12-28-pouch-and-loom-dragging.md).

## Why

Dragging in the pouch always slides the web. To move an item you select it, press
Move and click where it goes. You can't split a stack, and only the console can drop
one. Items should follow the mouse, in the pouch and at the loom.

## Agreed

### Pouch

- **Click** a pocket to select it. **Double-click** centres it. Centre and Home stay.
- **Drag an item** with the left button to carry it. It follows the cursor and the pocket
  under it lights up. Let go over a pocket to put it there: an empty one takes it, the same
  item merges up to its limit, a different one swaps.
- **Drag an empty pocket or the rim** to slide the web. **Drag with the right button** to
  slide it from anywhere.
- **Hold an item near the rim** and the web slides, so far pockets come closer.
- The Move button goes.

### Splitting

- Drag takes the whole stack. **Shift + drag** takes half.
- **The wheel** changes how many you hold. The number shows at the cursor and the rest
  stays in its pocket.
- Part of a stack goes into an empty pocket or onto the same item. Over a different
  item it goes back, because there is no pocket for the other one.

### Dropping

- Let go **over the open world** and what you hold flies out in front of you. The hint
  line says "Drop" first. There is no confirmation: walk away and back to pick it up.
- Let go over the pouch's leather, a panel, a button or the wells, or press **Esc**, and it
  goes back.

### Loom

Moved to the [wand web](2026-12-28-wand-web-design.md), which replaces the sockets. What
follows is what was approved before that.

- Drag a graft **from the list onto a knot** to put it in, **from knot to knot** to swap,
  and **off the web** to return it to the pouch. Nothing drops on the ground here.
- While you carry a graft, the knots it fits light up.
- The web slides as in the pouch.
- Clicking a graft still puts it into the selected knot. Take it out stays. Swap with goes.
- The wheel scrolls the list, which shows 7 of the 9 kinds of graft today.

## Approaches

| Splitting | Trade-off |
| --- | --- |
| **Wheel while carrying (chosen)** | Any amount in one motion, but needs a hint line |
| Right-drag takes half | Halves only, and it takes the button that slides the web |
| Amount window | Easy to find, but interrupts every split |

## Calls made while writing this

- A drag starts after the same small movement as today, so a click never moves anything.
- Half of an odd stack is rounded up. One step of the wheel is one piece, from 1 to all.
- The world goes on while the pouch is open. If the pocket you took from runs low, you hold
  what is left. If it empties or changes to another item, the carry ends.
- Esc while carrying only puts the item back. A second Esc closes the pouch. Closing it any
  other way, dying, or losing the window also puts the item back.
- The item stays in its pocket until you let go, so nothing can be lost on the way.
- The pocket or knot where something lands becomes the selected one.
- The dragged graft goes back, with the notice there is today, if it doesn't fit, if the
  pouch is full or if you hold the first wand. The wand in the middle can't be dragged.
- There is no Drop button. It was proposed; letting go over the world was chosen.

## Limits

- Rules that stay: stack limits, which spell fits where, what each station opens, and how
  thrown items fall and are picked up (after about 4.5 m).
- Not part of this: the grafting station, touch and gamepad, and dragging onto keys 2 to 4.
- The console's `throw <slot> <amount>` counts in m³, so in the living tree any amount above
  0 throws the whole stack. Left as it is.
- It has failed if a click moves something, if a drag meant to slide the web moves an item,
  or if items vanish or multiply.

## For the builder

- Screen: `godot/ui/living.gd`, `godot/ui/sheet.gd`. Bridge: `gd/src/lib.rs`. Rules:
  `core/src/world/survival/mod.rs`, `core/src/world/items.rs`.
- `Containers::shift` can move part of a stack and `throw_item` can throw part of one.
  `shift_pocket` always passes the whole stack, and nothing lets the screen throw.
- `docs/VISUAL-STYLE.md` says to keep item movement a separate action from dragging. Change
  that line, the hint texts and `docs/SLICE-PLAN.md` in the same change.
- Test with real mouse events: click, drag, split, merge, swap, refusal, drop, put back,
  sliding while carrying, and each loom move. Count all items before and after.
- Look at it in the running game at the smallest readable pocket and knot.
