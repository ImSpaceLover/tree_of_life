extends SceneTree
## Pictures of the living tree's interface: the field, the pouch, the grafting station and
## the loom: tools/screenshots.sh <out dir> tests/living_shot.gd
var main

func _process(_delta: float) -> bool:
	return Time.get_ticks_msec() > 840000

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.at_once = true
	root.add_child(main)
	_run.call_deferred()

func _shot(name: String) -> void:
	for i in 3:
		await process_frame
	RenderingServer.force_draw()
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
	if "--growths" in OS.get_cmdline_user_args():
		w.new_living_tree(12)
	for i in 3000:
		await process_frame
		var h: Dictionary = w.hud()
		if i > 60 and h["surface_m"] < 1.2 and h["voxel_nodes"] == h["voxel_targets"] and h["voxel_nodes"] > 0:
			break
	print("shown ", w.growths_shown())
	if "--growths" in OS.get_cmdline_user_args():
		if await _growths(w):
			print("SMOKE OK")
			quit()
		else:
			print("SMOKE FAILED hitting the splinter")
			quit(1)
		return
	if "--grafting" in OS.get_cmdline_user_args():
		await _grafting(main.hud.living)
		print("SMOKE OK")
		quit()
		return
	if "--loom" in OS.get_cmdline_user_args():
		await _loom(main.hud.living)
		print("SMOKE OK")
		quit()
		return
	if "--web" in OS.get_cmdline_user_args():
		await _webs(main.hud.living)
		print("SMOKE OK")
		quit()
		return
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
	print("loom ", w.craft("loom"))
	for i in 5:
		await process_frame
	print(w.living_info()["station"])
	hud.living.go(Living.Mode.LOOM)
	await _shot("loom")
	print("SMOKE OK")
	quit()


func _face_other() -> void:
	for i in 20:
		main.world.inject_input({"yaw": PI / 20.0})
	while main.world.injected_pending():
		await process_frame
	await process_frame


## Put these knots on the web, each with its cell and side.
func _put(living: Living, knots: Array) -> void:
	for k in knots:
		var from: int = main.world.living_info().bag.find("graft_" + k[0])
		print(k[0], main.world.weave_put(k[1], from))
		main.world.weave_turn(k[1], k[2] - main.world.living_info().sides[k[1]])
	await process_frame
	living.info = main.world.living_info()
	living._lay()


# tools/screenshots.sh <dir> tests/living_shot.gd --loom
func _loom(living: Living) -> void:
	var w = main.world
	for item in ["piece_wood", "piece_heartwood", "fibre", "piece_resin", "amber", "silk", "organ_silk"]:
		w.console("give %s 12" % item)
	print("grafting ", w.craft("grafting"))
	await _face_other()
	print("loom ", w.craft("loom"))
	living.go(Living.Mode.LOOM)
	await _shot("first")
	living.go(Living.Mode.FIELD)
	await _face_other()
	print("ash ", w.craft("ash_wand"))
	await _face_other()
	for id in living.goods:
		if living.goods[id].knot and id != "graft_light":
			w.console("give %s 1" % id)
	living.go(Living.Mode.LOOM)
	var start = w.living_info().tick
	while w.living_info().tick - start < 180:
		await process_frame
	w.set_held(true)
	w.weave_turn(1, -1)
	for p in [["swift", 11, 6], ["bolt", 2, 6], ["hatch", 3, 0], ["fork", 0, 3], ["silk", 4, 3], ["impulse", 7, 3]]:
		print(p[0], w.weave_put(p[1], w.living_info().bag.find("graft_" + p[0])), w.weave_turn(p[1], p[2]))
	living._lay()
	living._over = living._centers[1]
	living.selected = 2
	await _shot("line")
	for cast in [["primary", 1], ["secondary", 17], ["continuous", 5]]:
		living.selected = cast[1]
		living._over = living._centers[cast[1]]
		await _shot(cast[0])
	living.selected = 2
	living._over = living._centers[1]
	# Point Swift at a second modifier that leads back to it.
	w.weave_put(2, w.living_info().bag.find("graft_heavy"))
	w.weave_turn(2, 2)
	await _shot("loop")
	w.weave_put(2, w.living_info().bag.find("graft_bolt"))
	w.weave_turn(2, 6)
	for cell in [8, 14, 20, 23, 26]:
		living.info = w.living_info()
		w.weave_put(cell, living._grafts()[0][0])
		w.weave_turn(cell, 3 if cell == 8 else 0)
	living._over = Vector2.ZERO
	await _shot("full")
	for i in 816:
		living._focus = -living._middles[2].normalized() * i * 0.001
		living._lay()
		if living._radii[2] >= 7 and living._radii[2] < 7.05:
			break
	assert(living._radii[2] >= 7 and living._radii[2] < 7.05)
	print("small ", living._radii[2])
	await _shot("small")
	living._focus = Vector2.ZERO
	living._lay()
	var press := InputEventMouseButton.new()
	press.pressed = true
	press.button_index = MOUSE_BUTTON_LEFT
	press.position = living._corner() + living._centers[2] * living._scale()
	living._gui_input(press)
	var motion := InputEventMouseMotion.new()
	motion.position = living._corner() + living._centers[9] * living._scale()
	living._gui_input(motion)
	await _shot("closed")
	living._put_back()
	# The line is cut behind Bolt, and a Branch that comes after it is cut on one side.
	for cell in 29:
		w.weave_take(cell)
	w.weave_turn(1, 6 - w.living_info().sides[1])
	await _put(living, [["bolt", 2, 6], ["light", 3, 6]])
	living._over = living._centers[1]
	living.selected = 2
	await _shot("cut")
	for cell in 29:
		w.weave_take(cell)
	await _put(living, [["bolt", 2, 0], ["fork", 0, 3], ["light", 4, 3], ["hatch", 7, 1], ["silk", 6, 3]])
	await _shot("cut_fork")
	# A knot in the hand over a bare cell, turned.
	press.position = living._corner() + living._centers[6] * living._scale()
	living._gui_input(press)
	motion.position = living._corner() + living._centers[8] * living._scale()
	living._gui_input(motion)
	living.loom.wheel(true, living._centers[8])
	await _shot("turning")
	living._put_back()
	w.select_place(1)
	await _shot("other_place")
	for cell in 29:
		w.weave_take(cell)
	await _shot("empty")
	w.shift_pocket(29, w.living_info().bag.find(""), 1)
	await _shot("no_wand")
	w.set_held(false)


# tools/screenshots.sh <dir> tests/living_shot.gd --grafting
func _grafting(living: Living) -> void:
	var w = main.world
	for item in ["piece_wood", "piece_heartwood", "fibre", "piece_resin", "amber", "silk", "organ_silk"]:
		w.console("give %s 12" % item)
	print("grafting ", w.craft("grafting"), " ash ", w.craft("ash_wand"))
	for id in living.goods:
		if living.goods[id].knot:
			w.console("give %s 1" % id)
	living.go(Living.Mode.GRAFTING)
	living._recipe = 2
	living.selected = 3
	await _shot("right")
	print("bolt ", w.graft(3, w.living_info().bag.find("graft_bolt")))
	living._recipe_first = 11
	living._recipe = 24
	living.loom.first = 8
	living._over = Vector2(198, 310)
	await _shot("scrolled")
	var pocket = w.living_info().bag.find("")
	w.shift_pocket(29, pocket, 1)
	living._over = Vector2.ZERO
	await _shot("no_wand")
	w.shift_pocket(pocket, 29, 1)
	living.go(Living.Mode.FIELD)
	await _face_other()
	print("loom ", w.craft("loom"))
	for cell in 29:
		living.info = w.living_info()
		if living.info.web[cell] == "":
			w.weave_put(cell, living._grafts()[0][0])
	await _face_other()
	living.go(Living.Mode.GRAFTING)
	w.select_place(1)
	living._recipe = 16
	await _shot("unlinked")
	w.console("give silk 2000")
	living.selected = 3
	print("take with full pouch ", w.graft(3, -1), w.living_info().notice)
	await _shot("full_pouch")


# What webs do in the world: Light on and off, a Bolt that leaves a light, one that
# gives a creature Perception, and a strike with wood.
# tools/screenshots.sh <dir> tests/living_shot.gd --web
func _webs(living: Living) -> void:
	var w = main.world
	w.console("order 0 0")
	await _shot("light_on")
	w.console("give piece_wood 12")
	w.shift_pocket(w.living_info().bag.find("piece_wood"), 30, 1)
	w.select_place(1)
	await _ticks(40)
	await _shot("light_off")
	w.inject_input({"dig": true})
	await _ticks(5)
	await _shot("strike")
	w.select_place(0)
	for item in ["piece_wood", "piece_heartwood", "fibre", "piece_resin", "amber", "silk", "organ_silk"]:
		w.console("give %s 12" % item)
	print("grafting ", w.craft("grafting"), " ash ", w.craft("ash_wand"))
	await _face_other()
	print("loom ", w.craft("loom"))
	for id in ["bolt", "hatch", "light", "perception"]:
		w.console("give graft_%s 1" % id)
	living.info = w.living_info()
	w.weave_turn(1, -1)
	for p in [["bolt", 11, 6], ["hatch", 2, 6], ["light", 3, 0]]:
		print(p[0], w.weave_put(p[1], w.living_info().bag.find("graft_" + p[0])), w.weave_turn(p[1], p[2]))
	await _turn(PI / 2.0)
	w.inject_input({"pitch": -0.3})
	print("creatures before ", w.creatures().size())
	w.console("spawn beetle")
	await _ticks(60)
	await _shot("before")
	w.inject_input({"dig": true})
	await _ticks(60)
	await _shot("bolt_light")
	await _turn(-PI / 2.0)
	print("perception ", w.weave_put(3, w.living_info().bag.find("graft_perception")))
	await _turn(PI / 2.0)
	await _ticks(320)
	w.inject_input({"dig": true})
	await _ticks(60)
	await _shot("keen")


func _turn(by: float) -> void:
	for i in 10:
		main.world.inject_input({"yaw": by / 10.0})
	await _ticks(20)


func _ticks(n: int) -> void:
	var start = main.world.living_info().tick
	while main.world.living_info().tick - start < n:
		await process_frame


func _growths(w) -> bool:
	if "--close" in OS.get_cmdline_user_args():
		w.set_setting("third_person", 0.0)
		await _ticks(45)
	if not await preload("res://tests/growth_test.gd").aim(self, w):
		return false
	await _shot("01_before")
	for hit in range(1, 6):
		print("hit ", hit, " ", w.living_info().target_name, " ", w.growth_wounds(), " ", w.living_info().tick)
		if w.living_info().target_name != "Heartwood splinter":
			return false
		w.inject_input({"dig": true})
		if hit == 1:
			await _shot("02_hit")
			if w.growth_wounds().size() != 1 or w.growth_pieces() != 4:
				return false
			for i in 14:
				await process_frame
			await _shot("03_settling")
		elif hit == 5:
			await _shot("05_break")
			if not w.growth_wounds().is_empty() or w.growth_pieces() != 9:
				return false
			await _ticks(12)
			await _shot("06_flying")
			await _ticks(60)
			await _shot("07_gone")
			return w.growth_pieces() == 0
		await _ticks(60)
		if hit == 4:
			await _shot("04_lean")
	return false
