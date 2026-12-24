extends SceneTree
## Presets and `bench`, through the console as a player types them.
var main

func _initialize() -> void:
	main = load("res://main.tscn").instantiate()
	root.add_child(main)
	_run.call_deferred()

func _run() -> void:
	await process_frame
	var ok := true
	var hud = main.hud
	print(await hud._console_line("preset deck"))
	ok = ok and main.world.get_setting("view") == 2.0 and hud._sliders["view"][0].value == 2.0
	ok = ok and hud._preset_ui.selected == 1
	ok = ok and (await hud._console_line("preset toaster")).begins_with("error")
	var result: String = await hud._console_line("bench quick")
	ok = ok and result.count("\n") == 3 and "fly: frame" in result
	print("SMOKE OK" if ok else "SMOKE FAILED")
	quit(int(not ok))
