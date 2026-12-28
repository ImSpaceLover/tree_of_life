extends SceneTree
## Wake up in the living tree and take pictures all round:
## tools/screenshots.sh <out dir> tests/tree_shot.gd [seed]
var main

func _process(_delta: float) -> bool:
	return Time.get_ticks_msec() > 240000

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.at_once = true
	root.add_child(main)
	_run.call_deferred()

func _shot(name: String) -> void:
	for i in 3:
		await process_frame
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)
	print("SHOT ", name)

func _press(keys: Dictionary, frames := 1) -> void:
	for i in frames:
		main.world.inject_input(keys)
	while main.world.injected_pending() > 0:
		await process_frame
	await process_frame

func _run() -> void:
	var w = main.world
	for i in 2000:
		await process_frame
		var h: Dictionary = w.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	for i in 60:
		await process_frame
	print("shown ", w.growths_shown(), " ", w.hud()["tris_drawn"])
	for i in 4:
		await _shot("tree_%d" % i)
		await _press({"yaw": PI / 40.0}, 20)
	print("SMOKE OK")
	quit()
