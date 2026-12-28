extends SceneTree
## Several worlds and their saves, from files older than both to a world thrown away:
##   tools/smoke.sh tests/worlds_test.gd
## With `-- --shots` it takes pictures of the pages. It wants a user folder of its own.

var main
var hud
var menu
var w


func _initialize() -> void:
	if DirAccess.dir_exists_absolute(Worlds.ROOT) or FileAccess.file_exists("user://autosave.tol"):
		printerr("SMOKE FAILED: there are worlds here that are not the test's")
		quit(1)
		return
	_run.call_deferred()


func _check(ok: bool, what: String) -> void:
	if not ok:
		printerr("SMOKE FAILED: ", what)
		quit(1)


func _start() -> void:
	main = load("res://main.tscn").instantiate()
	root.add_child(main)
	hud = main.hud
	menu = hud.menu
	w = main.world


func _end() -> void:
	main.queue_free()
	for i in 3:
		await process_frame


func _shot(name: String) -> void:
	var on := "--shots" in OS.get_cmdline_user_args()
	RenderingServer.render_loop_enabled = on
	for i in 3:
		await process_frame
	if on:
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().save_png("user://%s.png" % name)
		print("SHOT ", name)
		# drawing without a graphics card takes most of the time
		RenderingServer.render_loop_enabled = false


func _tap(code: int, letter := "") -> void:
	var k := InputEventKey.new()
	k.physical_keycode = code
	k.unicode = letter.unicode_at(0) if letter != "" else 0
	k.pressed = true
	Input.parse_input_event(k)
	await process_frame
	k = k.duplicate()
	k.pressed = false
	Input.parse_input_event(k)
	await process_frame


## Press the mouse at a place on the sheet.
func _click(at: Vector2) -> void:
	await process_frame
	var b := InputEventMouseButton.new()
	b.button_index = MOUSE_BUTTON_LEFT
	b.pressed = true
	b.position = menu._corner() + at * menu._scale()
	menu._gui_input(b)
	await process_frame


func _idle() -> void:
	for i in 1200:
		await process_frame
		if menu._busy == "" and i > 4:
			return
	_check(false, "still busy: " + menu._busy)


func _pick(name: String) -> void:
	for i in menu._worlds.size():
		if menu._worlds[i]["name"] == name:
			menu._picked = i
			return
	_check(false, "no world %s among %s" % [name, menu._worlds.map(func(x): return x["name"])])


func _wood() -> int:
	return hud.living._had.get("piece_wood", 0)


func _names() -> Array:
	return Worlds.all().map(func(x): return x["name"])


func _frames(n: int) -> void:
	for i in n:
		await process_frame


func _run() -> void:
	# the first start: nothing is written before you begin a world
	_start()
	_check(menu.is_open() and w.is_living() and Worlds.all().is_empty(), "the start screen over a new tree")
	await _frames(5)
	await _shot("first")
	await _tap(KEY_ESCAPE)
	_check(menu.is_open(), "there is nothing to play yet")
	menu._new_page()
	_check(menu._name == "Tree 1", "it suggests a name: " + menu._name)
	for i in 6:
		await _tap(KEY_BACKSPACE)
	for c in "Home!":
		await _tap(KEY_A, c)
	await _tap(KEY_A, "Ж")
	_check(menu._name == "Home!" and menu._note != "", "typing gives %s" % menu._name)
	await _tap(KEY_TAB)
	for i in 5:
		await _tap(KEY_BACKSPACE)
	await _tap(KEY_7, "7")
	await _tap(KEY_A, "x")
	_check(menu._seed == "7", "the seed is " + menu._seed)
	await _shot("new")
	await _tap(KEY_ENTER)
	await _idle()
	_check(not menu.is_open() and menu.here == "1" and _names() == ["Home!"], "the first world: %s %s" % [menu.here, _names()])
	_check(Worlds.about("1")["seed"] == 7 and w.get_setting("seed") == 7.0, "it grows from its seed")

	# played time runs, but not behind the menu, and the world stands still there
	await _frames(20)
	_check(menu.played > 0.0, "time runs")
	print(w.console("give piece_wood 5"))
	await _frames(3)
	_check(_wood() == 5, "wood in the pouch: %d" % _wood())
	await _tap(KEY_F5)
	_check(FileAccess.file_exists(Worlds.path("1", Worlds.HAND)), "F5 saves")
	await _tap(KEY_ESCAPE)
	var before: float = menu.played
	await _frames(5)
	_check(menu.is_open() and menu.played == before, "Esc stops the world")
	await _shot("menu")

	# back to what you saved, and back again
	await _click(Vector2(320, 196 - 14 * 5 + 10))
	_check(not menu.is_open(), "the first tag plays on")
	var t0 := Time.get_ticks_usec()
	menu.save()
	print("a save took %.1f ms" % ((Time.get_ticks_usec() - t0) / 1000.0))
	print(w.console("give piece_wood 3"))
	await _frames(3)
	_check(_wood() == 8, "more wood: %d" % _wood())
	await _tap(KEY_F10)
	await _frames(3)
	_check(_wood() == 5, "F10 goes back: %d" % _wood())
	var files := Worlds.saves("1").map(func(s): return s[0])
	_check(Worlds.BEFORE in files and Worlds.NOW in files, "the saves are %s" % [files])
	_check(menu.open("1", Worlds.BEFORE) == "", "undoing it")
	await _frames(3)
	_check(_wood() == 8, "and forth: %d" % _wood())

	# a second world does not touch the first
	menu.go(Menu.Page.WORLDS)
	menu._new_page()
	menu._name = "Second"
	menu._seed = "12"
	menu._accept_name()
	await _idle()
	await _frames(3)
	_check(menu.here == "2" and _wood() == 0 and w.get_setting("seed") == 12.0, "a second world")
	menu.go(Menu.Page.WORLDS)
	_check(menu._worlds.size() == 2 and menu._worlds[menu._picked]["name"] == "Second", "the one you are in is picked")
	await _shot("worlds")
	# the fruits hang in the order you played them; a click picks one, another opens it
	await _click(Menu.TWIGS[1] + Vector2(0, 40))
	_check(menu._worlds[menu._picked]["name"] == "Home!", "the second fruit is " + menu._worlds[menu._picked]["name"])
	await _tap(KEY_LEFT)
	_check(menu._picked == 0, "the arrows go along the branch")
	await _tap(KEY_RIGHT)
	await _click(Menu.TWIGS[1] + Vector2(0, 40))
	await _idle()
	await _frames(3)
	_check(menu.here == "1" and _wood() == 8 and w.get_setting("seed") == 7.0, "back in the first: %d" % _wood())

	# names, copies
	menu.go(Menu.Page.WORLDS)
	_pick("Second")
	menu._name_page()
	menu._name = "  "
	menu._accept_name()
	_check(menu.page == Menu.Page.NAME, "a world needs a name")
	menu._name = "Other"
	menu._accept_name()
	_check(menu.page == Menu.Page.WORLDS and "Other" in _names(), "renamed: %s" % [_names()])
	_pick("Home!")
	menu._copy_picked()
	_check(_names().size() == 3 and "Home! 1" in _names(), "copied: %s" % [_names()])
	_check(FileAccess.get_md5(Worlds.path("1")) == FileAccess.get_md5(Worlds.path("3")), "a copy is the same")
	menu._of = Worlds.about("1")
	menu.go(Menu.Page.SAVES)
	# the newest save is the outermost ring, the oldest the heart
	await _click(Menu.SLICE + Vector2(2, 1))
	_check(menu._picked == menu._saves.size() - 1, "the heart is save %d" % menu._picked)
	await _click(Menu.SLICE + menu._ring_at(2.0) * 0.88)
	_check(menu._picked == 0, "the rim is save %d" % menu._picked)
	await _click(Vector2(400, 46 + 24 + 10))
	_check(menu._picked == 1, "the second line is save %d" % menu._picked)
	await _shot("saves")
	menu.back()

	# a world that can't be read leaves you where you are, and stays as it is
	var f := FileAccess.open(Worlds.path("3"), FileAccess.WRITE)
	f.store_buffer("TOL1".to_ascii_buffer())
	f.store_32(999)
	f.close()
	menu.go(Menu.Page.WORLDS)
	_pick("Home! 1")
	menu._open_picked()
	await _idle()
	_check(menu.is_open() and menu.here == "1" and "newer version" in menu._note, "it says why: " + menu._note)
	_check(FileAccess.get_file_as_bytes(Worlds.path("3")).size() == 8, "and keeps the file")
	await _shot("unread")

	# throwing worlds away, the one you are in last
	menu._of = Worlds.about("3")
	menu.go(Menu.Page.DROP)
	await _shot("delete")
	menu._for_good = true
	menu._drop()
	_check(_names().size() == 2 and not DirAccess.dir_exists_absolute(Worlds.dir("3")), "one is gone: %s" % [_names()])
	menu._of = Worlds.about("1")
	menu.go(Menu.Page.DROP)
	menu._for_good = true
	menu._drop()
	menu.back()
	await _tap(KEY_ESCAPE)
	_check(menu.is_open() and menu.here == "" and _names() == ["Other"], "nothing to go back to")
	_check(menu.save_and_leave() and _names() == ["Other"], "leaving does not bring it back")
	_pick_and_open("Other")
	await _idle()
	_check(menu.here == "2", "into the one that is left")
	print(w.console("give piece_wood 2"))

	# test worlds
	print(await hud._console_line("world sphere"))
	_check(w.hud()["world"] == "sphere", "a test world")
	await _frames(3)
	menu.go(Menu.Page.MAIN)
	menu.play()
	_check(not menu.is_open(), "the menu closes there too")
	print(await hud._console_line("world default"))
	await _frames(3)
	_check(menu.here == "2" and _wood() == 2, "back from it: %d" % _wood())

	# earlier saves pile up slowly and only so many stay
	for file in DirAccess.get_files_at(Worlds.dir("2")):
		if file.begins_with("earlier-"):
			DirAccess.remove_absolute(Worlds.path("2", file))
	for i in 5:
		Worlds.tell("2", {"last": 1000 + i * Worlds.APART_S})
		_check(menu.save(), "it saves")
	Worlds.tell("2", {"last": 1001 + 4 * Worlds.APART_S})
	menu.save()
	var kept := Worlds.saves("2").map(func(s): return s[0]).filter(func(s): return s.begins_with("earlier"))
	_check(kept.size() == Worlds.MOST_EARLIER and kept[0] == Worlds.EARLIER % (1000 + 4 * Worlds.APART_S), "earlier saves: %s" % [kept])

	# files from before there were worlds; the newest is from a newer game
	menu.save()
	await _end()
	DirAccess.copy_absolute(Worlds.path("2"), "user://trees-4.tol")
	Worlds.remove("2")
	DirAccess.rename_absolute("user://trees-4.tol", "user://world.tol")
	DirAccess.copy_absolute("user://world.tol", "user://trees-4.tol")
	await create_timer(1.1).timeout
	f = FileAccess.open("user://autosave.tol", FileAccess.WRITE)
	f.store_buffer("TOL1".to_ascii_buffer())
	f.store_32(999)
	f.close()
	_start()
	_check(_names().size() == 3 and _names()[0] == "Old trees", "they are worlds now: %s" % [_names()])
	_check(not FileAccess.file_exists("user://autosave.tol") and not FileAccess.file_exists("user://trees-4.tol"), "and moved")
	_check(menu.here == "" and menu.is_open() and "newer version" in hud._toast.text, "the screen says what is wrong: " + hud._toast.text)
	await _shot("adopted")
	_pick_and_open("Trees you left 4")
	await _idle()
	await _frames(3)
	_check(not menu.is_open() and _wood() == 2, "your old trees are as they were: %d" % _wood())

	# the next start goes on with the world you played last
	menu.save_and_leave()
	var last: String = menu.here
	await _end()
	_start()
	_check(menu.is_open() and menu.here == last, "it goes on where you were")
	await _frames(5)
	await _shot("start")
	await _tap(KEY_ENTER)
	_check(not menu.is_open(), "Enter plays")
	print("SMOKE OK")
	quit()


func _pick_and_open(name: String) -> void:
	menu.go(Menu.Page.WORLDS)
	_pick(name)
	menu._open_picked()
