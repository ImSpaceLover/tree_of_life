class_name Menu
extends Sheet
## The start screen and the one Esc opens: your worlds, their saves, new worlds. It also
## holds which world you are in and saves it. The world stands still while it is open.

enum Page { SHUT, MAIN, WORLDS, SAVES, NEW, NAME, DROP }

## How long you play before the world is saved again (s).
const SAVE_EVERY := 300.0
const ROWS := 6
const LIST := Rect2(48, 76, 250, 216)
const SIDE := 322.0

var world: Node
var hud: Node
var page := Page.SHUT
## The world you are in. "" if it has no folder yet.
var here := ""
var played := 0.0
## A test's world, which needs no folder.
var sandbox := false

var _since := 0.0
var _started := false
# how many pictures the screen had shown when the menu was last open
var _drawn := 0
var _worlds: Array = []
var _saves: Array = []
var _picked := 0
var _first := 0
# the world whose saves, name or end the page is about
var _of := {}
var _about := {}
var _any := false
var _name := ""
var _seed := ""
var _on_seed := false
var _note := ""
var _busy := ""
var _for_good := false
var _shown := {}
# what the arrow keys are on, among what can be pressed
var _at := -1
var _blink := 0.0


func _ready() -> void:
	_make_sheet(_draw_page)
	visible = false


func _process(delta: float) -> void:
	if page == Page.SHUT:
		if here != "" and _in_trees():
			played += delta
			_since += delta
			if _since > SAVE_EVERY and not save():
				hud.say("Your world could not be saved. Is the disk full?", 10.0)
		return
	_drawn = Engine.get_frames_drawn()
	_blink += delta
	_redraw()


func is_open() -> bool:
	return page != Page.SHUT


func _in_trees() -> bool:
	return world.hud()["world"] == "default"


# worlds --------------------------------------------------------------------------------


## Open the world you played last, or begin the first one. What went wrong, or "".
func begin() -> String:
	Worlds.adopt()
	var there := Worlds.all()
	if not there.is_empty():
		var msg := open(there[0]["id"])
		if here != "":
			return msg
		_begin_new(_new_seed())
		return "%s: %s" % [there[0]["name"], msg]
	_begin_new(_new_seed())
	return ""


func _new_seed() -> int:
	return randi_range(1, 9999)


func _begin_new(seed: int) -> void:
	here = ""
	played = 0.0
	_since = 0.0
	world.new_living_tree(seed)
	hud.came_to_world()


## Save the world you are in. True if there was nothing to save.
func save(by_hand := false, rotate := true) -> bool:
	_since = 0.0
	if not _in_trees():
		return true
	if here == "":
		here = Worlds.make(Worlds.free_name())
		if here == "":
			return false
	if not Worlds.save(here, world, played, by_hand, rotate):
		return false
	_take_picture()
	return true


## A picture of the world for the list, if the menu was not on the screen just now.
func _take_picture() -> void:
	if _started and not is_open() and here != "" and _in_trees() and Engine.get_frames_drawn() > _drawn + 2:
		Worlds.picture(here, get_viewport())


## Before leaving: only a world that has begun is worth a save.
func save_and_leave() -> bool:
	return here == "" or save()


## Go to a world, or back to an earlier save of one. What you leave is saved first. The
## answer is "" or a message; if it could not be opened, you are still where you were.
func open(id: String, file := Worlds.NOW) -> String:
	if here != "" and not save(false, false):
		return "Your world could not be saved first. Is the disk full?"
	var msg: String = world.load_world(Worlds.path(id, file))
	if msg != "" and not msg.begins_with("Loaded"):
		return msg
	var last := here
	here = id
	played = Worlds.about(id)["played"]
	_since = 0.0
	var safe := true
	if msg != "":
		# the next save will not hold what this one held
		safe = Worlds.keep_as(id, file, Worlds.KEPT % Worlds.now())
	if file != Worlds.NOW:
		safe = safe and Worlds.keep_as(id, Worlds.NOW, Worlds.BEFORE) and save(false, false)
	if not safe:
		msg = "Loaded, but nothing could be written. Is the disk full?"
	if last != id or msg != "":
		hud.say(msg if msg != "" else Worlds.about(id)["name"])
	hud.came_to_world()
	return msg


## Begin a world of its own. "" or what went wrong.
func start_new(name: String, seed: int) -> String:
	if not save_and_leave():
		return "Your world could not be saved first. Is the disk full?"
	var id := Worlds.make(name)
	if id == "":
		return "There is no place to write a new world. Is the disk full?"
	# the first world is already behind the start screen
	if here != "" or _started or int(world.get_setting("seed")) != seed or not world.is_living() or not _in_trees():
		_begin_new(seed)
	here = id
	return "" if save() else "Your new world could not be saved. Is the disk full?"


# opening and closing --------------------------------------------------------------------


func go(to: Page) -> void:
	if to != Page.SHUT:
		_take_picture()
	page = to
	visible = is_open()
	_at = -1
	_note = ""
	_for_good = false
	_shown = {}
	mouse_filter = Control.MOUSE_FILTER_STOP if is_open() else Control.MOUSE_FILTER_IGNORE
	world.set_held(is_open())
	if to == Page.MAIN:
		_about = Worlds.about(here) if here != "" else {}
		_any = not Worlds.all().is_empty()
	elif to == Page.WORLDS:
		_worlds = Worlds.all()
		_picked = clampi(_picked, 0, maxi(_worlds.size() - 1, 0))
		for i in _worlds.size():
			if _worlds[i]["id"] == _of.get("id", here):
				_picked = i
	elif to == Page.SAVES:
		_saves = Worlds.saves(_of["id"])
		_picked = 0
	_first = clampi(_picked - ROWS + 1, 0, 99999) if to in [Page.WORLDS, Page.SAVES] else 0
	if to == Page.SHUT:
		_started = true
		_of = {}
	hud.set_mouse()


func can_play() -> bool:
	return here != "" or sandbox or not _in_trees()


## Whether what you type is a name or a seed.
func writes() -> bool:
	return page == Page.NEW or page == Page.NAME


## Close it and play, if there is a world to play in.
func play() -> void:
	if can_play():
		go(Page.SHUT)


## Esc: one page back.
func back() -> void:
	match page:
		Page.MAIN:
			play()
		Page.WORLDS:
			go(Page.MAIN)
		Page.NEW:
			go(Page.WORLDS if not Worlds.all().is_empty() else Page.MAIN)
		Page.SAVES, Page.NAME, Page.DROP:
			go(Page.WORLDS)


## Show what takes a while before it stops the picture, then do it. It answers "" to play
## on, or what went wrong.
func _wait(what: String, act: Callable) -> void:
	_busy = what
	_redraw()
	for i in 3:
		await get_tree().process_frame
	var msg: String = act.call()
	_busy = ""
	if msg == "" or msg.begins_with("Loaded"):
		go(Page.SHUT)
	else:
		_note = msg


func _open_picked(file := Worlds.NOW) -> void:
	var w: Dictionary = _of if page == Page.SAVES else _worlds[_picked]
	if file == Worlds.NOW and w["id"] == here and _in_trees():
		play()
		return
	await _wait("Growing " + w["name"], open.bind(w["id"], file))


func _new_page() -> void:
	go(Page.NEW)
	_name = Worlds.free_name()
	# the first world is already behind the start screen
	_seed = str(int(world.get_setting("seed")) if here == "" and not _started else _new_seed())
	_on_seed = false


func _name_page() -> void:
	_of = _worlds[_picked]
	go(Page.NAME)
	_name = _of["name"]


func _accept_name() -> void:
	var name := _name.strip_edges()
	if name == "":
		_note = "It needs a name."
	elif page == Page.NAME:
		if Worlds.tell(_of["id"], {"name": name}):
			go(Page.WORLDS)
		else:
			_note = "The name could not be written. Is the disk full?"
	else:
		await _wait("Growing " + name, start_new.bind(name, _seed.to_int()))


func _copy_picked() -> void:
	var w: Dictionary = _worlds[_picked]
	if w["id"] == here and not save():
		_note = "It could not be saved first. Is the disk full?"
	elif not Worlds.copy(w["id"]):
		_note = "It could not be copied. Is the disk full?"
	else:
		go(Page.WORLDS)


func _drop() -> void:
	var gone := Worlds.remove(_of["id"]) if _for_good else Worlds.throw_away(_of["id"])
	if not gone:
		if _for_good:
			_note = "It could not be deleted."
		_for_good = true
		return
	if _of["id"] == here:
		here = ""
	_of = {}
	go(Page.WORLDS)


func _quit() -> void:
	if save_and_leave():
		get_tree().quit()
	else:
		_note = "Your world could not be saved, so the game stays open. Is the disk full?"


func _save_by_hand() -> void:
	_note = "Saved." if save(true) else "Your world could not be saved. Is the disk full?"


# input ----------------------------------------------------------------------------------


## The keys that mean something here. While it is open that is all of them but the
## settings and the console.
func key(event: InputEventKey) -> void:
	if _busy != "":
		return
	var code := event.physical_keycode
	if code == KEY_ESCAPE:
		back()
	elif code in [KEY_ENTER, KEY_KP_ENTER]:
		if _at >= 0 and _at < _hot.size():
			_hot[_at][1].call()
		elif writes():
			_accept_name()
		elif page == Page.MAIN:
			_hot[0][1].call()
		elif page == Page.WORLDS and not _worlds.is_empty():
			_open_picked()
	elif code in [KEY_UP, KEY_DOWN] and not _hot.is_empty():
		_at = posmod(_at + (1 if code == KEY_DOWN else -1 if _at >= 0 else 0), _hot.size())
		_over = Vector2(-1, -1)
	elif writes() and code == KEY_TAB:
		_on_seed = page == Page.NEW and not _on_seed
	elif writes() and code == KEY_BACKSPACE:
		if _on_seed:
			_seed = _seed.left(-1)
		else:
			_name = _name.left(-1)
	elif writes() and event.unicode >= 32:
		_write(char(event.unicode))


func _write(c: String) -> void:
	_note = ""
	_at = -1
	if _on_seed:
		if c.is_valid_int() and _seed.length() < 4:
			_seed += c
	elif c != " " and c.to_upper() not in Pixels.FONT:
		_note = "Names are made of plain letters and digits."
	elif _name.length() < Worlds.LONGEST_NAME:
		_name += c


func _gui_input(event: InputEvent) -> void:
	if not is_open() or not (event is InputEventMouse):
		return
	accept_event()
	_over = _on_sheet(event.position)
	if event is InputEventMouseMotion:
		_at = -1
	if _busy != "" or not event is InputEventMouseButton or not event.pressed:
		return
	var many := _worlds.size() if page == Page.WORLDS else _saves.size() if page == Page.SAVES else 0
	if event.button_index == MOUSE_BUTTON_WHEEL_DOWN:
		_first = clampi(_first + 1, 0, maxi(many - ROWS, 0))
	elif event.button_index == MOUSE_BUTTON_WHEEL_UP:
		_first = maxi(_first - 1, 0)
	elif event.button_index == MOUSE_BUTTON_LEFT:
		for h in _hot:
			if h[0].has_point(_over):
				h[1].call()
				return


# drawing --------------------------------------------------------------------------------


func _shade() -> Color:
	return Color(0.03, 0.02, 0.04, 0.45 if page == Page.MAIN else 0.72)


func _press(c: Control, r: Rect2, label: String, act: Callable) -> void:
	_button(c, r, label, act, _hot.size() == _at)


func _draw_page(c: Control) -> void:
	_hot.clear()
	_art.clear()
	if page == Page.SHUT:
		return
	if _busy != "":
		var wide := maxi(Pixels.wide(_busy) + 40, 180)
		Pixels.frame(c, Rect2(320 - wide / 2, 158, wide, 40))
		Pixels.text(c, 320, 175, _busy, Pixels.GOLD)
		return
	match page:
		Page.MAIN:
			_draw_main(c)
		Page.WORLDS:
			_draw_worlds(c)
		Page.SAVES:
			_draw_saves(c)
		Page.NEW, Page.NAME:
			_draw_name(c)
		Page.DROP:
			_draw_drop(c)


func _notes(c: Control, x: float, y: float, most := 40) -> void:
	var lines := Pixels.wrap(_note, most)
	for i in lines.size():
		Pixels.text(c, x, y + 11 * i, lines[i], Pixels.SPARK)


func _draw_main(c: Control) -> void:
	var trees := _in_trees()
	var alive := can_play()
	var all := []
	if alive:
		all.append(["Continue", play])
	if alive and trees and _started:
		all.append(["Save", _save_by_hand])
	if not alive:
		all.append(["New world", _new_page])
	if alive or _any:
		all.append(["Worlds", go.bind(Page.WORLDS)])
	all.append(["Settings", hud.toggle_panel])
	all.append(["Save and quit" if alive and trees and _started else "Quit", _quit])
	var high := 74 + 23 * all.size()
	var top := roundf((SIZE.y - high) / 2)
	Pixels.frame(c, Rect2(224, top, 192, high))
	Pixels.text(c, 320, top + 15, "Tree of Life", Pixels.GOLD, 11)
	Pixels.rule(c, 240, top + 31, 160)
	var name: String = "" if not alive else "A test world" if not trees else _about.get("name", "")
	Pixels.text(c, 320, top + 41, name, Pixels.SILK)
	for i in all.size():
		_press(c, Rect2(244, top + 58 + 23 * i, 152, 19), all[i][0], all[i][1])
	_notes(c, 320, top + high + 8)


func _panel(c: Control, title: String) -> void:
	Pixels.frame(c, Rect2(32, 34, 576, 292))
	Pixels.text_from(c, 50, 47, title, Pixels.GOLD, 9)
	Pixels.rule(c, 48, 62, 544)


## A list on the left. `rows` holds the two lines of each.
func _draw_list(c: Control, rows: Array) -> void:
	for i in range(_first, mini(_first + ROWS, rows.size())):
		var r := Rect2(LIST.position.x, LIST.position.y + 36 * (i - _first), LIST.size.x - 10, 32)
		Pixels.box(c, r, i == _picked)
		var on := i == _picked or r.has_point(_over) or _hot.size() == _at
		Pixels.text_from(c, r.position.x + 9, r.position.y + 7, rows[i][0], Pixels.GOLD if on else Pixels.BONE)
		Pixels.text_from(c, r.position.x + 9, r.position.y + 19, rows[i][1], Pixels.SILK if i == _picked else Pixels.DIM)
		_hot.append([r, _pick.bind(i)])
	if rows.size() > ROWS:
		var high := LIST.size.y - 4
		var part := high * ROWS / rows.size()
		var x := LIST.end.x - 5
		Pixels.px(c, x, LIST.position.y, Pixels.DEEP, 3, high)
		Pixels.px(c, x, LIST.position.y + high * _first / rows.size(), Pixels.COPPER, 3, roundf(part))


## Pick a row; the one that is picked already opens.
func _pick(i: int) -> void:
	if i == _picked:
		if page == Page.WORLDS:
			_open_picked()
		return
	_picked = i
	_note = ""


func _draw_picture(c: Control, id: String) -> void:
	var r := Rect2(SIDE, 76, 270, 104)
	Pixels.box(c, r)
	if not _shown.has(id):
		var im := Image.new()
		var file := Worlds.path(id, Worlds.PICTURE)
		_shown[id] = ImageTexture.create_from_image(im) if FileAccess.file_exists(file) and im.load(ProjectSettings.globalize_path(file)) == OK else null
	if _shown[id] == null:
		Pixels.text(c, r.get_center().x, r.get_center().y - 3, "No picture yet", Pixels.DIM)
		return
	_image(_shown[id], r.grow(-3))


func _draw_worlds(c: Control) -> void:
	_panel(c, "Worlds")
	_draw_list(c, _worlds.map(func(w): return [w["name"], Worlds.ago(w["last"])]))
	_press(c, Rect2(48, 298, 118, 19), "New world", _new_page)
	_press(c, Rect2(172, 298, 116, 19), "Back", back)
	if _worlds.is_empty():
		Pixels.text(c, 168, 170, "No worlds yet", Pixels.DIM)
		return
	var w: Dictionary = _worlds[_picked]
	_draw_picture(c, w["id"])
	Pixels.text_from(c, SIDE, 192, w["name"], Pixels.GOLD)
	Pixels.text_from(c, SIDE, 206, "Played %s" % Worlds.long(w["played"]), Pixels.SILK)
	Pixels.text_from(c, SIDE, 218, "Seed %s" % (str(w["seed"]) if w["seed"] >= 0 else "?"), Pixels.SILK)
	if w["id"] == here:
		Pixels.text_from(c, SIDE + 150, 206, "You are here", Pixels.COOL)
	_press(c, Rect2(SIDE, 236, 270, 19), "Play", _open_picked)
	_press(c, Rect2(SIDE, 259, 132, 19), "Earlier saves", func(): _of = w; go(Page.SAVES))
	_press(c, Rect2(SIDE + 138, 259, 132, 19), "Rename", _name_page)
	_press(c, Rect2(SIDE, 282, 132, 19), "Copy", _copy_picked)
	_press(c, Rect2(SIDE + 138, 282, 132, 19), "Delete", func(): _of = w; go(Page.DROP))
	_notes(c, 320, 332, 90)


func _save_name(file: String) -> String:
	match file.get_slice("-", 0):
		Worlds.NOW:
			return "Newest"
		Worlds.HAND:
			return "Saved by you"
		Worlds.BEFORE:
			return "Before you went back"
		"kept":
			return "Kept as it was"
	return "Earlier"


func _draw_saves(c: Control) -> void:
	_panel(c, _of["name"])
	_draw_list(c, _saves.map(func(s): return [_save_name(s[0]), Worlds.ago(s[1])]))
	_press(c, Rect2(48, 298, 240, 19), "Back", back)
	_draw_picture(c, _of["id"])
	if _saves.is_empty():
		return
	var s: Array = _saves[_picked]
	Pixels.text_from(c, SIDE, 192, _save_name(s[0]), Pixels.GOLD)
	Pixels.text_from(c, SIDE, 206, Worlds.day(s[1]), Pixels.SILK)
	if s[0] != Worlds.NOW:
		var lines := Pixels.wrap("How the world is now stays in this list, so you can undo it.", 44)
		for i in lines.size():
			Pixels.text_from(c, SIDE, 224 + 11 * i, lines[i], Pixels.DIM)
	_press(c, Rect2(SIDE, 259, 270, 19), "Play" if s[0] == Worlds.NOW else "Go back to this", _open_picked.bind(s[0]))
	_notes(c, 320, 332, 90)


func _draw_field(c: Control, y: float, label: String, text: String, on: bool, act: Callable) -> void:
	var r := Rect2(224, y + 12, 192, 21)
	Pixels.text_from(c, 224, y, label, Pixels.SILK)
	Pixels.box(c, r, on)
	Pixels.text_from(c, 233, y + 19, text, Pixels.BONE)
	if on and fmod(_blink, 1.0) < 0.6:
		Pixels.px(c, 233 + 6 * text.length(), y + 18, Pixels.GOLD, 1, 9)
	_hot.append([r, act])


func _draw_name(c: Control) -> void:
	var new := page == Page.NEW
	Pixels.frame(c, Rect2(204, 82, 232, 180 if new else 134))
	Pixels.text(c, 320, 95, "New world" if new else "Rename", Pixels.GOLD, 9)
	Pixels.rule(c, 220, 110, 200)
	_draw_field(c, 122, "Name", _name, not _on_seed, func(): _on_seed = false)
	var y := 172
	if new:
		_draw_field(c, 166, "Seed: same seed, same trees", _seed, _on_seed, func(): _on_seed = true)
		y = 220
	_press(c, Rect2(224, y, 93, 19), "Begin" if new else "Rename", _accept_name)
	_press(c, Rect2(323, y, 93, 19), "Back", back)
	_notes(c, 320, y + 50)


func _draw_drop(c: Control) -> void:
	Pixels.frame(c, Rect2(180, 104, 280, 134))
	Pixels.text(c, 320, 117, "Delete this world?", Pixels.GOLD)
	Pixels.rule(c, 200, 132, 240)
	Pixels.text(c, 320, 144, _of["name"], Pixels.BONE)
	Pixels.text(c, 320, 157, "Played %s" % Worlds.long(_of["played"]), Pixels.SILK)
	var why := "All its saves go too, for good: there is no trash here." if _for_good else "All its saves go into the trash of your computer."
	var lines := Pixels.wrap(why, 40)
	for i in lines.size():
		Pixels.text(c, 320, 175 + 11 * i, lines[i], Pixels.SPARK if _for_good else Pixels.DIM)
	_press(c, Rect2(200, 207, 117, 19), "Keep it", back)
	_press(c, Rect2(323, 207, 117, 19), "Delete for good" if _for_good else "Delete", _drop)
	_notes(c, 320, 248)
