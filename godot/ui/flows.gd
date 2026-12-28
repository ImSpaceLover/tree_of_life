class_name Flows
extends Node3D
## The currents that Perception shows: thousands of specks in each that all drift one way
## (shaders/current.gdshader). Their places are worked out on the graphics card, from the
## line each current is on (`HyperWorld.threads`).

const FULL := 10000
const FEW := 8000
## So fast (m/s) they drift; at the current's own speed while it carries you.
const DRIFT := 26.0
const RIDE := 110.0
const SPEEDS := [0.85, 1.0, 1.2]
## After so far (m) they begin again: the length of the longer stretch in the shader.
const AGAIN := 2000.0

var _mesh: ArrayMesh
var _drawn: Array[MeshInstance3D] = []
var _come := [0.0, 0.0, 0.0]


func show_all(t: Dictionary, delta: float) -> void:
	var lines: PackedVector4Array = t.get("currents", PackedVector4Array())
	for k in 3:
		_come[k] = fmod(_come[k] + delta * SPEEDS[k] * (RIDE if t.get("riding", false) else DRIFT), AGAIN)
	@warning_ignore("integer_division")
	var many := lines.size() / 5
	while _drawn.size() < many:
		_drawn.append(_one())
	for i in _drawn.size():
		_drawn[i].visible = i < many
		if i >= many:
			continue
		var mat: ShaderMaterial = _drawn[i].material_override
		for k in 5:
			mat.set_shader_parameter(["at", "way", "aside", "above", "line"][k], lines[5 * i + k])
		var mid := lines[5 * i + 4].x
		mat.set_shader_parameter("come", Vector3(fposmod(_come[0] - mid, AGAIN), fposmod(_come[1] - mid, AGAIN), fposmod(_come[2] - mid, AGAIN)))
		mat.set_shader_parameter("r_m", t["r_m"])
		mat.set_shader_parameter("klein_scale", t["unit"] * t["r_m"])


func _one() -> MeshInstance3D:
	if _mesh == null:
		_mesh = _dice()
	var m := MeshInstance3D.new()
	m.mesh = _mesh
	m.extra_cull_margin = 16384.0
	var mat := ShaderMaterial.new()
	mat.shader = load("res://shaders/current.gdshader")
	m.material_override = mat
	add_child(m)
	return m


func _dice() -> ArrayMesh:
	var rng := RandomNumberGenerator.new()
	rng.seed = 7
	var at := PackedVector3Array()
	var corner := PackedVector2Array()
	var dice := PackedVector2Array()
	for i in FULL + FEW:
		# most are close to the middle, one in four farther out
		var wide := 2.4 if rng.randf() < 0.25 else 0.75
		var p := Vector3(rng.randf(), rng.randfn(0.0, wide), rng.randfn(0.0, wide))
		var d := Vector2(rng.randi_range(0, 2) + (0 if i < FULL else 3), rng.randf())
		for c in [Vector2(0, 0), Vector2(1, 0), Vector2(1, 1), Vector2(0, 0), Vector2(1, 1), Vector2(0, 1)]:
			at.append(p)
			corner.append(c)
			dice.append(d)
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = at
	arrays[Mesh.ARRAY_TEX_UV] = corner
	arrays[Mesh.ARRAY_TEX_UV2] = dice
	var m := ArrayMesh.new()
	m.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return m
