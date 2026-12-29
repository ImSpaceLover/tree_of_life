class_name Stage
extends SubViewport
## The station you are at, as the model that stands in the world, for the screen behind the
## panels. It is as sharp as the screen allows. Its colours are already multiplied by how much
## of a pixel they cover, see Sheet._back.

## The middle of the loom's web and the hoop that holds it (m), as in tools/slice/items.py.
const HUB := Vector3(0, 0.92, 0.018)
const HOOP := 0.6
## Of each station: its square on the sheet, what the camera looks at, how far that is and
## from how high (m, m, radians), and how much of it fits into half the square (m).
const VIEWS := {
	"loom": {"at": Rect2(130, -24, 380, 380), "look": HUB, "far": 6.0, "pitch": 0.0, "half": HOOP * 190.0 / 107.0},
	"grafting": {"at": Rect2(174, 0, 300, 300), "look": Vector3(0, 0.72, 0), "far": 6.0, "pitch": 0.28, "half": 1.22},
}

var shown := ""
var model: Node3D
var camera := Camera3D.new()
var _age := 0.0


func _init() -> void:
	own_world_3d = true
	transparent_bg = true
	msaa_3d = Viewport.MSAA_4X
	render_target_update_mode = SubViewport.UPDATE_DISABLED
	add_child(camera)
	camera.near = 1.0
	camera.far = 12.0
	var air := Environment.new()
	air.background_mode = Environment.BG_COLOR
	# Color.TRANSPARENT is white, and would shine through at every edge
	air.background_color = Color(0, 0, 0, 0)
	air.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	air.ambient_light_color = Color("b9a4b4")
	air.ambient_light_energy = 0.5
	camera.environment = air
	for lamp in [[Vector3(-0.7, -0.5, 0), Color("ffe6c8"), 0.85], [Vector3(-0.2, 2.2, 0), Color("6fa7c4"), 0.35]]:
		var light := DirectionalLight3D.new()
		light.rotation = lamp[0]
		light.light_color = lamp[1]
		light.light_energy = lamp[2]
		add_child(light)


## Put this station on, or nothing.
func present(station: String) -> void:
	if station == shown:
		return
	shown = station
	if model:
		model.queue_free()
		model = null
	render_target_update_mode = SubViewport.UPDATE_ALWAYS if station != "" else SubViewport.UPDATE_DISABLED
	if station == "":
		return
	model = load("res://models/stations/%s.glb" % station).instantiate()
	add_child(model)
	_age = 0.0
	var view: Dictionary = VIEWS[station]
	camera.fov = rad_to_deg(2.0 * atan(view.half / view.far))
	var away := Vector3(0, sin(view.pitch), cos(view.pitch)) * float(view.far)
	camera.look_at_from_position(view.look + away, view.look)


## The loom stands still under its web. The other station sways a little.
func turn(delta: float) -> void:
	if shown == "grafting":
		_age += delta
		model.rotation.y = 0.3 + 0.3 * sin(_age * 0.4)


## Where on the sheet a place of the model is.
func on_sheet(p: Vector3) -> Vector2:
	var at: Rect2 = VIEWS[shown].at
	return at.position + camera.unproject_position(p) * at.size / Vector2(size)


func draw(on: CanvasItem, corner: Vector2, k: float) -> void:
	if shown == "":
		return
	var at: Rect2 = VIEWS[shown].at
	var wide := Vector2i((at.size * k).round())
	if size != wide:
		size = wide
	on.draw_texture_rect(get_texture(), Rect2((corner + at.position * k).round(), wide), false)
