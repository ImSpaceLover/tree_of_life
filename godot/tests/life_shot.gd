extends SceneTree
## Pictures of what lives and moves in the living tree: every creature, a strand of silk,
## a bridge, the currents, and what Perception shows, and what they cost to draw:
## tools/screenshots.sh <out dir> tests/life_shot.gd
var main

func _process(_delta: float) -> bool:
	return Time.get_ticks_msec() > 200000

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.at_once = true
	root.add_child(main)
	_run.call_deferred()

func _shot(name: String) -> void:
	RenderingServer.render_loop_enabled = true
	for i in 2:
		await process_frame
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)
	print("SHOT ", name, ": ", Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME), " draw calls, ",
		Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME), " triangles")
	RenderingServer.render_loop_enabled = false

func _run() -> void:
	var w = main.world
	RenderingServer.render_loop_enabled = false
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	print(w.console("order 0 0"))
	for kind in ["centipede", "beetle"]:
		print(w.console("spawn " + kind))
		for i in 30:
			await process_frame
		w.inject_input({"pitch": -0.12})
		await _shot(kind)
		w.inject_input({"pitch": 0.12})
		for i in 12:
			w.inject_input({"yaw": TAU / 60.0})
		for i in 40:
			await process_frame
	print("health ", w.living_info()["health"])
	for line in ["give piece_wood 30", "give graft_bind 1", "give graft_perception 1", "give graft_silk 1", "give piece_heartwood 5", "give fibre 9",
			"give piece_resin 5", "give amber 3", "give silk 6", "give organ_silk 1", "give graft_bolt 1"]:
		w.console(line)
	print(w.craft("grafting"), w.craft("ash_wand"))
	for i in 20:
		w.inject_input({"yaw": PI / 20.0})
	await _frames(60)
	print(w.craft("loom"))
	await _frames(10)
	var bag: Array = w.living_info()["bag"]
	print(w.living_info()["station"], w.graft(1, bag.find("graft_bind")))
	for i in 15:
		w.inject_input({"yaw": PI / 30.0})
	w.inject_input({"pitch": 0.45})
	await _frames(30)
	w.inject_input({"fill": true})
	await _frames(250)
	w.inject_input({"pitch": -0.2, "yaw": 0.3})
	await _frames(20)
	await _shot("bridge")
	# a bolt on its way
	print("bolt ", w.graft(1, _pocket("graft_bolt")))
	w.inject_input({"fill": true})
	await _frames(4)
	await _shot("bolt")
	# a strand over the bark
	print("silk ", w.graft(1, _pocket("graft_silk")))
	for i in 20:
		w.inject_input({"yaw": PI / 20.0})
	await _look(-0.25)
	w.inject_input({"fill": true})
	await _frames(12)
	await _shot("silk")
	# what Perception shows; it takes the loom
	for i in 20:
		w.inject_input({"yaw": PI / 20.0})
	for i in 200:
		if w.graft(2, _pocket("graft_perception")):
			break
		w.inject_input({"forward": 1.0})
		await process_frame
	Input.action_press("steady")
	await _frames(3)
	Input.action_release("steady")
	var t: Dictionary = w.threads()
	print("currents ", t["away"].size(), " strands ", t["strands"].size(), " life ", t["life"].size(), " perceives ", t["perceives"])
	# at the nearest current
	var best := Vector3.ZERO
	for at: Vector3 in t["currents"]:
		if best == Vector3.ZERO or at.length() < best.length():
			best = at
	print("a current ends ", best.length() / t["unit"], " m off")
	w.inject_input({"yaw": atan2(-best.x, -best.z), "pitch": atan2(best.y, Vector2(best.x, best.z).length())})
	await _frames(30)
	await _shot("currents")
	print("SMOKE OK")
	quit()

func _pocket(good: String) -> int:
	return main.world.living_info()["bag"].find(good)

func _look(pitch: float) -> void:
	main.world.inject_input({"pitch": pitch})
	await _frames(20)

func _frames(n: int) -> void:
	for i in n:
		await process_frame
