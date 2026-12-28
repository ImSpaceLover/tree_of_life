extends SceneTree
## The view distance: farther trees are drawn, coarser ones the farther they are, and a
## new setting takes the place of the old one without the trees going away.
## With pictures: tools/screenshots.sh <out> tests/view_test.gd
var main
var bad := 0

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	_run.call_deferred()

func _check(ok: bool, what: String) -> void:
	if not ok:
		bad += 1
		print("SMOKE FAILED: " + what)

## Wait until nothing new has been uploaded for a while; the fewest meshes on the way. The
## while is one of time: frames that draw nothing are over before the work has begun.
func _settle() -> int:
	var w = main.world
	var quiet := 0
	var since := Time.get_ticks_msec()
	var least := 1 << 30
	var last := -1
	for i in 40000:
		await process_frame
		var h: Dictionary = w.hud()
		least = mini(least, h["meshes"])
		var still: bool = h["uploads_pending"] == 0 and h["jobs"] == 0 and h["meshes"] == last
		last = h["meshes"]
		quiet = quiet + 1 if still else 0
		if not still:
			since = Time.get_ticks_msec()
		if quiet > 40 and Time.get_ticks_msec() - since > 2000:
			break
	var h: Dictionary = w.hud()
	print("view %.1f: %d meshes, %d chunks of %d, %d triangles, %d trees" % [w.get_setting("view"), h["meshes"], h["voxel_nodes"], h["voxel_targets"], h["triangles"], h["solids"]])
	return least

func _shot(name: String) -> void:
	if DisplayServer.get_name() == "headless":
		return
	await process_frame
	await RenderingServer.frame_post_draw
	root.get_texture().get_image().save_png("user://%s.png" % name)

## Parameters change on a tick: let the world run for one.
func _param(line: String) -> void:
	main.world.console("time 1")
	print(main.world.console("param " + line))
	for i in 5:
		await process_frame
	main.world.console("time 0")

func _run() -> void:
	var w = main.world
	for line in ["param voxel_range 0.15", "param voxel_m 2", "param view 3"]:
		print(w.console(line))
	for i in 3000:
		await process_frame
		if w.hud()["mode"] == "walking":
			break
	w.console("time 0")
	await _settle()
	var near: Dictionary = w.hud()
	w.inject_input({"pitch": 0.35})
	await _shot("view_3")
	await _param("view 5.5")
	var least: int = await _settle()
	var far: Dictionary = w.hud()
	print("3 R: %d meshes, 5.5 R: %d, at least %d on the way" % [near["meshes"], far["meshes"], least])
	_check(far["meshes"] > near["meshes"] + 50, "a farther view should show more")
	_check(least > near["meshes"] * 0.9, "trees went away while the view grew")
	await _shot("view_5_5")
	var fine: int = far["triangles"]
	await _param("detail 0.004")
	await _settle()
	var coarse: int = w.hud()["triangles"]
	print("triangles: %d fine, %d coarse" % [fine, coarse])
	_check(coarse < fine, "coarser detail should take fewer triangles")
	await _shot("view_5_5_coarse")
	print("SMOKE OK" if bad == 0 else "SMOKE FAILED")
	quit(int(bad > 0))
