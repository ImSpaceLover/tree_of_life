extends Node3D
## Builds the scene: a camera fixed at the origin (the world moves around it), the
## hyperbolic sky, the HyperWorld node from the Rust extension, and the HUD.

const Hud := preload("res://ui/hud.gd")

var world: Node
var hud: CanvasLayer
var wick: Wick
## Tests of the open world set this before the scene is in the tree: no living tree, and
## your worlds are left alone.
var sandbox := false
## Tests set this to go past the start screen into a new world.
var at_once := false


func _ready() -> void:
	var cam := Camera3D.new()
	cam.keep_aspect = Camera3D.KEEP_WIDTH
	cam.fov = 100.0  # horizontal; the HUD applies the saved comfort setting
	cam.current = true
	add_child(cam)

	var sky_mat := ShaderMaterial.new()
	sky_mat.shader = load("res://shaders/sky.gdshader")
	var sky := Sky.new()
	sky.sky_material = sky_mat
	sky.process_mode = Sky.PROCESS_MODE_INCREMENTAL
	sky.radiance_size = Sky.RADIANCE_SIZE_32
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	env.sky = sky
	env.tonemap_mode = Environment.TONE_MAPPER_LINEAR
	# a soft glow around what is brighter than white: fruits and lamps
	env.glow_enabled = true
	env.glow_blend_mode = Environment.GLOW_BLEND_MODE_ADDITIVE
	env.glow_hdr_threshold = 1.0
	env.glow_intensity = 0.9
	env.glow_bloom = 0.0
	var we := WorldEnvironment.new()
	we.environment = env
	add_child(we)

	if not ClassDB.class_exists("HyperWorld"):
		push_error("The Rust extension is not loaded. Build it with `cargo build` in the repository root, then restart Godot.")
		var l := Label.new()
		l.text = "The Rust extension is not loaded.\nBuild it with `cargo build` in the repository root, then restart Godot."
		l.position = Vector2(40, 40)
		var layer := CanvasLayer.new()
		layer.add_child(l)
		add_child(layer)
		return

	Controls.setup()
	world = ClassDB.instantiate("HyperWorld")
	var mods: Dictionary = world.mod_info()
	Worlds.select_profile(mods)
	add_child(world)
	world.attach(cam, sky_mat)
	wick = Wick.new()
	world.set_traveller(wick)

	var creatures := Creatures.new()
	creatures.name = "Creatures"
	creatures.world = world
	add_child(creatures)

	var threads := Threads.new()
	threads.world = world
	add_child(threads)

	var sounds := preload("res://sound.gd").new()
	sounds.load_overrides(mods.sounds)
	sounds.world = world
	sounds.creatures = creatures
	wick.footfall.connect(sounds.step)
	add_child(sounds)

	hud = Hud.new()
	hud.world = world
	hud.camera = cam
	add_child(hud)
	hud.player_snapshot.connect(sounds.player_snapshot)
	hud.menu.button_pressed.connect(sounds.click)
	hud.living.button_pressed.connect(sounds.click)
	hud.living.pouch_opened.connect(sounds.pouch)
	hud.menu.sandbox = sandbox
	if at_once:
		hud.menu.start_new(Worlds.free_name(), 1)
	elif not sandbox:
		var msg: String = hud.menu.begin()
		hud.menu.go(Menu.Page.MAIN)
		if msg != "":
			push_warning(msg)
			hud.say(msg, 12.0)
	get_tree().set_auto_accept_quit(false)


func _process(delta: float) -> void:
	if world == null or not world.is_living():
		return
	var s: Dictionary = world.living_info()
	wick.hold(s["held"])
	wick.pose(s["pace"], s["grounded"], s["swung"], delta)


func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_CLOSE_REQUEST:
		if world and not sandbox:
			hud.menu.save_and_leave()
		get_tree().quit()
