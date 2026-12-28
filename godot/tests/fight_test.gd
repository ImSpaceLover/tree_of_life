extends SceneTree
## A spider bites you, the HUD shows it, bolts kill it, and when you die you come back
## at your beacon. Runs without drawing (tools/smoke.sh tests/fight_test.gd); --shots
## takes pictures.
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

func _shot(name: String) -> void:
	if not shots:
		return
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)

## Wait until `done` says so, at most `seconds`.
func _until(seconds: float, done: Callable) -> bool:
	var t0 := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t0 < seconds * 1000.0:
		await process_frame
		if done.call():
			return true
	return false

func _run() -> void:
	var w = main.world
	var hud = main.hud
	_check(w.get_setting("wild") == 1.0, "wild spiders are on in the game")
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 3"]:
		w.console(line)
	var landed := func() -> bool:
		var h: Dictionary = w.hud()
		return h["mode"] == "walking" and h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0
	_check(await _until(60.0, landed), "did not land")
	w.inject_input({"set_home": true, "pitch": -0.25})
	await process_frame
	await process_frame
	_check(w.hud()["home_m"] < 1.0, "home was not set")
	_check(w.hud()["health"] == 100.0, "not whole at the start")

	# it bites
	print(w.console("spawn spider"))
	_check(await _until(20.0, func(): return w.hud()["health"] < 100.0), "it does not bite")
	await process_frame
	_check(hud._hurt.color.a > 0.1, "the screen shows no bite")
	await _shot("fight_bitten")

	# three bolts, straight ahead where it was put
	w.console("order 0 0")
	w.console("respawn")
	_check(await _until(30.0, landed), "did not land again")
	w.console("spawn spider")
	w.inject_input({"pitch": -0.25})
	for i in 10:
		await process_frame
	var had: int = w.creatures()["models"].size()
	for i in 12:
		w.inject_input({"cast": true})
	await _until(10.0, func(): return w.injected_pending() == 0)
	await _shot("fight_bolt")
	var shoot := func() -> bool:
		w.inject_input({"cast": true})
		return w.creatures()["models"].size() < had
	_check(await _until(10.0, shoot), "the bolts do nothing")

	# dead, and back at the beacon
	w.console("kill")
	_check(await _until(2.0, func(): return w.is_dead()), "still alive")
	await process_frame
	await process_frame
	_check(hud._death.visible and "beacon" in hud._death_label.text, "the death text says nothing of it")
	_check(await _until(8.0, func(): return not w.is_dead()), "did not come back")
	_check(await _until(20.0, landed), "did not stand up")
	_check(w.hud()["home_m"] < 2.0, "back %.1f m from home" % w.hud()["home_m"])
	_check(w.hud()["health"] == 100.0, "a new body is whole")
	w.inject_input({"pitch": 0.5})
	for i in 5:
		await process_frame
	var hint: Rect2 = hud._hint.get_global_rect()
	_check(hint.end.y <= hud._overlay.size.y, "the key hints run off the screen")
	await _shot("fight_beacon")
	print("SMOKE OK")
	quit()
