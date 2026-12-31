extends ColorRect
## Modal settings over the title or pause menu. The menu retains the world hold.
const PAGES := ["Graphics", "Audio", "Controls", "Gameplay", "Accessibility"]
const SIZES := [Vector2i.ZERO, Vector2i(960, 540), Vector2i(1280, 720), Vector2i(1600, 900), Vector2i(1920, 1080), Vector2i(2560, 1440), Vector2i(3840, 2160)]
const LIMITS := [0, 30, 60, 90, 120, 144, 165, 240]
const GOLD := Color("ffd88a")
const COPPER := Color("ca8546")
const BONE := Color("ffe7be")
const DIM := Color("d3b69a")
const COOL := Color("94dac9")
var panel := PanelContainer.new()
var pages := {}
var buttons := {}
var message := Label.new()
var ui_scale := 1.0
var _last_resolution := -1
var active := "Graphics"
signal closed
signal clicked


func _box(fill: Color, edge: Color) -> StyleBoxFlat:
	var style := StyleBoxFlat.new()
	style.bg_color = fill
	style.border_color = edge
	style.set_border_width_all(1)
	style.set_corner_radius_all(4)
	style.corner_detail = 1
	style.set_content_margin_all(8)
	return style


func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	color = Color("100c0fee")
	add_child(panel)
	var frame := _box(Color("24171a"), COPPER)
	frame.set_content_margin_all(22)
	frame.set_border_width_all(2)
	frame.shadow_color = Color("0e0b12aa")
	frame.shadow_size = 12
	panel.add_theme_stylebox_override("panel", frame)
	panel.theme = Theme.new()
	panel.theme.default_font_size = 16
	for type in ["Button", "OptionButton", "CheckBox"]:
		panel.theme.set_color("font_color", type, BONE)
		panel.theme.set_color("font_hover_color", type, GOLD)
		panel.theme.set_color("font_pressed_color", type, GOLD)
		panel.theme.set_stylebox("normal", type, _box(Color("1a1014"), Color("643b31")))
		panel.theme.set_stylebox("hover", type, _box(Color("382020"), COPPER))
		panel.theme.set_stylebox("pressed", type, _box(Color("56281d"), GOLD))
		panel.theme.set_stylebox("focus", type, _box(Color.TRANSPARENT, COOL))
	panel.theme.set_color("font_color", "Label", BONE)
	for key in ["slider", "grabber_area", "grabber_area_highlight"]:
		var track := _box(Color("130d11") if key == "slider" else COPPER, Color("643b31"))
		track.set_content_margin_all(3)
		panel.theme.set_stylebox(key, "HSlider", track)
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 14)
	panel.add_child(column)
	var header := HBoxContainer.new()
	column.add_child(header)
	var title := Label.new()
	title.text = "Settings"
	title.add_theme_color_override("font_color", GOLD)
	title.add_theme_font_size_override("font_size", 28)
	title.size_flags_horizontal = SIZE_EXPAND_FILL
	header.add_child(title)
	var back := Button.new()
	back.text = "  Back   [Esc]  "
	back.pressed.connect(func(): clicked.emit(); closed.emit())
	header.add_child(back)
	column.add_child(HSeparator.new())
	var body := HBoxContainer.new()
	body.add_theme_constant_override("separation", 22)
	body.size_flags_vertical = SIZE_EXPAND_FILL
	column.add_child(body)
	var nav := VBoxContainer.new()
	nav.custom_minimum_size.x = 175
	nav.add_theme_constant_override("separation", 8)
	body.add_child(nav)
	for section in PAGES:
		var b := Button.new()
		b.text = "  " + section
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.custom_minimum_size.y = 44
		b.toggle_mode = true
		b.pressed.connect(select.bind(section))
		nav.add_child(b)
		buttons[section] = b
		var scroll := ScrollContainer.new()
		scroll.size_flags_horizontal = SIZE_EXPAND_FILL
		scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
		scroll.follow_focus = true
		body.add_child(scroll)
		var rows := VBoxContainer.new()
		rows.size_flags_horizontal = SIZE_EXPAND_FILL
		rows.add_theme_constant_override("separation", 12)
		scroll.add_child(rows)
		pages[section] = rows
	column.add_child(HSeparator.new())
	message.add_theme_color_override("font_color", DIM)
	message.clip_text = true
	column.add_child(message)
	resized.connect(fit)
	select(active, false)
	fit()


func fit() -> void:
	var factor := minf(ui_scale, minf(size.x / 780.0, size.y / 460.0))
	if factor <= 0.0:
		return
	panel.scale = Vector2.ONE * factor
	panel.size = Vector2(820, 650).min(size / factor - Vector2(28, 28))
	panel.position = ((size - panel.size * factor) / 2.0).round()


func select(section: String, sound := true) -> void:
	active = section
	if sound:
		clicked.emit()
	for key in PAGES:
		pages[key].get_parent().visible = key == section
		buttons[key].set_pressed_no_signal(key == section)
	message.text = "Choose an action, then press a key or mouse button." if section == "Controls" else "Changes are saved automatically."


func choice(page: String, title: String, labels: Array, selected: int, changed: Callable) -> OptionButton:
	var row := HBoxContainer.new()
	pages[page].add_child(row)
	var label := Label.new()
	label.text = title
	label.size_flags_horizontal = SIZE_EXPAND_FILL
	row.add_child(label)
	var picker := OptionButton.new()
	picker.custom_minimum_size.x = 204
	for item in labels:
		picker.add_item(item)
	picker.selected = maxi(0, selected)
	picker.item_selected.connect(changed)
	picker.item_selected.connect(func(_i): clicked.emit())
	row.add_child(picker)
	return picker


func apply_display(values: Dictionary) -> void:
	Engine.max_fps = values.fps
	get_viewport().msaa_3d = values.msaa
	if DisplayServer.get_name() == "headless":
		return
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_ENABLED if values.vsync else DisplayServer.VSYNC_DISABLED)
	var window := get_window()
	if values.fullscreen:
		window.mode = Window.MODE_FULLSCREEN
		return
	if window.mode in [Window.MODE_FULLSCREEN, Window.MODE_EXCLUSIVE_FULLSCREEN]:
		window.mode = Window.MODE_WINDOWED
	if _last_resolution == values.resolution:
		return
	var initial := _last_resolution < 0
	_last_resolution = values.resolution
	if values.resolution > 0 or not initial:
		var area := DisplayServer.screen_get_usable_rect(window.current_screen)
		var wanted: Vector2i = SIZES[values.resolution] if values.resolution > 0 else Vector2i(1600, 900)
		var available := area.size - Vector2i(16, 48)
		var ratio := minf(1.0, minf(float(available.x) / wanted.x, float(available.y) / wanted.y))
		window.size = Vector2i(Vector2(wanted) * ratio)
		window.position = area.position + (area.size - window.size) / 2
