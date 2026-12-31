extends SceneTree
## Exercise the same sheet coordinates and mouse events used at both stations.

var main
var living
var world
var failed := false


func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.at_once = true
	root.add_child(main)
	_run.call_deferred()


func _check(ok: bool, what: String) -> void:
	if not ok:
		failed = true
		print("SMOKE FAILED ", what)


func _at(cell: int) -> Vector2:
	living._lay()
	return living._centers[cell]


func _mouse(button: int, pressed: bool, at: Vector2, shift := false) -> void:
	var event := InputEventMouseButton.new()
	event.button_index = button
	event.pressed = pressed
	event.shift_pressed = shift
	event.position = living._corner() + at * living._scale()
	living._gui_input(event)


func _to(at: Vector2) -> void:
	var event := InputEventMouseMotion.new()
	event.position = living._corner() + at * living._scale()
	living._gui_input(event)


func _key(code: int) -> void:
	var event := InputEventKey.new()
	event.physical_keycode = code
	event.pressed = true
	living.key(event)


func _all() -> Dictionary:
	var counts := {}
	var info: Dictionary = world.living_info()
	for part in ["bag", "bar"]:
		for i in info[part].size():
			var id: String = info[part][i]
			if id != "":
				counts[id] = counts.get(id, 0) + info[part + "_n"][i]
	for id in info["web"]:
		if id.begins_with("graft_"):
			counts[id] = counts.get(id, 0) + 1
	return counts


func _click(at: Vector2) -> void:
	_mouse(MOUSE_BUTTON_LEFT, true, at)
	_mouse(MOUSE_BUTTON_LEFT, false, at)


func _drag(a: Vector2, b: Vector2, turns := 0) -> void:
	var before := _all()
	_mouse(MOUSE_BUTTON_LEFT, true, a)
	_to(b)
	for i in turns:
		_mouse(MOUSE_BUTTON_WHEEL_UP, true, b)
	_mouse(MOUSE_BUTTON_LEFT, false, b)
	_check(before == _all(), "a drag must conserve every graft")


func _row(id: String) -> Vector2:
	var row := 0
	if id != "empty":
		row = 1
		for g in living._grafts():
			if g[1] == id:
				break
			row += 1
	var list := Vector2(70, 120)
	for i in 20:
		if row - living.loom.first in range(7):
			break
		_mouse(MOUSE_BUTTON_WHEEL_UP if row < living.loom.first else MOUSE_BUTTON_WHEEL_DOWN, true, list)
	return Vector2(70, 113 + 26 * (row - living.loom.first))


func _run() -> void:
	world = main.world
	living = main.hud.living
	for i in 3000:
		await process_frame
		var h: Dictionary = world.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] > 0:
			break
	for item in ["piece_wood", "piece_heartwood", "fibre", "piece_resin", "amber", "silk", "organ_silk"]:
		world.console("give %s 12" % item)
	_check(world.craft("grafting"), "build grafting station")
	await _grafting()
	if failed:
		quit(1)
		return
	_check(world.living_info().wand == "ash_wand", "make ash wand")
	for i in 20:
		world.inject_input({"yaw": PI / 20.0})
	while world.injected_pending():
		await process_frame
	_check(world.craft("loom"), "build loom")
	for id in living.goods:
		if living.goods[id]["knot"] and id != "graft_light":
			world.console("give %s 1" % id)
	await process_frame
	await process_frame
	_check(living.info["station"] == "loom", "beside loom")
	_key(KEY_E)
	_check(living.mode == Living.Mode.LOOM, "use opens loom")
	if failed:
		quit(1)
		return
	await process_frame
	await process_frame
	await _edit()
	await _cast()
	if not failed:
		print("SMOKE OK")
	quit(1 if failed else 0)


func _edit() -> void:
	var inventory := Loom.LIST.get_center()
	_mouse(MOUSE_BUTTON_WHEEL_DOWN, true, Vector2(70, 120))
	_check(living.loom.first == 1, "list scrolls")
	_mouse(MOUSE_BUTTON_WHEEL_UP, true, _at(0))
	_check(living.info.sides[0] == -1, "bare cell ignores wheel")
	_drag(_row("graft_heavy"), _at(0), 2)
	_check(living.info.web[0] == "graft_heavy" and living.info.sides[0] == 2, "turn in hand")
	_drag(_row("graft_wide"), _at(0))
	_check(living.info.web[0] == "graft_wide" and living.info.bag.has("graft_heavy"), "replace")
	for cell in [9, 1]:
		var old = living.info.web
		_drag(_row("graft_heavy"), _at(cell))
		_check(old == living.info.web, "closed and cast refuse")
	_mouse(MOUSE_BUTTON_WHEEL_UP, true, _at(0))
	_check(living.info.sides[0] == 1, "turn knot")
	_drag(_at(0), _at(2))
	_check(living.info.web[0] == "graft_sever" and living.info.sides[0] == 3 and living.info.sides[2] == 1, "swap keeps sides")
	_drag(_at(2), _at(7))
	_check(living.info.web[2] == "" and living.info.web[7] == "graft_wide" and living.info.sides[7] == 1, "move keeps side")
	_drag(_at(7), Vector2(450, 160))
	_check(living.info.web[7] == "graft_wide", "missing the list cancels the drop")
	_click(_at(7))
	await _settle()
	_click(Vector2(558, 176))
	_check(world.living_info().web[7] == "graft_wide", "no removal button at loom")
	_drag(_at(7), inventory)
	_check(living.info.bag.has("graft_wide") and living.info.web[7] == "", "back to the list")
	_drag(_row("empty"), _at(7))
	_check(living.info.web[7] == "empty", "place empty knot")
	var bag = living.info.bag
	_drag(_at(7), inventory)
	_check(bag == living.info.bag and living.info.web[7] == "", "free empty knot")
	_drag(_at(1), _at(1) + Vector2(10, -5))
	_check(living._focus.length() > 0.01 and living.info.web[1] == "left", "slide by cast")
	living._focus = Vector2.ZERO
	for cancel in ["escape", "close", "blur"]:
		var old = living.info.web
		_mouse(MOUSE_BUTTON_LEFT, true, _at(0))
		_to(_at(2))
		_check(living._carry.get("kind") == "knot", "carrying")
		match cancel:
			"escape": _key(KEY_ESCAPE)
			"close": living.go(Living.Mode.FIELD)
			"blur": living.notification(NOTIFICATION_APPLICATION_FOCUS_OUT)
		_check(living._carry.is_empty() and world.living_info().web == old, cancel)
		living.go(Living.Mode.LOOM)
	await _stands()
	await _splinter()
	_quiet()
	_cast_numbers()
	_click(_at(1))
	await process_frame
	await process_frame
	for i in 7:
		_click(Vector2(598, 153))
		_check(living.info.sides[1] == i, "turn button")
	_mouse(MOUSE_BUTTON_WHEEL_DOWN, true, _at(1))
	_check(living.info.sides[1] == 5, "turn cast")
	for p in [["swift", 11, 6], ["bolt", 2, 6], ["hatch", 3, 0], ["fork", 0, 3], ["silk", 4, 3], ["impulse", 7, 3]]:
		_drag(_row("graft_" + p[0]), _at(p[1]), p[2])
		_check(living.info.web[p[1]] == "graft_" + p[0] and living.info.sides[p[1]] == p[2], p[0])
	_arrows()
	_cuts()
	_pointing()
	_dead_arm()
	_mouse(MOUSE_BUTTON_WHEEL_DOWN, true, Vector2(540, 230))
	_check(living.loom.scroll == 1, "steps scroll")
	world.console("give silk 2000")
	living.info = world.living_info()
	_check(not living.info.bag.has(""), "full pouch")
	_drag(_at(6), inventory)
	_check(living.info.web[6] == "graft_light" and living.info.notice == "The pouch is full", "failed take")


## The loom on the screen is the model that stands in the world. It is centred and stays still,
## and the web lies right in its hoop.
func _stands() -> void:
	var stage: Stage = living.stage
	_check(stage.shown == "loom" and stage.model != null, "the loom's model")
	_check(stage.camera.environment.background_color == Color(0, 0, 0, 0), "nothing light around its edges")
	var before := [stage.model.transform, stage.camera.global_transform]
	for i in 20:
		await process_frame
	_check(before == [stage.model.transform, stage.camera.global_transform], "it stays still")
	var middle := stage.on_sheet(Stage.HUB)
	_check(middle.distance_to(living._middle) < 0.5, "centred: %s" % middle)
	for way in [Vector3.UP, Vector3.LEFT, Vector3.RIGHT, Vector3.DOWN]:
		var far := stage.on_sheet(Stage.HUB + way * Stage.HOOP).distance_to(middle)
		_check(absf(far - Living.PANE_R) < 0.6, "the web fits the hoop: %s" % far)


## A splinter wand has two cells. The loom shows nothing of the others.
func _splinter() -> void:
	living.go(Living.Mode.FIELD)
	world.console("give splinter_wand 1")
	world.console("give graft_bolt 1")
	var at: int = world.living_info().bag.find("splinter_wand")
	_check(at >= 0, "a splinter wand in the pouch")
	world.shift_pocket(at, 31, 1)
	world.select_place(2)
	for i in 5:
		await process_frame
	living.info = world.living_info()
	living.go(Living.Mode.LOOM)
	living._lay()
	_check(living.info.wand == "splinter_wand" and living.info.most_mana == 30.0, "30 mana: %s" % living.info.most_mana)
	var seen := range(29).filter(func(i): return not living.hidden(i))
	_check(seen == [0, 1], "two cells: %s" % [seen])
	var middle: Vector2 = (living._centers[0] + living._centers[1]) / 2.0
	_check(middle.distance_to(living._middle) < 1.0, "in the middle: %s" % middle)
	_check(living._cell_at(living._centers[2]) == -1, "nothing where it has no cell")
	_check(living.info.aims[2] == 0 and living.info.web[0] == "graft_construct", "Primary leads to Construct")
	_drag(_at(0), _at(3))
	_check(living.info.web[0] == "graft_construct", "a hidden cell does not remove Construct")
	_drag(_at(0), Loom.LIST.get_center())
	_check(living.info.web[0] == "" and living.info.bag.has("graft_construct"), "Construct comes out")
	_drag(_row("graft_bolt"), _at(0))
	_check(living.info.web[0] == "graft_bolt", "Bolt goes in: %s" % living.info.web[0])
	living.go(Living.Mode.FIELD)
	world.select_place(0)
	for i in 5:
		await process_frame
	living.info = world.living_info()
	living.go(Living.Mode.LOOM)
	_check(range(29).all(func(i): return not living.hidden(i)), "other wands show their closed cells")


## The screen shows the rules, it doesn't tell them.
func _quiet() -> void:
	living.info.notice = ""
	var bar := func(): return living.loom.bar()
	_check(bar.call() == "", "nothing to say")
	_mouse(MOUSE_BUTTON_LEFT, true, _at(0))
	for spot in [_at(2), _at(9), _at(1), Vector2(450, 160)]:
		_to(spot)
		_check(bar.call() == "", "nothing to say about what is held")
	living._put_back()
	living.info.notice = "The pouch is full"
	_check(bar.call() == "The pouch is full", "a notice shows")
	living.info.notice = ""
	for row in living.loom._steps():
		_check(not row.has("line") or row.line.end == "" or row.text == "", "a row of rules: %s" % [row])
	var casts := {}
	for id in Loom.CAST:
		var picture: Texture2D = living._picture(Loom.picture(id))
		_check(picture != null, "a picture of " + id)
		casts[picture.get_image().get_data()] = id
	_check(casts.size() == 3 and Loom.CAST.values() == ["Primary", "Secondary", "Continuous"], "three casts that differ")


## What this kind of wand does with a cast's spells.
func _cast_numbers() -> void:
	var steps = world.wand_steps()
	_check(living.loom.times(steps[0].times) == [], "Primary changes nothing here")
	_check(living.loom.times(steps[1].times) == ["Power x2", "Lasts x2", "Range x1.5", "Mana x2.5", "Recharge x4"], "Secondary: %s" % [living.loom.times(steps[1].times)])
	_check(living.loom.times(steps[2].times) == ["Power x0.1", "Lasts x0.1", "Range x0.3", "Mana x0.4", "Recharge x0.25"], "Continuous: %s" % [living.loom.times(steps[2].times)])


## An arm that ends without a spell still shows which arm it is.
func _dead_arm() -> void:
	var web: Array = Array(living.info.web)
	_drag(_at(11), _at(4))
	_check(living.info.web[4] == "graft_swift", "Swift on the arm")
	var rows = living.loom._steps().filter(func(row): return row.has("line") and row.button == "right" and row.line.branch == "a")
	_check(rows.size() == 1 and rows[0].mods == PackedStringArray(["graft_swift"]) and living.loom.leads(rows[0]), "the dead arm: %s" % [rows])
	_drag(_at(4), _at(11))
	_check(Array(living.info.web) == web, "all back")


## The head of an arrow lies where its line comes into the next cell. If nothing is there,
## there is no arrow.
func _arrows() -> void:
	for focus in [Vector2.ZERO, -0.35 * living._middles[2].normalized()]:
		living._focus = focus
		living._lay()
		for p in [[1, 0, 11], [11, 0, 2], [2, 0, 3], [3, 0, 0], [0, 0, 4], [0, 1, 7], [4, 0, -1], [7, 0, -1]]:
			var a: Dictionary = living.loom.arrow(p[0], p[1])
			_check(a.to == p[2], "arrow of %d leads to %d" % [p[0], a.to])
			_check(not a.cut, "arrow of %d is cut" % p[0])
			if p[2] < 0:
				continue
			_check(living._cell_at(a.tip) == p[2], "arrow of %d ends in the wrong cell" % p[0])
			_check(living._cell_at(a.tail) == p[0], "arrow of %d starts at home" % p[0])
	living._focus = Vector2.ZERO
	living._lay()


## The arrow is cut right behind a spell, and whole again when something that fits follows.
func _cuts() -> void:
	var inventory := Loom.LIST.get_center()
	_drag(_at(3), inventory)
	var a: Dictionary = living.loom.arrow(2, 0)
	_check(a.to == -1 and not a.cut, "no arrow with nothing behind Bolt")
	_drag(_at(7), _at(3))
	a = living.loom.arrow(2, 0)
	_check(a.to == -1 and a.cut and living._cell_at(a.tip) == 2, "cut behind Bolt")
	var last: Dictionary = world.wand_steps()[0].lines[-1]
	_check(last.end == "stop", "ends there: " + last.end)
	var lit: Dictionary = living.loom.lit("left", living.loom._steps())
	_check(lit.has(2) and lit.has(11) and not lit.has(3), "the line ends at Bolt")
	_check(living.loom.lit("right", living.loom._steps()).has(3), "Impulse is in the other line")
	var right: int = living.info.web.find("right")
	world.weave_turn(right, 1)
	living.info = world.living_info()
	_check(not living.loom.lit("right", living.loom._steps()).has(3), "Impulse isn't in a line")
	world.weave_turn(right, -1)
	living.info = world.living_info()
	_drag(_at(3), _at(7))
	# Two lines share the Branch. Only the one without a spell before it goes on to Silk.
	_drag(_row("graft_heavy"), _at(3))
	world.weave_turn(2, 1)
	living.info = world.living_info()
	_check(living.info.aims[4] == 0 and living.info.aims[6] == 0 and living.info.aims[0] == 4, "both come to the Branch")
	_check(not living.loom.lit("left", living.loom._steps()).has(4), "Left doesn't get to Silk")
	_check(living.loom.lit("right", living.loom._steps()).has(4), "Right does")
	world.weave_turn(2, -1)
	living.info = world.living_info()
	_drag(_at(3), inventory)
	_drag(_row("graft_hatch"), _at(3))
	a = living.loom.arrow(2, 0)
	_check(a.to == 3 and not a.cut, "whole again")
	# Silk leads back to Hatch, so the steps are full before they get to Impulse.
	world.weave_turn(4, -2)
	living.info = world.living_info()
	_check(living.info.aims[8] == 3, "Silk leads back")
	_check(living.loom.lit("left", living.loom._steps()).has(7), "and lit")
	world.weave_turn(4, 2)
	living.info = world.living_info()


## A short line shows where the knot points that you handle, if it has no arrow.
func _pointing() -> void:
	var away := Vector2(450, 160)
	living.selected = 2
	_to(_at(4))
	_check(living.loom.pointing() == [[4, 3]], "points: %s" % [living.loom.pointing()])
	_to(_at(2))
	_check(living.loom.pointing() == [], "Bolt has its arrow")
	living.selected = 4
	_to(away)
	_check(living.loom.pointing() == [[4, 3]], "the chosen one")
	living.selected = 2
	_mouse(MOUSE_BUTTON_LEFT, true, _row("graft_heavy"))
	_to(_at(8))
	for i in 2:
		_mouse(MOUSE_BUTTON_WHEEL_UP, true, _at(8))
	_check(living.loom.pointing() == [[8, 2]], "held: %s" % [living.loom.pointing()])
	for side in 7:
		var line: Array = living.loom.stub(8, side)
		_check(line[0].distance_to(line[1]) >= 4.5 and living._cell_at(line[1]) == 8, "a line you can see in a small cell")
	for spot in [_at(9), _at(1), away]:
		_to(spot)
		_check(living.loom.pointing() == [], "nothing to show there")
	living._put_back()
	# a Branch in the hand points two ways
	_mouse(MOUSE_BUTTON_LEFT, true, _at(0))
	_to(_at(8))
	_check(living.loom.pointing() == [[8, 3], [8, 6]], "held Branch: %s" % [living.loom.pointing()])
	living._put_back()


func _cast() -> void:
	var lines = world.wand_steps()[0].lines
	var spells = lines.filter(func(line): return line.has("power") and line.end == "")
	_check(spells.size() == 3, "three spells on Left")
	if spells.size() != 3:
		return
	_check(spells[0].id == "graft_bolt" and spells[0].modifiers == PackedStringArray(["graft_swift"]), "Swift Bolt")
	_check(spells[1].id == "graft_silk" and spells[1].branch == "a", "a Silk")
	_check(spells[2].id == "graft_impulse" and spells[2].branch == "b", "b Impulse")
	_check(spells[1].depth == spells[2].depth and spells[1].depth == lines[2].depth + 1, "one level below Branch")
	_key(KEY_E)
	_check(not living.is_open(), "leave loom")
	world.inject_input({"dig": true})
	for i in 400:
		await process_frame
		var t: Dictionary = world.threads()
		if not t.bursts.is_empty():
			# The Bolt lands and hatches the Branch: Impulse bursts there at once, and the Silk
			# flies on from the bark, tying a cord only if it lands (the core tests check that).
			_check(t.bursts.size() == 1, "one burst: %d" % t.bursts.size())
			return
	_check(false, "the mouse-built web fired")


func _settle() -> void:
	await process_frame
	await process_frame


func _grafting() -> void:
	await _settle()
	_key(KEY_E)
	_check(living.mode == Living.Mode.GRAFTING, "use opens grafting station")
	if failed:
		return
	await _settle()
	_check(living.stage.shown == "grafting" and living.stage.model != null, "the station's model")
	var recipes = living.recipes.filter(func(r): return not r.hand)
	_check(recipes.size() == 27, "all station recipes")
	for i in recipes.size():
		var recipe = recipes[i]
		var makes: String = recipe.makes
		for j in recipe.needs.size():
			var need: int = recipe.n[j] - _all().get(recipe.needs[j], 0)
			if need > 0:
				world.console("give %s %d" % [recipe.needs[j], need])
		if i >= 14:
			_mouse(MOUSE_BUTTON_WHEEL_DOWN, true, Vector2(70, 50))
		await _settle()
		_check(living._recipe_first == maxi(0, i - 13), "recipe scroll")
		_click(Vector2(70, 43 + 19 * mini(i, 13)))
		await _settle()
		_check(living._recipe == i, "pick " + makes)
		var before: int = _all().get(makes, 0)
		_click(Vector2(558, 188))
		await _settle()
		_check(_all().get(makes, 0) == before + 1, "make " + makes)
		if failed:
			return
		if makes == "graft_bolt":
			await _exchanges()
		# Keep room for the next recipe and leave the loom fixture unchanged.
		if makes not in ["ash_wand", "refined_stone"]:
			world.drop_pocket(living.info.bag.find(makes), 1)
	_key(KEY_E)
	_check(not living.is_open(), "leave grafting station")


## Where a graft lies in the bar of the grafting station.
func _in_strip(id: String) -> Vector2:
	var i: int = living._grafts().map(func(g): return g[1]).find(id)
	_check(i in range(8), "%s in the bar" % id)
	return Vector2(199 + 36 * i, 309)


## The grafting station shows the cells that have something in them, and exchanges it.
func _exchanges() -> void:
	var nowhere := Vector2(200, 60)
	var seen := range(29).filter(func(i): return not living.hidden(i))
	_check(seen.size() == 6 and [1, 2, 3, 5, 6].all(func(i): return i in seen), "only cells with something: %s" % [seen])
	_check(living.info.web[3] == "empty", "an empty knot stays")
	_check(living._cell_at(_at(0)) == -1 and living._cell_at(_at(20)) == -1 and living._cell_at(_at(3)) == 3, "hidden cells don't take the mouse")
	_check(living.selected == 1, "a cell is chosen")
	var web = living.info.web
	var sides = living.info.sides
	for spot in [_at(1), _at(0), _at(20), nowhere]:
		_drag(_in_strip("graft_bolt"), spot)
		_check(living.info.web == web, "Bolt can't go to %s" % spot)
	_drag(_in_strip("graft_bolt"), _at(3))
	_check(living.info.web[3] == "graft_bolt" and living.info.sides == sides and living.selected == 3, "Bolt in the empty knot")
	web = living.info.web
	_drag(_at(3), _at(2))
	_check(living.info.web == web, "spells don't move here")
	_mouse(MOUSE_BUTTON_WHEEL_UP, true, _at(3))
	_check(living.info.sides == sides, "or turn")
	_drag(_at(3), nowhere)
	_check(living.info.web == web, "missing the strip cancels the drop")
	_drag(_at(3), Grafting.STRIP.get_center())
	_check(living.info.web[3] == "empty" and living.info.sides == sides and living.info.bag.has("graft_bolt"), "Bolt comes out")
	_check(not living.hidden(3), "and leaves its ring")
	_drag(_in_strip("graft_bolt"), _at(2))
	_check(living.info.web[2] == "graft_bolt" and living.info.bag.has("graft_sever"), "Bolt for Sever")
	_drag(_in_strip("graft_sever"), _at(2))
	_check(living.info.web[2] == "graft_sever" and living.info.bag.has("graft_bolt"), "and back")
	_drag(_in_strip("graft_bolt"), _at(3))
	await _settle()
	_click(_at(3))
	await _settle()
	_click(Vector2(558, 308))
	_check(world.living_info().web[3] == "graft_bolt", "no removal button at grafting station")
	_drag(_at(3), Vector2(190, 310))
	_check(world.living_info().web[3] == "empty" and living._grafts().any(func(g): return g[1] == "graft_bolt"), "take out Bolt")
