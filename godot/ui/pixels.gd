class_name Pixels
## Drawing in whole pixels, for the interface of the living tree: letters of 5 x 7,
## panels with cut corners and knots, and lines one pixel wide. Colours are in COLORS.

const INK := Color("160f16")
const DEEP := Color("0e0b12")
const PANEL := Color("24171a")
const EDGE := Color("643b31")
const BROWN := Color("955131")
const COPPER := Color("ca8546")
const GOLD := Color("ffd88a")
const DIM := Color("bd9982")
const SILK := Color("d3b69a")
const BONE := Color("ffe7be")
const SPARK := Color("fc8c45")
const COOL := Color("94dac9")

## Rows of five bits from above.
const FONT := {
	"A": "0e11111f111111", "B": "1e11111e11111e", "C": "0f10101010100f", "D": "1e11111111111e", "E": "1f10101e10101f",
	"F": "1f10101e101010", "G": "0f10101711110f", "H": "1111111f111111", "I": "0e04040404040e", "J": "0702020212120c",
	"K": "11121418141211", "L": "1010101010101f", "M": "111b1515111111", "N": "11191513111111", "O": "0e11111111110e",
	"P": "1e11111e101010", "Q": "0e11111115120d", "R": "1e11111e141211", "S": "0f10100e01011e", "T": "1f040404040404",
	"U": "1111111111110e", "V": "11111111110a04", "W": "11111115151b11", "X": "11110a040a1111", "Y": "11110a04040404",
	"Z": "1f01020408101f", "0": "0e11131519110e", "1": "040c040404040e", "2": "0e11010204081f", "3": "1e01010e01011e",
	"4": "02060a121f0202", "5": "1f10101e01011e", "6": "0e10101e11110e", "7": "1f010204080808", "8": "0e11110e11110e",
	"9": "0e11110f01010e", ".": "00000000000606", ",": "00000000000604", ":": "00040400040400", "+": "0004041f040400",
	"-": "0000001f000000", "/": "01010204081010", ">": "00100804081000", "<": "00010204020100", "!": "04040404040004",
	"?": "0e110102040004", "'": "04040800000000", "%": "18190204081303", "(": "02040808080402", ")": "08040202020408",
}

static var _letters: Texture2D
static var _places := {}
static var _grain: Texture2D


static func _make() -> void:
	var im := Image.create(6 * FONT.size(), 8, false, Image.FORMAT_RGBA8)
	var i := 0
	for c in FONT:
		var rows: String = FONT[c]
		for y in 7:
			var bits := rows.substr(2 * y, 2).hex_to_int()
			for x in 5:
				if bits & (16 >> x):
					im.set_pixel(6 * i + x, y, Color.WHITE)
		_places[c] = Rect2(6 * i, 0, 5, 7)
		i += 1
	_letters = ImageTexture.create_from_image(im)
	var g := Image.create(320, 340, false, Image.FORMAT_RGBA8)
	for y in 340:
		for x in 320:
			var v := (x * 397 + y * 991 + x * y * 139) % 101
			if v < 7:
				g.set_pixel(x, y, Color("301e1f") if v < 4 else Color("1c1116"))
	_grain = ImageTexture.create_from_image(g)


static func wide(t: String, space := 6) -> int:
	return t.length() * space - space + 5


## Letters around `x`. Their shadow is one pixel lower.
static func text(c: CanvasItem, x: float, y: float, t: String, col := BONE, space := 6) -> void:
	text_from(c, roundf(x - wide(t, space) / 2.0), y, t, col, space)


static func text_from(c: CanvasItem, x: float, y: float, t: String, col := BONE, space := 6) -> void:
	if _letters == null:
		_make()
	t = t.to_upper()
	for layer in [1, 0]:
		for i in t.length():
			if t[i] in _places:
				var at := Rect2(roundf(x) + i * space, roundf(y) + layer, 5, 7)
				c.draw_texture_rect_region(_letters, at, _places[t[i]], DEEP if layer else col)


## Text in lines of at most `most` letters.
static func wrap(t: String, most: int) -> PackedStringArray:
	var lines := PackedStringArray()
	var now := ""
	for word in t.split(" ", false):
		if now != "" and now.length() + 1 + word.length() > most:
			lines.append(now)
			now = word
		else:
			now = word if now == "" else now + " " + word
	if now != "":
		lines.append(now)
	return lines


static func px(c: CanvasItem, x: float, y: float, col: Color, w := 1.0, h := 1.0) -> void:
	c.draw_rect(Rect2(roundf(x), roundf(y), w, h), col)


## One pixel wide, through these points.
static func chain(c: CanvasItem, p: PackedVector2Array, col: Color, down := 0.0) -> void:
	c.draw_set_transform(Vector2(0.5, 0.5 + down))
	c.draw_polyline(p, col, -1.0)
	c.draw_set_transform(Vector2.ZERO)


static func fill(c: CanvasItem, p: PackedVector2Array, col: Color) -> void:
	if p.size() >= 3 and not Geometry2D.triangulate_polygon(p).is_empty():
		c.draw_colored_polygon(p, col)


static func knot(c: CanvasItem, at: Vector2, col := COPPER) -> void:
	px(c, at.x - 1, at.y, INK, 3, 2)
	px(c, at.x, at.y - 1, col, 1, 3)
	px(c, at.x - 1, at.y, col, 3)
	px(c, at.x, at.y, BONE)


static func box(c: CanvasItem, r: Rect2, active := false) -> void:
	var a := r.position
	var b := r.end
	var p := PackedVector2Array([Vector2(a.x + 4, a.y), Vector2(b.x - 4, a.y), Vector2(b.x, a.y + 4), Vector2(b.x, b.y - 4),
		Vector2(b.x - 4, b.y), Vector2(a.x + 4, b.y), Vector2(a.x, b.y - 4), Vector2(a.x, a.y + 4), Vector2(a.x + 4, a.y)])
	c.draw_colored_polygon(p.slice(0, 8), Color("56281d") if active else PANEL)
	chain(c, p, DEEP, 1.0)
	chain(c, p, GOLD if active else COPPER)
	px(c, a.x + 5, a.y + 2, BROWN if active else EDGE, r.size.x - 9)
	px(c, a.x + 5, b.y - 2, DEEP, r.size.x - 9)


## A large panel: a box with grain and knots in its corners.
static func frame(c: CanvasItem, r: Rect2) -> void:
	box(c, r)
	if _grain == null:
		_make()
	var inner := r.grow(-4)
	# the grain repeats: some panels are wider than its picture
	for x in range(0, int(inner.size.x), _grain.get_width()):
		for y in range(0, int(inner.size.y), _grain.get_height()):
			var part := Rect2(inner.position + Vector2(x, y), _grain.get_size()).intersection(inner)
			c.draw_texture_rect_region(_grain, part, Rect2(Vector2.ZERO, part.size))
	for x in [r.position.x + 4, r.end.x - 4]:
		for y in [r.position.y + 4, r.end.y - 4]:
			knot(c, Vector2(x, y))


static func rule(c: CanvasItem, x: float, y: float, w: float) -> void:
	px(c, x, y, EDGE, w)
	knot(c, Vector2(roundf(x + w / 2), y))
