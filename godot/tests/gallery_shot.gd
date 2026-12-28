extends SceneTree
## Stand models of tools/slice on a branch and take pictures close by and from afar:
## tools/screenshots.sh <out dir> tests/gallery_shot.gd items/wood stations/loom ...
var main

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	_run.call_deferred()

func _shot(name: String) -> void:
	for i in 3:
		await process_frame
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)
	print("SHOT ", name)

func _run() -> void:
	var w = main.world
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 30"]:
		w.console(line)
	for i in 1200:
		await process_frame
		var h: Dictionary = w.hud()
		if h["mode"] == "walking" and h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	var names := OS.get_cmdline_user_args()
	names.remove_at(names.find("--shots"))
	var ids := []
	var across := 1.3
	for i in names.size():
		var side := (i - (names.size() - 1) / 2.0) * across
		for ahead in [3.2, 14.0]:
			var id: int = w.spawn_model("res://models/%s.glb" % names[i], ahead, side)
			if id == 0:
				printerr("SMOKE FAILED: no ", names[i])
	w.inject_input({"pitch": -0.2})
	await _shot("gallery")
	print("SMOKE OK")
	quit()
