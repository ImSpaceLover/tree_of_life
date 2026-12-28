extends SceneTree
## Items on the ground: one of each material thrown down, how they lie there, what comes
## back when you walk up to them, and a satchel with no room. Runs without drawing
## (tools/smoke.sh tests/items_test.gd); with --shots it takes pictures.
const KINDS := ["wood", "bark", "heartwood", "resin", "burl", "packed"]
var main
var shots := false

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	shots = "--shots" in OS.get_cmdline_user_args() and DisplayServer.get_name() != "headless"
	_run.call_deferred()

func _check(ok: bool, what: String) -> void:
	if not ok:
		printerr("SMOKE FAILED: ", what)
		quit(1)

func _press(keys: Dictionary, frames := 1) -> void:
	for i in frames:
		main.world.inject_input(keys)
	while main.world.injected_pending() > 0:
		await process_frame
	await process_frame

func _settle() -> void:
	for i in 3000:
		await process_frame
		var h: Dictionary = main.world.hud()
		if h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0 and h["jobs"] == 0 and h["uploads_pending"] == 0:
			break

func _shot(name: String) -> void:
	if shots:
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().save_png("user://%s.png" % name)

func _carried() -> float:
	var all := 0.0
	for m3 in main.world.hud()["gathered"].values():
		all += m3
	return all

func _walk(way: float, secs: float) -> void:
	var end := Time.get_ticks_msec() + int(1000 * secs)
	while Time.get_ticks_msec() < end:
		await _press({"forward": way})

func _send(event: InputEvent) -> void:
	Input.parse_input_event(event)
	for i in 3:
		await process_frame

## Keys and the wheel change the spell. They need a screen, or no mouse is captured.
func _keys() -> void:
	Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
	for want in [[KEY_1, "Nibble"], [KEY_2, "Gnaw"], [KEY_3, "Gnaw"]]:
		for down in [true, false]:
			var k := InputEventKey.new()
			k.physical_keycode = want[0]
			k.pressed = down
			await _send(k)
		_check(main.world.hud()["spell"] == want[1], "key %d: %s" % [want[0] - KEY_0, main.world.hud()["spell"]])
	for want in [[MOUSE_BUTTON_WHEEL_DOWN, "Nibble"], [MOUSE_BUTTON_WHEEL_UP, "Gnaw"]]:
		var b := InputEventMouseButton.new()
		b.button_index = want[0]
		b.pressed = true
		await _send(b)
		_check(main.world.hud()["spell"] == want[1], "the wheel: %s" % main.world.hud()["spell"])
	print("keys and wheel change the spell")

func _run() -> void:
	var w = main.world
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 45"]:
		w.console(line)
	for i in 3000:
		await process_frame
		if w.hud()["mode"] == "walking" and w.hud()["surface_m"] < 1.0:
			break
	await _settle()
	w.set_setting("dig_cursor", 0.0)
	if DisplayServer.get_name() != "headless":
		await _keys()
	# one of each, side by side
	await _press({"pitch": -0.1})
	await _press({"yaw": 0.6})
	for i in KINDS.size():
		_check(w.console("give %s 20" % KINDS[i]).begins_with("gave"), "there is %s" % KINDS[i])
		_check(w.console("throw 0").begins_with("threw"), "%s is thrown" % KINDS[i])
		# it goes at the next tick
		for wait in 600:
			await process_frame
			if _carried() == 0.0:
				break
		await _press({"yaw": -0.24})
	_check(_carried() == 0.0, "the satchel is empty again")
	await create_timer(3.0).timeout
	_check(w.hud()["items"] == KINDS.size(), "each has a model: %d" % w.hud()["items"])
	await _press({"yaw": 0.84})
	await _press({"pitch": -0.25})
	main.hud.visible = false
	await _shot("items_all")
	main.hud.visible = true
	if shots:
		# drawn in software the game is too slow to walk about in
		print("SMOKE OK")
		quit(0)
		return
	# what you threw stays until you have been away from it; then it comes to you
	_check(_carried() == 0.0, "what you threw away stays there")
	await _walk(-1.0, 6.0)
	_check(_carried() == 0.0, "nothing comes from afar")
	await _walk(1.0, 9.0)
	_check(_carried() >= 60.0, "items come to you: %s" % w.hud()["gathered"])
	_check(w.hud()["items"] < KINDS.size(), "and their models go")
	# no room
	for i in 12:
		w.console("give burl 10000")
	_check(w.console("give burl 5").ends_with("5.0 m³ did not fit"), "it is full")
	print("SMOKE OK")
	quit(0)
