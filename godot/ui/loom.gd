class_name Loom
extends RefCounted
## Edits live on the sheet until release. The world owns the web and its trace.

const CAST := {"left": "Left", "right": "Right", "steady": "Continuous"}
const LIST := Rect2(10, 100, 134, 182)
const STEPS := Rect2(496, 190, 134, 130)
const OFF := Color("a98470")
var sheet: Living
var first := 0
var scroll := 0


func _init(of: Living) -> void:
	sheet = of


func _list() -> Array:
	var rows := sheet._grafts()
	rows.push_front([-1, "empty"])
	first = mini(first, maxi(0, rows.size() - 7))
	return rows


func press_list(at: Vector2) -> bool:
	if not LIST.has_point(at):
		return false
	var rows := _list()
	var i := first + floori((at.y - LIST.position.y) / 26)
	if i < rows.size():
		sheet._press = {"from": at, "cell": rows[i][0], "id": rows[i][1],
			"kind": "list", "button": MOUSE_BUTTON_LEFT, "moved": false}
	return true


func lift() -> bool:
	var p := sheet._press
	if p.kind == "knot":
		if p.id in ["", "closed"] or p.id in CAST:
			return false
		sheet.selected = p.cell
	sheet._carry = {"kind": p.kind, "cell": p.cell, "id": p.id, "turn": 0}
	return true


func source_exists() -> bool:
	var hand := sheet._carry
	if hand.kind == "list":
		return hand.cell == -1 or sheet._id(hand.cell) == hand.id
	return sheet.info.web[hand.cell] == hand.id


func click(cell: int) -> void:
	if sheet.info.web[cell] != "closed":
		sheet.selected = cell


func _turn(cell: int, by: int) -> void:
	if cell >= 0 and sheet.info.sides[cell] >= 0 and sheet.world.weave_turn(cell, by):
		sheet.info = sheet.world.living_info()


func wheel(up: bool, at: Vector2) -> void:
	var by := 1 if up else -1
	if not sheet._carry.is_empty():
		sheet._carry.turn += by
	elif LIST.has_point(at):
		first = clampi(first - by, 0, maxi(0, _list().size() - 7))
	elif STEPS.has_point(at):
		scroll = clampi(scroll - by, 0, maxi(0, _steps().size() - 10))
	else:
		_turn(sheet._cell_at(at), by)


func _take(cell: int) -> void:
	sheet.world.weave_take(cell)
	sheet.info = sheet.world.living_info()


func let_go(at: Vector2) -> void:
	var hand := sheet._carry
	var cell := sheet._cell_at(at)
	if cell < 0:
		if hand.kind == "knot":
			_take(hand.cell)
		return
	var placed: bool
	if hand.kind == "list":
		placed = sheet.world.weave_put(cell, hand.cell)
	else:
		placed = sheet.world.weave_move(hand.cell, cell)
	if placed:
		sheet.selected = cell
		if hand.turn % 7:
			sheet.world.weave_turn(cell, hand.turn)
		sheet.info = sheet.world.living_info()


func _name(id: String) -> String:
	if id in CAST:
		return CAST[id]
	if id == "empty":
		return "Empty knot"
	return sheet._label(id)


func _icon(c: Control, id: String, p: Vector2, width: float, tint := Color.WHITE) -> void:
	if id == "empty":
		c.draw_circle(p, maxf(2, width * 0.32), Pixels.COPPER, false, 1)
	elif id in CAST:
		sheet._icon("items/graft_root", p.x, p.y, width, tint)
	else:
		sheet._icon(sheet._item(id), p.x, p.y, width, tint)


## Where an arrow of the knot in `cell` begins and ends, and which knot it leads to (-1: none).
## Its head lies where the line comes into the next cell, so the line reads from knot to knot.
func arrow(cell: int, arm: int) -> Dictionary:
	var info := sheet.info
	var at := sheet._centers[cell]
	# The drawing starts one side after Slot.next[0].
	var side: PackedVector2Array = sheet._sides[cell][(info.sides[cell] + arm * 3 + 6) % 7]
	var door: Vector2 = side[side.size() / 2]
	var out := (door - at).normalized()
	var tail := at + out * minf(0.62 * sheet._radii[cell], at.distance_to(door) - 3)
	var next: int = info.aims[cell * 2 + arm]
	if next < 0 or info.web[next] in ["closed", ""] or info.web[next] in CAST:
		return {"to": -1, "tail": tail, "tip": at + out * maxf(at.distance_to(door) - 3, 2), "way": out}
	var way := (sheet._centers[next] - door).normalized()
	return {"to": next, "tail": tail, "door": door, "tip": door + way * clampf(0.5 * sheet._radii[next], 3, 6), "way": way}


## All of a line's dark edge lies under all of its light.
func _arrow(c: Control, cell: int, arm: int) -> void:
	var a := arrow(cell, arm)
	var way: Vector2 = a.way
	var tip: Vector2 = a.tip
	if a.to < 0:
		# a blunt end: a bar across it
		var bar := way.orthogonal() * 3
		for under in [true, false]:
			var color := Pixels.DEEP if under else OFF
			c.draw_line(a.tail, tip, color, 3 if under else 1)
			c.draw_line(tip - bar, tip + bar, color, 4 if under else 2)
		return
	var long := clampf(0.8 * sheet._radii[a.to], 5, 7)
	var wing := way.orthogonal() * long * 0.55
	var base := tip - way * long
	var line := PackedVector2Array([a.tail, a.door, base])
	var head := PackedVector2Array([tip, base + wing, base - wing])
	c.draw_polyline(line, Pixels.DEEP, 3)
	c.draw_polyline(PackedVector2Array([tip, base + wing, base - wing, tip]), Pixels.DEEP, 3)
	c.draw_polyline(line, Pixels.GOLD, 1)
	c.draw_colored_polygon(head, Pixels.GOLD)


func hint() -> String:
	if sheet._carry.is_empty():
		return sheet.info.notice if sheet.info.notice != "" else "Drag a knot / Wheel: turn it"
	var cell := sheet._cell_at(sheet._over)
	if cell < 0:
		return "Let go: back to the pouch" if sheet._carry.kind == "knot" else "Let go: put it back"
	var id: String = sheet.info.web[cell]
	if id == "closed":
		return "That cell is closed"
	if id in CAST:
		return CAST[id] + " stays where it is"
	return "Let go to place / Wheel: turn it"


func _web(c: Control, highlight: String, steps: Array) -> void:
	var info := sheet.info
	var hand := sheet._carry
	var target := sheet._cell_at(sheet._over) if not hand.is_empty() else -1
	if target >= 0 and (info.web[target] == "closed" or info.web[target] in CAST):
		target = -1
	sheet._lay()
	c.draw_texture(sheet._picture("loom"), Vector2(149, 3))
	c.draw_circle(sheet._middle, Living.PANE_R, Color("170f14"))
	sheet._draw_threads(c, true)
	var lit := {}
	if highlight != "":
		lit[info.web.find(highlight)] = ""
		for row in steps:
			if row.button == highlight and row.has("line") and row.line.cell < 29 and info.sides[row.line.cell] >= 0 and info.web[row.line.cell] not in CAST:
				lit[row.line.cell] = row.line.branch
		# Modifiers pass in zero time and share a trace row with their spell.
		for cell in lit.keys():
			for arm in (2 if info.web[cell] == "graft_fork" else 1):
				var to: int = info.aims[2 * cell + arm]
				while to >= 0 and info.web[to] not in ["closed", ""] and to not in CAST and to not in lit:
					lit[to] = lit[cell]
					to = info.aims[2 * to]
	for i in 29:
		var col := Color("382329")
		if info.web[i] == "closed":
			col = Color("0d090c")
		elif i == target:
			col = Color("405352")
		elif i in lit:
			col = Color("78472a")
		elif i == sheet.selected:
			col = Color("63321e")
		elif info.web[i] == "":
			col = Color("1c1219")
		Pixels.fill(c, sheet._paths[i], col)
	sheet._edges(c, target, Color("caa785"))
	for i in 29:
		var id: String = info.web[i]
		var at := sheet._centers[i]
		var r := sheet._radii[i]
		if id == "" and r > 3:
			Pixels.px(c, at.x - 1, at.y, Color("916b51"), 3)
			Pixels.px(c, at.x, at.y - 1, Color("916b51"), 1, 3)
		if info.sides[i] < 0 or r < 2:
			continue
		var lifted: bool = hand.get("kind") == "knot" and hand.cell == i
		_icon(c, id, at, r * 1.22, Color(0.45, 0.4, 0.4) if lifted else Color.WHITE)
	# above every picture: a head lies in the cell its line leads to
	for i in 29:
		if info.sides[i] >= 0 and sheet._radii[i] >= 6.9:
			for arm in (2 if info.web[i] == "graft_fork" else 1):
				_arrow(c, i, arm)
	for i in 29:
		var id: String = info.web[i]
		var at := sheet._centers[i]
		var r := sheet._radii[i]
		if info.sides[i] >= 0 and r >= 6.9:
			var mark := at + Vector2(0.64, 0.53) * r
			if id == "steady":
				c.draw_circle(mark, 3, Pixels.BONE, false, 1)
			elif id in CAST or lit.get(i, "") != "":
				Pixels.px(c, mark.x - 3, mark.y - 4, Pixels.DEEP, 7, 9)
				Pixels.text(c, mark.x, mark.y - 3, id.left(1) if id in CAST else lit[i], Pixels.BONE)


func _inventory(c: Control) -> void:
	var info := sheet.info
	Pixels.frame(c, Rect2(10, 12, 134, 279))
	if info.wand == "":
		Pixels.text(c, 77, 34, "No wand", Pixels.GOLD)
		Pixels.text(c, 77, 52, "Put a wand in")
		Pixels.text(c, 77, 64, "the hotbar")
	else:
		_icon(c, info.wand, Vector2(34, 36), 35)
		Pixels.text(c, 93, 29, _name(info.wand), Pixels.GOLD)
		Pixels.text(c, 77, 54, "Mana %d / %d" % [info.mana, info.most_mana])
		Pixels.text(c, 77, 67, "Refill %.1f / s" % info.refill, Pixels.COOL)
		Pixels.text(c, 77, 80, "Recharge %.2f s" % info.recharge, Pixels.SILK)
	Pixels.rule(c, 20, 94, 114)
	var rows := _list()
	for i in mini(7, rows.size() - first):
		var id: String = rows[i + first][1]
		var y := 113 + 26 * i
		if Rect2(16, y - 12, 120, 24).has_point(sheet._over):
			Pixels.box(c, Rect2(16, y - 12, 120, 24), true)
		_icon(c, id, Vector2(30, y), 22)
		Pixels.text_from(c, 45, y - 3, _name(id))
		if id != "empty":
			Pixels.text(c, 126, y - 3, str(sheet._have(id)), Pixels.GOLD)
	if rows.size() > 7:
		Pixels.px(c, 139, 100 + first * 182.0 / rows.size(), Pixels.COPPER, 2, 7 * 182.0 / rows.size())


func _amount(n: float) -> String:
	if n >= 1000000:
		return String.num_scientific(n)
	return str(int(n)) if is_equal_approx(n, roundf(n)) else ("%.1f" % n)


# The bridge gives the multipliers for this visit, including the cast type.
func _numbers(line: Dictionary) -> Array:
	var result := []
	var power := {"graft_bolt": 40, "graft_impulse": 15, "graft_sever": 25, "graft_gravity": 30}
	var reach := {"graft_bolt": 90, "graft_impulse": 26, "graft_sever": 3.8, "graft_silk": 32, "graft_gravity": 45, "graft_bind": 8}
	var duration := {"graft_light": 5, "graft_perception": 5, "graft_sail": 4, "graft_silk": 5, "graft_gravity": 4}
	if line.id in power:
		result.append("Power " + _amount(power[line.id] * line.power))
	if line.id in reach:
		result.append("Range %s m" % _amount(reach[line.id] * line.reach))
	if line.id in duration:
		result.append("Lasts %s s" % _amount(duration[line.id] * line.duration))
	if line.id in ["graft_light", "graft_perception"]:
		result.append("Range %s m" % _amount((45 if line.id == "graft_light" else 60) * line.active))
	if line.id == "graft_bolt":
		result.append("Speed %s m/s" % _amount(60 * line.speed))
	if line.id == "graft_impulse" or (line.id == "graft_sever" and line.hatched):
		result.append("Size %s m" % _amount((6.5 if line.id == "graft_impulse" else 2.2) * line.size))
	if line.id in duration and line.id != "graft_light":
		result.append("Cast %s m" % _amount(3 * line.cast))
	return result


func _details(c: Control, steps: Array) -> void:
	var cell := sheet.selected
	var id: String = sheet.info.web[cell]
	Pixels.frame(c, Rect2(496, 12, 134, 128))
	if id in ["closed", ""]:
		Pixels.text(c, 563, 60, "Closed" if id == "closed" else "Bare cell", Pixels.DIM)
		return
	_icon(c, id, Vector2(563, 37), 34)
	Pixels.text(c, 563, 57, _name(id), Pixels.GOLD)
	var about := sheet._about(id).trim_prefix("Graft. ")
	match id:
		"left": about = "Cast with " + Controls.key("dig")
		"right": about = "Cast with " + Controls.key("fill")
		"steady": about = "Casts while held"
		"empty": about = "Ends the line. Fill it at a station"
	var y := 70
	for text in Pixels.wrap(about, 20):
		Pixels.text(c, 563, y, text)
		y += 10
	var cost: float = sheet.goods.get(id, {}).get("cost", 0)
	var numbers := []
	for row in steps:
		if row.has("line") and row.line.cell == cell and row.line.has("power") and row.line.end == "":
			cost = row.line.mana
			numbers = _numbers(row.line)
			break
	if cost > 0:
		Pixels.text(c, 563, 95, "Mana " + _amount(cost), Pixels.COOL)
		for i in numbers.size():
			Pixels.text(c, 563, 105 + i * 10, numbers[i], Pixels.SILK)
	sheet._button(c, Rect2(496, 144, 65, 19), "< Turn", func(): _turn(cell, -1))
	sheet._button(c, Rect2(565, 144, 65, 19), "Turn >", func(): _turn(cell, 1))
	if id not in CAST:
		sheet._button(c, Rect2(496, 167, 134, 19), "Take it out", func(): _take(cell))


func _steps() -> Array:
	var rows := []
	for cast in sheet.world.wand_steps():
		var button: String = cast.button
		var cost := (_amount(cast.mana) if cast.mana >= 1000000 else "%.1f" % cast.mana) + " mana"
		if button == "steady":
			var rate: float = cast.mana / cast.seconds
			cost = (_amount(rate) if rate >= 1000000 else "%.1f" % rate) + " a second"
		var heading: String = CAST[button] + " " + cost
		if Pixels.wide(heading) > 120:
			rows.append({"button": button, "text": CAST[button]})
			heading = cost
		rows.append({"button": button, "text": heading})
		var hatched := {0: false}
		for line in cast.lines:
			line.hatched = hatched.get(line.depth, false)
			hatched[line.depth + 1] = line.hatched or line.id in ["graft_hatch", "graft_bloom"]
			var row := {"button": button, "line": line}
			var indent := mini(6 * line.depth, 42)
			var width := 120 - indent - (9 if line.branch != "" else 0)
			row.x = 503 + indent
			var mods: PackedStringArray = line.modifiers
			if line.end != "" or line.has("power"):
				var per_row := floori(width / 10.0)
				while mods.size() > per_row:
					rows.append({"button": button, "line": line, "x": row.x, "mods": mods.slice(0, per_row), "text": ""})
					mods = mods.slice(per_row)
			if line.end != "":
				if not mods.is_empty():
					rows.append({"button": button, "line": line, "x": row.x, "mods": mods, "text": ""})
				var initial := true
				for part in Pixels.wrap(line.end, width / 6):
					rows.append({"button": button, "line": line, "x": row.x, "text": part, "initial": initial})
					initial = false
				continue
			row.text = _name(line.id)
			if line.has("power"):
				var cost_text := _amount(line.mana)
				if Pixels.wide(row.text + " " + cost_text) + 13 > width:
					row.cost = cost_text
				else:
					row.text += " " + cost_text
				if Pixels.wide(row.text) + 13 + 10 * mods.size() > width and not mods.is_empty():
					rows.append({"button": button, "line": line, "x": row.x, "mods": mods, "text": ""})
				else:
					row.mods = mods
			row.icon = line.id
			rows.append(row)
			if row.has("cost"):
				rows.append({"button": button, "line": line, "x": row.x, "text": row.cost})
	return rows


func _unused(line: Dictionary, mod: String) -> bool:
	if line.end != "":
		return true
	match mod:
		"graft_swift":
			return line.id in ["graft_light", "graft_perception", "graft_sail"] or (line.hatched and line.id in ["graft_sever", "graft_impulse", "graft_silk", "graft_gravity"])
		"graft_wide":
			return line.id in ["graft_light", "graft_bolt", "graft_bind"] or (line.id == "graft_sever" and not line.hatched)
		"graft_lasting":
			return line.id in ["graft_sever", "graft_bind", "graft_bolt", "graft_impulse"]
		"graft_heavy":
			return line.id in ["graft_sail", "graft_light", "graft_perception", "graft_silk", "graft_bind"]
	return false


func _draw_steps(c: Control, rows: Array) -> String:
	Pixels.frame(c, STEPS)
	var hover := ""
	scroll = mini(scroll, maxi(0, rows.size() - 10))
	for i in mini(10, rows.size() - scroll):
		var row: Dictionary = rows[i + scroll]
		var y := 197 + i * 12
		if Rect2(500, y - 2, 126, 12).has_point(sheet._over):
			hover = row.button
			Pixels.px(c, 501, y - 2, Color("593024"), 124, 12)
		if not row.has("line"):
			Pixels.text(c, 563, y, row.text, Pixels.GOLD, 5 if row.text.length() > 20 else 6)
			continue
		var x: int = row.x
		if row.line.branch != "":
			if row.has("icon") or row.get("initial", false):
				Pixels.text_from(c, x, y, row.line.branch, Pixels.COOL)
			x += 9
		for mod in row.get("mods", []):
			var crossed := _unused(row.line, mod)
			_icon(c, mod, Vector2(x + 4, y + 3), 9, Color(1, 1, 1, 0.5) if crossed else Color.WHITE)
			if crossed:
				Pixels.chain(c, [Vector2(x, y + 7), Vector2(x + 8, y - 1)], Pixels.SPARK)
			x += 10
		if row.has("icon"):
			_icon(c, row.icon, Vector2(x + 5, y + 3), 11)
			x += 13
		Pixels.text_from(c, x, y, row.text, Pixels.DIM if row.line.end != "" else Pixels.BONE, 5 if Pixels.wide(row.text) > 624 - x else 6)
	if rows.size() > 10:
		Pixels.px(c, 626, 196 + 118.0 * scroll / rows.size(), Pixels.COPPER, 2, 1180.0 / rows.size())
	return hover


func draw(c: Control) -> void:
	var rows := _steps()
	var highlight := _draw_steps(c, rows)
	var cell := sheet._cell_at(sheet._over)
	if cell >= 0 and sheet.info.web[cell] in CAST:
		highlight = sheet.info.web[cell]
	_web(c, highlight, rows)
	_inventory(c)
	_details(c, rows)
	sheet._button(c, Rect2(10, 300, 134, 19), "%s  Leave" % Controls.key("use"), func(): sheet.go(Living.Mode.FIELD))
	if not sheet._carry.is_empty():
		_icon(c, sheet._carry.id, sheet._over, 21)
	Pixels.box(c, Rect2(198, 337, 244, 18))
	Pixels.text(c, 320, 343, hint(), Pixels.SILK)
