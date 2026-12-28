extends SceneTree
## Pictures of what lives and moves in the living tree: every creature, a strand of silk,
## a bridge, the currents, and what Perception shows, and what they cost to draw:
## tools/screenshots.sh <out dir> tests/life_shot.gd
var main

func _process(_delta: float) -> bool:
	return Time.get_ticks_msec() > 200000

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	root.add_child(main)
	_run.call_deferred()

func _shot(name: String) -> void:
	for i in 3:
		await process_frame
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)
	print("SHOT ", name, ": ", Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME), " draw calls, ",
		Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME), " triangles")

func _run() -> void:
	var w = main.world
	RenderingServer.render_loop_enabled = false
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	RenderingServer.render_loop_enabled = true
	for i in 10:
		await process_frame
	for kind in ["threadling", "weaver", "centipede", "feeder", "beetle"]:
		print(w.console("spawn %s 6" % kind))
		for i in 12:
			await process_frame
		await _shot(kind)
		w.console("creatures none")
	print("SMOKE OK")
	quit()
