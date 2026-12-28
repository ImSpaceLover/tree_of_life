extends SceneTree
## Culling must not change the picture: frames with it on and off, compared pixel by
## pixel (tools/screenshots.sh <out> tests/cull_test.gd). Without drawing it only
## checks the counts.
var main
var bad := 0

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	_run.call_deferred()

func _picture() -> Image:
	await process_frame
	await RenderingServer.frame_post_draw
	return root.get_texture().get_image()

func _differ(a: Image, b: Image) -> int:
	var n := 0
	for y in a.get_height():
		for x in a.get_width():
			n += int(a.get_pixel(x, y) != b.get_pixel(x, y))
	return n

func _run() -> void:
	var w = main.world
	var draws := DisplayServer.get_name() != "headless"
	root.size = Vector2i(480, 270)
	for line in ["param view 1.5", "param voxel_range 0.15", "param voxel_m 1.0"]:
		w.console(line)
	for i in 2000:
		await process_frame
		var h: Dictionary = w.hud()
		if h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0 and h["uploads_pending"] == 0:
			break
	main.hud.visible = false
	print(w.console("time 0"))
	for i in 5:
		await process_frame
	for turn in 4:
		w.inject_input({"yaw": PI / 2, "pitch": 0.5 if turn == 0 else 0.0})
		for i in 3:
			await process_frame
		var on: Dictionary = w.hud()
		print("view %d: %s" % [turn, w.console("cull")])
		if on["meshes_drawn"] >= on["meshes"] or on["meshes_drawn"] == 0:
			bad += 1
		if draws:
			var a := await _picture()
			w.console("cull off")
			var b := await _picture()
			var differ := _differ(a, b)
			print("view %d: %d pixels differ" % [turn, differ])
			bad += int(differ > 0)
			b.save_png("user://cull_view_%d_all.png" % turn)
			w.console("cull on")
			a.save_png("user://cull_view_%d.png" % turn)
	print(w.console("cull freeze"))
	w.inject_input({"yaw": PI})
	if draws:
		(await _picture()).save_png("user://cull_frozen.png")
	print(w.console("cull thaw"))
	print("SMOKE OK" if bad == 0 else "SMOKE FAILED: culling changed the picture or culls nothing")
	quit(int(bad > 0))
