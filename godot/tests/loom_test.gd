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
	var away := Vector2(450, 160)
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
	_drag(_at(7), away)
	_check(living.info.bag.has("graft_wide") and living.info.web[7] == "", "off web")
	_drag(_row("empty"), _at(7))
	_check(living.info.web[7] == "empty", "place empty knot")
	var bag = living.info.bag
	_drag(_at(7), away)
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
	_hints()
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
	_mouse(MOUSE_BUTTON_WHEEL_DOWN, true, Vector2(540, 230))
	_check(living.loom.scroll == 1, "steps scroll")
	world.console("give silk 2000")
	living.info = world.living_info()
	_check(not living.info.bag.has(""), "full pouch")
	_drag(_at(6), away)
	_check(living.info.web[6] == "graft_light" and living.info.notice == "The pouch is full", "failed take")


## What the line at the bottom says while a knot is held over something.
func _hints() -> void:
	living.info.notice = ""
	_check(living.loom.hint() == "Drag a knot / Wheel: turn it", "hint with nothing in hand")
	_mouse(MOUSE_BUTTON_LEFT, true, _at(0))
	for spot in [[_at(2), "Let go to place / Wheel: turn it"], [_at(9), "That cell is closed"],
			[_at(1), "Left stays where it is"], [Vector2(450, 160), "Let go: back to the pouch"]]:
		_to(spot[0])
		_check(living.loom.hint() == spot[1], "hint: " + living.loom.hint())
	living._put_back()


## The head of an arrow lies where its line comes into the next cell. If nothing is there,
## it stays at home.
func _arrows() -> void:
	for focus in [Vector2.ZERO, -0.35 * living._middles[2].normalized()]:
		living._focus = focus
		living._lay()
		for p in [[1, 0, 11], [11, 0, 2], [2, 0, 3], [3, 0, 0], [0, 0, 4], [0, 1, 7], [4, 0, -1], [7, 0, -1]]:
			var a: Dictionary = living.loom.arrow(p[0], p[1])
			_check(a.to == p[2], "arrow of %d leads to %d" % [p[0], a.to])
			_check(living._cell_at(a.tip) == (p[2] if p[2] >= 0 else p[0]), "arrow of %d ends in the wrong cell" % p[0])
			_check(living._cell_at(a.tail) == p[0], "arrow of %d starts at home" % p[0])
	living._focus = Vector2.ZERO
	living._lay()


func _cast() -> void:
	var lines = world.wand_steps()[0].lines
	var spells = lines.filter(func(line): return line.has("power") and line.end == "")
	_check(spells.size() == 3, "three spells on Left")
	if spells.size() != 3:
		return
	_check(spells[0].id == "graft_bolt" and spells[0].modifiers == PackedStringArray(["graft_swift"]), "Swift Bolt")
	_check(spells[1].id == "graft_silk" and spells[1].branch == "a", "a Silk")
	_check(spells[2].id == "graft_impulse" and spells[2].branch == "b", "b Impulse")
	_check(spells[1].depth == spells[2].depth and spells[1].depth == lines[2].depth + 1, "one level below Fork")
	_key(KEY_E)
	_check(not living.is_open(), "leave loom")
	world.inject_input({"dig": true})
	for i in 400:
		await process_frame
		var t: Dictionary = world.threads()
		if not t.bursts.is_empty():
			# One strand and the segment joining the wand to the ride.
			_check(t.strands.size() == 4 and t.bursts.size() == 1, "one strand and one burst")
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
	var recipes = living.recipes.filter(func(r): return not r.hand)
	_check(recipes.size() == 25, "all station recipes")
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
			var knots = living._wand_knots()
			_check(knots.size() == 3 and knots[0].cell == 2 and knots[1].cell == 3 and knots[2].cell == 6, "only knots, in cast order")
			var side = living.info.sides[3]
			var all := _all()
			_click(Vector2(549, 257))
			await _settle()
			_click(Vector2(199, 309))
			await _settle()
			_check(living.info.web[3] == makes and living.info.sides[3] == side and all == _all(), "Bolt in Right")
			_click(Vector2(549, 257))
			await _settle()
			_click(Vector2(558, 308))
			await _settle()
			_check(living.info.web[3] == "empty" and living.info.sides[3] == side and living.info.bag.has(makes) and all == _all(), "take out Bolt")
		# Keep room for the next recipe and leave the loom fixture unchanged.
		if makes not in ["ash_wand", "refined_stone"]:
			world.drop_pocket(living.info.bag.find(makes), 1)
	_key(KEY_E)
	_check(not living.is_open(), "leave grafting station")
