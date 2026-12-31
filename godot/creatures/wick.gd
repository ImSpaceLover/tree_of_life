class_name Wick
extends Node3D
## You, as you see yourself: the wizard walking, and wood or a wand in the right hand. The
## world places the root (`HyperWorld.set_traveller`); all here is in the model's metres.

signal footfall

const MODEL := preload("res://models/creatures/wick.glb")
## Speed (m/s) at which the walk clip plays at its own pace.
const STRIDE := 1.6
## The body rests this high above the ground (m).
const HIGH := 0.9
const SWING_S := 0.3
const WANDS := ["twig_wand", "ash_wand", "splinter_wand"]

var skeleton: Skeleton3D
var _tree: AnimationTree
var _held: Node3D
var _arm := -1
var _pace := 0.0
var _walk_time := 0.0
var _cycle: float


func _init() -> void:
	var model: Node3D = MODEL.instantiate()
	model.position.y = -HIGH
	add_child(model)
	skeleton = model.find_children("*", "Skeleton3D", true, false)[0]
	var player: AnimationPlayer = model.find_children("*", "AnimationPlayer", true, false)[0]
	for clip in ["idle", "walk"]:
		player.get_animation(clip).loop_mode = Animation.LOOP_LINEAR
	_cycle = player.get_animation("walk").length
	var root := AnimationNodeBlendTree.new()
	var blend := AnimationNodeBlend2.new()
	for clip in ["idle", "walk"]:
		var a := AnimationNodeAnimation.new()
		a.animation = clip
		root.add_node(clip, a)
	var pace := AnimationNodeTimeScale.new()
	root.add_node("pace", pace)
	root.connect_node("pace", 0, "walk")
	root.add_node("mix", blend)
	root.connect_node("mix", 0, "idle")
	root.connect_node("mix", 1, "pace")
	root.connect_node("output", 0, "mix")
	_tree = AnimationTree.new()
	_tree.tree_root = root
	model.add_child(_tree)
	_tree.anim_player = _tree.get_path_to(player)
	_tree.callback_mode_process = AnimationMixer.ANIMATION_CALLBACK_MODE_PROCESS_MANUAL
	_tree.active = true
	_arm = skeleton.find_bone("arm_r")
	var hand := BoneAttachment3D.new()
	hand.name = "Hand"
	skeleton.add_child(hand)
	hand.bone_name = "wand"
	_held = Node3D.new()
	# the grip is in the fist, and the tip leans out, where you see it
	_held.rotation = Vector3(-0.35, 0.0, -0.55)
	hand.add_child(_held)
	# all from the start: the world gives its material only to what is here when it takes
	# the model over (`HyperWorld.set_traveller`)
	for item: String in WANDS:
		var wand := Node3D.new()
		wand.name = item
		wand.position.y = -0.2
		wand.add_child(load("res://models/items/%s.glb" % item).instantiate())
		wand.visible = false
		_held.add_child(wand)
	# Wood is centred on its length along Z. Stand it up in the same grip.
	var twig: Node3D = preload("res://models/items/wood.glb").instantiate()
	twig.name = "piece_wood"
	twig.rotation.x = -PI / 2.0
	twig.scale = Vector3.ONE * (0.5 / 0.36)
	twig.position = Vector3(0, 0.1, 0.11)
	twig.visible = false
	_held.add_child(twig)


## Only tools with a model in the fist are shown.
func hold(item: String) -> void:
	for c in _held.get_children():
		c.visible = c.name == item


## `swung` ticks ago the wand or twig was swung.
func pose(speed: float, grounded: bool, swung: int, delta: float) -> void:
	_pace = lerpf(_pace, clampf(speed / STRIDE, 0.0, 1.0) if grounded else 0.0, minf(10.0 * delta, 1.0))
	_tree.set("parameters/mix/blend_amount", _pace)
	var rate := clampf(speed / STRIDE, 0.6, 2.2)
	_tree.set("parameters/pace/scale", rate)
	# Opposite feet reach the front at 1/4 and 3/4 of the walk cycle.
	var before := _walk_time
	_walk_time = fmod(before + rate * delta, _cycle)
	if grounded and speed > 0.2 and _pace > 0.15 and delta > 0.0:
		if floori(2.0 * before / _cycle + 0.5) != floori(2.0 * (before + rate * delta) / _cycle + 0.5):
			footfall.emit()
	_tree.advance(delta)
	var t := swung / 60.0 / SWING_S
	if t < 1.0 and _arm >= 0:
		var up := sin(PI * sqrt(t)) * 1.5
		var turn := Quaternion(Vector3.RIGHT, up)
		skeleton.set_bone_pose_rotation(_arm, turn * skeleton.get_bone_pose_rotation(_arm))
