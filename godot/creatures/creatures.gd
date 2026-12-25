class_name Creatures
extends Node
## Poses the creatures' models: `HyperWorld` adds, places and removes them. This must
## come after the world in the tree, so that it sees this frame's feet.

var world: Node
## Model id -> CreatureRig.
var rigs := {}


func _process(delta: float) -> void:
	var c: Dictionary = world.creatures()
	var models: PackedInt64Array = c["models"]
	var speeds: PackedFloat32Array = c["speeds"]
	var feet: PackedVector4Array = c["feet"]
	var parts: Array = c["parts"]
	var flies: PackedByteArray = c["flies"]
	for id in rigs.keys():
		if id not in models:
			rigs.erase(id)
	# feet and parts of all of them follow each other
	var foot := 0
	var part := 0
	for i in models.size():
		var id := models[i]
		if id not in rigs:
			var made := CreatureRig.attach(world.model_node(id))
			# they move by the world's time, which can be slow or stand still
			made.tree.callback_mode_process = AnimationMixer.ANIMATION_CALLBACK_MODE_PROCESS_MANUAL
			rigs[id] = made
		var s: CreatureRig = rigs[id]
		s.set_speed(0.0 if flies[i] else absf(speeds[i]))
		s.set_parts(parts.slice(part, part + s.parts.size()))
		part += s.parts.size()
		s.set_feet(feet.slice(foot, foot + s.legs))
		foot += s.legs
		s.beat_wings(flies[i] != 0, delta * c["time_scale"])
		s.tree.advance(delta * c["time_scale"])
