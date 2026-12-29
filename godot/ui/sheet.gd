class_name Sheet
extends Control
## A screen drawn at 640 x 360 and scaled up with hard pixels. Pictures on it are finer.

const SIZE := Vector2(640, 360)
const ART := "res://ui/art/"

var _frames: Control
## Under the sheet: the shade on the world, and models.
var _back: Control
var _pictures := {}
## What can be pressed: [place, what it does].
var _hot: Array = []
var _over := Vector2(-1, -1)
# pictures waiting for the finer layer: [texture, place, colour]
var _art: Array = []
var _port: SubViewport


class Layer:
	extends Control
	var drawn: Callable

	func _draw() -> void:
		drawn.call(self)


func _make_sheet(draw: Callable) -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_port = SubViewport.new()
	_port.size = SIZE
	_port.transparent_bg = true
	_port.disable_3d = true
	_port.canvas_item_default_texture_filter = Viewport.DEFAULT_CANVAS_ITEM_TEXTURE_FILTER_NEAREST
	_port.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	add_child(_port)
	_frames = Layer.new()
	_frames.drawn = draw
	_frames.size = SIZE
	_port.add_child(_frames)
	texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	_back = Layer.new()
	_back.drawn = _draw_back
	_back.show_behind_parent = true
	_back.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_back.material = CanvasItemMaterial.new()
	_back.material.blend_mode = CanvasItemMaterial.BLEND_MODE_PREMULT_ALPHA
	add_child(_back)


func _redraw() -> void:
	_frames.queue_redraw()
	_back.queue_redraw()
	queue_redraw()


func _picture(name: String) -> Texture2D:
	if not _pictures.has(name):
		var path := ART + name + ".png"
		_pictures[name] = load(path) if ResourceLoader.exists(path) else null
	return _pictures[name]


func _scale() -> float:
	return minf(size.x / SIZE.x, size.y / SIZE.y)


func _corner() -> Vector2:
	return ((size - SIZE * _scale()) / 2.0).round()


## Where on the sheet a place on the screen is.
func _on_sheet(at: Vector2) -> Vector2:
	return (at - _corner()) / _scale()


func _icon(name: String, x: float, y: float, w: float, col := Color.WHITE) -> void:
	_image(_picture(name), Rect2(x - w / 2.0, y - w / 2.0, w, w), col)


func _image(what: Texture2D, at: Rect2, col := Color.WHITE) -> void:
	if what:
		_art.append([what, at, col])


## How dark the world behind the sheet gets.
func _shade() -> Color:
	return Color.TRANSPARENT


func _draw_back(c: Control) -> void:
	var s := _shade()
	if s.a > 0.0:
		c.draw_rect(Rect2(Vector2.ZERO, size), Color(s.r * s.a, s.g * s.a, s.b * s.a, s.a))
	_draw_behind(c, _corner(), _scale())


## What lies between the darkened world and the sheet.
func _draw_behind(_c: Control, _corner_at: Vector2, _k: float) -> void:
	pass


func _draw() -> void:
	var k := _scale()
	var o := _corner()
	draw_texture_rect(_port.get_texture(), Rect2(o, SIZE * k), false)
	for a in _art:
		var at: Rect2 = a[1]
		var wide := (at.size * k).round().max(Vector2.ONE)
		draw_texture_rect(a[0], Rect2((o + at.get_center() * k - wide / 2.0).round(), wide), false, a[2])


func _button(c: Control, r: Rect2, label: String, act: Callable, active := false) -> void:
	var over := r.has_point(_over)
	Pixels.box(c, r, active)
	Pixels.text(c, r.get_center().x, r.position.y + floorf((r.size.y - 7) / 2), label, Pixels.GOLD if active or over else Pixels.BONE)
	_hot.append([r, act])
