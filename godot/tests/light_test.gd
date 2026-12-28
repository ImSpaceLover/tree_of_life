extends SceneTree
## Lights that move: a lamp taken along and put down, and the sun put elsewhere. Runs
## without drawing (tools/smoke.sh tests/light_test.gd); with --shots it takes pictures.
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

func _shot(name: String) -> void:
	if shots:
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().save_png("user://%s.png" % name)

func _run() -> void:
	var w = main.world
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 20"]:
		w.console(line)
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if h["mode"] == "walking" and h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	await _press({"pitch": -0.04}, 10)
	await _shot("light_noon")

	# you are a model too
	var others: int = w.get_child_count()
	await _press({"lamp": true})
	_check(w.hud()["lamps"] == 1, "L should place a lamp")
	await _press({"carry_lamp": true})
	_check(w.hud()["holds_lamp"] and w.hud()["lamps"] == 0, "G should take the lamp")
	_check(w.get_child_count() == others + 1, "the lamp in your hand has one model")
	_check("puts the lamp down" in main.hud._toast.text, "it says how to put it down")

	# the sun low ahead of you, across the branch (which points at the sun's own place)
	await _press({"yaw": PI / 20.0, "pitch": 0.05}, 10)
	await _press({"sun": true})
	_check(w.hud()["sun_moved"], "K should move the sun")
	_check("The pale side of the sky is where you look" in main.hud._toast.text, "it says so")
	await _press({"pitch": -0.03}, 10)
	await _shot("light_low_sun")
	await _press({"yaw": PI / 30.0}, 30)
	await _shot("light_sun_behind")

	await _press({"carry_lamp": true})
	_check(not w.hud()["holds_lamp"] and w.hud()["lamps"] == 1, "G should put it down")
	await process_frame
	_check(w.get_child_count() == others, "its model is left in your hand")
	w.console("sun back")
	await process_frame
	await process_frame
	_check(not w.hud()["sun_moved"], "it goes back")
	# all actions the extension reads exist
	for a in Controls.ACTIONS:
		_check(InputMap.has_action(a[0]), a[0])
	print("SMOKE OK")
	quit()
