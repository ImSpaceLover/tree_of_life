class_name Threads
extends MeshInstance3D
## Everything in the living tree that is only light: silk strands, bursts, and what
## Perception shows: currents and creatures. Rebuilt every frame in the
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
const LIFE := Color(1.0, 0.55, 0.3, 0.9)

var world: Node
var _mesh := ImmediateMesh.new()
var _seen: MeshInstance3D
var _seen_mesh := ImmediateMesh.new()
var _flows := Flows.new()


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
	add_child(_flows)


func _process(delta: float) -> void:
	_mesh.clear_surfaces()
	_seen_mesh.clear_surfaces()
	var t: Dictionary = world.threads()
	_flows.show_all(t, delta)
	_areas(t.get("areas", []))
	if t.is_empty():
		return
	var unit: float = t["unit"]
	var quads: Array = []
	_magic(quads, t, unit)
	var strands: PackedVector3Array = t["strands"]
	for i in range(0, strands.size(), 2):
		_ribbon(quads, strands[i], strands[i + 1], 0.035 * unit, SILK)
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

# Share geometry and shader across casts. Each visible volume has its own uniforms.
const SHELL := """
shader_type spatial;
render_mode unshaded, blend_add, depth_draw_never, cull_disabled, shadows_disabled, fog_disabled;
uniform vec3 ink : source_color;
uniform int kind;
uniform float strength;
void fragment() {
	vec2 p = floor(UV * vec2(192.,96.)) / vec2(192.,96.);
	float rim = pow(1.0 - abs(dot(NORMAL,VIEW)), 3.);
	float x = p.x * 6.283185;
	float y = p.y;
	float t = floor(TIME*12.)/12.;
	float line = 0.;
	if (kind == 0) {
		// Bind. Pairs of twining briars.
		float braid = sin(4.*x+2.*y+t)*.064;
		line = 1.-step(.018,abs(abs(fract(y*4.)-.5)-abs(braid)*2.));
	} else if (kind == 1) {
		// Float. Staggered rising chevrons.
		float u = fract(p.x*16.)-.5;
		line = (1.-step(.065,abs(fract(y*5.+t*.75+abs(u)*.62)-.5)))*(1.-step(.33,abs(u)));
	} else if (kind == 2) {
		line = 1.-step(.053,abs(fract(y*5.+.32*sin(3.*x-t*5.))-.5));
	} else if (kind == 3) {
		line = 1.-step(.034,abs(fract(y*8.-t*2.)-.5));
	} else {
		line = step(.88,fract(13.*p.x))*step(.79,fract(9.*y));
	}
	float glint = step(.978,fract(sin(dot(p,vec2(55.3,38.7)))*893.));
	ALBEDO = ink*(1.1+rim+glint*.4);
	ALPHA = strength*min(.92,.026+.66*rim+.26*line+.19*glint);
}
"""
const HUES := {
	"graft_bind": Color("a9e755"), "graft_float": Color("38f7c8"),
	"graft_sail": Color("63bcff"), "graft_perception": Color("52ffe1"),
	"graft_impulse": Color("ff913e")
}
var _shells: Array[MeshInstance3D] = []
var _orb := SphereMesh.new()
var _skin := Shader.new()


func _areas(areas: Array) -> void:
	if _skin.code.is_empty():
		_skin.code = SHELL
		_orb.radius = 1.0
		_orb.height = 2.0
		_orb.radial_segments = 32
		_orb.rings = 16
	while _shells.size() < areas.size():
		var node := MeshInstance3D.new()
		var mat := ShaderMaterial.new()
		mat.shader = _skin
		node.mesh = _orb
		node.material_override = mat
		add_child(node)
		_shells.append(node)
	for i in _shells.size():
		var node := _shells[i]
		node.visible = i < areas.size()
		if not node.visible:
			continue
		var a: Dictionary = areas[i]
		var phase: float = a.phase
		var mat: ShaderMaterial = node.material_override
		mat.set_shader_parameter("ink", HUES[a.id])
		mat.set_shader_parameter("kind", HUES.keys().find(a.id))
		mat.set_shader_parameter("strength", 0.78 if phase < 0 else 1.0 - phase)
		node.position = a.at
		node.scale = Vector3.ONE * a.radius * (1.0 if phase < 0 else 1.0 - 0.86 * pow(1.0 - phase, 4.0))


func _magic(quads: Array, t: Dictionary, unit: float) -> void:
	var plans: PackedVector3Array = t.plans
	for i in range(0, plans.size(), 2):
		for n in 16:
			_ribbon(quads, plans[i].lerp(plans[i+1], n/16.0), plans[i].lerp(plans[i+1], (n+0.78)/16.0), 0.32 * unit, Color(0.25, 0.85, 1, 0.55))
	var blades: PackedVector3Array = t.blades
	for i in range(0, blades.size(), 26):
		for n in 12:
			var j := i + n*2
			quads.append([blades[j], blades[j+1], blades[j+3], blades[j+2], Color(1, 0.48, 0.09, 1.0-n/12.0)])
			_ribbon(quads, blades[j+1], blades[j+3], 0.045*unit, Color(1, 0.94, 0.55, 1.0-n/12.0))
	for mark: Vector4 in t.marks:
		var p := Vector3(mark.x, mark.y, mark.z)
		if p.z >= 0:
			continue
		var size := maxf(unit * 0.055, -p.z * 0.002)
		for k in 2:
			if (int(mark.w) & (1 << k)) == 0:
				continue
			var rows := [14, 17, 21, 17, 14] if k == 0 else [17, 27, 27, 14, 4]
			var col := Color("70ffe2") if k == 0 else Color("88caff")
			for y in 5:
				for x in 5:
					if (rows[y] & (1 << x)) == 0:
						continue
					var a := p + Vector3(x-2.5, 2.5-y, 0)*size
					quads.append([a, a+Vector3.RIGHT*size, a+Vector3(1,-1,0)*size, a+Vector3.DOWN*size, col])
			p.x += size * 6
