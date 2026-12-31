class_name Menu
extends Sheet
## The start screen and the one Esc opens: your worlds, their saves, new worlds. It also
## holds which world you are in and saves it. The world stands still while it is open.

signal button_pressed

enum Page { SHUT, MAIN, WORLDS, SAVES, NEW, NAME, DROP }

## How long you play before the world is saved again (s).
const SAVE_EVERY := 300.0
## How many worlds hang on the branch at once, and how many saves have a line.
const FRUITS := 4
const LINES := 8
# Where things are in the pictures tools/slice/menu.py paints: the ends of the twigs, the
# fruits (size, middle of the window, half its size), the tags and the slice of wood.
const TWIGS: Array[Vector2] = [Vector2(84, 84), Vector2(206, 92), Vector2(328, 80), Vector2(450, 90), Vector2(578, 92)]
const MANGOS := [[Vector2(60, 86), Vector2(29, 46), Vector2(18, 21)], [Vector2(71, 101), Vector2(34, 54), Vector2(22, 26)], [Vector2(82, 116), Vector2(40, 62), Vector2(26, 31)]]
## A fruit is one size larger after so long in its world (s).
const GROWS := [3600.0, 8.0 * 3600.0]
const TAGS := [24, 92, 118, 160]
const TAG_KINDS := 4
const TAG_HIGH := 20
const WAVES := [[2, 0.026, 0.9], [3, 0.021, 4.0], [5, 0.011, 2.2], [9, 0.005, 1.0]]
const SLICE := Vector2(163, 180)
const SLICE_R := 140.0
const RIM := 0.9
const HEART := 0.12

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
# the hanging tags: how far to the side, how fast, and which one you point at
var _sway := PackedFloat32Array([0, 0, 0, 0, 0, 0])
var _speed := PackedFloat32Array([0, 0, 0, 0, 0, 0])
var _touched := -1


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
	_swing(minf(delta, 0.05))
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
	_first = maxi(_picked - _room() + 1, 0) if to in [Page.WORLDS, Page.SAVES] else 0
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
			button_pressed.emit()
			_hot[_at][1].call()
		elif writes():
			_accept_name()
		elif page == Page.MAIN:
			button_pressed.emit()
			_hot[0][1].call()
		elif page == Page.WORLDS and not _worlds.is_empty():
			_open_picked()
	elif code in [KEY_LEFT, KEY_RIGHT] and page == Page.WORLDS:
		_step(1 if code == KEY_RIGHT else -1, _worlds.size())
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


## Step to another world or save, and bring it into view.
func _step(by: int, many: int) -> void:
	if many == 0:
		return
	_picked = clampi(_picked + by, 0, many - 1)
	_first = clampi(_first, _picked - _room() + 1, _picked)
	_first = maxi(_first, 0)
	_at = -1
	_note = ""


func _room() -> int:
	return FRUITS if page == Page.WORLDS else LINES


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
		_first = clampi(_first + 1, 0, maxi(many - _room(), 0))
	elif event.button_index == MOUSE_BUTTON_WHEEL_UP:
		_first = maxi(_first - 1, 0)
	elif event.button_index == MOUSE_BUTTON_LEFT:
		for h in _hot:
			if h[0].has_point(_over):
				button_pressed.emit()
				h[1].call()
				return
		var ring := _save_at(_over) if page == Page.SAVES else -1
		if ring >= 0:
			_pick(ring)


# drawing --------------------------------------------------------------------------------


func _shade() -> Color:
	return Color(0.03, 0.02, 0.04, 0.45 if page == Page.MAIN else 0.72)


func _put(c: Control, name: String, x: float, y: float, col := Color.WHITE) -> void:
	c.draw_texture(_picture("menu/" + name), Vector2(x, y).round(), col)


## The shape of the sign at a place. Neighbours differ on every page.
func _kind(x: float, y: float) -> int:
	return (int(y) / 28 + int(x) / 97 * 2) % TAG_KINDS


## A wooden sign as a button. Its width is one of TAGS; `aside` is how far it swings.
func _tag(c: Control, x: float, y: float, wide: int, label: String, act: Callable, aside := 0.0) -> void:
	var r := Rect2(x, y, wide, TAG_HIGH)
	var on := r.has_point(_over) or _hot.size() == _at
	var row := TAGS.find(wide) * TAG_KINDS + _kind(x, y)
	var at := Vector2(x + roundf(aside) - 1, y - 1)
	c.draw_texture_rect_region(_picture("menu/tags"), Rect2(at, Vector2(wide + 2, TAG_HIGH + 2)), Rect2(200 if on else 0, 26 * row, wide + 2, TAG_HIGH + 2))
	Pixels.text(c, at.x + 1 + wide / 2.0, y + 7, label, Pixels.GOLD if on else Pixels.BONE)
	_hot.append([r, act])


## The tags in the hollow hang one from another: point at one and it swings.
func _swing(delta: float) -> void:
	var touched := -1
	if page == Page.MAIN:
		for i in _hot.size():
			if _hot[i][0].has_point(_over) or i == _at:
				touched = i
	if touched != _touched and touched >= 0:
		_speed[touched] += 38.0 if touched % 2 else -38.0
	_touched = touched
	for i in _sway.size():
		var above := _sway[i - 1] if i > 0 else 0.0
		var below := _sway[i + 1] if i + 1 < _sway.size() else _sway[i]
		_speed[i] += (-90.0 * _sway[i] + 60.0 * (above - _sway[i]) + 40.0 * (below - _sway[i]) - 5.0 * _speed[i]) * delta
	for i in _sway.size():
		_sway[i] += _speed[i] * delta


func _draw_page(c: Control) -> void:
	_hot.clear()
	_art.clear()
	if page == Page.SHUT:
		return
	if _busy != "":
		_put(c, "board_wait", 190, 154)
		Pixels.text(c, 320, 177, _busy, Pixels.GOLD)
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
	all.append(["Settings", hud.open_settings])
	all.append(["Save and quit" if alive and trees and _started else "Quit", _quit])
	_put(c, "hollow", 155, 2)
	Pixels.text(c, 320, 71, "Tree of Life", Pixels.GOLD, 10)
	var name: String = "" if not alive else "A test world" if not trees else _about.get("name", "")
	Pixels.text(c, 320, 88, name, Pixels.SILK)
	var top := 196 - 14 * all.size()
	for side: float in [-69.0, 68.0]:
		var line := PackedVector2Array([Vector2(320 + side * 1.1, 82), Vector2(320 + side + roundf(_sway[0]), top + 9)])
		for i in range(1, all.size()):
			line.append(Vector2(320 + side + roundf(_sway[i]), top + 28 * i + 9))
		Pixels.chain(c, line, Pixels.DEEP, 1.0)
		Pixels.chain(c, line, Color("8a7468"))
		Pixels.knot(c, line[0], Pixels.SILK)
	for i in all.size():
		_tag(c, 240, top + 28 * i, 160, all[i][0], all[i][1], _sway[i])
	_notes(c, 320, top + 28 * all.size() + 4, 25)


## Which of the three sizes of fruit a world has.
func _grown(w: Dictionary) -> int:
	return GROWS.filter(func(s): return w["played"] >= s).size()


## The picture of a world, cut to the window in its fruit. Null if there is none.
func _window(w: Dictionary) -> Texture2D:
	var size := _grown(w)
	var id: String = "%s/%d" % [w["id"], size]
	if _shown.has(id):
		return _shown[id]
	_shown[id] = null
	var file := Worlds.path(w["id"], Worlds.PICTURE)
	var im := Image.new()
	if not FileAccess.file_exists(file) or im.load(ProjectSettings.globalize_path(file)) != OK:
		return null
	var half: Vector2 = MANGOS[size][2]
	var wide := mini(int(im.get_height() * half.x / half.y), im.get_width())
	# you stand left of the middle
	var left := clampi(int(im.get_width() * 0.36) - wide / 2, 0, im.get_width() - wide)
	im = im.get_region(Rect2i(left, 0, wide, im.get_height()))
	im.resize(int(half.x * 6), int(half.y * 6), Image.INTERPOLATE_BILINEAR)
	im.convert(Image.FORMAT_RGBA8)
	for y in im.get_height():
		for x in im.get_width():
			var d := Vector2((x + 0.5) / im.get_width() - 0.5, (y + 0.5) / im.get_height() - 0.5).length()
			if d > 0.5:
				im.set_pixel(x, y, Color.TRANSPARENT)
			else:
				# a little brighter than it was, and dark at the rim
				var col := im.get_pixel(x, y) * (1.45 - maxf(d - 0.38, 0.0) * 7.0)
				im.set_pixel(x, y, Color(col, 1.0))
	_shown[id] = ImageTexture.create_from_image(im)
	return _shown[id]


func _draw_fruit(c: Control, i: int, twig: Vector2) -> void:
	var w: Dictionary = _worlds[i]
	var size := _grown(w)
	var big: Vector2 = MANGOS[size][0]
	var at := Vector2(twig.x - big.x / 2, twig.y - 5).round()
	var r := Rect2(at.x - 10, at.y, big.x + 20, 238 - at.y)
	var over := r.has_point(_over) or _hot.size() == _at
	var col := Color.WHITE if i == _picked else Color(0.82, 0.76, 0.8) if over else Color(0.56, 0.5, 0.57)
	if i == _picked:
		_put(c, "glow_%d" % size, at.x - 24, at.y - 24)
	var window := _window(w)
	_put(c, "fruit_%d%s" % [size, "_open" if window else ""], at.x, at.y, col)
	if window:
		var half: Vector2 = MANGOS[size][2]
		_image(window, Rect2(at + MANGOS[size][1] - half, half * 2), col)
	var lines := Pixels.wrap(w["name"], 17)
	for k in mini(lines.size(), 2):
		Pixels.text(c, twig.x, 213 + 10 * k, lines[k].left(19), Pixels.GOLD if i == _picked or over else Pixels.SILK)
	_hot.append([r, _pick.bind(i)])


func _draw_worlds(c: Control) -> void:
	_put(c, "branch", 0, 0)
	for i in range(_first, mini(_first + FRUITS, _worlds.size())):
		_draw_fruit(c, i, TWIGS[i - _first])
	var last := TWIGS[FRUITS]
	var r := Rect2(last.x - 34, last.y - 4, 68, 142)
	var over := r.has_point(_over) or _hot.size() == _at
	if over:
		_put(c, "glow_0", last.x - 58, last.y - 30)
	_put(c, "bud", last.x - 27, last.y - 5, Color.WHITE if over or _worlds.is_empty() else Color(0.75, 0.7, 0.75))
	Pixels.text(c, last.x, 213, "New world", Pixels.GOLD if over else Pixels.SILK)
	_hot.append([r, _new_page])
	if _first > 0:
		_tag(c, 6, 140, 24, "<", func(): _first -= 1)
	if _first + FRUITS < _worlds.size():
		_tag(c, 502, 140, 24, ">", func(): _first += 1)
	_put(c, "board_world", 14, 242)
	if _worlds.is_empty():
		Pixels.text_from(c, 38, 264, "No worlds yet", Pixels.SILK)
		_tag(c, 300, 310, 160, "Back", back)
		return
	var w: Dictionary = _worlds[_picked]
	Pixels.text_from(c, 38, 259, w["name"], Pixels.GOLD, 8)
	Pixels.text_from(c, 38, 275, "Last played  %s" % Worlds.ago(w["last"]), Pixels.SILK)
	Pixels.text_from(c, 38, 287, "Played %s    Seed %s" % [Worlds.long(w["played"]), str(w["seed"]) if w["seed"] >= 0 else "?"], Pixels.SILK)
	if w["id"] == here:
		Pixels.text_from(c, 38, 299, "You are here", Pixels.COOL)
	_tag(c, 300, 258, 160, "Play", _open_picked)
	_tag(c, 468, 258, 118, "Earlier saves", func(): _of = w; go(Page.SAVES))
	_tag(c, 300, 284, 92, "Rename", _name_page)
	_tag(c, 397, 284, 92, "Copy", _copy_picked)
	_tag(c, 494, 284, 92, "Delete", func(): _of = w; go(Page.DROP))
	_tag(c, 300, 310, 160, "Back", back)
	_notes(c, 163, 314, 42)


## Pick a world or a save; the one that is picked already opens, if it is a world.
func _pick(i: int) -> void:
	if i == _picked:
		if page == Page.WORLDS:
			_open_picked()
		return
	_picked = i
	_note = ""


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


## A growth ring of the slice, `share` of the way out from its middle.
func _ring(share: float) -> PackedVector2Array:
	var out := PackedVector2Array()
	for i in 65:
		out.append(SLICE + _ring_at(TAU * i / 64.0) * share)
	return out


func _ring_at(a: float) -> Vector2:
	var k := 1.0
	for w in WAVES:
		k += w[1] * sin(w[0] * a + w[2])
	return Vector2.from_angle(a) * SLICE_R * k


## Between which rings a save lies: the newest at the rim, the oldest in the heart.
func _band(i: int) -> Vector2:
	var n := mini(_saves.size(), LINES)
	var thick := (RIM - HEART) / n
	return Vector2(RIM - thick * (i + 1) if i < n - 1 else 0.0, RIM - thick * i)


## The save whose ring is at a place on the sheet, or -1.
func _save_at(at: Vector2) -> int:
	var d := at - SLICE
	var share := d.length() / _ring_at(d.angle()).length()
	for i in mini(_saves.size(), LINES):
		var b := _band(i)
		if share >= b.x and share < b.y:
			return _first + i
	return -1


func _draw_band(c: Control, i: int, col: Color) -> void:
	var b := _band(i)
	var outer := _ring(b.y)
	var inner := _ring(b.x)
	for k in 64:
		if b.x == 0.0:
			c.draw_colored_polygon([outer[k], outer[k + 1], SLICE], col)
		else:
			c.draw_colored_polygon([outer[k], outer[k + 1], inner[k + 1], inner[k]], col)


func _draw_saves(c: Control) -> void:
	_put(c, "rings", 8, 22)
	Pixels.text_from(c, 346, 28, _of["name"], Pixels.GOLD, 9)
	_put(c, "board_save", 334, 250)
	_tag(c, 482, 314, 92, "Back", back)
	if _saves.is_empty():
		return
	var shown := mini(_saves.size() - _first, LINES)
	var aimed := _save_at(_over)
	var lines := []
	for i in shown:
		var r := Rect2(336, 46 + 24 * i, 288, 22)
		lines.append(r)
		if r.has_point(_over) or _hot.size() == _at:
			aimed = _first + i
		_hot.append([r, _pick.bind(_first + i)])
	for i in shown:
		var on := _first + i == _picked
		if on or _first + i == aimed:
			_draw_band(c, i, Color(1.0, 0.62, 0.2, 0.42) if on else Color(1.0, 0.85, 0.6, 0.2))
	for i in shown:
		var on := _first + i == _picked
		var edge := _ring(_band(i).y)
		Pixels.chain(c, edge, Color(0.2, 0.09, 0.08, 0.75))
		if on:
			Pixels.chain(c, edge, Pixels.GOLD)
			if _band(i).x > 0.0:
				Pixels.chain(c, _ring(_band(i).x), Pixels.GOLD)
	for i in shown:
		var on := _first + i == _picked
		var bright := on or _first + i == aimed
		var s: Array = _saves[_first + i]
		var r: Rect2 = lines[i]
		# a thread from its ring to its line
		var b := _band(i)
		# lower for each further in, so that no two threads cross
		var out := SLICE_R * (b.x + b.y) / 2.0
		var turn := asin(clampf(lerpf(-78.0, 6.0, i / maxf(shown - 1.0, 1.0)) / out, -0.9, 0.9))
		var pin := (SLICE + _ring_at(turn) * (b.x + b.y) / 2.0).round()
		var to := Vector2(338, r.position.y + 10)
		var mid := (pin + to) / 2.0 + Vector2(0, 5)
		var thread := PackedVector2Array([pin, pin.lerp(mid, 0.55) + Vector2(0, 1), mid, mid.lerp(to, 0.45) + Vector2(0, 1), to])
		Pixels.chain(c, thread, Pixels.DEEP, 1.0)
		Pixels.chain(c, thread, Pixels.GOLD if bright else Color("a08a7a"))
		Pixels.knot(c, pin, Pixels.GOLD if bright else Pixels.COPPER)
		Pixels.knot(c, to, Pixels.GOLD if bright else Pixels.COPPER)
		Pixels.text_from(c, 346, r.position.y + 7, _save_name(s[0]), Pixels.GOLD if bright else Pixels.BONE)
		var when := Worlds.ago(s[1])
		Pixels.text_from(c, 620 - Pixels.wide(when), r.position.y + 7, when, Pixels.SILK if bright else Pixels.DIM)
		Pixels.px(c, 346, r.position.y + 20, Pixels.EDGE, 274)
	if _saves.size() > LINES:
		Pixels.text(c, 480, 240, "%d - %d of %d" % [_first + 1, _first + shown, _saves.size()], Pixels.DIM)
	var s: Array = _saves[_picked]
	Pixels.text_from(c, 356, 266, _save_name(s[0]), Pixels.GOLD)
	Pixels.text_from(c, 356, 279, Worlds.day(s[1]), Pixels.SILK)
	if _note != "":
		_notes(c, 480, 291, 42)
	elif s[0] != Worlds.NOW:
		var why := Pixels.wrap("How the world is now stays here too, so you can undo it.", 42)
		for i in why.size():
			Pixels.text_from(c, 356, 291 + 10 * i, why[i], Pixels.DIM)
	_tag(c, 356, 314, 118, "Play" if s[0] == Worlds.NOW else "Go back to it", _open_picked.bind(s[0]))


func _draw_field(c: Control, y: float, label: String, text: String, on: bool, act: Callable) -> void:
	Pixels.text_from(c, 226, y, label, Pixels.SILK)
	c.draw_texture_rect_region(_picture("menu/tags"), Rect2(223, y + 11, 194, 23), Rect2(200 if on else 0, 26 * TAGS.size() * TAG_KINDS, 194, 23))
	Pixels.text_from(c, 234, y + 19, text, Pixels.GOLD if on else Pixels.BONE)
	if on and fmod(_blink, 1.0) < 0.6:
		Pixels.px(c, 234 + 6 * text.length(), y + 18, Pixels.GOLD, 1, 9)
	_hot.append([Rect2(224, y + 12, 192, 21), act])


func _draw_name(c: Control) -> void:
	var new := page == Page.NEW
	_put(c, "board_new" if new else "board_name", 200, 80)
	Pixels.text(c, 320, 97, "New world" if new else "Rename", Pixels.GOLD, 9)
	Pixels.rule(c, 240, 110, 160)
	_draw_field(c, 122, "Name", _name, not _on_seed, func(): _on_seed = false)
	var y := 178
	if new:
		_draw_field(c, 168, "Seed: same seed, same trees", _seed, _on_seed, func(): _on_seed = true)
		y = 224
	_tag(c, 224, y, 92, "Begin" if new else "Rename", _accept_name)
	_tag(c, 324, y, 92, "Back", back)
	_notes(c, 320, y + 50)


func _draw_drop(c: Control) -> void:
	_put(c, "board_drop", 176, 100)
	Pixels.text(c, 320, 117, "Delete this world?", Pixels.GOLD)
	Pixels.rule(c, 220, 130, 200)
	Pixels.text(c, 320, 141, _of["name"], Pixels.BONE)
	Pixels.text(c, 320, 154, "Played %s" % Worlds.long(_of["played"]), Pixels.SILK)
	var why := "All its saves go too, for good: there is no trash here." if _for_good else "All its saves go into the trash of your computer."
	var lines := Pixels.wrap(why, 40)
	for i in lines.size():
		Pixels.text(c, 320, 172 + 11 * i, lines[i], Pixels.SPARK if _for_good else Pixels.DIM)
	_tag(c, 197, 204, 118, "Keep it", back)
	_tag(c, 325, 204, 118, "For good" if _for_good else "Delete", _drop)
	_notes(c, 320, 250)
