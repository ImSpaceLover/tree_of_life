extends SceneTree
## The centipede and the beetle: models with every standing foot where the walker put it,
## a body whose parts follow the head, wings that open in the air and close on the ground.
## Runs without drawing (tools/smoke.sh tests/kinds_test.gd); --shots takes pictures.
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

func _frames(n: int) -> void:
	for i in n:
		await process_frame

func _seconds(s: float) -> void:
	var t0 := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t0 < 1000.0 * s:
		await process_frame

## The only creature there is, posed; null once it is gone.
func _rig() -> CreatureRig:
	var models: PackedInt64Array = main.world.creatures()["models"]
	_check(models.size() == 1, "there are %d creatures" % models.size())
	return main.get_node("Creatures").rigs.get(models[0]) if models.size() == 1 else null

## Watch it walk: what its feet and parts are off by, at worst (m).
func _watch(seconds: float) -> void:
	var rig := _rig()
	var worst := 0.0
	var part := 0.0
	var stood := 0
	var t0 := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t0 < 1000.0 * seconds:
		await process_frame
		var c: Dictionary = main.world.creatures()
		for n in rig.legs:
			var f: Vector4 = c["feet"][n]
			if f.w == 1.0:
				stood += 1
				worst = maxf(worst, rig.feet[n].distance_to(Vector3(f.x, f.y, f.z)))
		for k in rig.parts.size():
			var at: Transform3D = c["parts"][k]
			part = maxf(part, at.origin.distance_to(rig.skeleton.get_bone_pose_position(rig.parts[k])))
	print("%d standing feet, at most %.4f m off, parts %.4f m" % [stood, worst, part])
	# drawn in software there are few frames
	_check(stood > (2 if shots else 10) * rig.legs, "it does not stand")
	_check(worst < 0.02, "a standing foot is not where it was put")
	_check(part < 0.01, "a part of its body is elsewhere")

func _run() -> void:
	var w = main.world
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 6"]:
		w.console(line)
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if h["mode"] == "walking" and h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	w.inject_input({"pitch": -0.3})
	w.console("order 0 0")

	print(w.console("spawn centipede"))
	await _frames(20)
	var rig := _rig()
	if rig == null:
		return
	_check(rig.legs == 24 and rig.parts.size() == 11, "the centipede's bones are wrong")
	_check(w.creatures()["feet"].size() == 24, "its feet do not match its legs")
	await _shot("centipede_stands")
	w.console("order 1.6 1.2")
	await _watch(4.0)
	await _shot("centipede_turns")
	w.console("order 2.4 -0.8")
	await _watch(3.0)
	await _shot("centipede_walks")
	w.console("gait on")
	await _frames(2)
	_check(w.gait_marks().size() == 3 + 11 + 24, "the gait view misses something")
	await _shot("centipede_gait")
	w.console("gait off")

	w.console("world cylinder 7")
	await _frames(3)
	for i in 600:
		await process_frame
		if w.hud()["mode"] == "walking" and w.hud()["surface_m"] < 1.0:
			break
	w.console("order 0 0")
	print(w.console("spawn beetle"))
	await _frames(20)
	rig = _rig()
	if rig == null:
		return
	_check(rig.legs == 6 and rig.parts.is_empty(), "the beetle's bones are wrong")
	await _shot("beetle_stands")
	w.console("order 1.2 0.8")
	await _watch(4.0)
	await _shot("beetle_walks")
	_check(rig.openness() == 0.0, "its wings are out on the ground")
	w.console("order 0 0.4 2")
	await _seconds(0.8)
	await _shot("beetle_takes_off")
	w.console("order 2 1.5 0")
	await _seconds(1.0)
	_check(w.creatures()["flies"][0] == 1 and rig.openness() == 1.0, "its wings are not out in the air")
	await _shot("beetle_flies")
	w.console("order 0 0")
	await _seconds(3.0)
	_check(w.creatures()["flies"][0] == 0 and rig.openness() == 0.0, "it did not land")
	await _watch(1.5)
	await _shot("beetle_lands")

	# frozen, its wings stand still
	w.console("order 0 0 1")
	await _seconds(0.6)
	w.console("time 0")
	await _frames(3)
	var wing := rig.skeleton.find_bone("wing_l")
	var was := rig.skeleton.get_bone_pose_rotation(wing)
	await _frames(20)
	_check(was.is_equal_approx(rig.skeleton.get_bone_pose_rotation(wing)), "its wings beat while the world is frozen")

	# a save can bring back a spider under the handle a centipede has now
	w.console("time 1")
	w.console("world default")
	for i in 3000:
		await process_frame
		if w.hud()["mode"] == "walking" and w.hud()["surface_m"] < 1.0:
			break
	w.console("order 0 0")
	var empty := "user://kinds_empty.tol"
	var spider := "user://kinds_spider.tol"
	_check(w.save_world(empty), "it does not save")
	w.console("spawn spider")
	await _frames(20)
	_check(w.save_world(spider), "it does not save")
	_check(w.load_world(empty) == "", "it does not load")
	w.console("spawn centipede")
	await _frames(20)
	rig = _rig()
	_check(rig != null and rig.legs == 24, "no centipede in its place")
	# slow enough that no frame shows the world between the two
	Engine.max_fps = 30
	await _frames(5)
	_check(w.load_world(spider) == "", "it does not load")
	await _frames(20)
	rig = _rig()
	_check(rig != null and rig.legs == 8, "the spider has another's model")
	_check(w.creatures()["feet"].size() == 8, "its feet do not match its legs")
	print("SMOKE OK")
	quit()
