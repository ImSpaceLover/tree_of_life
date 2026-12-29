extends SceneTree
## Pictures of the living tree's interface: the field, the pouch, the grafting station and
## the loom: tools/screenshots.sh <out dir> tests/living_shot.gd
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

func _carry_shots(living: Living) -> void:
	living._lay()
	var press := InputEventMouseButton.new()
	press.pressed = true
	press.button_index = MOUSE_BUTTON_LEFT
	press.shift_pressed = true
	press.position = living._corner() + living._centers[0] * living._scale()
	living._gui_input(press)
	var small := -1
	for i in living._radii.size():
		if living._radii[i] >= 13 and (small < 0 or living._radii[i] < living._radii[small]):
			small = i
	var empty := (living.info["bag"] as PackedStringArray).find("")
	var spots := {
		"accept": living._centers[empty],
		"refuse": living._centers[1],
		"drop": Vector2(120, 270),
		"small": living._centers[small],
	}
	for name in spots:
		var motion := InputEventMouseMotion.new()
		motion.position = living._corner() + spots[name] * living._scale()
		living._gui_input(motion)
		await _shot("carry_" + name)
	living._put_back()
	living._focus = Vector2.ZERO


func _run() -> void:
	var w = main.world
	RenderingServer.render_loop_enabled = false
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	RenderingServer.render_loop_enabled = true
	print("shown ", w.growths_shown())
	await _shot("field")
	for line in ["give piece_wood 20", "give piece_heartwood 9", "give fibre 9", "give piece_resin 6", "give amber 3", "give sap 7", "give seed 3", "give silk 9",
			"give organ_silk 1", "give organ_needle 1", "give glowcap 3", "give fruit 4", "give moss 5", "give graft_bolt 1", "give graft_gravity 1", "give graft_silk 1", "give organ_sail 1", "give graft_sail 1", "give sap_heart 1", "give ember_seed 1"]:
		print(line, ": ", w.console(line))
	var hud = main.hud
	hud.living.go(Living.Mode.POUCH)
	hud.living.selected = 3
	await _shot("pouch")
	await _carry_shots(hud.living)
	hud.living._build = true
	await _shot("build")
	hud.living.go(Living.Mode.FIELD)
	print("grafting ", w.craft("grafting"))
	for i in 5:
		await process_frame
	hud.living.go(Living.Mode.GRAFTING)
	print("ash ", w.craft("ash_wand"))
	await process_frame
	print(hud.living.info["station"], hud.living._grafts())
	print("bolt ", w.graft(3, w.living_info()["bag"].find("graft_bolt")))
	await _shot("grafting")
	hud.living.go(Living.Mode.FIELD)
	await _shot("station")
	for line in ["give piece_wood 10", "give organ_silk 1", "give silk 9"]:
		w.console(line)
	for i in 20:
		w.inject_input({"yaw": PI / 20.0})
	RenderingServer.render_loop_enabled = false
	for i in 200:
		await process_frame
	RenderingServer.render_loop_enabled = true
	print("loom ", w.craft("loom"))
	for i in 5:
		await process_frame
	print(w.living_info()["station"])
	hud.living.go(Living.Mode.LOOM)
	await _shot("loom")
	print("SMOKE OK")
	quit()
