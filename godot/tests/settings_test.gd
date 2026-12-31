extends SceneTree
## The settings panel: test worlds and the way back, the digging cursor, the controls.
var main
var w
var hud
var ok := true


func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	_run.call_deferred()


func _check(good: bool, what: String) -> void:
	if not good:
		ok = false
		print("SMOKE FAIL ", what)


func _frames(n: int) -> void:
	for i in n:
		await process_frame


func _press(code: int, down := true) -> void:
	var k := InputEventKey.new()
	k.physical_keycode = code as Key
	k.keycode = code as Key
	k.pressed = down
	Input.parse_input_event(k)
	await _frames(2)


func _tap(code: int) -> void:
	await _press(code)
	await _press(code, false)


func _land() -> bool:
	var t0 := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t0 < 30000:
		await process_frame
		if w.hud()["mode"] == "walking":
			return true
	return false


## What you dig with, and the box in the settings: free building gives the wheel its size.
func _spells() -> void:
	w.console("spell nibble")
	await _frames(2)
	_check(w.hud()["spell"] == "Nibble" and is_equal_approx(w.hud()["brush_m"], 0.9), "Nibble is in hand: %s" % w.hud()["spell"])
	_check(hud._toast.text.begins_with("Nibble digs 0.9 m"), "the HUD says so: " + hud._toast.text)
	_check("Nibble, 0.9 m" in hud._readout.text, "the readout names it")
	_check(w.console("spell hollow").begins_with("error"), "Hollow is not known yet")
	hud._free_ui.button_pressed = true
	await _frames(2)
	_check(w.hud()["free_building"], "the box turns free building on")
	_check(w.console("spell hollow").begins_with("hollow in hand"), "with it you know every spell")
	w.console("world default")
	await _frames(2)
	_check(not w.hud()["free_building"] and not hud._free_ui.button_pressed, "a new world starts without it")


func _pick_world(i: int) -> void:
	hud._world_ui.selected = i
	hud._world_ui.item_selected.emit(i)
	await _frames(3)


func _run() -> void:
	w = main.world
	hud = main.hud
	for line in ["param view 1.5", "param voxel_range 0.2", "param voxel_m 4"]:
		w.console(line)
	_check(await _land(), "landing on the trees")

	# the glow is only for those who can afford it
	var env := root.find_world_3d().environment
	var was: String = hud._preset
	for p in ["low", "pc"]:
		hud._console_line("preset " + p)
		_check(env.glow_enabled == (p == "pc"), "glow on preset " + p)
		_check(w.get_setting("see_through") == (1.0 if p == "pc" else 0.0), "resin on preset " + p)
		_check(hud._comfort_ui["see_through"].button_pressed == (p == "pc"), "resin in the panel on " + p)
	hud._comfort_ui["see_through"].button_pressed = false
	await _frames(3)
	_check(w.get_setting("see_through") == 0.0, "resin can be turned off")
	hud._comfort_ui["see_through"].button_pressed = true
	hud._preset = was
	hud._save_comfort()
	for line in ["param view 1.5", "param voxel_range 0.2", "param voxel_m 4"]:
		w.console(line)

	# test worlds, and your trees as you left them
	w.inject_input({"pitch": -0.9})
	await _frames(3)
	for i in 20:
		w.inject_input({"dig": true})
	await _frames(25)
	var edits: int = w.hud()["edits"]
	_check(edits > 0, "digging")
	for i in [2, 3, 1]:
		await _pick_world(i)
		_check(w.hud()["world"] == hud.WORLDS[i][0], "world %d is %s" % [i, w.hud()["world"]])
		_check(w.hud()["edits"] == 0, "edits came along")
		_check(await _land(), "landing on the " + w.hud()["world"])
		_check(hud._world_radius[0].get_parent().visible == (i != 3), "radius slider of world %d" % i)
	await _pick_world(2)
	hud._world_radius[0].value = 20.0
	hud._world_radius[0].drag_ended.emit(true)
	await _frames(3)
	_check(absf(w.get_setting("test_radius_m") - 20.0) < 0.5, "radius %f" % w.get_setting("test_radius_m"))
	_check(await _land(), "landing on a tiny planet")
	hud._save()
	_check(hud._toast.text.contains("not saved"), "a test world was saved")
	await _pick_world(0)
	_check(w.hud()["world"] == "default", "back to the trees")
	_check(w.hud()["edits"] == edits, "%d edits, not %d" % [w.hud()["edits"], edits])
	_check(await _land(), "landing back home")

	# nothing on the way loses them
	print(await hud._console_line("world default"))
	await _frames(3)
	_check(w.hud()["edits"] == edits, "`world default` among the trees removed the edits")
	hud._save()
	for i in 20:
		w.inject_input({"dig": true})
	await _frames(25)
	edits = w.hud()["edits"]
	await _pick_world(2)
	hud._load()
	await _frames(3)
	_check(w.hud()["world"] == "default" and w.hud()["edits"] == edits, "Load in a test world lost the newest digs")

	# Esc stops the world and goes on again
	await _tap(KEY_ESCAPE)
	_check(hud.menu.is_open() and Input.mouse_mode == Input.MOUSE_MODE_VISIBLE, "Esc opens the menu")
	hud.open_settings()
	await _frames(2)
	_check(hud._options.visible and not hud._panel.visible, "player settings stay separate from the world editor")
	for section in ["Graphics", "Audio", "Controls", "Gameplay", "Accessibility"]:
		hud._options.select(section, false)
		_check(hud._options.pages[section].is_visible_in_tree(), section + " page")
	var old_speed: float = hud._comfort.sensitivity
	var old_invert: bool = hud._comfort.invert_y
	hud._comfort_ui.sensitivity[0].value = 150
	hud._comfort_ui.invert_y.button_pressed = not old_invert
	_check(is_equal_approx(w.sensitivity, 0.0036) and w.invert_y != old_invert, "mouse options reach the extension")
	hud._comfort_ui.sensitivity[0].value = old_speed
	hud._comfort_ui.invert_y.button_pressed = old_invert
	await _tap(KEY_ESCAPE)
	_check(not hud._options.visible and hud.menu.is_open(), "Esc returns to the paused menu")
	await _tap(KEY_ESCAPE)
	_check(not hud.menu.is_open(), "and closes it")

	# the digging cursor
	hud._comfort_ui["pace"][0].value = 1.5
	_check(is_equal_approx(w.get_setting("pace"), 1.5), "the movement speed is passed on")
	w.console("fly")
	await _frames(3)
	_check(absf(w.hud()["fly_speed"] - 11.25) < 0.1, "flying at 1.5x: %f" % w.hud()["fly_speed"])
	w.console("walk")
	hud._comfort_ui["pace"][0].value = 1.0
	# a save from when you were hurt does not hurt
	w.console("damage 40")
	await _frames(5)
	_check(hud._hurt.color.a > 0.0, "being hurt shows")
	hud._save()
	w.console("respawn")
	await create_timer(0.8).timeout
	_check(w.hud()["health"] == 100.0 and hud._hurt.color.a == 0.0, "whole again")
	hud._load()
	for i in 5:
		await process_frame
		_check(hud._hurt.color.a == 0.0, "loading flashed")
	_check(w.hud()["health"] < 100.0, "the save knows you were hurt")
	var box: CheckBox = hud._comfort_ui["dig_cursor"]
	_check(w.get_setting("dig_cursor") == 1.0, "the cursor starts on")
	box.button_pressed = false
	_check(w.get_setting("dig_cursor") == 0.0, "the cursor goes")
	hud._comfort["dig_cursor"] = true
	hud._load_comfort()
	_check(hud._comfort["dig_cursor"] == false, "the choice is kept")
	box.button_pressed = true

	# controls
	hud.toggle_panel()
	await _frames(2)
	_check(hud._panel.get_global_rect().end.y <= hud._panel.get_viewport_rect().size.y, "the panel fits the screen")
	hud._bind_ui["forward"].pressed.emit()
	await _tap(KEY_ESCAPE)
	_check(Controls.key("forward") == "W", "Esc leaves the key: " + Controls.key("forward"))
	hud._bind_ui["forward"].pressed.emit()
	await _tap(KEY_I)
	_check(hud._bind_ui["forward"].text == "I", "the button says " + hud._bind_ui["forward"].text)
	_check(hud._hint.text.contains("IASD move"), "hint: " + hud._hint.text)
	await _press(KEY_I)
	_check(Input.is_action_pressed("forward"), "I goes forward")
	await _press(KEY_I, false)
	await _press(KEY_W)
	_check(not Input.is_action_pressed("forward"), "W no longer does")
	await _press(KEY_W, false)
	hud._bind_ui["settings"].pressed.emit()
	await _tap(KEY_O)
	_check(hud.panel_open(), "binding the key must not press it")
	await _tap(KEY_O)
	_check(not hud.panel_open(), "O closes the panel")
	# typing in the console presses nothing
	hud.toggle_console()
	var o := InputEventKey.new()
	o.physical_keycode = KEY_O
	o.unicode = 111
	o.pressed = true
	Input.parse_input_event(o)
	await _frames(2)
	_check(not hud.panel_open(), "typing opened the panel")
	hud.toggle_console()
	# the settings can't be locked behind a mouse button
	hud._bind_ui["settings"].pressed.emit()
	var click := InputEventMouseButton.new()
	click.button_index = MOUSE_BUTTON_LEFT
	click.pressed = true
	Input.parse_input_event(click)
	await _frames(2)
	_check(Controls.codes("settings") == [KEY_O], "a mouse button took the settings")
	await _tap(KEY_ESCAPE)
	# a printing key both opens and closes the console, and so does Esc
	hud._bind_ui["console"].pressed.emit()
	await _tap(KEY_QUOTELEFT)
	for closing in [KEY_QUOTELEFT, KEY_ESCAPE]:
		for code in [KEY_QUOTELEFT, closing]:
			var k := InputEventKey.new()
			k.physical_keycode = code
			k.unicode = 96 if code == KEY_QUOTELEFT else 0
			k.pressed = true
			Input.parse_input_event(k)
			await _frames(2)
			_check(hud._console_open == (code == KEY_QUOTELEFT and not hud._console.has_meta("seen")), "console after key %d" % code)
			hud._console.set_meta("seen", true)
		hud._console.remove_meta("seen")
	hud._bind_ui["dig"].pressed.emit()
	await _tap(KEY_F)
	_check(not InputMap.has_action("steady"), "the wand no longer binds F")
	_check(hud._toast.text.contains("Free flight"), "a shared key is mentioned: " + hud._toast.text)
	# they are read again at the next start
	InputMap.erase_action("forward")
	Controls.setup()
	_check(Controls.key("forward") == "I", "bindings are kept")
	Controls.reset()
	# bindings from before there were bolts: these keep off the keys you had given away
	for taken in [[MOUSE_BUTTON_MIDDLE], [KEY_B]]:
		var old := ConfigFile.new()
		old.set_value("controls", "grapple", taken)
		old.save(Controls.PATH)
		Controls.setup()
		_check(Controls.codes("grapple") == taken and Controls.codes("cast").size() == 1, "cast is on %s" % Controls.key("cast"))
		_check(Controls.also_on("cast", taken[0]) == ["Grapple"], "one key, two actions")
	# but a key you share knowingly stays shared
	Controls.reset()
	Controls.rebind("grapple", KEY_B)
	Controls.setup()
	_check(Controls.codes("cast") == [MOUSE_BUTTON_MIDDLE, KEY_B], "cast lost a key: " + Controls.key("cast"))
	Controls.reset()
	Controls.setup()
	_check(Controls.codes("forward") == [KEY_W] and Controls.codes("dig") == [MOUSE_BUTTON_LEFT], "reset")
	# the console keeps its last lines only, or a long game would take a second to lay out
	for i in 400:
		hud._print_line("line %d\nof two" % i)
	hud._on_world_events(PackedStringArray(["gathered 0 wood 5", "spawned 7"]))
	_check(hud._console_feed.get_paragraph_count() <= hud.FEED_LINES, "%d lines" % hud._console_feed.get_paragraph_count())
	var feed: String = hud._console_feed.get_parsed_text()
	_check("line 399" in feed and not "line 9\n" in feed, "the last lines stay")
	_check("spawned 7" in feed and not "gathered" in feed, "the readout counts what you gather")
	if "--shots" in OS.get_cmdline_user_args():
		hud._show_keys()
		hud.toggle_panel()
		hud._controls.visible = true
		await _frames(5)
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().save_png("user://panel.png")
		hud._panel.get_child(0).scroll_vertical = 10000
		await _frames(3)
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().save_png("user://panel_end.png")
		if "--panel" in OS.get_cmdline_user_args():
			quit()
			return
		hud.toggle_panel()
		for line in ["param view 4", "param voxel_range 0.5", "param voxel_m 2"]:
			w.console(line)
		for i in [1, 2, 3]:
			await _pick_world(i)
			await _land()
			var t0 := Time.get_ticks_msec()
			while Time.get_ticks_msec() - t0 < 25000 and (Time.get_ticks_msec() - t0 < 4000 or w.hud()["jobs"] > 0 or w.hud()["uploads_pending"] > 0):
				await process_frame
			await RenderingServer.frame_post_draw
			root.get_texture().get_image().save_png("user://world%d.png" % i)
	await _spells()
	print("SMOKE OK" if ok else "SMOKE FAILED")
	quit(0 if ok else 1)
