class_name Grafting
extends Loom
## The wand at the grafting station: a loom that shows only cells with something in them, and
## exchanges it instead of moving it.

const STRIP := Rect2(174, 296, 300, 26)
const WAND := Rect2(486, 214, 144, 108)


func hidden(cell: int) -> bool:
	return sheet.info.sides[cell] < 0


func takes(cell: int) -> bool:
	return sheet._carry.kind == "list" and super(cell)


func press_list(at: Vector2) -> bool:
	if not STRIP.has_point(at):
		return false
	var grafts := sheet._grafts()
	var i := first + floori((at.x - 182) / 36)
	if i >= first and i < mini(first + 8, grafts.size()):
		sheet._press = {"from": at, "cell": grafts[i][0], "id": grafts[i][1],
			"kind": "list", "button": MOUSE_BUTTON_LEFT, "moved": false}
	return true


func lift() -> bool:
	return sheet._press.id != "empty" and super()


func wheel(up: bool, at: Vector2) -> void:
	if not sheet._carry.is_empty():
		return
	var by := -1 if up else 1
	if STRIP.has_point(at):
		first = clampi(first + by, 0, maxi(0, sheet._grafts().size() - 8))
	else:
		sheet._recipe_wheel(at, by)


func _take(cell: int) -> void:
	sheet.world.graft(cell, -1)
	sheet.info = sheet.world.living_info()


func let_go(at: Vector2) -> void:
	var hand := sheet._carry
	var cell := sheet._cell_at(at)
	if hand.kind == "knot":
		if cell < 0:
			_take(hand.cell)
	elif cell >= 0 and takes(cell) and sheet.world.graft(cell, hand.cell):
		sheet.selected = cell
		sheet.info = sheet.world.living_info()


func pointing() -> Array:
	return super() if sheet._carry.is_empty() else []


func _ground(_c: Control) -> void:
	pass


func _chosen(c: Control) -> void:
	var info := sheet.info
	Pixels.frame(c, WAND)
	if info.wand == "":
		Pixels.text(c, 558, 247, "Put a wand in", Pixels.GOLD)
		Pixels.text(c, 558, 259, "the hotbar", Pixels.GOLD)
		return
	_icon(c, info.wand, Vector2(505, 226), 18)
	Pixels.text(c, 558, 223, _name(info.wand), Pixels.GOLD)
	var cell := sheet.selected
	if cell < 0 or hidden(cell):
		return
	var id: String = info.web[cell]
	_icon(c, id, Vector2(558, 255), 34)
	Pixels.text(c, 558, 280, _name(id), Pixels.GOLD)
	if id != "empty" and id not in CAST:
		sheet._button(c, Rect2(494, 298, 128, 19), "Take it out", func(): _take(cell))


func _strip(c: Control) -> void:
	Pixels.box(c, STRIP)
	var grafts := sheet._grafts()
	first = mini(first, maxi(0, grafts.size() - 8))
	if grafts.is_empty():
		Pixels.text(c, 324, 306, "No grafts in the pouch", Pixels.DIM)
	for i in mini(8, grafts.size() - first):
		var id: String = grafts[i + first][1]
		var at := Rect2(182 + 36 * i, 298, 34, 22)
		if at.has_point(sheet._over) and sheet._carry.is_empty():
			Pixels.box(c, at, true)
			Pixels.box(c, Rect2(248, 278, 152, 17))
			Pixels.text(c, 324, 283, _name(id), Pixels.GOLD)
		_icon(c, id, at.get_center(), 20)
	if grafts.size() > 8:
		Pixels.px(c, 182 + 284.0 * first / grafts.size(), 319, Pixels.COPPER, 2272.0 / grafts.size(), 2)


func draw(c: Control) -> void:
	sheet._draw_recipes(c)
	var rows := _steps()
	var cell := sheet._cell_at(sheet._over)
	_web(c, sheet.info.web[cell] if cell >= 0 and sheet.info.web[cell] in CAST else "", rows)
	_strip(c)
	_chosen(c)
	if not sheet._carry.is_empty():
		_icon(c, sheet._carry.id, sheet._over, 21)
