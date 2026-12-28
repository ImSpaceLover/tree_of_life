extends SceneTree
## Stand a model on a thin branch and take pictures: tools/screenshots.sh <out dir>
## tests/model_shot.gd [model]. The world is nearly empty, so it is quick even without a GPU.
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
	var model := "cube"
	for a in OS.get_cmdline_user_args():
		if a.begins_with("model="):
			model = a.trim_prefix("model=")
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 5"]:
		print(line, " -> ", w.console(line))
	var h: Dictionary
	for i in 1200:
		await process_frame
		h = w.hud()
		if h["mode"] == "walking" and h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	var id: int = w.spawn_model(model, 3.0, 0.0)
	print("model ", id)
	if id == 0:
		printerr("SMOKE FAILED: the model was not placed")
		quit(1)
		return
	w.inject_input({"pitch": -0.15})
	await _shot("model_3m")
	w.free_model(id)
	await _shot("model_gone")
	id = w.spawn_model(model, 1.5, 0.0)
	w.spawn_model(model, 8.0, 1.0)
	await _shot("model_near")
	print("SMOKE OK")
	quit()
