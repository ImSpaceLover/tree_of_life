class_name Threads
extends MeshInstance3D
## Everything in the living tree that is only light: silk strands, the currents between
## fruits, bursts, and the creatures that Perception shows. Rebuilt every frame in the
## camera's own space (`HyperWorld.threads`), where straight lines stay straight.

const SHADER := """
shader_type spatial;
render_mode unshaded, cull_disabled, blend_add, depth_draw_never, shadows_disabled, fog_disabled;
void fragment() {
	ALBEDO = COLOR.rgb;
	ALPHA = COLOR.a;
}
"""
const SILK := Color(0.9, 0.95, 1.0, 0.9)
const CURRENT := Color(0.35, 0.85, 0.75, 0.5)
const AWAY := Color(1.0, 0.7, 0.35, 0.6)
const LIFE := Color(1.0, 0.55, 0.3, 0.9)
## Motes in each current, and how far one goes in a second (share of the way).
const MOTES := 14
const FLOW := 0.12

var world: Node
var _mesh := ImmediateMesh.new()
var _seen: MeshInstance3D
var _seen_mesh := ImmediateMesh.new()


func _ready() -> void:
	mesh = _mesh
	var mat := ShaderMaterial.new()
	mat.shader = Shader.new()
	mat.shader.code = SHADER
	material_override = mat
	extra_cull_margin = 16384.0
	# life shows through wood
	_seen = MeshInstance3D.new()
	_seen.mesh = _seen_mesh
	_seen.extra_cull_margin = 16384.0
	var through := ShaderMaterial.new()
	through.shader = Shader.new()
	through.shader.code = SHADER.replace("depth_draw_never", "depth_draw_never, depth_test_disabled")
	_seen.material_override = through
	add_child(_seen)


func _process(_delta: float) -> void:
	_mesh.clear_surfaces()
	_seen_mesh.clear_surfaces()
	var t: Dictionary = world.threads()
	if t.is_empty():
		return
	var unit: float = t["unit"]
	var quads: Array = []
	var strands: PackedVector3Array = t["strands"]
	for i in range(0, strands.size(), 2):
		_ribbon(quads, strands[i], strands[i + 1], 0.035 * unit, SILK)
	var currents: PackedVector3Array = t["currents"]
	var time: float = t["tick"] / 60.0
	var clear: float = 1.0 if t["perceives"] else 0.35
	for i in t["away"].size():
		var a := currents[2 * i]
		var b := currents[2 * i + 1]
		var col := AWAY if t["away"][i] else CURRENT
		col.a *= clear
		if t["perceives"]:
			_ribbon(quads, a, b, 0.05 * unit, Color(col, col.a * 0.4))
		for k in MOTES:
			var s := fmod((k + 0.37 * (i % 3)) / MOTES + time * FLOW, 1.0)
			var fade := clampf(minf(s, 1.0 - s) * 8.0, 0.0, 1.0)
			var at := a.lerp(b, s)
			var along := a.lerp(b, minf(s + 0.02, 1.0))
			# a slow swirl round the line
			var side := at.cross(b - a).normalized() * sin(time * 1.7 + k * 2.4) * 0.8 * unit
			_ribbon(quads, at + side, along + side, 0.12 * unit, Color(col, col.a * fade))
	for b: Vector4 in t["bursts"]:
		var at := Vector3(b.x, b.y, b.z)
		var s := b.w / 0.66
		for k in 7:
			var a := TAU * k / 7.0 + 0.4
			var d := Vector3(cos(a), sin(a), 0.0)
			_ribbon(quads, at + d * (0.2 + 1.1 * s) * unit, at + d * (0.5 + 1.3 * s) * unit, 0.09 * unit * (1.0 - s), Color(1.0, 0.75, 0.4, 1.0 - s))
	_commit(_mesh, quads)
	var marks: Array = []
	for at: Vector3 in t["life"]:
		var r := maxf(0.25 * unit, at.length() * 0.008)
		for q in [[Vector3(0, 1, 0), Vector3(1, 0, 0)], [Vector3(1, 0, 0), Vector3(0, -1, 0)], [Vector3(0, -1, 0), Vector3(-1, 0, 0)], [Vector3(-1, 0, 0), Vector3(0, 1, 0)]]:
			_ribbon(marks, at + q[0] * r, at + q[1] * r, r * 0.16, LIFE)
	_commit(_seen_mesh, marks)


## A flat band from a to b that faces the eye.
func _ribbon(quads: Array, a: Vector3, b: Vector3, wide: float, col: Color) -> void:
	if a.z > 0.0 and b.z > 0.0:
		return
	var side := (b - a).cross((a + b) / 2.0).normalized() * wide / 2.0
	quads.append([a - side, a + side, b + side, b - side, col])


func _commit(into: ImmediateMesh, quads: Array) -> void:
	if quads.is_empty():
		return
	into.surface_begin(Mesh.PRIMITIVE_TRIANGLES)
	for q in quads:
		for i in [0, 1, 2, 0, 2, 3]:
			into.surface_set_color(q[4])
			into.surface_add_vertex(q[i])
	into.surface_end()
