class_name Living
extends Sheet
## The interface of the living tree: orbs, quick wells and a compass in the field, and the
## pouch, the grafting station and the loom when you open them. All of it is drawn at
## 640 x 360 and scaled up with hard pixels; pictures of items are finer.

enum Mode { FIELD, POUCH, GRAFTING, LOOM }

const PANE_R := 107.0
## The sockets of the wand, as the core numbers them.
const SOCKETS := ["Primary", "Secondary", "Continuous", "On hit"]
const FEEDS := {"ember_seed": "silk", "sap_heart": "moss", "quick_knot": "fibre", "clear_lens": "glowcap", "feather_stone": "piece_heartwood"}
const NEWS_S := 3.5

var world: Node
var camera: Camera3D
var mode := Mode.FIELD
## What `HyperWorld.living_info` said this frame.
var info := {}
var goods := {}
var recipes: Array = []

# the web: pockets on the Poincaré disk, and as they lie now
var _corners := PackedVector2Array()
var _middles := PackedVector2Array()
var _next := PackedInt32Array()
var _paths: Array[PackedVector2Array] = []
var _sides: Array = []
var _centers := PackedVector2Array()
var _radii := PackedFloat32Array()
var _laid := Vector3.INF
var _focus := Vector2.ZERO
var _flight: Tween
var _middle := Vector2(435, 150)
var _press := {}
var _carry := {}
var _solid: Array[Rect2] = []
var _masks := {}
const POUCH_FRAME := Rect2(13, 77, 232, 104)
const BUILD_FRAME := Rect2(13, 59, 232, 222)
const HINT := Rect2(312, 337, 244, 18)
const HOME := Rect2(92, 187, 74, 19)
const CENTRE := Rect2(14, 187, 74, 19)
const EAT := Rect2(14, 210, 74, 19)
const IN_BAR := Rect2(92, 210, 153, 19)
const CLOSE := Rect2(80, 13, 120, 19)
const BUILD := Rect2(80, 36, 120, 19)
const MASKS := {"bag": Vector2(267, 3), "dial": Vector2.ZERO, "bar": Vector2(0, 285)}
var _last_tap := [-1, 0]
var selected := 0
var _moving := -1
var _build := false
var _recipe := 0
var _socket := 1
# what came into the pouch lately: [id, how many, seconds left]
var _news: Array = []
var _had := {}
var _opened := false
var _age := 0.0


func _ready() -> void:
	_make_sheet(_draw_frames)
	goods = world.goods()
	recipes = world.recipes()
	var web: Dictionary = world.pockets()
	_corners = web["corners"]
	_middles = web["middles"]
	_next = web["next"]


func _process(delta: float) -> void:
	info = world.living_info()
	visible = not info.is_empty()
	if not visible:
		_put_back()
		return
	_age += delta
	if mode != Mode.FIELD and (info["health"] <= 0.0 or (mode == Mode.GRAFTING and info["station"] != "grafting") or (mode == Mode.LOOM and info["station"] != "loom")):
		go(Mode.FIELD)
	_check_source()
	if not _carry.is_empty():
		var offset := _over - _middle
		if offset.length() >= 0.8 * PANE_R and offset.length() <= 1.02 * PANE_R:
			_focus = project(offset.normalized() * 0.9 * delta, -_focus).limit_length(0.815)
	_count(delta)
	_redraw()


## Say what has come into the pouch.
func _count(delta: float) -> void:
	var have := {}
	for i in 33:
		var id := _id(i)
		if id != "":
			have[id] = have.get(id, 0) + _n(i)
	if not _had.is_empty() or _age > 1.0:
		for id in have:
			var more: int = have[id] - _had.get(id, 0)
			if more <= 0 or not goods.has(id):
				continue
			var known := _news.filter(func(n): return n[0] == id)
			if known.is_empty():
				_news.append([id, more, NEWS_S])
			else:
				known[0][1] += more
				known[0][2] = NEWS_S
	_had = have
	for n in _news:
		n[2] -= delta
	_news = _news.filter(func(n): return n[2] > 0.0)


# modes ---------------------------------------------------------------------------------


func is_open() -> bool:
	return mode != Mode.FIELD


func go(to: Mode) -> void:
	if to == mode:
		return
	mode = to
	_put_back()
	_last_tap = [-1, 0]
	if _flight:
		_flight.kill()
	_moving = -1
	_build = false
	_focus = Vector2.ZERO
	_middle = Vector2(320, 166) if to == Mode.LOOM else Vector2(435, 150)
	selected = _knot(_socket) if to == Mode.LOOM else 0
	mouse_filter = Control.MOUSE_FILTER_STOP if is_open() else Control.MOUSE_FILTER_IGNORE
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE if is_open() else Input.MOUSE_MODE_CAPTURED
	_opened = _opened or to == Mode.POUCH


## The keys that mean something here. True if this one did.
func key(event: InputEvent) -> bool:
	if info.is_empty() or info["health"] <= 0.0:
		return false
	if event is InputEventKey and event.physical_keycode == KEY_ESCAPE and is_open():
		if not _carry.is_empty():
			_put_back()
		else:
			go(Mode.FIELD)
	elif event.is_action("pouch"):
		go(Mode.FIELD if is_open() else Mode.POUCH)
	elif event.is_action("use"):
		if is_open():
			go(Mode.FIELD)
		elif info["station"] != "":
			go({"grafting": Mode.GRAFTING, "loom": Mode.LOOM}[info["station"]])
		else:
			world.pick_up_ahead()
	else:
		for i in 4:
			if not event.is_action("hand_%d" % (i + 1)):
				continue
			if mode == Mode.POUCH and _carry.is_empty() and _id(selected) != "":
				var to := 29 + i
				world.shift_pocket(selected, to, _n(selected))
				info = world.living_info()
				selected = to
			elif mode == Mode.FIELD:
				world.select_place(i)
			return true
		return false
	return true


# the web --------------------------------------------------------------------------------


## Move `z` as the disk moves when `f` comes into its middle: (z - f) / (1 - conj(f) z).
static func project(z: Vector2, f: Vector2) -> Vector2:
	var m := 1.0 - f.x * z.x - f.y * z.y
	var n := f.y * z.x - f.x * z.y
	return Vector2((z.x - f.x) * m + (z.y - f.y) * n, (z.y - f.y) * m - (z.x - f.x) * n) / (m * m + n * n)


## What has to be in the middle for `z` to be drawn at `t`.
static func focus_for(z: Vector2, t: Vector2) -> Vector2:
	var u := z.length_squared()
	var v := t.length_squared()
	return ((z * (1.0 - v) - t * (1.0 - u)) / (1.0 - u * v)).limit_length(0.815)


func _on_screen(z: Vector2) -> Vector2:
	return _middle + z * PANE_R


## The straight line of the hyperbolic plane between two points: part of a circle.
func _arc(a: Vector2, b: Vector2) -> PackedVector2Array:
	var q := 2.0 * a.cross(b)
	var out := PackedVector2Array()
	if absf(q) < 1e-6:
		return [_on_screen(a), _on_screen((a + b) / 2.0), _on_screen(b)]
	var u := 1.0 + a.length_squared()
	var v := 1.0 + b.length_squared()
	var m := Vector2(u * b.y - v * a.y, a.x * v - u * b.x) / q
	var r := sqrt(maxf(m.length_squared() - 1.0, 0.0))
	var from := (a - m).angle()
	var turn := angle_difference(from, (b - m).angle())
	for i in 7:
		out.append(_on_screen(m + Vector2.from_angle(from + turn * i / 6.0) * r))
	return out


func _lay() -> void:
	var now := Vector3(_focus.x, _focus.y, _middle.x)
	if now == _laid:
		return
	_laid = now
	_paths.clear()
	_sides.clear()
	_centers.resize(_middles.size())
	_radii.resize(_middles.size())
	for i in _middles.size():
		_centers[i] = _on_screen(project(_middles[i], _focus))
		var path := PackedVector2Array()
		var sides := []
		for k in 7:
			var a := project(_corners[7 * i + k], _focus)
			var b := project(_corners[7 * i + (k + 1) % 7], _focus)
			var side := _arc(a, b)
			sides.append(side)
			path.append_array(side.slice(0, side.size() - 1))
		_paths.append(path)
		_sides.append(sides)
		var r := INF
		for p in path:
			r = minf(r, p.distance_to(_centers[i]))
		_radii[i] = r


func _fly(to: Vector2) -> void:
	if _flight:
		_flight.kill()
	_flight = create_tween()
	_flight.tween_property(self, "_focus", to, 0.235).set_trans(Tween.TRANS_SINE)


## The pocket a socket of the wand is drawn in on the loom, around the wand in the middle.
func _knot(socket: int) -> int:
	return _next[[5, 1, 3, 0][socket]]


func _socket_at(cell: int) -> int:
	for s in 4:
		if _knot(s) == cell:
			return s
	return -1


# drawing ---------------------------------------------------------------------------------


func _shade() -> Color:
	return Color.TRANSPARENT if mode == Mode.FIELD else Color(0.03, 0.02, 0.04, 0.72 if mode != Mode.POUCH else 0.3)


func _item(id: String) -> String:
	if id in ["grafting", "loom", "ash_wand", "twig_wand"]:
		return "items/" + id
	return "items/" + goods[id]["model"] if goods.has(id) else ""


func _label(id: String) -> String:
	return goods[id]["label"] if goods.has(id) else id


func _id(cell: int) -> String:
	if cell < 0 or cell >= 33:
		return ""
	return info["bag"][cell] if cell < 29 else info["bar"][cell - 29]


func _n(cell: int) -> int:
	return info["bag_n"][cell] if cell < 29 else info["bar_n"][cell - 29]


func _well(i: int) -> Vector2:
	return Vector2(84.5 + 25.5 * i, 321)


func _edible(id: String) -> bool:
	return goods.has(id) and (goods[id]["health"] > 0.0 or goods[id]["mana"] > 0.0)


func _have(id: String) -> int:
	return _had.get(id, 0)


func _draw_frames(c: Control) -> void:
	_hot.clear()
	_solid.clear()
	_art.clear()
	if info.is_empty():
		return
	match mode:
		Mode.GRAFTING:
			_draw_grafting(c)
		Mode.LOOM:
			_draw_board(c)
			_draw_loom(c)
		_:
			if mode == Mode.POUCH:
				_draw_board(c)
			_draw_field(c)


func _draw_field(c: Control) -> void:
	if info["health"] <= 0.0:
		return
	c.draw_texture(_picture("dial"), Vector2.ZERO)
	_draw_needle(c)
	c.draw_texture(_picture("bar"), Vector2(0, 285))
	_draw_orb(c, "health", Vector2(26, 305), info["health"] / 100.0)
	_draw_orb(c, "mana", Vector2(180, 305), info["mana"] / maxf(1.0, info["most_mana"]))
	Pixels.text(c, 46, 321, "%d" % ceilf(info["health"]))
	Pixels.text(c, 200, 321, "%d" % info["mana"])
	for i in 4:
		var cell := 29 + i
		var id := _id(cell)
		var at := _well(i)
		var chosen: bool = info["place"] == i
		var well := Rect2(at.round() - Vector2(11, 11), Vector2(22, 22))
		if chosen:
			c.draw_texture(_picture("place"), Vector2(floorf(at.x) - 12 - (i % 2), 303))
		if _takes(cell) and _cell_at(_over) == cell:
			c.draw_rect(well.grow(-1.0), Color("405352"))
			c.draw_rect(well.grow(-1.0), Pixels.COOL, false, 1.0)
		elif mode == Mode.POUCH and selected == cell:
			c.draw_rect(well.grow(-1.0), Pixels.SILK, false, 1.0)
		if id != "":
			_icon(_item(id), at.x, at.y, 19 if id.ends_with("_wand") else 17, Color.WHITE if _left(cell) > 0 else Color(0.4, 0.35, 0.4))
			if _left(cell) > 1:
				Pixels.text(c, at.x + 7, at.y + 6, str(_left(cell)))
		Pixels.text(c, at.x, 334, str(i + 1), Pixels.GOLD if chosen else Pixels.SILK)
	var news := _news.slice(-5) if mode == Mode.FIELD else []
	for i in news.size():
		var n: Array = news[i]
		var y := (296.0 if info["station"] == "" and info["pick"] == "" and info["ride"] != "current" else 250.0) - 15.0 * i
		var col := Pixels.BONE
		col.a = clampf(n[2] * 2.0, 0.0, 1.0)
		_icon(_item(n[0]), 252, y + 3, 13, Color(1, 1, 1, col.a))
		Pixels.text_from(c, 264, y, "+%d %s" % [n[1], _label(n[0])], col)
	if info["notice"] != "":
		Pixels.text(c, 320, 74, info["notice"], Pixels.GOLD)
	if mode == Mode.POUCH:
		_draw_pouch(c)
		return
	if info["held"] in ["twig_wand", "ash_wand"]:
		_draw_sight(c)
	if info["station"] != "" or info["pick"] != "" or info["ride"] == "current":
		var what: String = info["pick"] if info["station"] == "" else "Grafting station" if info["station"] == "grafting" else "Spider loom"
		var label: String = "%s  %s" % [Controls.key("use"), what]
		if info["ride"] == "current":
			label = "%s  let go" % Controls.key("up")
		var w := Pixels.wide(label) + 24
		Pixels.box(c, Rect2(320 - w / 2, 258, w, 19))
		Pixels.text(c, 320, 264, label)
	elif not _opened and _age > 2.0 and _age < 60.0:
		var label := "%s cut   %s light   %s pouch" % [Controls.key("dig"), Controls.key("steady"), Controls.key("pouch")]
		var w := Pixels.wide(label) + 24
		Pixels.box(c, Rect2(434 - w / 2, 335, w, 19))
		Pixels.text(c, 434, 341, label, Pixels.SILK)


## The needle points home. Nothing is written beside it.
func _draw_needle(c: Control) -> void:
	var home: Vector3 = info["home"]
	var way := Vector2(home.x, home.z)
	if way.length() < 0.5:
		way = Vector2(0, 1)
	way = way.normalized()
	var side := way.orthogonal() * 3.0
	var at := Vector2(41, 41)
	for part in [[way * 13.0, Pixels.SPARK, Color("c9552c")], [way * -13.0, Color("1a1216"), Color("33242a")]]:
		c.draw_colored_polygon(PackedVector2Array([at + side, at + part[0], at]), part[1])
		c.draw_colored_polygon(PackedVector2Array([at - side, at + part[0], at]), part[2])
	Pixels.knot(c, at)


func _draw_orb(c: Control, what: String, at: Vector2, share: float) -> void:
	var high := roundf(37.0 * clampf(share, 0.0, 1.0))
	if share > 0.0:
		high = maxf(high, 2.0)
	var r := Rect2(0, 38 - high, 38, high)
	c.draw_texture_rect_region(_picture("orb_" + what), Rect2(at + r.position, r.size), r)
	c.draw_texture(_picture("orb_shine"), at)


## Where the wand points, and what it would cut.
func _draw_sight(c: Control) -> void:
	var sight: Vector2 = info["sight"]
	var half := tan(deg_to_rad(camera.fov) / 2.0)
	var wide := size.x / _scale()
	var at := (SIZE / 2.0 + Vector2(sight.x, -sight.y) * wide / 2.0 / half).round()
	at = at.clamp(Vector2(8, 8), SIZE - Vector2(8, 8))
	var on: bool = info["target"]
	var off := 7 if on else 5
	for d in [Vector2(0, 1), Vector2(0, -1), Vector2(1, 0), Vector2(-1, 0)]:
		var p: Vector2 = at + d * off
		Pixels.px(c, p.x, p.y + 1, Pixels.DEEP)
		Pixels.px(c, p.x, p.y, Pixels.GOLD if on else Pixels.BONE)
		if on:
			Pixels.px(c, p.x + d.y, p.y + d.x, Pixels.GOLD)
			Pixels.px(c, p.x - d.y, p.y - d.x, Pixels.GOLD)
	Pixels.px(c, at.x, at.y + 1, Pixels.DEEP)
	Pixels.px(c, at.x, at.y, Pixels.SPARK if on else Pixels.GOLD)
	if info["target_name"] != "":
		Pixels.text(c, at.x, at.y + 14, info["target_name"], Pixels.SILK)


## The pouch or the loom, and the web of pockets in it.
func _draw_board(c: Control) -> void:
	var loom := mode == Mode.LOOM
	_lay()
	c.draw_texture(_picture("loom" if loom else "bag"), Vector2(149, 3) if loom else Vector2(267, 3))
	c.draw_circle(_middle, PANE_R, Color("170f14"))
	_draw_threads(c, loom)
	var near := _next.slice(7 * selected, 7 * selected + 7) if selected < 29 else PackedInt32Array()
	var fed := _feeding(selected)
	var target := -1 if _carry.is_empty() else _cell_at(_over)
	if not _takes(target):
		target = -1
	for i in _paths.size():
		if _radii[i] < 1.0:
			continue
		var full := _id(i) != "" if not loom else i == 0 or _socket_at(i) >= 0
		var col := Color("1c1219")
		if _moving == i or target == i:
			col = Color("405352")
		elif i == selected:
			col = Color("63321e")
		elif i in fed:
			col = Color("2f4a44")
		elif near.has(i) and not loom:
			col = Color("452322")
		elif full:
			col = Color("382329") if loom else Color("2a181c")
		Pixels.fill(c, _paths[i], col)
	for i in _paths.size():
		for k in 7:
			var n := _next[7 * i + k]
			if n >= 0 and n < i:
				continue
			Pixels.chain(c, _sides[i][k], Pixels.DEEP, 1.0)
			Pixels.chain(c, _sides[i][k], Color("caa785") if loom else Color("a57557"))
	for i in _paths.size():
		if _radii[i] > 8.0:
			for k in 7:
				Pixels.knot(c, _sides[i][k][0])
	if selected < 29:
		for k in 7:
			Pixels.chain(c, _sides[selected][k], Pixels.COPPER, -1.0)
			Pixels.chain(c, _sides[selected][k], Pixels.GOLD)
	if target >= 0 and target < 29:
		for side in _sides[target]:
			Pixels.chain(c, side, Pixels.COOL)
	if loom:
		_draw_knots(c)
	else:
		_draw_pockets(c)


## Threads from the web's free corners to the rim, crossed by others like a spider's.
func _draw_threads(c: Control, loom: bool) -> void:
	var free := PackedFloat32Array()
	for i in _paths.size():
		for k in 7:
			if _next[7 * i + k] < 0:
				free.append((_sides[i][k][0] - _middle).angle())
	free.sort()
	var under := Color("493537") if loom else Color("39222a")
	for i in free.size():
		var a := free[i]
		var b := free[i + 1] if i + 1 < free.size() else free[0] + TAU
		if b - a < 0.025:
			continue
		var out := Vector2.from_angle(a)
		Pixels.chain(c, [_middle + out * PANE_R, _middle + out * 8.0], Color("462e2a"))
		for h: float in [104, 98, 90, 77, 64, 50, 35]:
			var mid := Vector2.from_angle((a + b) / 2.0) * (h - minf(6.0, (b - a) * 23.0))
			Pixels.chain(c, [_middle + out * h, _middle + mid, _middle + Vector2.from_angle(b) * h], Color("664940") if h > 92 else under)
	if not loom:
		return
	for pin: Vector2 in [Vector2(320, 34), Vector2(417, 77), Vector2(437, 184), Vector2(411, 265), Vector2(227, 265), Vector2(205, 184), Vector2(222, 77)]:
		var a := (pin - _middle).angle()
		for j in range(-2, 3):
			var p := _middle + Vector2.from_angle(a + j * 0.068) * 99.0
			Pixels.chain(c, [pin, p], Color("ffe9b2") if j == 0 else Color("ae8567"))
			Pixels.knot(c, p.round())


## The neighbours that feed the charm in a pocket.
func _feeding(cell: int) -> Array:
	var out := []
	var fed: PackedInt32Array = info["fed"]
	for i in range(0, fed.size(), 2):
		if fed[i] == cell:
			out.append(fed[i + 1])
	return out if mode == Mode.POUCH else []


func _draw_pockets(c: Control) -> void:
	for i in _centers.size():
		var at := _centers[i]
		var r := _radii[i]
		var id := _id(i)
		if id == "":
			if r > 3.0:
				Pixels.px(c, at.x - 1, at.y, Color("916b51"), 3)
				Pixels.px(c, at.x, at.y - 1, Color("916b51"), 1, 3)
			continue
		if r < 2.1:
			Pixels.px(c, at.x, at.y, Pixels.COPPER)
			continue
		_icon(_item(id), at.x, at.y, maxf(3.0, r * 1.42), Color.WHITE if _left(i) > 0 else Color(0.4, 0.35, 0.4))
		# a charm at work has a bright thread in its pocket's corners
		if info["works"][i] and r > 7.0:
			for k in 7:
				var p: Vector2 = at + (_sides[i][k][0] - at) * 0.82
				Pixels.px(c, p.x, p.y, Pixels.COOL)
		if r >= 13.0 and _left(i) > 1:
			var n := str(_left(i))
			_notes.append([at + Vector2(0.64, 0.53) * r, n])


# numbers that go over the pictures
var _notes: Array = []


func _draw_pouch(c: Control) -> void:
	_pouch_panels()
	_button(c, CLOSE, "%s  Close pouch" % Controls.key("pouch"), func(): go(Mode.FIELD))
	_button(c, BUILD, "Look inside" if _build else "Build or craft", func(): _build = not _build, _build)
	if _build:
		_draw_building(c)
	else:
		_draw_pocket(c)
	Pixels.box(c, HINT)
	var hint := "Drag items or the web / Shift: half"
	if not _carry.is_empty():
		hint = "Drop" if _over_world(_over) else "Wheel: how many / Esc: put back"
	Pixels.text(c, 434, 343, hint, Pixels.SILK if _carry.is_empty() else Pixels.COOL)
	if not _carry.is_empty():
		_icon(_item(_carry["id"]), _over.x, _over.y, 21)
		var count := str(_carry["n"])
		_notes.append([_over + Vector2(13 + Pixels.wide(count) / 2.0, 6), count])
	for n in _notes:
		var w := Pixels.wide(n[1])
		Pixels.px(c, n[0].x - w / 2.0 - 1, n[0].y - 4, Pixels.INK, w + 2, 9)
		Pixels.text(c, n[0].x, n[0].y - 3, n[1])
	_notes.clear()


func _draw_pocket(c: Control) -> void:
	Pixels.frame(c, POUCH_FRAME)
	Pixels.text_from(c, 27, 87, "Pouch", Pixels.GOLD, 9)
	var used := (info["bag"] as PackedStringArray).size() - (info["bag"] as PackedStringArray).count("")
	Pixels.text(c, 205, 87, "%d / %d" % [used, info["bag"].size()], Pixels.DIM)
	Pixels.rule(c, 26, 99, 206)
	Pixels.box(c, Rect2(24, 106, 49, 49))
	var id := _id(selected)
	if id == "":
		Pixels.text(c, 156, 127, "Empty pocket", Pixels.DIM)
	else:
		_icon(_item(id), 48.5, 130.5, 42)
		var n := _n(selected)
		Pixels.text(c, 156, 107, _label(id) + (" x%d" % n if n > 1 else ""), Pixels.GOLD)
		var y := 121
		for line in Pixels.wrap(_about(id), 25):
			Pixels.text(c, 156, y, line)
			y += 10
		var last := _status(id)
		Pixels.text(c, 130, 165, last[0], last[1])
	if selected < 29:
		_button(c, CENTRE, "Centre", func(): _fly(_middles[selected]))
	_button(c, HOME, "Home", func(): _fly(Vector2.ZERO))
	if id != "":
		Pixels.box(c, IN_BAR)
		Pixels.text(c, IN_BAR.get_center().x, 216, "1-4: to the hotbar", Pixels.SILK)
	if _edible(id):
		_button(c, EAT, "Eat" if goods[id]["health"] > 0.0 else "Drink", func(): world.eat_pocket(selected))


func _about(id: String) -> String:
	return goods[id]["about"] if goods.has(id) else ""


## The last line about an item: what it gives, or whether it works.
func _status(id: String) -> Array:
	if _edible(id):
		var gives := PackedStringArray()
		if goods[id]["health"] > 0.0:
			gives.append("+%d health" % goods[id]["health"])
		if goods[id]["mana"] > 0.0:
			gives.append("+%d mana" % goods[id]["mana"])
		return ["  ".join(gives), Pixels.COOL]
	if FEEDS.has(id) and selected < 29:
		var n := _feeding(selected).size()
		return ["Works alone" if n == 0 else "Fed by %d next to it" % n, Pixels.COOL if n else Pixels.SILK]
	if goods.has(id) and goods[id]["fits"].has(1):
		return ["Goes into a wand at a station", Pixels.DIM]
	return ["", Pixels.DIM]


func _hand_recipes() -> Array:
	return recipes.filter(func(r): return r["hand"])


func _draw_building(c: Control) -> void:
	Pixels.frame(c, BUILD_FRAME)
	Pixels.text_from(c, 27, 69, "Build or craft", Pixels.GOLD, 9)
	Pixels.rule(c, 26, 81, 206)
	var y := 89
	for r in _hand_recipes():
		_icon(_item(r["makes"]), 42, y + 13, 30)
		Pixels.text_from(c, 66, y, r["label"], Pixels.GOLD)
		_draw_needs(c, r, Vector2(66, y + 14), 4, 42)
		var can := _can(r)
		var label := "Make it" if r["makes"] == "twig_wand" else "Build it here"
		_button(c, Rect2(24, y + 31, 210, 19), label if can else "Something is missing", func(): _craft(r["makes"]), can)
		y += 62


## What it takes, and how much of that you have.
func _draw_needs(c: Control, r: Dictionary, at: Vector2, columns: int, wide: int) -> void:
	for i in r["needs"].size():
		var id: String = r["needs"][i]
		var need: int = r["n"][i]
		var p := at + Vector2(i % columns * wide, i / columns * 14)
		_icon(_item(id), p.x + 5, p.y + 4, 13)
		var enough := _have(id) >= need
		Pixels.text_from(c, p.x + 15, p.y, "%d/%d" % [mini(_have(id), 99), need], Pixels.COOL if enough else Pixels.SPARK)


func _can(r: Dictionary) -> bool:
	for i in r["needs"].size():
		if _have(r["needs"][i]) < r["n"][i]:
			return false
	return r["makes"] != "ash_wand" or _have("twig_wand") > 0


func _craft(what: String) -> void:
	if world.craft(what) and mode == Mode.POUCH:
		go(Mode.FIELD)


# stations -----------------------------------------------------------------------------------


## Where grafts lie in the pouch: [pocket, id], one of each kind.
func _grafts() -> Array:
	var out := []
	var seen := []
	for i in 33:
		var id := _id(i)
		if goods.has(id) and goods[id]["fits"].has(1) and id not in seen:
			seen.append(id)
			out.append([i, id])
	return out


func _draw_grafting(c: Control) -> void:
	var all := recipes.filter(func(r): return not r["hand"])
	_recipe = mini(_recipe, all.size() - 1)
	Pixels.frame(c, Rect2(10, 10, 152, 312))
	Pixels.text(c, 86, 19, "Grafting", Pixels.GOLD, 8)
	Pixels.rule(c, 20, 31, 132)
	for i in all.size():
		var r: Dictionary = all[i]
		var at := Rect2(16, 34 + 19 * i, 140, 18)
		if i == _recipe:
			Pixels.box(c, at, true)
		var col := Pixels.GOLD if i == _recipe else Pixels.BONE if _can(r) else Pixels.DIM.darkened(0.25)
		_icon(_item(r["makes"]), 30, at.position.y + 9, 17, Color.WHITE if _can(r) or i == _recipe else Color(0.55, 0.5, 0.55))
		Pixels.text_from(c, 45, at.position.y + 6, r["label"], col)
		_hot.append([at, func(): _recipe = i])
	c.draw_texture_rect(_picture("grafting"), Rect2(174, 0, 300, 300), false)
	var r: Dictionary = all[_recipe]
	var makes: String = r["makes"]
	Pixels.frame(c, Rect2(486, 10, 144, 196))
	Pixels.text(c, 558, 19, r["label"], Pixels.GOLD, 7)
	Pixels.rule(c, 496, 31, 124)
	_icon(_item(makes), 558, 56, 40)
	var y := 82
	for line in Pixels.wrap(_about(makes), 21):
		Pixels.text(c, 558, y, line)
		y += 10
	_draw_needs(c, r, Vector2(502, 122), 2, 60)
	var can := _can(r)
	var word := "You need a twig wand" if makes == "ash_wand" and _have("twig_wand") == 0 else "Make it" if can else "Something is missing"
	_button(c, Rect2(494, 178, 128, 19), word, func(): _craft(makes), can)
	# the wand, with the one socket this station opens
	Pixels.frame(c, Rect2(486, 214, 144, 108))
	_icon(_item(info["wand"]), 504, 231, 24)
	Pixels.text(c, 570, 224, _label(info["wand"]) if info["wand"] != "" else "No wand", Pixels.GOLD)
	Pixels.text(c, 570, 235, "Pick a graft" if (info["wand"] == "ash_wand") else "Takes no grafts", Pixels.DIM)
	for s in 3:
		var at := Rect2(494, 247 + 23 * s, 128, 21)
		var id: String = info["sockets"][s]
		var open: bool = s == 1 and (info["wand"] == "ash_wand")
		if open:
			Pixels.box(c, at, true)
			if id != "":
				_hot.append([at, func(): world.ungraft(1)])
		if id != "":
			_icon(_item(id), 506, at.position.y + 10.5, 17)
		Pixels.text_from(c, 519, at.position.y + 7, _label(id) if id != "" else "Empty", Pixels.GOLD if open else Pixels.SILK)
		Pixels.text_from(c, 604, at.position.y + 7, _short(["dig", "fill", "steady"][s]), Pixels.DIM)
	var grafts := _grafts()
	Pixels.box(c, Rect2(174, 296, 300, 26))
	if grafts.is_empty():
		Pixels.text(c, 324, 306, "No grafts in the pouch", Pixels.DIM)
	for i in grafts.size():
		var g: Array = grafts[i]
		var at := Rect2(182 + 36 * i, 298, 34, 22)
		if at.has_point(_over):
			Pixels.box(c, at, true)
			Pixels.text(c, 324, 284, "Graft %s" % _label(g[1]), Pixels.GOLD)
		_icon(_item(g[1]), at.get_center().x, at.get_center().y, 20)
		_hot.append([at, func(): world.graft(1, g[0])])
	if info["notice"] != "":
		Pixels.text(c, 324, 14, info["notice"], Pixels.GOLD)
	_button(c, Rect2(244, 332, 160, 19), "%s  Leave" % Controls.key("use"), func(): go(Mode.FIELD))


## A key's name when there is room for a few letters only.
func _short(action: String) -> String:
	return Controls.key(action).get_slice(" ", 0).left(3)


## The four sockets where they always are: the wand's pulse goes out from its middle.
func _draw_knots(c: Control) -> void:
	for way in [[0, 0], [0, 1], [0, 2], [1, 3], [2, 3]]:
		# from the middle to three sockets, and from the first two to what a hit sets off
		var from := 0 if way[1] < 3 else _knot(way[0] - 1)
		var to := _knot(way[1])
		var col := Color("ffa44e") if way[1] < 2 else Pixels.COOL
		var a := _centers[from]
		var b := _centers[to]
		var d := (b - a).normalized()
		var p := a + d * _radii[from] * 0.66
		var q := b - d * _radii[to] * 0.72
		if (q - p).dot(d) < 3.0:
			continue
		Pixels.chain(c, [p, q], Pixels.DEEP, 1.0)
		Pixels.chain(c, [p, q], col)
		var s := d.orthogonal() * 3.0
		var mid := (p + q) / 2.0
		c.draw_colored_polygon(PackedVector2Array([mid + d * 4.0, mid - d * 2.0 + s, mid - d * 2.0 - s]), col)
	for i in _centers.size():
		var s := _socket_at(i)
		var at := _centers[i]
		var id: String = info["wand"] if i == 0 else info["sockets"][s] if s >= 0 else ""
		if id == "":
			if _radii[i] > 3.0:
				var col := Pixels.GOLD if s >= 0 else Color("6b4c3c")
				Pixels.px(c, at.x - 1, at.y, col, 3)
				Pixels.px(c, at.x, at.y - 1, col, 1, 3)
			continue
		if _radii[i] > 2.0:
			_icon(_item(id), at.x, at.y, _radii[i] * 1.25)


func _draw_loom(c: Control) -> void:
	Pixels.frame(c, Rect2(10, 12, 134, 279))
	Pixels.text(c, 77, 23, "Spider loom", Pixels.GOLD, 8)
	Pixels.rule(c, 20, 36, 114)
	_icon(_item(info["wand"]), 34, 57, 31)
	Pixels.text(c, 94, 49, _label(info["wand"]) if info["wand"] != "" else "No wand")
	Pixels.text(c, 94, 62, "Docked" if (info["wand"] == "ash_wand") else "Cannot be woven", Pixels.COOL if (info["wand"] == "ash_wand") else Pixels.SPARK)
	Pixels.rule(c, 20, 77, 114)
	Pixels.text(c, 77, 86, "Pick a graft" if (info["wand"] == "ash_wand") else "Make an ash wand", Pixels.DIM)
	var grafts := _grafts()
	for i in mini(grafts.size(), 7):
		var g: Array = grafts[i]
		var fits: bool = goods[g[1]]["fits"][_socket] == 1
		var at := Rect2(18, 100 + 26 * i, 118, 24)
		if at.has_point(_over) and fits:
			Pixels.box(c, at, true)
		else:
			Pixels.px(c, 23, at.end.y, Pixels.EDGE, 109)
		_icon(_item(g[1]), 35, at.get_center().y, 21, Color.WHITE if fits else Color(0.5, 0.45, 0.5))
		Pixels.text(c, 88, at.position.y + 9, _label(g[1]), Pixels.BONE if fits else Pixels.DIM.darkened(0.3))
		_hot.append([at, func(): world.graft(_socket, g[0])])
	if grafts.is_empty():
		Pixels.text(c, 77, 150, "None in", Pixels.DIM)
		Pixels.text(c, 77, 161, "the pouch", Pixels.DIM)
	_button(c, Rect2(10, 301, 134, 19), "%s  Leave loom" % Controls.key("use"), func(): go(Mode.FIELD))
	_button(c, Rect2(10, 324, 134, 19), "Home", func(): _fly(Vector2.ZERO))
	var id: String = info["sockets"][_socket]
	Pixels.frame(c, Rect2(496, 12, 134, 116))
	Pixels.text(c, 563, 23, SOCKETS[_socket], Pixels.GOLD, 8)
	Pixels.rule(c, 506, 36, 114)
	if id == "":
		Pixels.text(c, 563, 60, "+", Pixels.DIM)
		Pixels.text(c, 563, 82, "Empty knot", Pixels.DIM)
	else:
		_icon(_item(id), 563, 57, 33)
		Pixels.text(c, 563, 79, _label(id), Pixels.GOLD, 7)
		var y := 92
		for line in Pixels.wrap(_about(id).trim_prefix("Graft. "), 20):
			Pixels.text(c, 563, y, line)
			y += 10
	_button(c, Rect2(496, 134, 134, 19), "Take it out" if id != "" else "Nothing in it", func(): world.ungraft(_socket))
	Pixels.frame(c, Rect2(496, 160, 134, 126))
	Pixels.text(c, 563, 171, "What it does", Pixels.GOLD, 7)
	var y := 188
	for s in 3:
		var spell: String = info["sockets"][s]
		var col := Pixels.SILK if s < 2 else Pixels.COOL
		_trace(c, y, _short(["dig", "fill", "steady"][s]), spell, col)
		y += 17
		if s < 2 and spell in ["graft_bolt"] and info["sockets"][3] != "":
			_trace(c, y, " >", info["sockets"][3], Pixels.COOL)
			y += 17
	_button(c, Rect2(496, 292, 134, 19), "Clear choice" if _moving >= 0 else "Swap with", func(): _moving = -1 if _moving >= 0 else selected, _moving >= 0)
	Pixels.box(c, Rect2(179, 337, 282, 18))
	Pixels.text(c, 320, 343, info["notice"] if info["notice"] != "" else "Pick the other knot" if _moving >= 0 else "Drag to pan / Pick a knot and a graft", Pixels.GOLD if info["notice"] != "" else Pixels.SILK)


func _trace(c: Control, y: float, key: String, spell: String, col: Color) -> void:
	Pixels.text_from(c, 506, y, key, Pixels.DIM)
	if spell != "":
		_icon(_item(spell), 536, y + 3, 14)
	Pixels.text_from(c, 547, y, _label(spell) if spell != "" else "-", col)


# the mouse ------------------------------------------------------------------------------------


func _cell_at(at: Vector2) -> int:
	if mode == Mode.POUCH:
		for i in 4:
			if at.distance_to(_well(i)) <= 11.0:
				return 29 + i
	if at.distance_to(_middle) <= PANE_R:
		_lay()
		for i in _paths.size():
			if Geometry2D.is_point_in_polygon(at, _paths[i]):
				return i
	return -1


func _put_back() -> void:
	_carry.clear()
	_press.clear()


func _notification(what: int) -> void:
	if what == NOTIFICATION_APPLICATION_FOCUS_OUT:
		_put_back()


func _check_source() -> void:
	if _carry.is_empty():
		return
	var cell: int = _carry["cell"]
	if _id(cell) != _carry["id"] or _n(cell) <= 0:
		_put_back()
	else:
		_carry["n"] = mini(_carry["n"], _n(cell))


func _takes(cell: int) -> bool:
	if _carry.is_empty() or cell < 0 or cell == _carry["cell"]:
		return false
	var id := _id(cell)
	if id == "":
		return true
	if id == _carry["id"] and not id.ends_with("_wand"):
		return _n(cell) < goods.get(id, {}).get("most", 0)
	return _n(_carry["cell"]) == _carry["n"]


func _left(cell: int) -> int:
	return _n(cell) - (_carry["n"] if _carry.get("cell", -1) == cell else 0)


func _pouch_panels() -> void:
	_solid.assign([HINT, CLOSE, BUILD, BUILD_FRAME if _build else POUCH_FRAME])
	if not _build:
		_solid.append(HOME)
		if selected < 29:
			_solid.append(CENTRE)
		if _edible(_id(selected)):
			_solid.append(EAT)
		if _id(selected) != "":
			_solid.append(IN_BAR)
	if info["notice"] != "":
		var width := Pixels.wide(info["notice"])
		_solid.append(Rect2(318 - width / 2.0, 72, width + 4, 11))


func _over_world(at: Vector2) -> bool:
	if mode != Mode.POUCH or not Rect2(Vector2.ZERO, size).has_point(_corner() + at * _scale()):
		return false
	if at.distance_to(_middle) <= PANE_R or _cell_at(at) >= 0:
		return false
	for rect in _solid:
		if rect.has_point(at):
			return false
	for button in _hot:
		if button[0].has_point(at):
			return false
	for name in MASKS:
		if not _masks.has(name):
			_masks[name] = _picture(name).get_image()
		var mask: Image = _masks[name]
		var pixel := Vector2i((at - MASKS[name]).floor())
		if Rect2i(Vector2i.ZERO, mask.get_size()).has_point(pixel) and mask.get_pixelv(pixel).a > 0.5:
			return false
	return true


func _let_go(at: Vector2) -> void:
	info = world.living_info()
	_check_source()
	if not _carry.is_empty():
		var to := _cell_at(at)
		if _takes(to):
			world.shift_pocket(_carry["cell"], to, _carry["n"])
			selected = to
		elif to < 0 and _over_world(at):
			world.drop_pocket(_carry["cell"], _carry["n"])
		info = world.living_info()
	_put_back()


func _motion(at: Vector2) -> void:
	if _press.is_empty() or not _carry.is_empty():
		return
	if not _press["moved"]:
		if at.distance_to(_press["from"]) <= 2.5:
			return
		_press["moved"] = true
		_last_tap = [-1, 0]
		var cell: int = _press["cell"]
		if mode == Mode.POUCH and _press["button"] == MOUSE_BUTTON_LEFT and _press["id"] != "":
			if _id(cell) != _press["id"]:
				_put_back()
				return
			selected = cell
			var n := _n(cell)
			_carry = {"kind": "pocket", "cell": cell, "id": _id(cell), "n": ceili(n / 2.0) if _press["half"] else n}
			_pouch_panels()
			return
	if _press["cell"] < 29:
		var z := ((at - _middle) / PANE_R).limit_length(0.965)
		_focus = focus_for(_press["anchor"], z)


func pick(cell: int) -> void:
	if mode == Mode.LOOM:
		var s := _socket_at(cell)
		if s < 0:
			return
		if _moving >= 0:
			world.swap_sockets(_socket_at(_moving), s)
			_moving = -1
		_socket = s
	selected = cell


func _gui_input(event: InputEvent) -> void:
	if not is_open() or not (event is InputEventMouse):
		return
	accept_event()
	var at: Vector2 = _on_sheet(event.position)
	_over = at
	if event is InputEventMouseMotion:
		_motion(at)
		return
	if not event is InputEventMouseButton:
		return
	var button: int = event.button_index
	if event.pressed and not _carry.is_empty() and button in [MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN]:
		var step := 1 if button == MOUSE_BUTTON_WHEEL_UP else -1
		_carry["n"] = clampi(_carry["n"] + step, 1, _n(_carry["cell"]))
		return
	if button not in [MOUSE_BUTTON_LEFT, MOUSE_BUTTON_RIGHT]:
		return
	if event.pressed:
		if not _press.is_empty():
			return
		if button == MOUSE_BUTTON_LEFT:
			for h in _hot:
				if h[0].has_point(at):
					h[1].call()
					return
		if mode not in [Mode.POUCH, Mode.LOOM]:
			return
		var cell := _cell_at(at)
		if cell < 0 and at.distance_to(_middle) > PANE_R * 1.02:
			return
		if button == MOUSE_BUTTON_RIGHT and (cell >= 29 or mode == Mode.LOOM):
			return
		if _flight:
			_flight.kill()
		var z := ((at - _middle) / PANE_R).limit_length(0.965)
		_press = {"from": at, "cell": cell, "id": _id(cell), "button": button, "half": event.shift_pressed, "anchor": project(z, -_focus), "moved": false}
	elif button == _press.get("button"):
		_motion(at)
		if not _carry.is_empty():
			_let_go(at)
			return
		var cell: int = _press.get("cell", -1)
		var click: bool = not _press.get("moved", true) and button == MOUSE_BUTTON_LEFT
		_put_back()
		if click and cell >= 0:
			pick(cell)
			var now := Time.get_ticks_msec()
			if cell < 29 and _last_tap[0] == cell and now - _last_tap[1] < 370:
				_fly(_middles[cell])
			_last_tap = [cell, now]
