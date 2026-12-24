class_name Creatures
extends Node
## Poses the creatures' models: `HyperWorld` adds, places and removes them. This must
## come after the world in the tree, so that it sees this frame's feet.

var world: Node
## Model id -> Spider.
var spiders := {}


func _process(delta: float) -> void:
	var c: Dictionary = world.creatures()
	var models: PackedInt64Array = c["models"]
	var speeds: PackedFloat32Array = c["speeds"]
	var feet: PackedVector4Array = c["feet"]
	for id in spiders.keys():
		if id not in models:
			spiders.erase(id)
	for i in models.size():
		var id := models[i]
		if id not in spiders:
			var made := Spider.attach(world.model_node(id))
			# they move by the world's time, which can be slow or stand still
			made.tree.callback_mode_process = AnimationMixer.ANIMATION_CALLBACK_MODE_PROCESS_MANUAL
			spiders[id] = made
		var s: Spider = spiders[id]
		s.set_speed(absf(speeds[i]))
		s.set_feet(feet.slice(i * Spider.LEGS, (i + 1) * Spider.LEGS))
		s.tree.advance(delta * c["time_scale"])
