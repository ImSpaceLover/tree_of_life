extends SceneTree
## The spider prototype on a thin branch: it animates, its feet stay on the bark when
## the body tilts, and it stays on the ground while it walks. (Crossing cells is tested in
## core/src/world/placing.rs.) Runs without
## drawing (tools/smoke.sh tests/spider_test.gd); with --shots it takes pictures.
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

## Height above the ground; a place without terrain is a failure, not a zero.
func _height(w, id: int, at: Vector3) -> float:
	var h: float = w.model_height(id, at)
	_check(not is_nan(h), "no terrain under the spider")
	return absf(h)

func _shot(name: String) -> void:
	if not shots:
		return
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)

func _frames(n: int) -> void:
	for i in n:
		await process_frame

func _run() -> void:
	var w = main.world
	for line in ["param view 1", "param voxel_range 0.2", "param voxel_m 0.5", "world cylinder 3"]:
		w.console(line)
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if h["mode"] == "walking" and h["surface_m"] < 1.0 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	w.inject_input({"pitch": -0.2})
	var id: int = w.spawn_model("res://models/creatures/spider.glb", 2.2, 0.0)
	if id == 0:
		print(w.hud())
		_check(false, "the spider was not placed")
		return
	var spider := CreatureRig.attach(w.model_node(id))
	await _frames(3)

	# standing, body level, then tilted 20 degrees: the feet stay on the bark
	var body: int = spider.skeleton.find_bone("body")
	for tilt in [0.0, 20.0, -20.0]:
		spider.tree.active = false
		spider.skeleton.set_bone_pose_rotation(body, Quaternion(Vector3(0, 0, 1), deg_to_rad(tilt)))
		spider.set_feet(w.model_feet(id, spider.rest))
		await _frames(3)
		var worst := 0.0
		var lowest_knee := 9.0
		for n in spider.legs:
			worst = maxf(worst, _height(w, id, spider.feet[n]))
			lowest_knee = minf(lowest_knee, spider.knees[n].y - spider.feet[n].y)
		print("tilt %d: worst foot %.4f m from the bark, lowest knee %.2f m above its foot" % [tilt, worst, lowest_knee])
		_check(worst < 0.03, "a foot left the bark")
		_check(lowest_knee > 0.1, "a knee bent down")
		await _shot("spider_tilt_%d" % tilt)

	# the walk clip moves the legs
	spider.skeleton.reset_bone_poses()
	spider.tree.active = true
	spider.set_speed(1.2)
	spider.ik.active = false
	var lo := INF
	var hi := -INF
	for i in 90:
		await process_frame
		lo = minf(lo, spider.feet[0].z)
		hi = maxf(hi, spider.feet[0].z)
	print("walk clip: foot 0 swings %.2f m" % (hi - lo))
	_check(hi - lo > 0.2, "the walk clip does not move the legs")
	spider.ik.active = true

	# walk 90 m, round and round the branch: it never leaves the ground
	var worst_drift := 0.0
	for i in 1800:
		_check(w.step_model(id, 0.05, 0.004), "it lost the ground after %d steps" % i)
		if i % 30 == 0:
			worst_drift = maxf(worst_drift, _height(w, id, Vector3.ZERO))
			await process_frame
	print("walked 90 m, at most %.4f m off the ground" % worst_drift)
	_check(worst_drift < 0.05, "it drifted off the ground")
	await _shot("spider_walked")
	print("SMOKE OK")
	quit()
