extends SceneTree
## A spider spawned from the console gets a model, walks round a 3 m branch with every
## standing foot where the walker put it, and is gone with the world it was in. Runs
## without drawing (tools/smoke.sh tests/creature_test.gd); --shots takes pictures.
var main
var shots := false

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	shots = "--shots" in OS.get_cmdline_user_args() and DisplayServer.get_name() != "headless"
	_run.call_deferred()

func _check(ok: bool, what: String) -> void:
	if not ok:
		printerr("SMOKE FAILED: ", what)
		quit(1)

func _shot(name: String) -> void:
	if not shots:
		return
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)

func _run() -> void:
	var w = main.world
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 3"]:
		w.console(line)
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if h["mode"] == "walking" and h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	w.inject_input({"pitch": -0.3})
	print(w.console("spawn spider"))
	for i in 20:
		await process_frame
	_check(w.creatures()["models"].size() == 1, "the spider has no model")
	var id: int = w.creatures()["models"][0]
	var spider: CreatureRig = main.get_node("Creatures").rigs[id]
	await _shot("creature_stands")
	print(w.console("gait on"))
	_check(w.gait_marks().size() == 3 + spider.legs, "the gait view misses something")
	await process_frame
	await _shot("creature_gait")

	print(w.console("order 1.5 0.3"))
	var worst := 0.0
	var stood := 0
	var stepped := 0
	var fastest := 0.0
	var t0 := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t0 < 12000:
		await process_frame
		# the world has not moved on yet: this is what the last frame showed
		var c: Dictionary = w.creatures()
		if c["models"].size() != 1:
			_check(false, "the spider was lost")
			return
		fastest = maxf(fastest, c["speeds"][0])
		for n in spider.legs:
			var f: Vector4 = c["feet"][n]
			if f.w == 1.0:
				stood += 1
				worst = maxf(worst, spider.feet[n].distance_to(Vector3(f.x, f.y, f.z)))
			elif f.w == 2.0:
				stepped += 1
	print("%d standing and %d stepping feet, at most %.4f m off; up to %.2f m/s" % [stood, stepped, worst, fastest])
	_check(stood > 200 and stepped > 100 and fastest > 1.2, "it did not walk")
	_check(worst < 0.02, "a standing foot is not where it was put")
	await _shot("creature_walked")

	# frozen, it does not move at all, animation included
	w.console("time 0")
	for i in 3:
		await process_frame
	var pose := spider.feet + spider.knees
	for i in 30:
		await process_frame
		for n in pose.size():
			_check(pose[n].distance_to((spider.feet + spider.knees)[n]) < 1e-4, "it moves while the world is frozen")
	w.console("time 1")
	print(w.console("gait off"))
	_check(w.gait_marks().is_empty(), "the gait view stays on")

	# a new world takes its creatures along
	w.console("world cylinder 5")
	for i in 3:
		await process_frame
	_check(w.creatures()["models"].is_empty(), "a creature of the old world is left")
	_check(main.get_node("Creatures").rigs.is_empty(), "the script still poses it")
	print("SMOKE OK")
	quit()
