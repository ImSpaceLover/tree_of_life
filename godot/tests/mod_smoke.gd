extends SceneTree
## Run only under a disposable user data directory with the grove example installed.
func _initialize() -> void:
	call_deferred("_run")


func _run() -> void:
	var w = ClassDB.instantiate("HyperWorld")
	root.add_child(w)
	var info: Dictionary = w.mod_info()
	assert(info.packs == "grove@1.0.0")
	assert(w.goods()["grove:tonic"].most == 8)
	assert(w.goods().graft_bolt.cost == 9)
	assert(w.goods()["grove:thorn"].knot and w.goods()["grove:thorn"].cost == 7)
	assert(w.console("spawn grove:briar_spider 0 0 1").contains("10501"))
	assert(w.recipes().any(func(r): return r.makes == "grove:tonic"))
	Worlds.select_profile(info)
	var modded := Worlds.dir("1")
	assert(modded.begins_with("user://mod_worlds/"))
	Worlds.select_profile({"packs":"", "items":""})
	assert(Worlds.dir("1") == "user://worlds/1/")
	Worlds.select_profile(info)
	assert(Worlds.dir("1") == modded)
	var sound := preload("res://sound.gd").new()
	sound.world = w
	sound.load_overrides(info.sounds)
	root.add_child(sound)
	sound.click()
	if info.sounds.has("click"):
		assert(sound._ui.click.stream != sound.UI.click)
	sound.queue_free()
	w.queue_free()
	await process_frame
	await create_timer(0.20).timeout
	print("Mod integration passed")
	quit()
