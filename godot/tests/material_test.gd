extends SceneTree
## What the ground is made of: a shaft through bark and wood into heartwood, by headlamp
## and by lamp, and what the HUD says of it. Runs without drawing
## (tools/smoke.sh tests/material_test.gd); with --shots it takes pictures.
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
	await _press({"pitch": -0.5}, 1)
	await _shot("material_bark")
	# hover, look down and a little ahead, and dig
	await _press({"toggle_fly": true})
	await _press({"pitch": -0.9}, 1)
	await process_frame
	_check(w.hud()["aimed"] in ["Bark", "Resin"], "the HUD names bark")
	w.set_setting("free_building", 1.0)
	var seen := {}
	for i in 900:
		await _press({"dig": true, "brush": 2.0})
		var aimed: String = w.hud()["aimed"]
		seen[aimed] = seen.get(aimed, 0) + 1
		if seen.get("Heartwood", 0) > 60:
			break
	_check("Bark" in seen and "Wood" in seen and "Heartwood" in seen, "every layer is met: %s" % seen)
	await _settle()
	main.hud.visible = false
	await _shot("material_down")
	# down into it, and look across at the wall
	for i in 400:
		await _press({"forward": 1.0})
		if w.hud()["home_m"] > 12.0 and i > 60:
			break
	await _press({"brake": true}, 60)
	await _settle()
	var got: Dictionary = w.hud()["gathered"]
	_check(got.get("Wood", 0.0) > 1.0, "what was dug out lies below and comes to you: %s" % got)
	_check("wood" in main.hud._readout.text.to_lower(), "the HUD counts it")
	await _shot("material_headlamp")
	await _press({"pitch": 0.9}, 1)
	await _shot("material_headlamp_wall")
	await _press({"headlamp": true})
	await _press({"lamp": true})
	await _settle()
	await _shot("material_lamp_wall")
	await _press({"pitch": 0.6}, 1)
	await _shot("material_lamp_up")
	main.hud.visible = true
	print(w.console("gathered"))
	print("SMOKE OK")
	quit(0)
