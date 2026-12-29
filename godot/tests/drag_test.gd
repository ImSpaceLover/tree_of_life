extends SceneTree
## Exercise the same sheet coordinates and mouse events used in the pouch.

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
	if cell >= 29:
		return Vector2(84.5 + 25.5 * (cell - 29), 321)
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
	return counts


func _drag(a: int, b: int, shift := false) -> void:
	var before := _all()
	_mouse(MOUSE_BUTTON_LEFT, true, _at(a), shift)
	_to(_at(b))
	_mouse(MOUSE_BUTTON_LEFT, false, _at(b))
	living.info = world.living_info()
	_check(_all() == before, "items changed between %d and %d" % [a, b])


func _run() -> void:
	world = main.world
	living = main.hud.living
	for i in 3000:
		await process_frame
		var h: Dictionary = world.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] > 0:
			break
	world.console("give piece_wood 40")
	world.console("give piece_wood 10")
	world.console("give silk 5")
	world.shift_pocket(0, 1, 10)
	living.go(Living.Mode.POUCH)
	await process_frame
	await process_frame
	var before := _all()
	_check(living.info["bag_n"][0] == 30 and living.info["bag_n"][1] == 20, "split fixture")
	_mouse(MOUSE_BUTTON_LEFT, true, _at(1))
	_to(_at(1) + Vector2(2, 0))
	_mouse(MOUSE_BUTTON_LEFT, false, _at(1))
	_check(living.selected == 1 and _all() == before, "click with a small movement")
	_drag(1, 3)
	_check(living._id(1) == "" and living._id(3) == "piece_wood" and living.selected == 3, "drag to an empty pocket")
	if failed:
		quit(1)
		return
	_drag(3, 0)
	_check(living._n(0) == 40 and living._n(3) == 10, "merge to limit")
	_drag(3, 2)
	_check(living._id(3) == "silk" and living._n(2) == 10, "swap")
	_drag(2, 30)
	_drag(3, 30)
	_check(living._id(30) == "silk" and living._n(3) == 10, "swap into hotbar")
	_drag(30, 32)
	_mouse(MOUSE_BUTTON_LEFT, true, _at(32))
	_mouse(MOUSE_BUTTON_LEFT, false, _at(32))
	_key(KEY_3)
	living.info = world.living_info()
	_check(living.selected == 31 and living._id(31) == "silk", "key moves a selected place")
	_drag(31, 2)
	_drag(29, 1)
	_check(living.info["held"] == "" and living._id(1) == "twig_wand", "wand leaves hand")
	for pair in [[4, MOUSE_BUTTON_LEFT], [2, MOUSE_BUTTON_RIGHT]]:
		var at := _at(pair[0])
		_mouse(pair[1], true, at)
		_to(at + Vector2(10, -5))
		_mouse(pair[1], false, at + Vector2(10, -5))
		_check(living._focus.length() > 0.01 and _all() == before, "slide without moving an item")
		living._focus = Vector2.ZERO
	_mouse(MOUSE_BUTTON_LEFT, true, _at(0))
	_to(_at(5))
	_mouse(MOUSE_BUTTON_RIGHT, true, _at(5))
	_mouse(MOUSE_BUTTON_RIGHT, false, _at(5))
	_check(not living._carry.is_empty() and living._focus == Vector2.ZERO, "ignore right during carry")
	_key(KEY_ESCAPE)
	_check(living._carry.is_empty() and living.is_open() and _all() == before, "Esc puts back")
	_key(KEY_ESCAPE)
	_check(not living.is_open(), "second Esc closes")
	for close in [true, false]:
		living.go(Living.Mode.POUCH)
		_mouse(MOUSE_BUTTON_LEFT, true, _at(2))
		_to(_at(4))
		if close:
			living.go(Living.Mode.FIELD)
		else:
			living.notification(NOTIFICATION_APPLICATION_FOCUS_OUT)
		_check(living._carry.is_empty() and _all() == before, "closing or losing focus")
	_mouse(MOUSE_BUTTON_LEFT, true, _at(0))
	_to(living._middle + Vector2.RIGHT * 0.9 * Living.PANE_R)
	for i in 30:
		await process_frame
	_check(living._focus.x > 0.0 and _all() == before, "slide at rim")
	_key(KEY_ESCAPE)
	living._focus = Vector2.ZERO
	for i in 2:
		_mouse(MOUSE_BUTTON_LEFT, true, _at(4))
		_mouse(MOUSE_BUTTON_LEFT, false, _at(4))
	_check(living._flight != null, "double-click centres")
	living.go(Living.Mode.FIELD)
	living.go(Living.Mode.POUCH)
	_mouse(MOUSE_BUTTON_LEFT, true, _at(2))
	_to(_at(5))
	world.drop_pocket(2, 3)
	await process_frame
	await process_frame
	_check(living._carry.get("n") == 2, "carried quantity falls with source")
	world.drop_pocket(2, 2)
	await process_frame
	await process_frame
	_check(living._carry.is_empty(), "source emptied")
	await _split_and_drop()
	if not failed:
		print("SMOKE OK")
	quit(1 if failed else 0)


func _split_and_drop() -> void:
	world.console("give silk 5")
	await process_frame
	await process_frame
	var before := _all()
	_drag(2, 4, true)
	_check(living._n(2) == 2 and living._n(4) == 3, "half rounds up")
	if failed:
		return
	_drag(4, 2)
	_drag(1, 29, true)
	_check(living.info["held"] == "twig_wand", "half of one is one")
	_mouse(MOUSE_BUTTON_LEFT, true, _at(2))
	_to(_at(5))
	for b in [MOUSE_BUTTON_WHEEL_DOWN, MOUSE_BUTTON_WHEEL_DOWN, MOUSE_BUTTON_WHEEL_UP]:
		_mouse(b, true, _at(5))
	_check(living._carry["n"] == 4, "one per wheel step")
	for i in 12:
		_mouse(MOUSE_BUTTON_WHEEL_DOWN, true, _at(5))
	_check(living._carry["n"] == 1, "wheel minimum")
	for i in 12:
		_mouse(MOUSE_BUTTON_WHEEL_UP, true, _at(5))
	_check(living._carry["n"] == 5, "wheel maximum")
	_key(KEY_ESCAPE)
	_drag(2, 0, true)
	_check(living._n(2) == 5 and living.selected == 2, "no partial swap")
	_drag(2, 30, true)
	_check(living._n(2) == 2 and living._n(30) == 3, "half onto an empty place")
	_drag(2, 30, true)
	_check(living._n(2) == 1 and living._n(30) == 4, "half onto a matching place")
	_drag(30, 2)
	_check(before == _all(), "splits conserve items")
	for p in [Vector2(290, 170), Vector2(100, 120), Vector2(122, 196), Vector2(45, 320), Vector2(199, 324), Vector2(41, 41), Vector2(434, 346)]:
		_mouse(MOUSE_BUTTON_LEFT, true, _at(2))
		_to(p)
		_check(not living._over_world(p), "protected at " + str(p))
		_mouse(MOUSE_BUTTON_LEFT, false, p)
		_check(_all() == before and living._n(2) == 5, "put back over " + str(p))
	var open := Vector2(120, 270)
	_mouse(MOUSE_BUTTON_LEFT, true, _at(2), true)
	_to(open)
	_check(living._over_world(open), "open world")
	_mouse(MOUSE_BUTTON_LEFT, false, open)
	_check(living._n(2) == 2 and _all()["silk"] == 2, "three pieces dropped")
	_mouse(MOUSE_BUTTON_LEFT, true, _at(29))
	_to(open)
	_mouse(MOUSE_BUTTON_LEFT, false, open)
	_check(living.info["held"] == "" and living.info["most_mana"] == 0 and not _all().has("twig_wand"), "drop held wand")
	world.console("give fibre 1040")
	await process_frame
	await process_frame
	_check(living.info["bag"].count("") == 0, "full pouch fixture")
	_drag(2, 0, true)
	_check(living._n(2) == 2 and living.selected == 2, "partial swap in a full pouch")
