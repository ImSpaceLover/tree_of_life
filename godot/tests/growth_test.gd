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
	if not await aim(self, w):
		print("SMOKE FAILED aiming at ", w.living_info().target_name)
		quit(1)
		return
	w.inject_input({"dig": true})
	for i in 60:
		await process_frame
		if w.has_method("growth_wounds") and w.growth_wounds().size() > 0 and w.growth_wounds()[0].w < 1.0:
			# Sever sweeps a crescent and takes everything in it once, so the splinter
			# and whatever grows beside it each break into pieces of their own
			if not w.has_method("growth_pieces") or w.growth_pieces() < 4:
				print("SMOKE FAILED no pieces: ", w.growth_pieces())
				quit(1)
				return
			var until: int = w.living_info().tick + 60
			while w.living_info().tick < until:
				await process_frame
			if w.growth_pieces() != 0:
				print("SMOKE FAILED pieces stayed")
				quit(1)
				return
			print("SMOKE OK")
			quit()
			return
	print("SMOKE FAILED no fresh wound")
	quit(1)


static func aim(tree: SceneTree, w) -> bool:
	# Walk a short way toward the crack and let the view settle before aiming.
	w.inject_input({"yaw": 0.29, "pitch": -0.21})
	await tree.process_frame
	var start: int = w.living_info().tick
	while w.living_info().tick - start < 11:
		w.inject_input({"forward": 1.0})
		await tree.process_frame
	while w.living_info().tick - start < 40:
		await tree.process_frame
	for i in 25:
		if w.living_info().target_name == "Heartwood splinter":
			return true
		w.inject_input({"pitch": 0.025})
		await tree.process_frame
	return false
