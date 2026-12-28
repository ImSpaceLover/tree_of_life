extends SceneTree
## Pictures of where a current goes through the trunk: the nursery, the mayfly, what
## Perception shows of the current, and a ride in it:
## tools/screenshots.sh <out dir> tests/current_shot.gd
## ONLY=ride leaves out the first two.
var main

func _process(_delta: float) -> bool:
	return Time.get_ticks_msec() > 280000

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

func _frames(n: int) -> void:
	for i in n:
		await process_frame

func _loaded() -> void:
	for i in 4000:
		await process_frame
		var h: Dictionary = main.world.hud()
		if i > 90 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break

func _run() -> void:
	var w = main.world
	RenderingServer.render_loop_enabled = false
	await _loaded()
	if OS.get_environment("ONLY") != "ride":
		await _mayfly()
	# a wand that sails and perceives
	for line in ["give piece_wood 30", "give graft_perception 1", "give graft_sail 1", "give piece_heartwood 5", "give fibre 9",
			"give piece_resin 5", "give amber 3", "give silk 6", "give organ_silk 1"]:
		w.console(line)
	for i in 20:
		w.inject_input({"yaw": PI / 20.0})
	print(w.craft("grafting"), w.craft("ash_wand"))
	print(w.graft(1, _pocket("graft_sail")))
	for i in 12:
		w.inject_input({"yaw": TAU / 12.0})
		await _frames(20)
		if w.craft("loom"):
			break
	for i in 300:
		if w.graft(2, _pocket("graft_perception")):
			break
		w.inject_input({"forward": 1.0})
		await process_frame
	print("sockets ", w.living_info()["sockets"])
	if OS.get_environment("ONLY") != "ride":
		await _places()
	# the current, seen with Perception from beside it, and from in it
	w.console("current")
	await _loaded()
	w.console("current")
	await _loaded()
	Input.action_press("steady")
	await _frames(3)
	Input.action_release("steady")
	w.inject_input({"pitch": 0.5})
	await _frames(60)
	var t: Dictionary = w.threads()
	print("perceives ", t["perceives"], ", currents ", t["currents"].size() / 5)
	for i in 4:
		await _shot("seen_%d" % i)
		w.inject_input({"yaw": TAU / 4.0})
		await _frames(20)
	w.console("current")
	w.inject_input({"pitch": 0.6})
	w.inject_input({"fill": true})
	await _frames(4)
	print("ride ", w.living_info()["ride"], " ", w.living_info()["notice"])
	for i in 4:
		for j in 90:
			w.inject_input({"fill": true})
			await process_frame
		await _shot("ride_%d" % i)
		print("ride ", w.living_info()["ride"], " ", w.living_info()["notice"])
	# from some way off
	w.inject_input({"jump": true})
	await _frames(3)
	print("let go: ", w.living_info()["ride"] == "")
	w.console("fly")
	Input.action_press("steady")
	await _frames(3)
	Input.action_release("steady")
	w.inject_input({"yaw": PI / 2.0})
	for i in 300:
		w.inject_input({"forward": 1.0})
		await process_frame
	w.inject_input({"yaw": PI})
	await _frames(60)
	print("perceives ", w.threads()["perceives"])
	await _shot("afar")
	print("SMOKE OK")
	quit()


## The mayfly where you wake up, where there is light.
func _mayfly() -> void:
	var w = main.world
	w.console("order 0 0")
	w.console("spawn mayfly")
	await _frames(40)
	w.inject_input({"pitch": -0.1})
	await _shot("mayfly")
	w.console("order 0 1.2")
	await _frames(80)
	w.console("order 0 0")
	await _shot("mayfly_side")
	w.console("order 0 0 0.6")
	await _frames(45)
	for i in 3:
		await _frames(2)
		await _shot("mayfly_flies_%d" % i)


## Where it comes out of the bark, and where it goes in.
func _places() -> void:
	var w = main.world
	for side in ["", " in"]:
		print(w.console("current" + side))
		await _loaded()
		print(w.console("current" + side))
		await _loaded()
		await _frames(400)
		var h: Dictionary = w.hud()
		print("ground ", h["surface_m"], " m, creatures ", w.creatures().size())
		var tag := "out" if side == "" else "in"
		w.inject_input({"pitch": -0.25})
		await _shot("place_" + tag)
		for i in 3:
			w.inject_input({"yaw": TAU / 4.0})
			await _frames(20)
			await _shot("place_%s_%d" % [tag, i])


func _pocket(good: String) -> int:
	return main.world.living_info()["bag"].find(good)
