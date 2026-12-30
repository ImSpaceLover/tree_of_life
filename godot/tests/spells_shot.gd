extends SceneTree
## Each of the ten spells cast in the field beside a beetle, and a few lines that combine
## them: tools/screenshots.sh <out dir> tests/spells_shot.gd
## Prints what each cast did; the pictures are for looking at the effects.
var main

func _process(_delta: float) -> bool:
	return Time.get_ticks_msec() > 1500000

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.at_once = true
	root.add_child(main)
	_run.call_deferred()

func _shot(name: String) -> void:
	# drawing only the frames that are kept needs --fixed-fps (see tools/screenshots.sh)
	RenderingServer.render_loop_enabled = true
	for i in 3:
		await process_frame
	RenderingServer.force_draw()
	root.get_texture().get_image().save_png("user://%s.png" % name)
	RenderingServer.render_loop_enabled = false
	print("SHOT ", name)

func _ticks(n: int) -> void:
	var start = main.world.living_info().tick
	while main.world.living_info().tick - start < n:
		await process_frame

## Wait until the spells are over and you stand on the bark again.
func _settle() -> void:
	await _ticks(260)
	for i in 1200:
		if main.world.hud()["mode"] == "walking":
			return
		await _ticks(1)
	printerr("still ", main.world.hud()["mode"])

func _turn(by: float) -> void:
	for i in 10:
		main.world.inject_input({"yaw": by / 10.0})
	await _ticks(20)

func _clear() -> void:
	for cell in [11, 2, 3]:
		main.world.weave_take(cell)

## Turn until the loom is the station at hand; returns how far it turned.
func _face_loom() -> float:
	var turned := 0.0
	for i in 8:
		if str(main.world.living_info().station).to_lower().contains("loom"):
			return turned
		await _turn(PI / 4.0)
		turned += PI / 4.0
	printerr("no loom at hand: ", main.world.living_info().station)
	return turned

## Put these knots on the line from Primary: cells 11, 2 and 3 in turn.
func _line(knots: Array) -> void:
	var w = main.world
	var turned := await _face_loom()
	_clear()
	var cells := [11, 2, 3]
	var sides := [6, 6, 0]
	for i in knots.size():
		w.console("give graft_%s 1" % knots[i])
		var put = w.weave_put(cells[i], w.living_info().bag.find("graft_" + knots[i]))
		w.weave_turn(cells[i], sides[i] - w.living_info().sides[cells[i]])
		if not put:
			printerr("could not put ", knots[i])
	if turned != 0.0:
		await _turn(-turned)

func _cast(name: String, knots: Array, wait: int, after: Array = []) -> void:
	var w = main.world
	await _line(knots)
	await _ticks(10)
	w.console("give sap 3")
	w.inject_input({"dig": true})
	await _ticks(wait)
	var h: Dictionary = w.hud()
	print(name, ": ", knots, " mode ", h["mode"], " gravity ", h["gravity"], " notice ", w.living_info().notice)
	await _shot(name)
	for t in after:
		await _ticks(t)
		await _shot("%s_%d" % [name, t])

func _run() -> void:
	var w = main.world
	RenderingServer.render_loop_enabled = false
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	for item in ["piece_wood", "piece_heartwood", "fibre", "piece_resin", "amber", "silk", "organ_silk", "sap"]:
		w.console("give %s 30" % item)
	print("grafting ", w.craft("grafting"), " ash ", w.craft("ash_wand"))
	await _turn(PI)
	print("loom ", w.craft("loom"))
	await _turn(PI)
	print("station ", w.living_info().station)
	await _face_loom()
	w.weave_turn(1, -1)
	# cast toward the open bark, away from the stations
	await _turn(-PI * 0.75)
	w.inject_input({"pitch": -0.15})
	w.console("order 0 0")
	w.console("spawn beetle")
	await _ticks(90)
	await _shot("before")
	# Float goes last: it lifts you, and the fall back takes you from the loom.
	for s in [["bolt", 2, [4]], ["silk", 6, [30, 90]], ["sever", 2, [3]], ["impulse", 2, [10]], ["perception", 10, []],
			["sail", 10, []], ["construct", 10, []], ["light", 20, []], ["bind", 20, [60]]]:
		await _cast(s[0], [s[0]], s[1], s[2])
		await _settle()
	await _cast("pursuit_bind", ["pursuit", "bind"], 10, [30, 60])
	await _settle()
	await _cast("sever_hatch_light", ["sever", "hatch", "light"], 30)
	await _settle()
	await _cast("float", ["float"], 40, [60])
	await _settle()
	await _cast("pursuit_float", ["pursuit", "float"], 15, [40])
	print("SMOKE OK")
	quit()
