class_name Spider
extends Node
## Animates a spider model (tools/make_spider.py names the bones): idle and walk
## blended by speed, then every foot pulled to a target by inverse kinematics.
## All in the model's own metres: Godot never sees a hyperbolic coordinate.

const LEGS := 8
## Speed (m/s) at which the walk clip plays at its own pace.
const WALK_SPEED := 1.2

var skeleton: Skeleton3D
var tree: AnimationTree
var ik: TwoBoneIK3D
var targets: Array[Marker3D] = []
## Where the feet rest, in the model's metres.
var rest := PackedVector3Array()
## Where the feet and knees are after animation and inverse kinematics.
var feet := PackedVector3Array()
var knees := PackedVector3Array()


static func attach(model: Node3D) -> Spider:
	var s := Spider.new()
	s.name = "Spider"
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
		blend.add_blend_point(clip, float(i), -1, clip.animation)
	tree = AnimationTree.new()
	tree.tree_root = blend
	model.add_child(tree)
	tree.anim_player = tree.get_path_to(player)
	tree.active = true

	ik = TwoBoneIK3D.new()
	skeleton.add_child(ik)
	ik.setting_count = LEGS
	for n in LEGS:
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
		# knees bend toward the pole: up and a little out. Without a pole node
		# Godot leaves the leg as it is.
		var pole := Marker3D.new()
		pole.position = rest[n] * 0.6 + Vector3(0, 2, 0)
		model.add_child(pole)
		ik.set_pole_node(n, ik.get_path_to(pole))
	feet = rest.duplicate()
	knees = rest.duplicate()
	skeleton.skeleton_updated.connect(_posed)


## How fast it goes (m/s): blends idle into walk.
func set_speed(v: float) -> void:
	tree.set("parameters/blend_position", clampf(v / WALK_SPEED, 0.0, 1.0))


## Pull the feet to these points (from `HyperWorld.model_feet`); w = 0 lets go.
func set_feet(feet: PackedVector4Array) -> void:
	for n in mini(LEGS, feet.size()):
		var f := feet[n]
		targets[n].position = Vector3(f.x, f.y, f.z)


# Godot puts the animated pose back once the skeleton is drawn, so what inverse
# kinematics did can only be read while the skeleton updates.
func _posed() -> void:
	for n in LEGS:
		feet[n] = _bone_at("foot_%d" % n)
		knees[n] = _bone_at("tibia_%d" % n)


func _bone_at(bone: String) -> Vector3:
	return skeleton.global_transform * skeleton.get_bone_global_pose(skeleton.find_bone(bone)).origin
