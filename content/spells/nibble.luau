-- A small mouth: for steps and shapes.
return {
	name = "Nibble",
	order = 1, -- its place among the others
	starts = true, -- you know it from the start
	radius = 0.9, -- of the ball it takes (m)
	bite = 0.35, -- how deep one bite goes (m)
	pace = 1, -- how often it bites: 2 is twice as fast
	reach = 40, -- how far away (m)
	leaves = 1, -- how much of what it breaks is left as items, 0 to 1
}
