extends SceneTree
## Land and take one screenshot: a quick look while changing shaders.
##   tools/screenshots.sh <out dir> tests/quick_shot.gd
var main
func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	_run.call_deferred()
func _run() -> void:
	var w = main.world
	var t0 := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t0 < 60000:
		for i in 30:
			await process_frame
		var h: Dictionary = w.hud()
		if h["mode"] == "walking" and h["jobs"] == 0 and h["voxel_nodes"] > 0 and h["voxel_nodes"] == h["voxel_targets"]:
			break
	for i in 10:
		w.inject_input({"pitch": -0.04})
		await process_frame
	for i in 5:
		await process_frame
	await RenderingServer.frame_post_draw
	var name := "quick"
	root.get_texture().get_image().save_png("user://%s.png" % name)
	print("SHOT ", ProjectSettings.globalize_path("user://%s.png" % name))
	quit()
