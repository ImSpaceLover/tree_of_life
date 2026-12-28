class_name Living
extends Control
## The interface of the living tree: orbs, quick wells and a compass in the field, and the
## pouch, the grafting station and the loom when you open them. All of it is drawn at
## 640 x 360 and scaled up with hard pixels; pictures of items are finer.

enum Mode { FIELD, POUCH, GRAFTING, LOOM }

const SIZE := Vector2(640, 360)
const ART := "res://ui/art/"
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

var _frames: Control
var _pictures := {}
var _hot: Array = []
var _over := Vector2(-1, -1)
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
var _drag := {}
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


class Layer:
	extends Control
	var drawn: Callable

	func _draw() -> void:
		drawn.call(self)


func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	var port := SubViewport.new()
	port.size = SIZE
	port.transparent_bg = true
	port.disable_3d = true
	port.canvas_item_default_texture_filter = Viewport.DEFAULT_CANVAS_ITEM_TEXTURE_FILTER_NEAREST
	port.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(port)
	_frames = Layer.new()
	_frames.drawn = _draw_frames
	_frames.size = SIZE
	port.add_child(_frames)
	texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	set_meta("port", port)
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
		return
	_age += delta
	if mode != Mode.FIELD and (info["health"] <= 0.0 or (mode == Mode.GRAFTING and info["station"] != "grafting") or (mode == Mode.LOOM and info["station"] != "loom")):
		go(Mode.FIELD)
	_count(delta)
	_frames.queue_redraw()
	queue_redraw()


## Say what has come into the pouch.
func _count(delta: float) -> void:
	var have := {}
	for i in info["bag"].size():
		if info["bag"][i] != "":
			have[info["bag"][i]] = have.get(info["bag"][i], 0) + info["bag_n"][i]
	if not _had.is_empty() or _age > 1.0:
		for id in have:
			var more: int = have[id] - _had.get(id, 0)
			if more <= 0 or not goods.has(id):
				continue
			_keep_at_hand(id)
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


## The first of each thing to eat or drink goes to a free key.
func _keep_at_hand(id: String) -> void:
	if _had.has(id) or not _edible(id) or id in info["quick"]:
		return
	for j in 3:
		if info["quick"][j] == "":
			world.set_quick(j, info["bag"].find(id))
			info["quick"][j] = id
			return


# modes ---------------------------------------------------------------------------------


func is_open() -> bool:
	return mode != Mode.FIELD


func go(to: Mode) -> void:
	if to == mode:
		return
	mode = to
	_drag = {}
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
		go(Mode.FIELD)
	elif event.is_action("pouch"):
		go(Mode.FIELD if is_open() else Mode.POUCH)
	elif event.is_action("use") and (is_open() or info["station"] != ""):
		go(Mode.FIELD if is_open() else {"grafting": Mode.GRAFTING, "loom": Mode.LOOM}[info["station"]])
	elif event.is_action("hand_2") or event.is_action("hand_3") or event.is_action("hand_4"):
		var place := 0 if event.is_action("hand_2") else 1 if event.is_action("hand_3") else 2
		if mode == Mode.POUCH and _edible(_id(selected)):
			world.set_quick(place, selected)
		elif not is_open():
			world.eat(place)
	else:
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


func _picture(name: String) -> Texture2D:
	if not _pictures.has(name):
		var path := ART + name + ".png"
		_pictures[name] = load(path) if ResourceLoader.exists(path) else null
	return _pictures[name]


func _scale() -> float:
	return minf(size.x / SIZE.x, size.y / SIZE.y)


func _corner() -> Vector2:
	return ((size - SIZE * _scale()) / 2.0).round()


# pictures of items, waiting for the finer layer: [name, middle, width, colour]
var _art: Array = []


func _icon(name: String, x: float, y: float, w: float, col := Color.WHITE) -> void:
	_art.append([name, Vector2(x, y), w, col])


func _draw() -> void:
	var k := _scale()
	var o := _corner()
	if mode != Mode.FIELD:
		draw_rect(Rect2(Vector2.ZERO, size), Color(0.03, 0.02, 0.04, 0.72 if mode != Mode.POUCH else 0.3))
	draw_texture_rect((get_meta("port") as SubViewport).get_texture(), Rect2(o, SIZE * k), false)
	for a in _art:
		var pic := _picture(a[0])
		if pic:
			var w: float = maxf(roundf(a[2] * k), 1.0)
			draw_texture_rect(pic, Rect2((o + a[1] * k - Vector2(w, w) / 2.0).round(), Vector2(w, w)), false, a[3])


func _item(id: String) -> String:
	if id in ["grafting", "loom", "ash_wand", "twig_wand"]:
		return "items/" + id
	return "items/" + goods[id]["model"] if goods.has(id) else ""


func _label(id: String) -> String:
	return goods[id]["label"] if goods.has(id) else id


func _id(cell: int) -> String:
	return info["bag"][cell] if cell >= 0 and cell < info["bag"].size() else ""


func _edible(id: String) -> bool:
	return goods.has(id) and (goods[id]["health"] > 0.0 or goods[id]["mana"] > 0.0)


func _have(id: String) -> int:
	return _had.get(id, 0)


func _button(c: Control, r: Rect2, label: String, act: Callable, active := false) -> void:
	var over := r.has_point(_over)
	Pixels.box(c, r, active)
	Pixels.text(c, r.get_center().x, r.position.y + floorf((r.size.y - 7) / 2), label, Pixels.GOLD if active or over else Pixels.BONE)
	_hot.append([r, act])


func _draw_frames(c: Control) -> void:
	_hot.clear()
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
	_draw_orb(c, "mana", Vector2(180, 305), info["mana"] / info["most_mana"])
	Pixels.text(c, 46, 321, "%d" % ceilf(info["health"]))
	Pixels.text(c, 200, 321, "%d" % info["mana"])
	_icon(_item("ash_wand" if info["ash"] else "twig_wand"), 84.5, 321, 19)
	Pixels.text(c, 85, 334, "1", Pixels.GOLD)
	for j in 3:
		var id: String = info["quick"][j]
		var x := 84.5 + 25.5 * (j + 1)
		if id != "":
			var none: bool = info["quick_n"][j] == 0
			_icon(_item(id), x, 321, 17, Color(0.4, 0.35, 0.4) if none else Color.WHITE)
		Pixels.text(c, x, 334, str(j + 2), Pixels.SILK)
	var news := _news.slice(-5) if mode == Mode.FIELD else []
	for i in news.size():
		var n: Array = news[i]
		var y := (296.0 if info["station"] == "" and info["ride"] != "current" else 250.0) - 15.0 * i
		var col := Pixels.BONE
		col.a = clampf(n[2] * 2.0, 0.0, 1.0)
		_icon(_item(n[0]), 252, y + 3, 13, Color(1, 1, 1, col.a))
		Pixels.text_from(c, 264, y, "+%d %s" % [n[1], _label(n[0])], col)
	if info["notice"] != "":
		Pixels.text(c, 320, 74, info["notice"], Pixels.GOLD)
	if mode == Mode.POUCH:
		_draw_pouch(c)
		return
	_draw_sight(c)
	if info["station"] != "" or info["ride"] == "current":
		var what := "Grafting station" if info["station"] == "grafting" else "Spider loom"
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
	var near := _next.slice(7 * selected, 7 * selected + 7)
	var fed := _feeding(selected)
	for i in _paths.size():
		if _radii[i] < 1.0:
			continue
		var full := _id(i) != "" if not loom else i == 0 or _socket_at(i) >= 0
		var col := Color("1c1219")
		if _moving == i:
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
	for k in 7:
		Pixels.chain(c, _sides[selected][k], Pixels.COPPER, -1.0)
		Pixels.chain(c, _sides[selected][k], Pixels.GOLD)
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
		_icon(_item(id), at.x, at.y, maxf(3.0, r * 1.42))
		# a charm at work has a bright thread in its pocket's corners
		if info["works"][i] and r > 7.0:
			for k in 7:
				var p: Vector2 = at + (_sides[i][k][0] - at) * 0.82
				Pixels.px(c, p.x, p.y, Pixels.COOL)
		if r >= 13.0 and info["bag_n"][i] > 1:
			var n := str(info["bag_n"][i])
			_notes.append([at + Vector2(0.64, 0.53) * r, n])


# numbers that go over the pictures
var _notes: Array = []


func _draw_pouch(c: Control) -> void:
	_button(c, Rect2(80, 13, 120, 19), "%s  Close pouch" % Controls.key("pouch"), func(): go(Mode.FIELD))
	_button(c, Rect2(80, 36, 120, 19), "Look inside" if _build else "Build a station", func(): _build = not _build, _build)
	if _build:
		_draw_building(c)
	else:
		_draw_pocket(c)
	Pixels.box(c, Rect2(312, 337, 244, 18))
	Pixels.text(c, 434, 343, "Pick where it goes" if _moving >= 0 else "Drag the web  /  Click a pocket", Pixels.COOL if _moving >= 0 else Pixels.SILK)
	for n in _notes:
		var w := Pixels.wide(n[1])
		Pixels.px(c, n[0].x - w / 2.0 - 1, n[0].y - 4, Pixels.INK, w + 2, 9)
		Pixels.text(c, n[0].x, n[0].y - 3, n[1])
	_notes.clear()


func _draw_pocket(c: Control) -> void:
	Pixels.frame(c, Rect2(13, 77, 232, 104))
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
		var n: int = info["bag_n"][selected]
		Pixels.text(c, 156, 107, _label(id) + (" x%d" % n if n > 1 else ""), Pixels.GOLD)
		var y := 121
		for line in Pixels.wrap(_about(id), 25):
			Pixels.text(c, 156, y, line)
			y += 10
		var last := _status(id)
		Pixels.text(c, 130, 165, last[0], last[1])
	_button(c, Rect2(14, 187, 74, 19), "Cancel" if _moving >= 0 else "Move", _move, _moving >= 0)
	_button(c, Rect2(92, 187, 74, 19), "Centre", func(): _fly(_middles[selected]))
	_button(c, Rect2(170, 187, 74, 19), "Home", func(): _fly(Vector2.ZERO))
	if _edible(id):
		_button(c, Rect2(14, 210, 74, 19), "Eat" if goods[id]["health"] > 0.0 else "Drink", func(): world.eat_pocket(selected))
		for j in 3:
			var on: bool = info["quick"][j] == id
			_button(c, Rect2(92 + 52 * j, 210, 48, 19), "Key %d" % (j + 2), func(): world.set_quick(j, -1 if on else selected), on)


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
	if FEEDS.has(id):
		var n := _feeding(selected).size()
		return ["Works alone" if n == 0 else "Fed by %d next to it" % n, Pixels.COOL if n else Pixels.SILK]
	if goods.has(id) and goods[id]["fits"].has(1):
		return ["Goes into a wand at a station", Pixels.DIM]
	return ["", Pixels.DIM]


func _hand_recipes() -> Array:
	return recipes.filter(func(r): return r["hand"])


func _draw_building(c: Control) -> void:
	Pixels.frame(c, Rect2(13, 77, 232, 196))
	Pixels.text_from(c, 27, 87, "Build", Pixels.GOLD, 9)
	Pixels.rule(c, 26, 99, 206)
	var y := 108
	for r in _hand_recipes():
		_icon(_item(r["makes"]), 42, y + 14, 34)
		Pixels.text_from(c, 66, y, r["label"], Pixels.GOLD)
		_draw_needs(c, r, Vector2(66, y + 12), 2, 88)
		var can := _can(r)
		_button(c, Rect2(24, y + 40, 210, 19), "Build it here" if can else "Something is missing", func(): _craft(r["makes"]), can)
		y += 78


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
	return r["makes"] != "ash_wand" or not info["ash"]


func _craft(what: String) -> void:
	if world.craft(what) and mode == Mode.POUCH:
		go(Mode.FIELD)


# stations -----------------------------------------------------------------------------------


## Where grafts lie in the pouch: [pocket, id], one of each kind.
func _grafts() -> Array:
	var out := []
	var seen := []
	for i in info["bag"].size():
		var id: String = info["bag"][i]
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
		var at := Rect2(16, 35 + 20 * i, 140, 19)
		if i == _recipe:
			Pixels.box(c, at, true)
		var col := Pixels.GOLD if i == _recipe else Pixels.BONE if _can(r) else Pixels.DIM.darkened(0.25)
		_icon(_item(r["makes"]), 30, at.position.y + 9.5, 17, Color.WHITE if _can(r) or i == _recipe else Color(0.55, 0.5, 0.55))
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
	for line in Pixels.wrap("Takes grafts. Yours at once" if makes == "ash_wand" else _about(makes), 21):
		Pixels.text(c, 558, y, line)
		y += 10
	_draw_needs(c, r, Vector2(502, 122), 2, 60)
	var can := _can(r)
	var word := "You hold one" if makes == "ash_wand" and info["ash"] else "Make it" if can else "Something is missing"
	_button(c, Rect2(494, 178, 128, 19), word, func(): _craft(makes), can)
	# the wand, with the one socket this station opens
	Pixels.frame(c, Rect2(486, 214, 144, 108))
	_icon(_item("ash_wand" if info["ash"] else "twig_wand"), 504, 231, 24)
	Pixels.text(c, 570, 224, "Ash wand" if info["ash"] else "Twig wand", Pixels.GOLD)
	Pixels.text(c, 570, 235, "Pick a graft" if info["ash"] else "Takes no grafts", Pixels.DIM)
	for s in 3:
		var at := Rect2(494, 247 + 23 * s, 128, 21)
		var id: String = info["sockets"][s]
		var open: bool = s == 1 and info["ash"]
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
		var id: String = ("ash_wand" if info["ash"] else "twig_wand") if i == 0 else info["sockets"][s] if s >= 0 else ""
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
	_icon(_item("ash_wand" if info["ash"] else "twig_wand"), 34, 57, 31)
	Pixels.text(c, 94, 49, "Ash wand" if info["ash"] else "Twig wand")
	Pixels.text(c, 94, 62, "Docked" if info["ash"] else "Cannot be woven", Pixels.COOL if info["ash"] else Pixels.SPARK)
	Pixels.rule(c, 20, 77, 114)
	Pixels.text(c, 77, 86, "Pick a graft" if info["ash"] else "Make an ash wand", Pixels.DIM)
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


func _move() -> void:
	_moving = -1 if _moving >= 0 else selected if _id(selected) != "" else -1


## Pick a pocket or a knot, or end a move there.
func pick(cell: int) -> void:
	if mode == Mode.LOOM:
		var s := _socket_at(cell)
		if s < 0:
			return
		if _moving >= 0:
			world.swap_sockets(_socket_at(_moving), s)
			_moving = -1
		_socket = s
	elif _moving >= 0:
		world.shift_pocket(_moving, cell)
		_moving = -1
	selected = cell


func _gui_input(event: InputEvent) -> void:
	if not is_open() or not (event is InputEventMouse):
		return
	accept_event()
	var at: Vector2 = (event.position - _corner()) / _scale()
	_over = at
	var web := mode == Mode.POUCH or mode == Mode.LOOM
	var on_web := web and at.distance_to(_middle) <= PANE_R * 1.02
	var z := ((at - _middle) / PANE_R).limit_length(0.965)
	if event is InputEventMouseMotion:
		if not _drag.is_empty():
			if at.distance_to(_drag["from"]) > 2.5:
				_drag["moved"] = true
			if _drag["moved"]:
				_focus = focus_for(_drag["anchor"], z)
		return
	if event.button_index != MOUSE_BUTTON_LEFT:
		return
	if event.pressed:
		for h in _hot:
			if h[0].has_point(at):
				h[1].call()
				return
		if on_web:
			if _flight:
				_flight.kill()
			_drag = {"from": at, "anchor": project(z, -_focus), "moved": false}
	elif not _drag.is_empty():
		var moved: bool = _drag["moved"]
		_drag = {}
		if moved:
			return
		_lay()
		for i in _paths.size():
			if Geometry2D.is_point_in_polygon(at, _paths[i]):
				var now := Time.get_ticks_msec()
				pick(i)
				if _last_tap[0] == i and now - _last_tap[1] < 370:
					_fly(_middles[i])
				_last_tap = [i, now]
				return
