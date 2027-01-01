extends CanvasLayer
## HUD: readouts, crosshair and horizon ring, home beacon, grapple rope, brush
## marker, the comfort vignette, the death overlay, the settings panel (Tab)
## and the console (F9). Everything is built in code so there is no scene to
## keep in sync with the extension.

signal player_snapshot(state: Dictionary, delta: float)

const Options := preload("res://ui/player_settings.gd")
var _options := Options.new()
var _resolution: OptionButton
const Mixer := preload("res://mixer.gd")
const COMFORT_PATH := "user://comfort.cfg"
# lines the console keeps
const FEED_LINES := 300

var world: Node
var camera: Camera3D

var _readout: Label
var _hint: Label
var _toast: Label
var _toast_t := 0.0
var _overlay: Control
var _panel: PanelContainer
var _sliders := {}
var _pending_regen := false
var _hud := {}
## The interface of the living tree; shows itself only there.
var living: Living
## The start screen, your worlds and their saves.
var menu: Menu
var _box: PanelContainer
var _numbers := false
var _vignette: ColorRect
# the death overlay (F3): a dark fade and the respawn countdown while dead
var _death: ColorRect
var _death_label: Label
# red for a moment when something hurts you
var _hurt: ColorRect
# comfort settings, kept in COMFORT_PATH between runs
var _free_ui: CheckBox
var _comfort := {"fov": 100.0, "pace": 1.0, "vignette": 0.6, "horizon": true, "dig_cursor": true, "third_person": false, "wild": true, "see_through": true,
	"resolution": 0, "fullscreen": false, "vsync": true, "fps": 0, "msaa": 2,
	"shade": 100.0, "distance": 0.0, "sensitivity": 100.0, "invert_y": false,
	"ui_size": 100.0, "brightness": 100.0, "effects": 100.0, "show_hud": true, "hints": true}
var _comfort_ui := {}
var _audio := {}
# what the machine can take, as a console `preset`; empty until you choose one
var _preset := ""
var _preset_ui: OptionButton
var _bench_running := false
# the world you are in, by its console name, as the panel shows it
var _world_shown := ""
var _world_ui: OptionButton
var _world_radius: Array
# the list of controls, and the action waiting for its new key
var _controls: PanelContainer
var _bind_ui := {}
var _binding := ""
var _save_button: Button
var _load_button: Button
# the console (F9): a command line, its answers and the engine's event feed
var _console: PanelContainer
var _console_input: LineEdit
var _console_feed: RichTextLabel
var _console_open := false

# name, label, min, max, step, log scale, unit
const SETTINGS := [
	["r_meters", "Curvature radius R", 20.0, 4000.0, 1.0, true, "m"],
	["girth", "Main limb radius (R)", 0.06, 0.5, 0.01, false, ""],
	["branching", "Branching", 0.0, 1.0, 0.05, false, ""],
	["foliage", "Foliage", 0.0, 1.0, 0.05, false, ""],
	["density", "Trees per region", 0.1, 1.0, 0.05, false, ""],
	["surface_g", "Surface gravity (main limbs)", 0.5, 30.0, 0.1, false, "m/s²"],
	["voxel_range", "Voxel terrain range (R)", 0.1, 1.6, 0.05, false, ""],
	["voxel_m", "Finest voxel size", 0.5, 8.0, 0.25, false, "m"],
	["seed", "Seed", 0.0, 9999.0, 1.0, false, ""],
]

# name, label, min, max, step, log scale, unit (the same layout as SETTINGS)
const COMFORT_SLIDERS := [
	["fov", "Field of view (horizontal)", 60.0, 120.0, 1.0, false, "°"],
	["pace", "Movement speed", 0.5, 4.0, 0.1, false, "×"],
	["vignette", "Darken edges when moving", 0.0, 1.0, 0.05, false, ""],
]
const COMFORT_TOGGLES := [
	["third_person", "Third-person camera"],
	["horizon", "Horizon ring around the crosshair"],
	["dig_cursor", "Digging cursor on the terrain"],
	["wild", "Wild creatures among the trees"],
	["see_through", "See through resin"],
]

# name in the console, label
const PRESETS := [["pc", "PC"], ["low", "Slower PC"]]

# name in the console, label, smallest and biggest radius (m; 0 = it has none)
const WORLDS := [
	["default", "Trees", 0.0, 0.0],
	["cylinder", "Test cylinder", 1.0, 400.0],
	["sphere", "Test sphere", 3.0, 10000.0],
	["hyperplane", "Test hyperplane", 0.0, 0.0],
]
const WORLD_RADIUS := ["radius", "Its radius", 1.0, 400.0, 1.0, true, "m"]

const VIGNETTE_SHADER := """
shader_type canvas_item;
// Darkens the edges of the screen; 0 = off, 1 = a narrow window in the middle.
uniform float amount = 0.0;
void fragment() {
	vec2 uv = UV - 0.5;
	uv.x *= SCREEN_PIXEL_SIZE.y / SCREEN_PIXEL_SIZE.x;
	float inner = mix(0.95, 0.25, amount);
	COLOR = vec4(0.0, 0.0, 0.0, smoothstep(inner, inner + 0.35, length(uv)) * min(amount * 1.6, 1.0));
}
"""


class Overlay:
	extends Control
	var hud

	func _draw() -> void:
		hud.draw_overlay(self)


func _ready() -> void:
	# the vignette goes first, so every other HUD element stays readable on top of it
	_vignette = ColorRect.new()
	_vignette.set_anchors_preset(Control.PRESET_FULL_RECT)
	_vignette.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var vm := ShaderMaterial.new()
	vm.shader = Shader.new()
	vm.shader.code = VIGNETTE_SHADER
	_vignette.material = vm
	add_child(_vignette)

	_hurt = ColorRect.new()
	_hurt.set_anchors_preset(Control.PRESET_FULL_RECT)
	_hurt.color = Color(0.8, 0.05, 0.0, 0.0)
	_hurt.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_hurt)

	# the death overlay goes right after the vignette: readable over the world,
	# under the panels and console added below
	_death = ColorRect.new()
	_death.set_anchors_preset(Control.PRESET_FULL_RECT)
	_death.color = Color(0, 0, 0, 0.3)
	_death.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_death.visible = false
	_death_label = Label.new()
	_death_label.set_anchors_preset(Control.PRESET_FULL_RECT)
	_death_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_death_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_death_label.add_theme_font_size_override("font_size", 22)
	_death.add_child(_death_label)
	add_child(_death)

	_overlay = Overlay.new()
	_overlay.hud = self
	_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	_overlay.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_overlay)

	living = Living.new()
	living.world = world
	living.camera = camera
	add_child(living)

	menu = Menu.new()
	menu.world = world
	menu.hud = self
	add_child(menu)

	var box := PanelContainer.new()
	_box = box
	box.position = Vector2(12, 12)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_readout = Label.new()
	_readout.add_theme_font_size_override("font_size", 13)
	box.add_child(_readout)
	add_child(box)

	_hint = Label.new()
	_hint.add_theme_font_size_override("font_size", 12)
	_hint.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	_hint.offset_top = -30
	_hint.offset_bottom = -10
	_hint.grow_vertical = Control.GROW_DIRECTION_BEGIN  # a second line goes above the first
	_hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	add_child(_hint)

	_toast = Label.new()
	# readable over bright fruit too
	_toast.add_theme_color_override("font_outline_color", Color("160F16"))
	_toast.add_theme_constant_override("outline_size", 6)
	_toast.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	_toast.offset_top = 16
	_toast.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	add_child(_toast)

	_load_comfort()
	if _preset != "":
		world.console("preset " + _preset)
		_use_glow()
	if _comfort.distance <= 0.0:
		_comfort.distance = world.get_setting("view")
	world.set_setting("view", _comfort.distance)
	_build_panel()
	_build_player_settings()
	_build_console()
	_show_keys()
	_apply_comfort()
	world.events.connect(_on_world_events)


func _load_comfort() -> void:
	var cfg := ConfigFile.new()
	var loaded := cfg.load(COMFORT_PATH) == OK
	Mixer.setup()
	for channel in Mixer.CHANNELS:
		var level = cfg.get_value("audio", channel, 100.0)
		_audio[channel] = clampf(level, 0.0, 100.0) if level is float or level is int else 100.0
		Mixer.set_level(channel, _audio[channel])
	if not loaded:
		return
	for k in _comfort.keys():
		_comfort[k] = cfg.get_value("comfort", k, _comfort[k])
	_comfort.resolution = clampi(_comfort.resolution, 0, Options.SIZES.size() - 1)
	_comfort.msaa = clampi(_comfort.msaa, 0, 3)
	if not _comfort.fps in Options.LIMITS:
		_comfort.fps = 0
	_preset = cfg.get_value("graphics", "preset", "")
	# the second preset has had another name
	if _preset != "" and _preset != "pc":
		_preset = "low"
	_comfort["see_through"] = cfg.get_value("comfort", "see_through", _preset != "low")


func _save_comfort() -> void:
	var cfg := ConfigFile.new()
	for k in _comfort.keys():
		cfg.set_value("comfort", k, _comfort[k])
	for channel in _audio:
		cfg.set_value("audio", channel, _audio[channel])
	cfg.set_value("graphics", "preset", _preset)
	cfg.save(COMFORT_PATH)


func _apply_comfort() -> void:
	camera.keep_aspect = Camera3D.KEEP_WIDTH
	camera.fov = _comfort["fov"]
	world.sensitivity = 0.0024 * _comfort.sensitivity / 100.0
	world.invert_y = _comfort.invert_y
	living.show_hints = _comfort.hints
	living.hud_scale = _comfort.ui_size / 100.0
	_options.ui_scale = living.hud_scale
	_options.fit()
	_resolution.disabled = _comfort.fullscreen
	RenderingServer.global_shader_parameter_set("hyp_shadow_strength", _comfort.shade / 100.0)
	_use_glow()
	# in the living tree you always see yourself
	if not world.is_living():
		world.set_setting("third_person", 1.0 if _comfort["third_person"] else 0.0)
	world.set_setting("pace", _comfort["pace"])
	world.set_setting("dig_cursor", 1.0 if _comfort["dig_cursor"] else 0.0)
	world.set_setting("wild", 1.0 if _comfort["wild"] else 0.0)
	world.set_setting("see_through", 1.0 if _comfort["see_through"] else 0.0)


func _add_slider(v: VBoxContainer, s: Array, value: float, on_change: Callable) -> Array:
	var row := VBoxContainer.new()
	var top := HBoxContainer.new()
	var name_l := Label.new()
	name_l.text = s[1]
	name_l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var val_l := Label.new()
	top.add_child(name_l)
	top.add_child(val_l)
	var sl := HSlider.new()
	sl.min_value = s[2]
	sl.max_value = s[3]
	sl.step = s[4]
	sl.exp_edit = s[5]
	sl.value = value
	sl.custom_minimum_size = Vector2(320, 0)
	sl.value_changed.connect(on_change.bind(s, val_l))
	sl.focus_mode = Control.FOCUS_CLICK
	row.add_child(top)
	row.add_child(sl)
	v.add_child(row)
	return [sl, val_l]


func _build_audio(v: VBoxContainer) -> void:
	v.add_child(HSeparator.new())
	var title := Label.new()
	title.text = "Sound"
	v.add_child(title)
	for channel in Mixer.CHANNELS:
		var spec := [channel, channel, 0.0, 100.0, 1.0, false, "%"]
		var pair := _add_slider(v, spec, _audio[channel], _on_audio_slider)
		_show_value(pair[0].value, spec, pair[1])


func _on_audio_slider(value: float, spec: Array, label: Label) -> void:
	_show_value(value, spec, label)
	_audio[spec[0]] = value
	Mixer.set_level(spec[0], value)
	_save_comfort()


func _build_player_settings() -> void:
	_options.hide()
	add_child(_options)
	_options.closed.connect(close_settings)
	_options.clicked.connect(menu.button_pressed.emit)
	_preset_ui = _options.choice("Graphics", "Graphics preset", ["PC", "Slower PC"],
		1 if _preset == "low" or (_preset == "" and world.get_setting("detail") > 0.0015) else 0,
		func(i: int): _console_line("preset " + PRESETS[i][0]))
	var sizes := ["Automatic"]
	for dimensions in Options.SIZES.slice(1):
		sizes.append("%d × %d" % [dimensions.x, dimensions.y])
	_resolution = _options.choice("Graphics", "Window resolution", sizes, _comfort.resolution, _display_changed.bind("resolution"))
	_options.choice("Graphics", "Frame limit", ["Unlimited", "30 FPS", "60 FPS", "90 FPS", "120 FPS", "144 FPS", "165 FPS", "240 FPS"],
		Options.LIMITS.find(_comfort.fps), func(i): _display_changed(Options.LIMITS[i], "fps"))
	_options.choice("Graphics", "Anti-aliasing", ["Off", "MSAA 2×", "MSAA 4×", "MSAA 8×"], _comfort.msaa, _display_changed.bind("msaa"))
	for spec in [["fullscreen", "Fullscreen"], ["vsync", "Vertical sync"], ["see_through", "Transparent resin"]]:
		_toggle("Graphics", spec)
	_slider("Graphics", ["shade", "Shadow strength", 0.0, 100.0, 5.0, false, "%"])
	_slider("Graphics", ["distance", "View distance", 1.5, 6.0, 0.1, false, "R"])
	_build_audio(_options.pages.Audio)
	_slider("Controls", ["sensitivity", "Mouse sensitivity", 10.0, 300.0, 5.0, false, "%"])
	_toggle("Controls", ["invert_y", "Invert vertical look"])
	_build_controls()
	for spec in COMFORT_SLIDERS:
		_slider("Accessibility" if spec[0] == "vignette" else "Gameplay", spec)
	for spec in COMFORT_TOGGLES:
		if spec[0] != "see_through":
			_toggle("Gameplay", spec)
	_toggle("Gameplay", ["show_hud", "Show interface"])
	_toggle("Gameplay", ["hints", "Show interaction hints"])
	_slider("Accessibility", ["ui_size", "Interface scale", 75.0, 125.0, 5.0, false, "%"])
	_slider("Accessibility", ["brightness", "Brightness", 60.0, 160.0, 5.0, false, "%"])
	_slider("Accessibility", ["effects", "Glow and damage flash", 0.0, 100.0, 5.0, false, "%"])
	_options.apply_display(_comfort)


func _display_changed(value: int, key: String) -> void:
	_comfort[key] = value
	_options.apply_display(_comfort)
	_save_comfort()


func _slider(section: String, spec: Array) -> void:
	var pair := _add_slider(_options.pages[section], spec, _comfort[spec[0]], _on_comfort_slider)
	_comfort_ui[spec[0]] = pair
	_show_value(pair[0].value, spec, pair[1])


func _toggle(section: String, spec: Array) -> void:
	var cb := CheckBox.new()
	cb.text = spec[1]
	cb.button_pressed = _comfort[spec[0]]
	cb.toggled.connect(_on_comfort_toggle.bind(spec[0]))
	cb.pressed.connect(menu.button_pressed.emit)
	_options.pages[section].add_child(cb)
	_comfort_ui[spec[0]] = cb


func open_settings() -> void:
	if _panel.visible:
		toggle_panel()
	_comfort_ui.distance[0].set_value_no_signal(world.get_setting("view"))
	_comfort_ui.distance[1].text = "%.1f R" % world.get_setting("view")
	_comfort_ui.third_person.disabled = world.is_living()
	_comfort_ui.third_person.text = "Third-person camera (fixed in Living Tree)" if world.is_living() else "Third-person camera"
	_comfort_ui.third_person.set_pressed_no_signal(world.is_living() or _comfort.third_person)
	_options.show()
	_options.select(_options.active, false)
	_options.fit()
	_options.buttons[_options.active].grab_focus()
	set_mouse()


func close_settings() -> void:
	_binding = ""
	_show_keys()
	_options.hide()
	get_viewport().gui_release_focus()
	set_mouse()


func _build_panel() -> void:
	_panel = PanelContainer.new()
	_panel.set_anchors_and_offsets_preset(Control.PRESET_RIGHT_WIDE)
	_panel.offset_left = -372
	_panel.offset_right = -12
	_panel.offset_top = 12
	_panel.offset_bottom = -44  # above the hint bar
	_panel.visible = false
	var v := _scrolling(_panel)
	var title := Label.new()
	title.text = "Developer · World settings"
	v.add_child(title)
	_world_ui = OptionButton.new()
	_world_ui.focus_mode = Control.FOCUS_NONE
	_world_ui.item_selected.connect(func(i: int): _go_to_world(_world_ui.get_item_metadata(i)))
	_list_worlds()
	v.add_child(_world_ui)
	_world_radius = _add_slider(v, WORLD_RADIUS, 1.0, _show_value)
	_world_radius[0].drag_ended.connect(func(changed: bool):
		if changed:
			_go_to_world("%s %s" % [_world_shown, _world_radius[0].value]))
	for s in SETTINGS:
		var pair := _add_slider(v, s, world.get_setting(s[0]), _on_setting)
		_sliders[s[0]] = pair
		_on_setting(pair[0].value, s, pair[1], true)
	v.add_child(HSeparator.new())
	# it belongs to the world, not to you, so it is not among the comfort settings
	_free_ui = CheckBox.new()
	_free_ui.text = "Free building: every digging spell, and the wheel sets the size"
	_free_ui.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_free_ui.focus_mode = Control.FOCUS_NONE
	_free_ui.toggled.connect(func(on: bool): world.set_setting("free_building", 1.0 if on else 0.0))
	v.add_child(_free_ui)
	v.add_child(HSeparator.new())
	var buttons := [
		["Apply and regenerate", _apply],
		["Back to spawn", func(): world.respawn()],
		["Save", _save],
		["Load", _load],
		["Put the pale side of the sky back", func(): world.console("sun back")],
		["Remove all edits", func(): world.clear_edits(); say("Edits removed, and all that was dug out.")],
	]
	for b in buttons:
		var btn := Button.new()
		btn.text = b[0]
		btn.pressed.connect(b[1])
		btn.focus_mode = Control.FOCUS_NONE
		v.add_child(btn)
		if b[0] == "Save":
			_save_button = btn
		elif b[0] == "Load":
			_load_button = btn
	add_child(_panel)


## A list in `parent` that scrolls when it is taller than the screen.
func _scrolling(parent: Control) -> VBoxContainer:
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	parent.add_child(scroll)
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(list)
	return list


func _build_controls() -> void:
	_controls = PanelContainer.new()
	_controls.add_theme_stylebox_override("panel", StyleBoxEmpty.new())
	_options.pages.Controls.add_child(_controls)
	var v := VBoxContainer.new()
	_controls.add_child(v)
	for a in Controls.ACTIONS:
		var row := HBoxContainer.new()
		var name_l := Label.new()
		name_l.text = a[1]
		name_l.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		name_l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(name_l)
		var btn := Button.new()
		btn.custom_minimum_size = Vector2(148, 0)
		btn.focus_mode = Control.FOCUS_NONE
		btn.pressed.connect(menu.button_pressed.emit)
		btn.pressed.connect(_start_binding.bind(a[0]))
		row.add_child(btn)
		v.add_child(row)
		_bind_ui[a[0]] = btn
	var reset := Button.new()
	reset.text = "Back to the default controls"
	reset.focus_mode = Control.FOCUS_NONE
	reset.pressed.connect(menu.button_pressed.emit)
	reset.pressed.connect(func(): Controls.reset(); _show_keys())
	v.add_child(reset)


## Put the keys in use everywhere they are named.
func _show_keys() -> void:
	for action in _bind_ui:
		_bind_ui[action].text = Controls.key(action)
	_hint.text = Controls.hint()
	_save_button.text = "Save (%s)" % Controls.key("save")
	_load_button.text = "Load (%s)" % Controls.key("load")


func _start_binding(action: String) -> void:
	_binding = action
	_show_keys()
	_bind_ui[action].text = "Press a key…"
	_options.message.text = "Press a key or mouse button. Esc cancels."


## The next key or mouse button goes to the action that waits for one.
func _finish_binding(event: InputEvent) -> void:
	var action := _binding
	_options.message.text = "Changes are saved automatically."
	var code := Controls.code_of(event)
	if event is InputEventKey and event.physical_keycode == KEY_ESCAPE:
		_binding = ""
	elif code != 0 and code < KEY_SPACE and not Controls.can_be_mouse(action):
		say("This one needs a key: a mouse button would keep you from using the settings.")
		return
	elif code != 0:
		_binding = ""
		Controls.rebind(action, code)
		var others := Controls.also_on(action, code)
		if not others.is_empty():
			say("%s is also: %s" % [Controls.name_of(code), ", ".join(others)])
	else:
		say("That can't be bound. Press another key, or Esc to leave it.")
		return
	_show_keys()


func _list_worlds() -> void:
	_world_ui.clear()
	for w in WORLDS:
		_world_ui.add_item("World: " + w[1])
		_world_ui.set_item_metadata(-1, w[0])


## You are in another world, or in another save of this one: what differs from before has
## not just happened.
func came_to_world() -> void:
	_hud = {}
	_show_world(world.hud()["world"])
	world.set_setting("view", _comfort.distance)
	_show_settings()
	_apply_comfort()


func _go_to_world(name_and_radius: String) -> void:
	var answer: String = await _console_line("world " + name_and_radius)
	say(answer.substr(0, 1).to_upper() + answer.substr(1).trim_suffix(".") + ".")


## Bring the world picker in step with the world you are in.
func _show_world(name: String) -> void:
	_world_shown = name
	for i in WORLDS.size():
		var w: Array = WORLDS[i]
		if w[0] == name:
			_world_ui.selected = i
			var sl: HSlider = _world_radius[0]
			sl.get_parent().visible = w[3] > 0.0
			if w[3] > 0.0:
				sl.min_value = w[2]
				sl.max_value = w[3]
				sl.set_value_no_signal(world.get_setting("test_radius_m"))
				_show_value(sl.value, WORLD_RADIUS, _world_radius[1])


func _show_value(value: float, s: Array, val_l: Label) -> void:
	var unit: String = s[6]
	val_l.text = ("%d" % value if s[4] >= 1.0 else "%.2f" % value) + ("" if unit == "" else (unit if unit == "°" else " " + unit))


func _on_comfort_slider(value: float, s: Array, val_l: Label) -> void:
	_show_value(value, s, val_l)
	_comfort[s[0]] = value
	if s[0] == "distance":
		world.set_setting("view", value)
	_apply_comfort()
	_save_comfort()


func _on_comfort_toggle(on: bool, key: String) -> void:
	_comfort[key] = on
	if key in ["fullscreen", "vsync"]:
		_options.apply_display(_comfort)
	_apply_comfort()
	_save_comfort()


func _on_setting(value: float, s: Array, val_l: Label, initial := false) -> void:
	_show_value(value, s, val_l)
	if initial:
		return
	if world.set_setting(s[0], value):
		_pending_regen = true
		say("Press Apply to rebuild the world with the new settings.")


func _apply() -> void:
	world.regenerate()
	_pending_regen = false
	say("World rebuilt.")


func _save() -> void:
	if _world_shown != "default":
		say("Test worlds are not saved.")
		return
	say("Saved." if menu.save(true) else "Could not write the save file.")


## Back to what you saved yourself. How the world is now stays among its saves.
func _load() -> void:
	if _world_shown != "default":
		# first the trees as you left them: they may be newer than the save
		_go_to_world("default")
		return
	if menu.here == "" or not FileAccess.file_exists(Worlds.path(menu.here, Worlds.HAND)):
		say("You have not saved this world yourself yet (%s)." % Controls.key("save"))
		return
	var msg := menu.open(menu.here, Worlds.HAND)
	say(msg if msg != "" else "Loaded.")


## Bring the sliders in step with the world.
func _show_settings() -> void:
	for s in SETTINGS:
		var pair = _sliders[s[0]]
		pair[0].set_value_no_signal(world.get_setting(s[0]))
		_on_setting(pair[0].value, s, pair[1], true)


func say(text: String, seconds := 4.0) -> void:
	_toast.text = text
	if _options.visible:
		_options.message.text = text
	_toast_t = seconds


# _input, not _unhandled_input: a focused slider would otherwise swallow Tab for
# focus navigation, and the panel could no longer be closed.
func _input(event: InputEvent) -> void:
	if not (event is InputEventKey or event is InputEventMouseButton) or not event.pressed or (event.is_echo() and not menu.writes()):
		return
	if _binding != "":
		get_viewport().set_input_as_handled()
		_finish_binding(event)
	elif _options.visible:
		if event is InputEventKey and event.physical_keycode == KEY_ESCAPE:
			close_settings()
			get_viewport().set_input_as_handled()
		return
	elif _console_open and event is InputEventKey and event.physical_keycode == KEY_ESCAPE:
		toggle_console()
		get_viewport().set_input_as_handled()
	elif _console_open and event is InputEventKey and _is_typing(event):
		pass
	elif event is InputEventKey and event.physical_keycode == KEY_ESCAPE and _panel.visible:
		toggle_panel()
		get_viewport().set_input_as_handled()
	elif menu.is_open() and event is InputEventKey and not _console_open and not _panel.visible:
		if event.is_action("console") and not menu.writes():
			toggle_console()
		elif event.is_action("settings") and not menu.writes():
			toggle_panel()
		else:
			menu.key(event)
		get_viewport().set_input_as_handled()
	elif not _console_open and not _panel.visible and living.key(event):
		get_viewport().set_input_as_handled()
	elif event is InputEventKey and event.physical_keycode == KEY_ESCAPE:
		menu.go(Menu.Page.MAIN)
		get_viewport().set_input_as_handled()
	elif event.is_action("collision_view") and world.is_living():
		_numbers = not _numbers
	elif event.is_action("settings"):
		if living.is_open():
			living.go(Living.Mode.FIELD)
		toggle_panel()
		get_viewport().set_input_as_handled()
	elif event.is_action("save"):
		_save()
	elif event.is_action("console"):
		toggle_console()
		get_viewport().set_input_as_handled()
	elif event.is_action("load"):
		_load()


## Whether a key writes something a command may hold. Others, such as `, still do what
## they are bound to while the console is open.
func _is_typing(event: InputEventKey) -> bool:
	var c := char(event.unicode).to_lower() if event.unicode != 0 else ""
	return c != "" and c in "abcdefghijklmnopqrstuvwxyz0123456789 .-_/"


func toggle_panel() -> void:
	_panel.visible = not _panel.visible
	if not _panel.visible:
		_binding = ""
		_show_keys()
		get_viewport().gui_release_focus()
	set_mouse()


## The mouse is yours while anything is open, and turns your head otherwise.
func set_mouse() -> void:
	var free := _options.visible or _panel.visible or _console_open or menu.is_open() or living.is_open()
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE if free else Input.MOUSE_MODE_CAPTURED


func panel_open() -> bool:
	return _panel.visible or _options.visible


func _build_console() -> void:
	_console = PanelContainer.new()
	_console.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	_console.offset_left = 12
	_console.offset_right = -12
	_console.offset_top = -200
	_console.offset_bottom = -36  # above the hint bar
	_console.visible = false
	var v := VBoxContainer.new()
	_console.add_child(v)
	# answers and engine events, newest at the bottom, kept scrolled to the end
	_console_feed = RichTextLabel.new()
	_console_feed.scroll_following = true
	_console_feed.focus_mode = Control.FOCUS_NONE
	_console_feed.custom_minimum_size = Vector2(0, 130)
	v.add_child(_console_feed)
	_console_input = LineEdit.new()
	_console_input.placeholder_text = "command — empty line for usage"
	_console_input.text_submitted.connect(_on_console_submitted)
	v.add_child(_console_input)
	add_child(_console)


func toggle_console() -> void:
	_console_open = not _console_open
	_console.visible = _console_open
	# the extension stops feeding the world any keys while the console is open
	world.set_console_open(_console_open)
	set_mouse()
	if _console_open:
		_console_input.grab_focus()
	else:
		get_viewport().gui_release_focus()
		_console_input.text = ""


func _on_console_submitted(text: String) -> void:
	_console_input.text = ""
	_print_line(await _console_line(text))


## The feed keeps its last lines: all of a long game would take a second to lay out.
func _print_line(text: String) -> void:
	_console_feed.add_text(text + "\n")
	while _console_feed.get_paragraph_count() > FEED_LINES:
		_console_feed.remove_paragraph(0)


## Run a console line: the world's own commands, and what only the HUD can do.
func _console_line(text: String) -> String:
	var words := text.split(" ", false)
	if words.size() > 0 and words[0] == "bench":
		return await _bench("quick" in words)
	if words.size() > 1 and words[0] == "world":
		var here: String = world.hud()["world"]
		if here == "default" and words[1] != "default":
			if not menu.save():
				return "error: your trees could not be saved first"
		elif here != "default" and words[1] == "default" and menu.here != "":
			var msg := menu.open(menu.here)
			return msg if msg != "" else "back among your trees"
		elif here == "default" and words[1] == "default":
			return "you are among your trees already"
	var answer: String = world.console(text)
	if words.size() > 1 and words[0] == "world":
		var there: String = world.hud()["world"]
		_show_world(there)
		if there != "default" and not answer.begins_with("error"):
			answer += "; your trees are saved, pick Trees to go back"
	if words.size() == 2 and words[0] == "preset" and not answer.begins_with("error"):
		_preset = words[1]
		_preset_ui.selected = 1 if _preset == "low" else 0
		_use_glow()
		_comfort.distance = world.get_setting("view")
		var spec := ["distance", "View distance", 1.5, 6.0, 0.1, false, "R"]
		_comfort_ui.distance[0].set_value_no_signal(_comfort.distance)
		_show_value(_comfort.distance, spec, _comfort_ui.distance[1])
		# a preset decides this too, but you can change it after
		_comfort_ui["see_through"].button_pressed = world.get_setting("see_through") > 0.5
		_save_comfort()
		_show_settings()
	return answer


func _bench(quick: bool) -> String:
	if _bench_running:
		return "error: bench is running"
	_bench_running = true
	_print_line("bench: about a minute, hands off...")
	var result: String = await Bench.run(self, quick)
	_bench_running = false
	print(result)
	return result


func _on_world_events(batch: PackedStringArray) -> void:
	for line in batch:
		# the readout counts these up already
		if not line.begins_with("gathered "):
			_print_line(line)
		if line.begins_with("script_failed "):
			say(line.trim_prefix("script_failed "))


func _process(delta: float) -> void:
	var before := _hud
	_hud = world.hud()
	player_snapshot.emit(_hud, delta)
	var h := _hud
	if not before.is_empty() and before["world"] == h["world"]:
		_tell(before, h)
	if h["world"] != _world_shown:
		_show_world(h["world"])
	if _free_ui.button_pressed != h["free_building"]:
		_free_ui.set_pressed_no_signal(h["free_building"])
	# scripts can switch the camera too; keep the checkbox and the saved setting in step
	var alive: bool = world.is_living()
	var covered := menu.is_open()
	_box.visible = (not alive or _numbers) and not covered and _comfort.show_hud
	_hint.visible = not alive and not covered and _comfort.show_hud and _comfort.hints
	_overlay.visible = not covered and _comfort.show_hud
	living.modulate.a = 0.0 if covered or (not _comfort.show_hud and not living.is_open()) else 1.0
	if not alive and h["third_person"] != _comfort["third_person"]:
		_comfort["third_person"] = h["third_person"]
		_comfort_ui["third_person"].set_pressed_no_signal(h["third_person"])
		_save_comfort()
	_vignette.material.set_shader_parameter("amount", float(h["comfort"]) * float(_comfort["vignette"]))
	# death (F3): the fade and the respawn countdown while the body is dead;
	# the respawn key is already handled by the extension
	var dead: bool = h["life"] == "dead"
	_death.visible = dead and not covered
	if dead:
		_death_label.text = ("You died. What you carried lies where you fell.\nYou wake up at home in %d s — %s to go now" if alive else "You died.\nBack at your beacon in %d s — %s to go now") % [int(ceil(float(h["respawn_in"]))), Controls.key("respawn")]
	_hurt.color.a = maxf(_hurt.color.a - 0.8 * delta, 0.0)
	var surf: float = h["surface_m"]
	var speed_txt := "%8.1f m/s" % h["speed_m_s"]
	if h["mode"] == "free flight":
		speed_txt += " (set %.0f)" % h["fly_speed"]
	_readout.text = "%s · gravity %.1f m/s²\nspeed     %s\nsurface   %s\nhome      %s\nfuel      %3d%%\nspell     %s, %.1f m%s\nsatchel   %s\ncell      %s\nsolids %d · voxel nodes %d/%d (%d empty) · jobs %d\n%.2f of %.2fM tris · %d edits · core %.1f ms" % [
		h["mode"], h["gravity"], speed_txt, _dist(surf) if surf >= 0.0 else "—", _dist(h["home_m"]),
		int(h["fuel"] * 100.0), h["spell"], h["brush_m"], " on " + h["aimed"].to_lower() if h["aimed"] else "", _gathered(h["gathered"]), h["cell"], h["solids"], h["voxel_nodes"], h["voxel_targets"], h["nodes_empty"],
		h["jobs"], h["tris_drawn"] / 1.0e6, h["triangles"] / 1.0e6, h["edits"], h["core_ms"]]
	if _toast_t > 0.0:
		_toast_t -= delta
		if _toast_t <= 0.0:
			_toast.text = ""
	_overlay.queue_redraw()


## The glow around fruits and lamps is worked out over the whole picture: not on slow PCs.
func _use_glow() -> void:
	var env := get_viewport().find_world_3d().environment
	if env:
		env.glow_enabled = _preset != "low" and _comfort.effects > 0.0
		env.glow_intensity = 0.9 * _comfort.effects / 100.0
		env.adjustment_enabled = _comfort.brightness != 100.0
		env.adjustment_brightness = _comfort.brightness / 100.0


## Say what a key has just done where the picture alone may not.
func _tell(before: Dictionary, now: Dictionary) -> void:
	if now["health"] < before["health"]:
		_hurt.color.a = 0.35 * _comfort.effects / 100.0
	if now["sun_moved"] and not before["sun_moved"]:
		say("The pale side of the sky is where you look. %s while you look at it puts it back." % Controls.key("sun"))
	elif before["sun_moved"] and not now["sun_moved"]:
		say("The sky is as it was.")
	if now["holds_lamp"] and not before["holds_lamp"]:
		say("%s puts the lamp down." % Controls.key("carry_lamp"))
	if now["spell"] != before["spell"] and not world.is_living():
		say("%s digs %s m at a time." % [now["spell"], String.num(now["brush_m"], 1)])
	if now["no_room"] and now["no_room"] != before["no_room"]:
		say("Your satchel is full. The %s stays on the ground." % now["no_room"].to_lower())


## What you carry, in m³.
func _gathered(have: Dictionary) -> String:
	var parts := PackedStringArray()
	for what in have:
		parts.append("%s %.0f m³" % [what.to_lower(), have[what]])
	return ", ".join(parts) if parts else "nothing"


func _dist(m: float) -> String:
	return "%.0f m" % m if m < 1000.0 else "%.2f km" % (m / 1000.0)


func draw_overlay(c: Control) -> void:
	if _hud.is_empty():
		return
	if world.is_living():
		_draw_gait(c)
		return
	var size := c.get_viewport_rect().size
	var center := size * 0.5
	var col := Color(1, 1, 1, 0.85)
	# brush marker or crosshair
	var target = world.brush_target()
	if target != null and not camera.is_position_behind(target):
		var p := camera.unproject_position(target)
		c.draw_arc(p, 9.0, 0.0, TAU, 32, Color(0.1, 0.1, 0.1, 0.5), 3.0)
		c.draw_arc(p, 9.0, 0.0, TAU, 32, Color(1.0, 0.65, 0.3, 0.95), 1.5)
	c.draw_arc(center, 4.0, 0.0, TAU, 16, Color(0, 0, 0, 0.4), 3.0)
	c.draw_arc(center, 4.0, 0.0, TAU, 16, col, 1.5)
	if _comfort["horizon"]:
		_draw_horizon(c, center)
	_draw_gait(c)
	# grapple rope: a geodesic is a straight line in the Klein model
	if _hud.has("anchor_pos"):
		var a: Vector3 = _hud["anchor_pos"]
		if not camera.is_position_behind(a):
			c.draw_line(Vector2(size.x * 0.62, size.y), camera.unproject_position(a), Color(0.25, 0.18, 0.1), 2.0)
	_draw_health(c, size)
	# home beacon
	var hp: Vector3 = _hud["home_pos"]
	var sp: Vector2
	var on_screen := false
	if _hud["home_in_front"]:
		sp = camera.unproject_position(hp)
		on_screen = Rect2(Vector2(20, 20), size - Vector2(40, 40)).has_point(sp)
	if not on_screen:
		var d := Vector2(hp.x, -hp.y)
		if d.length() < 1e-6:
			d = Vector2(0, 1)
		d = d.normalized()
		var k: float = min((size.x * 0.5 - 34.0) / max(abs(d.x), 1e-6), (size.y * 0.5 - 34.0) / max(abs(d.y), 1e-6))
		sp = center + d * k
	var green := Color(0.85, 1.0, 0.9)
	var pts := PackedVector2Array([sp + Vector2(0, -7), sp + Vector2(6, 0), sp + Vector2(0, 7), sp + Vector2(-6, 0), sp + Vector2(0, -7)])
	c.draw_polyline(pts, green, 1.5)
	c.draw_string(ThemeDB.fallback_font, sp + Vector2(-40, 22), "HOME " + _dist(_hud["home_dist_m"]), HORIZONTAL_ALIGNMENT_CENTER, 80, 11, green)


## How much of you is left: a bar above the hints. The dead have none.
func _draw_health(c: Control, size: Vector2) -> void:
	var share: float = _hud["health"] / 100.0
	if share <= 0.0:
		return
	var bar := Rect2(size.x * 0.5 - 110.0, _hint.position.y - 18.0, 220.0, 8.0)
	c.draw_rect(bar.grow(2.0), Color(0, 0, 0, 0.5))
	var full := Color(0.55, 0.9, 0.6, 0.9)
	bar.size.x *= clampf(share, 0.0, 1.0)
	c.draw_rect(bar, Color(0.95, 0.3, 0.2, 0.9).lerp(full, clampf(share * 1.5 - 0.3, 0.0, 1.0)))


## `gait on`: every creature's body axes and feet, colored by the group they step in.
func _draw_gait(c: Control) -> void:
	for m in world.gait_marks():
		var a: Vector3 = m[0]
		var b: Vector3 = m[1]
		if camera.is_position_behind(a) or camera.is_position_behind(b):
			continue
		var p := camera.unproject_position(a)
		if a == b:
			c.draw_circle(p, 5.0, m[2])
		else:
			c.draw_line(p, camera.unproject_position(b), m[2], 2.0)


## A still reference around the crosshair: a ring, a pointer toward "down" (where
## gravity pulls) and a horizon line across it, like an aircraft's attitude
## indicator. When you drift with no gravity, only the ring shows.
func _draw_horizon(c: Control, center: Vector2) -> void:
	var r := 34.0
	var shade := Color(0, 0, 0, 0.3)
	var ring := Color(1, 1, 1, 0.35)
	c.draw_arc(center, r, 0.0, TAU, 48, shade, 3.0)
	c.draw_arc(center, r, 0.0, TAU, 48, ring, 1.0)
	var felt: float = _hud["gravity_felt"]
	if felt <= 0.0:
		return
	var g: Vector3 = _hud["gravity_dir"]
	var d := Vector2(g.x, -g.y)  # screen y points down
	var in_plane := d.length()
	if in_plane < 0.05:
		return  # gravity points along the view: no direction to show
	d /= in_plane
	var a: float = clamp(felt / 2.0, 0.35, 1.0) * clamp(in_plane * 2.0, 0.0, 1.0)
	var col := Color(1.0, 0.85, 0.55, 0.9 * a)
	var dark := Color(0, 0, 0, 0.45 * a)
	# pointer on the ring toward "down"
	var tip := center + d * (r + 9.0)
	var side := Vector2(-d.y, d.x)
	var tri := PackedVector2Array([tip, center + d * (r + 1.0) + side * 5.0, center + d * (r + 1.0) - side * 5.0])
	c.draw_colored_polygon(tri, col)
	# horizon: across the ring, perpendicular to "down"
	for sgn in [-1.0, 1.0]:
		var a0: Vector2 = center + side * sgn * (r + 6.0)
		var a1: Vector2 = center + side * sgn * (r + 34.0)
		c.draw_line(a0, a1, dark, 4.0)
		c.draw_line(a0, a1, col, 2.0)
