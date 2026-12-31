class_name CreatureRig
extends Node
## Animates a creature's model (tools/creature_model.py names the bones): idle and walk
## blended by speed, the parts of a long body and the feet put where they are in the world,
## the feet by inverse kinematics, and wings opened and beaten in the air.
## All in the model's own metres: Godot never sees a hyperbolic coordinate.

## Speed (m/s) at which the walk clip plays at its own pace.
const WALK_SPEED := 1.2
## How long (s) opening the wing cases takes, and wing beats a second.
const OPEN_S := 0.25
const BEATS := 9.0
## The length of a folded wing, as a share of an open one.
const FOLDED := 0.45

var skeleton: Skeleton3D
var tree: AnimationTree
var ik: TwoBoneIK3D
## How many legs it has, and which part of the body (0 is the first) each is on.
var legs := 0
var part_of_leg := PackedInt32Array()
## The bones of the parts behind the first.
var parts := PackedInt32Array()
var targets: Array[Marker3D] = []
var poles: Array[Marker3D] = []
## Where the feet rest, in the model's metres.
var rest := PackedVector3Array()
## Where the feet and knees are after animation and inverse kinematics.
var feet := PackedVector3Array()
var knees := PackedVector3Array()
## Where knees bend to, each in its part's own space.
var _bend := PackedVector3Array()
## Wing cases and wings, left and right; empty for creatures without.
var _cases := PackedInt32Array()
var _wings := PackedInt32Array()
## Wings that stand up like sails when it sits.
var _sails := PackedInt32Array()
var _open := 0.0
var _beat := 0.0


static func attach(model: Node3D) -> CreatureRig:
	var s := CreatureRig.new()
	s.name = "Rig"
	model.add_child(s)
	s._build(model)
	return s


func _build(model: Node3D) -> void:
	skeleton = model.find_children("*", "Skeleton3D", true, false)[0]
	var player: AnimationPlayer = model.find_children("*", "AnimationPlayer", true, false)[0]
	for clip in ["idle", "walk"]:
		player.get_animation(clip).loop_mode = Animation.LOOP_LINEAR
	var blend := AnimationNodeBlendSpace1D.new()
	blend.min_space = 0.0
	blend.max_space = 1.0
	for i in 2:
		var clip := AnimationNodeAnimation.new()
		clip.animation = ["idle", "walk"][i]
		blend.add_blend_point(clip, float(i))
	tree = AnimationTree.new()
	tree.tree_root = blend
	model.add_child(tree)
	tree.anim_player = tree.get_path_to(player)
	tree.active = true

	while skeleton.find_bone("segment_%d" % (parts.size() + 1)) >= 0:
		parts.append(skeleton.find_bone("segment_%d" % (parts.size() + 1)))
	while skeleton.find_bone("femur_%d" % legs) >= 0:
		legs += 1
	if skeleton.find_bone("wing_l") >= 0:
		_cases = [skeleton.find_bone("elytron_l"), skeleton.find_bone("elytron_r")]
		_wings = [skeleton.find_bone("wing_l"), skeleton.find_bone("wing_r")]
		beat_wings(false, 0.0)
	elif skeleton.find_bone("sail_l") >= 0:
		_sails = [skeleton.find_bone("sail_l"), skeleton.find_bone("sail_r")]

	ik = TwoBoneIK3D.new()
	skeleton.add_child(ik)
	ik.setting_count = legs
	for n in legs:
		var foot := skeleton.find_bone("foot_%d" % n)
		rest.append(skeleton.global_transform * skeleton.get_bone_global_rest(foot).origin)
		var t := Marker3D.new()
		t.position = rest[n]
		model.add_child(t)
		targets.append(t)
		ik.set_root_bone_name(n, "femur_%d" % n)
		ik.set_middle_bone_name(n, "tibia_%d" % n)
		ik.set_end_bone_name(n, "foot_%d" % n)
		ik.set_target_node(n, ik.get_path_to(t))
		var part := parts.find(skeleton.get_bone_parent(skeleton.find_bone("femur_%d" % n))) + 1
		part_of_leg.append(part)
		var middle := Vector3.ZERO if part == 0 else skeleton.get_bone_global_rest(parts[part - 1]).origin
		# knees bend toward the pole: up and a little out. Without a pole node
		# Godot leaves the leg as it is.
		_bend.append((rest[n] - middle) * 0.6 + Vector3(0, 2, 0))
		var pole := Marker3D.new()
		pole.position = middle + _bend[n]
		model.add_child(pole)
		poles.append(pole)
		ik.set_pole_node(n, ik.get_path_to(pole))
	feet = rest.duplicate()
	knees = rest.duplicate()
	skeleton.skeleton_updated.connect(_posed)


## How fast it goes (m/s): blends idle into walk.
func set_speed(v: float) -> void:
	tree.set("parameters/blend_position", clampf(v / WALK_SPEED, 0.0, 1.0))


## Pull the feet to these points (from `HyperWorld.creatures`).
func set_feet(at: PackedVector4Array) -> void:
	for n in mini(legs, at.size()):
		var f := at[n]
		targets[n].position = Vector3(f.x, f.y, f.z)


## Put the parts of its body behind the first where they are.
func set_parts(at: Array) -> void:
	for k in mini(parts.size(), at.size()):
		var t: Transform3D = at[k]
		skeleton.set_bone_pose_position(parts[k], t.origin)
		skeleton.set_bone_pose_rotation(parts[k], t.basis.get_rotation_quaternion())
	for n in legs:
		var part := part_of_leg[n]
		if part > 0 and part <= at.size():
			poles[n].position = at[part - 1] * _bend[n]


## `delta` seconds later: wings are out while it flies.
func beat_wings(flies: bool, delta: float) -> void:
	_open = move_toward(_open, 1.0 if flies else 0.0, delta / OPEN_S)
	_beat = fmod(_beat + delta * BEATS, 1.0) if _open > 0.0 else 0.0
	var stroke := sin(TAU * _beat)
	for i in _sails.size():
		# down to the side and up again, twisting a little
		var side := -1.0 if i == 0 else 1.0
		var down := Quaternion(Vector3.BACK, -side * (0.95 + 0.6 * stroke) * _open)
		skeleton.set_bone_pose_rotation(_sails[i], down * Quaternion(Vector3.UP, side * 0.25 * cos(TAU * _beat) * _open))
	if _wings.is_empty():
		return
	for i in 2:
		var side := -1.0 if i == 0 else 1.0
		# the cases swing up and out, the wings from pointing back to pointing sideways
		var case := Quaternion(Vector3.UP, side * 0.75 * _open) * Quaternion(Vector3.RIGHT, -0.55 * _open)
		skeleton.set_bone_pose_rotation(_cases[i], case)
		var out := Quaternion(Vector3.UP, side * (1.35 + 0.12 * cos(TAU * _beat)) * _open)
		var flap := Quaternion(Vector3.BACK, side * (0.15 + 0.6 * stroke) * _open)
		skeleton.set_bone_pose_rotation(_wings[i], flap * out)
		skeleton.set_bone_pose_scale(_wings[i], Vector3(1.0, 1.0, lerpf(FOLDED, 1.0, _open)))


## How far the wings are out: 0 is folded.
func openness() -> float:
	return _open


# Godot puts the animated pose back once the skeleton is drawn, so what inverse
# kinematics did can only be read while the skeleton updates.
func _posed() -> void:
	for n in legs:
		feet[n] = _bone_at("foot_%d" % n)
		knees[n] = _bone_at("tibia_%d" % n)


func _bone_at(bone: String) -> Vector3:
	return skeleton.global_transform * skeleton.get_bone_global_pose(skeleton.find_bone(bone)).origin


func beat_seconds() -> float:
	return _beat / BEATS
