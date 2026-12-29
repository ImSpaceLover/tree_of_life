extends SceneTree
## Aim at one of the heartwood splinters beside the starting crack.

var main


func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.at_once = true
	root.add_child(main)
	_run.call_deferred()


func _run() -> void:
	var w = main.world
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if i > 60 and h.surface_m < 1.2 and h.voxel_nodes > 0 and h.voxel_nodes == h.voxel_targets and w.living_info().grounded:
			break
	w.inject_input({"yaw": 0.39, "pitch": -0.07})
	for i in 100:
		await process_frame
		var target: String = w.living_info().target_name
		if target == "Heartwood splinter":
			break
		if i < 10:
			w.inject_input({"forward": 1.0})
		elif i % 5 == 0:
			w.inject_input({"pitch": 0.04})
	if w.living_info().target_name != "Heartwood splinter":
		print("SMOKE FAILED aiming at ", w.living_info().target_name)
		quit(1)
		return
	w.inject_input({"dig": true})
	for i in 60:
		await process_frame
		if w.has_method("growth_wounds") and w.growth_wounds().size() > 0 and w.growth_wounds()[0].w < 1.0:
			print("SMOKE OK")
			quit()
			return
	print("SMOKE FAILED no fresh wound")
	quit(1)
