extends SceneTree
## Scripted smoke test: run the game, let the world stream in, land, dig, save and
## reload, optionally take screenshots. Run with:
##   godot --path godot --script res://tests/smoke_test.gd [-- --shots]

const AUTOSAVE := "user://autosave.tol"
const UNREAD := AUTOSAVE + ".unread"

var main
var newer := false


func _initialize() -> void:
	# an autosave from a newer game, unless there is a real one: that is not ours to touch
	newer = not (FileAccess.file_exists(AUTOSAVE) or FileAccess.file_exists(UNREAD))
	if newer:
		var f := FileAccess.open(AUTOSAVE, FileAccess.WRITE)
		f.store_buffer("TOL1".to_ascii_buffer())
		f.store_32(999)
		f.close()
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	_run.call_deferred()


## An assert that ends the run: a failed `assert` only stops the script, and the
## game would go on until the timeout. Prints what failed; the exit code is 1.
func _check(ok: bool, what: String) -> void:
	if not ok:
		printerr("SMOKE FAILED: ", what)
		quit(1)


func _frames(n: int) -> void:
	for i in n:
		await process_frame


func _shot(name: String) -> void:
	if not "--shots" in OS.get_cmdline_user_args():
		return
	await RenderingServer.frame_post_draw
	var img := root.get_texture().get_image()
	img.save_png("user://%s.png" % name)
	print("SHOT ", ProjectSettings.globalize_path("user://%s.png" % name))


func _run() -> void:
	var w = main.world
	if newer:
		var kept := FileAccess.file_exists(UNREAD)
		DirAccess.remove_absolute(AUTOSAVE)
		DirAccess.remove_absolute(UNREAD)
		_check(kept, "an autosave that can't be read should be kept")
		_check("newer version" in main.hud._toast.text, "and the screen should say why")
	var t0 := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t0 < 60000:
		await _frames(30)
		var h: Dictionary = w.hud()
		print("t=%5.1fs mode=%s surface=%.1fm solids=%d voxels=%d/%d jobs=%d tris=%d core=%.1fms phases=%s" % [
			(Time.get_ticks_msec() - t0) / 1000.0, h["mode"], h["surface_m"], h["solids"], h["voxel_nodes"], h["voxel_targets"], h["jobs"], h["triangles"], h["core_ms"], str(h["phases"])])
		if h["mode"] == "walking" and h["jobs"] == 0 and h["voxel_nodes"] > 0 and h["voxel_nodes"] == h["voxel_targets"]:
			break
	await _shot("ground")
	var h0: Dictionary = w.hud()
	_check(h0["mode"] == "walking", "player should have landed")
	_check(h0["voxel_nodes"] > 0, "voxel terrain should be meshed")
	print("orientation: ", w.debug_orientation())
	# dig: look ahead and down, and hold the dig button with a big brush
	await _hold({"pitch": -0.02}, 30)
	print("orientation after pitch: ", w.debug_orientation())
	var e0: int = w.hud()["edits"]
	w.set_setting("free_building", 1.0)
	await _hold({"dig": true, "brush": 2.0}, 40)
	await _hold({"pitch": 0.012}, 30)
	await _settle(w)
	var e1: int = w.hud()["edits"]
	print("edits %d -> %d" % [e0, e1])
	_check(e1 > e0, "digging should add edits")
	await _shot("dig")
	# lights: the headlamp is on from the start, then a lamp placed in the shaft
	_check(w.hud()["headlamp"], "the headlamp should be on at the start")
	await _shot("dig_headlamp")
	await _hold({"headlamp": true}, 1)
	_check(not w.hud()["headlamp"], "T should turn the headlamp off")
	await _hold({"lamp": true}, 1)
	await _frames(5)
	print("lamps: ", w.hud()["lamps"])
	_check(w.hud()["lamps"] == 1, "L should place a lamp")
	await _shot("dig_lamp")
	# collision view: the surface physics feels, as a green wireframe
	await _hold({"collision_view": true}, 1)
	await _frames(30)
	_check(w.hud()["collision_view"], "F3 should turn the collision view on")
	await _shot("dig_collision_view")
	await _hold({"collision_view": true}, 1)
	# dig while flying
	await _hold({"toggle_fly": true}, 1)
	var e2: int = w.hud()["edits"]
	await _hold({"dig": true}, 20)
	print("fly-dig edits %d -> %d" % [e2, w.hud()["edits"]])
	_check(w.hud()["edits"] > e2, "digging should work in fly mode")
	await _hold({"toggle_fly": true}, 1)
	# Tab closes the settings panel even after a slider took focus
	var hud = main.hud
	hud.toggle_panel()
	var slider: HSlider = hud._sliders["view"][0]
	slider.grab_focus()
	var tab := InputEventKey.new()
	tab.physical_keycode = KEY_TAB
	tab.keycode = KEY_TAB
	tab.pressed = true
	Input.parse_input_event(tab)
	await _frames(3)
	print("panel open after Tab: ", hud.panel_open())
	_check(not hud.panel_open(), "Tab should close the panel after a slider was used")
	# fast flight: lag check
	await _hold({"toggle_fly": true}, 1)
	var worst := 0.0
	var t_fly := Time.get_ticks_usec()
	for i in 120:
		var a := Time.get_ticks_usec()
		main.world.inject_input({"forward": 1.0})
		await process_frame
		worst = max(worst, (Time.get_ticks_usec() - a) / 1000.0)
	print("fast flight: %d frames in %.1fs, worst frame %.1f ms, core %.2f ms, uploads pending %d" % [120, (Time.get_ticks_usec() - t_fly) / 1.0e6, worst, w.hud()["core_ms"], w.hud()["uploads_pending"]])
	await _shot("flight")
	await _hold({"toggle_fly": true}, 1)
	await _frames(30)
	# grapple: with weak gravity, fly up, look down, fire, get reeled in
	w.respawn()
	await _frames(60)
	w.set_gravity_now(0.2)
	await _hold({"toggle_fly": true}, 1)
	await _hold({"up": 1.0}, 60)
	# come to rest first: speed across the rope would carry the body past the anchor
	for i in 300:
		await _frames(1)
		if w.hud()["speed_m_s"] < 0.05:
			break
	await _hold({"toggle_fly": true}, 1)
	await _hold({"pitch": -0.05}, 20)
	print("orientation before hook: ", w.debug_orientation())
	print("before hook: ", w.hud()["mode"], " ", w.hud()["surface_m"])
	await _hold({"hook": true}, 1)
	print("grappled: ", w.hud()["grappled"])
	var landed := false
	# it lets go near the anchor, and with so little gravity the rest is a slow fall
	for i in 120:
		await _frames(10)
		if w.hud()["mode"] == "walking":
			landed = true
			break
	print("after hook: ", w.hud()["mode"], " surface ", w.hud()["surface_m"])
	_check(landed, "the grapple should reel the player back onto the surface")
	w.set_gravity_now(9.8)
	# view from above
	await _hold({"toggle_fly": true}, 1)
	await _hold({"up": 1.0}, 150)
	await _hold({"pitch": 0.03}, 20)
	await _settle(w)
	await _shot("above")
	# third-person camera, standing on the spawn limb
	w.respawn()
	await _frames(60)
	w.set_setting("third_person", 1.0)
	await _frames(90)
	_check(w.hud()["third_person"], "third-person camera should be on")
	await _settle(w)
	await _shot("third_person")
	w.set_setting("third_person", 0.0)
	print("save: ", w.save_world("user://smoke.tol"))
	print("load: '", w.load_world("user://smoke.tol"), "'")
	# death (F3): kill the body — the camera spectates its death point behind a
	# dark fade with the respawn countdown — and the console's respawn brings it back
	print("kill: '", w.console("kill"), "'")
	await _frames(10)
	_check(w.is_dead(), "kill should kill the body")
	_check(w.hud()["life"] == "dead", "the HUD should report death")
	_check(w.respawn_in() > 0.0, "the death timer should be counting down")
	await _frames(60)
	_check(w.is_dead(), "the body should still be dead after 1 s")
	await _centre_not_black("dead")
	await _shot("dead")
	print("respawn: '", w.console("respawn"), "'")
	_check(not w.is_dead(), "respawn should bring the body back")
	_check(w.hud()["life"] == "alive", "the HUD should report life")
	await _frames(60)
	await _centre_not_black("respawned")
	await _shot("respawned")
	# spectator (F4): the camera flies freely by the player's choice — on and
	# back off again, landing on the body; the world keeps its mode either way
	var spec_on: String = w.console("spectator")
	print("spectator: '", spec_on, "'")
	_check(spec_on == "spectator on", "spectator should turn on")
	await _frames(60)
	await _shot("spectator")
	var spec_off: String = w.console("spectator")
	print("spectator off: '", spec_off, "'")
	_check(spec_off == "spectator off", "spectator should turn off")
	await _frames(30)
	_check(not w.is_dead(), "the body should still be alive")
	await _centre_not_black("after spectator")
	await _shot("after_spectator")
	print("SMOKE OK")
	quit()


func _hold(input: Dictionary, frames: int) -> void:
	for i in frames:
		main.world.inject_input(input)
	while main.world.injected_pending() > 0:
		await process_frame
	await process_frame


func _settle(w) -> void:
	for i in 40:
		await _frames(10)
		if w.hud()["jobs"] == 0:
			break


func _centre_not_black(name: String) -> void:
	# the view dims but does not black out
	if DisplayServer.get_name() == "headless":
		return  # nothing is drawn, so `frame_post_draw` never comes
	await RenderingServer.frame_post_draw
	var tex := root.get_texture()
	if tex == null:
		return
	var img := tex.get_image()
	var c := img.get_pixel(img.get_width() / 2, img.get_height() / 2)
	print(name, " centre pixel: ", c)
	_check(c.r + c.g + c.b > 0.05, "the %s view should not be black" % name)
