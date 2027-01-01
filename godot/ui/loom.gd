class_name Loom
extends RefCounted
## Edits live on the sheet until release. The world owns the web and its trace.

const CAST := {"left": "Primary", "right": "Secondary", "steady": "Continuous"}
const LIST := Rect2(10, 100, 134, 182)
const STEPS := Rect2(496, 190, 134, 130)
const OFF := Color("a98470")
var sheet: Living
var first := 0
var scroll := 0


func _init(of: Living) -> void:
	sheet = of


## Cells that aren't drawn and don't take the mouse: those that a bare wand doesn't have.
func hidden(cell: int) -> bool:
	return sheet.info.get("bare", false) and sheet.info.web[cell] == "closed"


## Whether what you carry may go into this cell.
func takes(cell: int) -> bool:
	return sheet.info.web[cell] != "closed" and sheet.info.web[cell] not in CAST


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
		if hand.kind == "knot" and LIST.has_point(at):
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


## The picture of a cast type.
static func picture(id: String) -> String:
	return "items/cast_" + CAST[id].to_lower()


func _icon(c: Control, id: String, p: Vector2, width: float, tint := Color.WHITE) -> void:
	if id == "empty":
		c.draw_circle(p, maxf(2, width * 0.32), Pixels.COPPER, false, 1)
	elif id in CAST:
		sheet._icon(picture(id), p.x, p.y, width, tint)
	else:
		sheet._icon(sheet._item(id), p.x, p.y, width, tint)


## Where the middle of a knot's `side` is, and where a line out of it begins.
func _door(cell: int, side: int) -> Array:
	var at := sheet._centers[cell]
	# The drawing starts one side after Slot.next[0].
	var line: PackedVector2Array = sheet._sides[cell][(side + 6) % 7]
	var door: Vector2 = line[line.size() / 2]
	return [door, at.move_toward(door, minf(0.62 * sheet._radii[cell], at.distance_to(door) - 3))]


## A line toward this side that stays in its cell.
func stub(cell: int, side: int) -> Array:
	var at := sheet._centers[cell]
	var d := _door(cell, side)
	var tip := at.move_toward(d[0], maxf(at.distance_to(d[0]) - 2, 2))
	var far := at.distance_to(tip)
	return [at.move_toward(tip, minf(at.distance_to(d[1]), maxf(far - 5, 0))), tip]


## The arrow of the knot in `cell`. It leads to a knot, or is cut because the one there doesn't
## fit, or there is none. The head of a whole one lies where the line comes into the next cell,
## so the line reads from knot to knot. A cut one ends in a bar, right behind its knot.
func arrow(cell: int, arm: int) -> Dictionary:
	var info := sheet.info
	var d := _door(cell, info.sides[cell] + arm * 3)
	var next: int = info.aims[cell * 2 + arm]
	if next < 0:
		var line := stub(cell, info.sides[cell] + arm * 3)
		return {"to": -1, "cut": info.cuts[cell * 2 + arm] == 1, "tail": line[0], "tip": line[1], "way": line[0].direction_to(line[1])}
	var way: Vector2 = d[0].direction_to(sheet._centers[next])
	return {"to": next, "cut": false, "tail": d[1], "door": d[0], "tip": d[0] + way * clampf(0.5 * sheet._radii[next], 3, 6), "way": way}


## All of a line's dark edge lies under all of its light.
func _arrow(c: Control, cell: int, arm: int) -> void:
	var a := arrow(cell, arm)
	var way: Vector2 = a.way
	var tip: Vector2 = a.tip
	if a.cut:
		var bar := way.orthogonal() * 3
		for under in [true, false]:
			var color := Pixels.DEEP if under else OFF
			c.draw_line(a.tail, tip, color, 3 if under else 1)
			c.draw_line(tip - bar, tip + bar, color, 4 if under else 2)
	if a.to < 0:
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


## The cells and sides where a short line shows the direction of the knot you handle: the one
## you carry, or else the one under the cursor and the chosen one, unless an arrow does it.
func pointing() -> Array:
	var info := sheet.info
	var hand := sheet._carry
	var over := sheet._cell_at(sheet._over)
	var out := []
	if not hand.is_empty():
		if over >= 0 and info.web[over] != "closed" and info.web[over] not in CAST:
			var side: int = hand.turn + (info.sides[hand.cell] if hand.kind == "knot" else 0)
			for arm in _arms(hand.id):
				out.append([over, posmod(side + 3 * arm, 7)])
		return out
	for cell in [over] if over == sheet.selected else [over, sheet.selected]:
		if cell < 0 or cell >= 29 or info.sides[cell] < 0:
			continue
		for arm in _arms(info.web[cell]):
			if info.aims[2 * cell + arm] < 0 and info.cuts[2 * cell + arm] == 0:
				out.append([cell, (info.sides[cell] + 3 * arm) % 7])
	return out


func _arms(id: String) -> int:
	return 2 if id == "graft_fork" else 1


## The rules are in the picture. Only what it can't show is said, while it lasts.
func bar() -> String:
	return sheet.info.notice


## The cells of the line that begins at this cast type, each with the letter of its arm.
func lit(button: String, rows: Array) -> Dictionary:
	var cells := {}
	if button == "":
		return cells
	cells[sheet.info.web.find(button)] = ""
	for row in rows:
		if row.button != button:
			continue
		for cell in row.get("cells", []):
			cells[cell] = ""
		if row.has("line"):
			for cell in row.line.passed:
				if sheet.info.web[cell] not in CAST:
					cells[cell] = row.line.branch
	return cells


func _ground(c: Control) -> void:
	c.draw_circle(sheet._middle, Living.PANE_R, Color("170f14"))
	sheet._draw_threads(c, true)


func _web(c: Control, highlight: String, steps: Array) -> void:
	var info := sheet.info
	var hand := sheet._carry
	var target := sheet._cell_at(sheet._over) if not hand.is_empty() else -1
	if target >= 0 and not takes(target):
		target = -1
	sheet._lay()
	_ground(c)
	var shown := lit(highlight, steps)
	for i in 29:
		if hidden(i):
			continue
		var col := Color("382329")
		if info.web[i] == "closed":
			col = Color("0d090c")
		elif i == target:
			col = Color("405352")
		elif i in shown:
			col = Color("78472a")
		elif i == sheet.selected:
			col = Color("63321e")
		elif info.web[i] == "":
			col = Color("1c1219")
		Pixels.fill(c, sheet._paths[i], col)
	sheet._edges(c, target, Color("caa785"))
	for i in 29:
		if hidden(i):
			continue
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
			for arm in _arms(info.web[i]):
				_arrow(c, i, arm)
	for spot in pointing():
		if sheet._radii[spot[0]] >= 6.9:
			var line := stub(spot[0], spot[1])
			c.draw_line(line[0], line[1], Pixels.DEEP, 3)
			c.draw_line(line[0], line[1], OFF, 1)
	for i in 29:
		var id: String = info.web[i]
		var at := sheet._centers[i]
		var r := sheet._radii[i]
		if info.sides[i] >= 0 and r >= 6.9:
			var mark := at + Vector2(0.64, 0.53) * r
			if id not in CAST and shown.get(i, "") != "":
				Pixels.px(c, mark.x - 3, mark.y - 4, Pixels.DEEP, 7, 9)
				Pixels.text(c, mark.x, mark.y - 3, shown[i], Pixels.BONE)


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
	var effect: String = line.get("effect", line.id)
	var result := []
	var power := {"graft_bolt": 40, "graft_sever": 25}
	var reach := {"graft_bolt": 90, "graft_sever": 3.8, "graft_silk": 32}
	var duration := {"graft_light": 5, "graft_perception": 5, "graft_sail": 4, "graft_silk": 5, "graft_float": 4, "graft_bind": 4}
	if effect in power:
		result.append("Power " + _amount(power[effect] * line.power))
	if effect in reach:
		result.append("Range %s m" % _amount(reach[effect] * line.reach))
	if effect in duration:
		result.append("Lasts %s s" % _amount(duration[effect] * line.duration))
	if effect in ["graft_light", "graft_perception"]:
		result.append("Range %s m" % _amount((45 if effect == "graft_light" else 60) * line.active))
	if effect in ["graft_bolt", "graft_silk"]:
		result.append("Speed %s m/s" % _amount(60 * line.speed))
	if effect == "graft_impulse":
		result.append("Push %s m/s" % _amount(9 * line.power))
		result.append("Radius %s m" % _amount(6.5 * line.size))
	if effect == "graft_sever":
		result.append("Arc %s°" % _amount(minf(350, 150 * line.size)))
	if effect in ["graft_float", "graft_bind", "graft_construct", "graft_sail", "graft_perception"]:
		result.append("Radius %s m" % _amount(3 * line.cast))
	return result


func _details(c: Control, steps: Array) -> void:
	var cell := sheet.selected
	var id: String = sheet.info.web[cell]
	Pixels.frame(c, Rect2(496, 12, 134, 128))
	if id in ["closed", ""]:
		return
	_icon(c, id, Vector2(563, 37), 34)
	Pixels.text(c, 563, 57, _name(id), Pixels.GOLD)
	var about := sheet._about(id).trim_prefix("Graft. ")
	match id:
		"left": about = Controls.key("dig")
		"right": about = Controls.key("fill")
		"steady", "empty": about = ""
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
	for row in steps:
		if row.button == id and row.has("times"):
			var changes := times(row.times)
			for i in changes.size():
				Pixels.text(c, 563, 83 + i * 10, changes[i], Pixels.SILK)
	if cost > 0:
		Pixels.text(c, 563, 95, "Mana " + _amount(cost), Pixels.COOL)
		for i in numbers.size():
			Pixels.text(c, 563, 105 + i * 10, numbers[i], Pixels.SILK)
	sheet._button(c, Rect2(496, 144, 65, 19), "< Turn", func(): _turn(cell, -1))
	sheet._button(c, Rect2(565, 144, 65, 19), "Turn >", func(): _turn(cell, 1))


## What a cast type multiplies by on this wand, but for what it leaves alone.
func times(by: Dictionary) -> Array:
	var out := []
	for what in by:
		if by[what] != 1:
			out.append("%s x%s" % [what, String.num(by[what], 2).trim_suffix(".0")])
	return out


func _steps() -> Array:
	var rows := []
	for cast in sheet.world.wand_steps():
		var button: String = cast.button
		var cost := (_amount(cast.mana) if cast.mana >= 1000000 else "%.1f" % cast.mana) + " mana"
		if button == "steady":
			var rate: float = cast.mana / cast.seconds
			cost = (_amount(rate) if rate >= 1000000 else "%.1f" % rate) + " a second"
		rows.append({"button": button, "text": cost, "cells": cast.cells, "times": cast.times})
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
					if line.end == "stop":
						rows[-1].mark = "stop"
				if line.end != "stop":
					rows.append({"button": button, "line": line, "x": row.x, "text": "", "mark": line.end})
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


## Whether this row of a line carries the letter of its arm.
func leads(row: Dictionary) -> bool:
	return row.has("icon") or row.has("mark")


func _unused(line: Dictionary, mod: String) -> bool:
	var effect: String = line.get("effect", line.id)
	if line.end != "":
		return true
	match mod:
		"graft_pursuit":
			return effect in ["graft_impulse", "graft_perception", "graft_sail", "graft_construct"]
		"graft_swift":
			return effect in ["graft_perception", "graft_sail", "graft_impulse", "graft_construct"]
		"graft_wide":
			return effect in ["graft_light", "graft_bolt", "graft_silk"]
		"graft_lasting":
			return effect in ["graft_sever", "graft_construct", "graft_bolt", "graft_impulse"]
		"graft_heavy":
			return effect not in ["graft_bolt", "graft_sever", "graft_impulse"]
	return false


## A line that goes round, or one that is too long to list.
func _mark(c: Control, what: String, at: Vector2) -> void:
	if what == "stop":
		return
	if what == "long":
		for i in 3:
			Pixels.px(c, at.x - 3 + 4 * i, at.y + 1, Pixels.DIM, 2, 2)
		return
	c.draw_arc(at, 3.5, -0.2 * PI, 1.4 * PI, 9, Pixels.DIM, 1)
	Pixels.px(c, at.x, at.y - 5, Pixels.DIM, 1, 3)
	Pixels.px(c, at.x + 1, at.y - 4, Pixels.DIM)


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
			var from := 563 - Pixels.wide(row.text) / 2 - 7
			_icon(c, row.button, Vector2(from, y + 3), 13)
			Pixels.text_from(c, from + 10, y, row.text, Pixels.GOLD)
			continue
		var x: int = row.x
		if row.line.branch != "":
			if leads(row):
				Pixels.text_from(c, x, y, row.line.branch, Pixels.COOL)
			x += 9
		for mod in row.get("mods", []):
			var crossed := _unused(row.line, mod)
			_icon(c, mod, Vector2(x + 4, y + 3), 9, Color(1, 1, 1, 0.5) if crossed else Color.WHITE)
			if crossed:
				Pixels.chain(c, [Vector2(x, y + 7), Vector2(x + 8, y - 1)], Pixels.SPARK)
			x += 10
		if row.has("mark"):
			_mark(c, row.mark, Vector2(x + 4, y + 3))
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
	if bar() != "":
		Pixels.box(c, Rect2(198, 337, 244, 18))
		Pixels.text(c, 320, 343, bar(), Pixels.SILK)
