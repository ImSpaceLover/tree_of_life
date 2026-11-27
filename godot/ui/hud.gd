extends CanvasLayer
## HUD: readouts, crosshair, home beacon, grapple rope, brush marker, and the
## world settings panel (Tab). Everything is built in code so there is no scene to
## keep in sync with the extension.

const SAVE_PATH := "user://world.tol"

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

# name, label, min, max, step, log scale, unit
const SETTINGS := [
	["r_meters", "Curvature radius R", 20.0, 4000.0, 1.0, true, "m"],
	["girth", "Main limb radius (R)", 0.06, 0.5, 0.01, false, ""],
	["branching", "Branching", 0.0, 1.0, 0.05, false, ""],
	["foliage", "Foliage", 0.0, 1.0, 0.05, false, ""],
	["density", "Trees per region", 0.1, 1.0, 0.05, false, ""],
	["view", "View distance (R)", 2.5, 5.5, 0.1, false, ""],
	["surface_g", "Surface gravity (main limbs)", 0.5, 30.0, 0.1, false, "m/s²"],
	["voxel_range", "Voxel terrain range (R)", 0.4, 1.6, 0.05, false, ""],
	["voxel_m", "Finest voxel size", 0.5, 8.0, 0.25, false, "m"],
	["seed", "Seed", 0.0, 9999.0, 1.0, false, ""],
]


class Overlay:
	extends Control
	var hud

	func _draw() -> void:
		hud.draw_overlay(self)


func _ready() -> void:
	_overlay = Overlay.new()
	_overlay.hud = self
	_overlay.set_anchors_preset(Control.PRESET_FULL_RECT)
	_overlay.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_overlay)

	var box := PanelContainer.new()
	box.position = Vector2(12, 12)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_readout = Label.new()
	_readout.add_theme_font_size_override("font_size", 13)
	box.add_child(_readout)
	add_child(box)

	_hint = Label.new()
	_hint.text = "Click to look · WASD move · Space jump/up · Shift down/sprint · F fly · E grapple (Q reel fast) · LMB dig · RMB fill · wheel speed/brush · Ctrl+wheel brush · T headlamp · L lamp · H home · R respawn · Tab settings · F5 save · F9 load"
	_hint.add_theme_font_size_override("font_size", 12)
	_hint.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	_hint.offset_top = -30
	_hint.offset_bottom = -10
	_hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	add_child(_hint)

	_toast = Label.new()
	_toast.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	_toast.offset_top = 16
	_toast.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	add_child(_toast)

	_build_panel()


func _build_panel() -> void:
	_panel = PanelContainer.new()
	_panel.set_anchors_preset(Control.PRESET_TOP_RIGHT)
	_panel.position = Vector2(-360, 12)
	_panel.custom_minimum_size = Vector2(340, 0)
	_panel.visible = false
	var v := VBoxContainer.new()
	_panel.add_child(v)
	var title := Label.new()
	title.text = "World settings"
	v.add_child(title)
	for s in SETTINGS:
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
		sl.value = world.get_setting(s[0])
		sl.custom_minimum_size = Vector2(320, 0)
		sl.value_changed.connect(_on_setting.bind(s, val_l))
		sl.focus_mode = Control.FOCUS_CLICK
		row.add_child(top)
		row.add_child(sl)
		v.add_child(row)
		_sliders[s[0]] = [sl, val_l]
		_on_setting(sl.value, s, val_l, true)
	var buttons := [
		["Apply and regenerate", _apply],
		["Back to spawn", func(): world.respawn()],
		["Save (F5)", _save],
		["Load (F9)", _load],
		["Remove all edits", func(): world.clear_edits(); _say("Edits removed.")],
	]
	for b in buttons:
		var btn := Button.new()
		btn.text = b[0]
		btn.pressed.connect(b[1])
		btn.focus_mode = Control.FOCUS_NONE
		v.add_child(btn)
	add_child(_panel)


func _on_setting(value: float, s: Array, val_l: Label, initial := false) -> void:
	val_l.text = ("%d" % value if s[4] >= 1.0 else "%.2f" % value) + (" " + s[6] if s[6] != "" else "")
	if initial:
		return
	if world.set_setting(s[0], value):
		_pending_regen = true
		_say("Press Apply to rebuild the world with the new settings.")


func _apply() -> void:
	world.regenerate()
	_pending_regen = false
	_say("World rebuilt.")


func _save() -> void:
	_say("Saved." if world.save_world(SAVE_PATH) else "Could not write the save file.")


func _load() -> void:
	var msg: String = world.load_world(SAVE_PATH)
	_say(msg if msg != "" else "Loaded.")
	for s in SETTINGS:
		var pair = _sliders[s[0]]
		pair[0].set_value_no_signal(world.get_setting(s[0]))
		_on_setting(pair[0].value, s, pair[1], true)


func _say(text: String) -> void:
	_toast.text = text
	_toast_t = 4.0


# _input, not _unhandled_input: a focused slider would otherwise swallow Tab for
# focus navigation, and the panel could no longer be closed.
func _input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo:
		match event.physical_keycode:
			KEY_TAB:
				toggle_panel()
				get_viewport().set_input_as_handled()
			KEY_F5:
				_save()
			KEY_F9:
				_load()


func toggle_panel() -> void:
	_panel.visible = not _panel.visible
	if not _panel.visible:
		get_viewport().gui_release_focus()
	Input.mouse_mode = Input.MOUSE_MODE_VISIBLE if _panel.visible else Input.MOUSE_MODE_CAPTURED


func panel_open() -> bool:
	return _panel.visible


func _process(delta: float) -> void:
	_hud = world.hud()
	var h := _hud
	var surf: float = h["surface_m"]
	_readout.text = "%s · gravity %.1f m/s²\nspeed     %8.1f m/s\nsurface   %s\nhome      %s\nfuel      %3d%%\nbrush     %6.1f m\ncell      %s\ntrees %d · voxel nodes %d/%d · jobs %d\n%.2fM tris · %d edits · core %.1f ms" % [
		h["mode"], h["gravity"], h["speed_m_s"], _dist(surf) if surf >= 0.0 else "—", _dist(h["home_m"]),
		int(h["fuel"] * 100.0), h["brush_m"], h["cell"], h["trees"], h["voxel_nodes"], h["voxel_targets"],
		h["jobs"], h["triangles"] / 1.0e6, h["edits"], h["core_ms"]]
	if _toast_t > 0.0:
		_toast_t -= delta
		if _toast_t <= 0.0:
			_toast.text = ""
	_overlay.queue_redraw()


func _dist(m: float) -> String:
	return "%.0f m" % m if m < 1000.0 else "%.2f km" % (m / 1000.0)


func draw_overlay(c: Control) -> void:
	if _hud.is_empty():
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
	# grapple rope: a geodesic is a straight line in the Klein model
	if _hud.has("anchor_pos"):
		var a: Vector3 = _hud["anchor_pos"]
		if not camera.is_position_behind(a):
			c.draw_line(Vector2(size.x * 0.62, size.y), camera.unproject_position(a), Color(0.25, 0.18, 0.1), 2.0)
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
