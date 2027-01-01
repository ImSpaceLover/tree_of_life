extends SceneTree
## Presets and `bench`, through the console as a player types them.
var main

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	main.sandbox = true
	root.add_child(main)
	_run.call_deferred()

func _run() -> void:
	await process_frame
	var ok := true
	var hud = main.hud
	print(await hud._console_line("preset low"))
	ok = ok and main.world.get_setting("view") == 4.0 and hud._comfort_ui["distance"][0].value == 4.0
	ok = ok and hud._preset_ui.selected == 1
	ok = ok and (await hud._console_line("preset toaster")).begins_with("error")
	main.world.set_setting("pace", 2.0)
	var result: String = await hud._console_line("bench quick")
	ok = ok and main.world.get_setting("pace") == 2.0 and main.world.get_setting("wild") == 1.0
	ok = ok and result.count("\n") == 3 and "fly: frame" in result
	print("SMOKE OK" if ok else "SMOKE FAILED")
	quit(int(not ok))
