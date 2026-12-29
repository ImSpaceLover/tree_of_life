class_name Controls
## The controls: what can be bound, to what by default, and what you chose instead.
## The game reads them as Godot input actions, by position on the keyboard, so WASD
## stays where it is on other layouts.

const PATH := "user://controls.cfg"

## What only the living tree has, and what only the open worlds have: the two can share
## a key.
const LIVING := ["pouch", "use", "steady"]
const OPEN := ["fly", "grapple", "reel_fast", "brake", "down", "brush_size", "cast", "headlamp", "lamp",
	"carry_lamp", "sun", "set_home", "spectator", "collision_view"]

# action, label, default keys and mouse buttons. The extension reads most of them
# (`read_input`); the last four, `pouch` and `use` are the HUD's.
const ACTIONS := [
	["forward", "Forward", [KEY_W]],
	["back", "Back", [KEY_S]],
	["left", "Left", [KEY_A]],
	["right", "Right", [KEY_D]],
	["up", "Jump, thrust up", [KEY_SPACE]],
	["down", "Thrust down", [KEY_SHIFT, KEY_C]],
	["sprint", "Sprint", [KEY_SHIFT]],
	["brake", "Jetpack brake", [KEY_X]],
	["fly", "Free flight", [KEY_F]],
	["grapple", "Grapple", [KEY_E]],
	["reel_fast", "Reel faster (hold)", [KEY_Q]],
	["dig", "First spell of the wand, dig (hold)", [MOUSE_BUTTON_LEFT]],
	["fill", "Second spell of the wand, build up (hold)", [MOUSE_BUTTON_RIGHT]],
	["brush_size", "Wheel changes the digging spell (hold)", [KEY_CTRL]],
	["hand_1", "Hotbar, first place, first digging spell", [KEY_1]],
	["hand_2", "Hotbar, second place, second digging spell", [KEY_2]],
	["hand_3", "Hotbar, third place, third digging spell", [KEY_3]],
	["hand_4", "Hotbar, fourth place, fourth digging spell", [KEY_4]],
	["pouch", "Open the pouch", [KEY_I]],
	["use", "Use a station, pick up", [KEY_E]],
	["steady", "Wand's light on or off", [KEY_F]],
	["cast", "Cast a bolt (hold)", [MOUSE_BUTTON_MIDDLE, KEY_B]],
	["headlamp", "Headlamp", [KEY_T]],
	["lamp", "Place or remove a lamp", [KEY_L]],
	["carry_lamp", "Take a lamp, put it down", [KEY_G]],
	["sun", "Pale side of the sky to where you look, or back", [KEY_K]],
	["set_home", "Set home here", [KEY_H]],
	["respawn", "Back to spawn, or home when dead", [KEY_R]],
	["spectator", "Spectator camera", [KEY_V]],
	["pause", "Pause", [KEY_P]],
	["collision_view", "Collision view", [KEY_F3]],
	["settings", "Settings", [KEY_TAB]],
	["save", "Save", [KEY_F5]],
	["load", "Load", [KEY_F10]],
	["console", "Console", [KEY_F9]],
]


## Make the actions and give them your bindings. Call it before the world exists.
static func setup() -> void:
	var cfg := ConfigFile.new()
	cfg.load(PATH)
	# files from before `cast` say nothing of what they know
	var known: Array = cfg.get_value("file", "known", ACTIONS.map(func(a): return a[0]).filter(func(n): return n != "cast"))
	for a in ACTIONS:
		if not InputMap.has_action(a[0]):
			InputMap.add_action(a[0])
		var codes = cfg.get_value("controls", a[0], a[2])
		if not (codes is Array) or codes.is_empty() or not codes.all(_usable) or (codes.min() < KEY_SPACE and not can_be_mouse(a[0])):
			codes = a[2]
		if a[0] not in known:
			# a new action keeps off the keys you had already given to others
			var free: Array = codes.filter(func(c): return not _taken(cfg, a[0], c))
			codes = free if not free.is_empty() else codes
		_bind(a[0], codes)


static func _taken(cfg: ConfigFile, action: String, code: int) -> bool:
	return ACTIONS.any(func(a):
		if _apart(action, a[0]):
			return false
		var yours = cfg.get_value("controls", a[0], [])
		return yours is Array and code in yours)


static func _usable(code) -> bool:
	return code is int and _event(code) != null


## The HUD's own actions need keys: on a mouse button they would act on every click in
## the settings, with no way to click them back.
static func can_be_mouse(action: String) -> bool:
	return action not in ["settings", "save", "load", "console", "pouch", "use"]


static func _bind(action: String, codes: Array) -> void:
	InputMap.action_erase_events(action)
	for code in codes:
		InputMap.action_add_event(action, _event(code))


## Mouse buttons and keys have numbers that don't overlap: buttons are below 10 (the
## wheel, 4 to 7, turns and can't be held), keys start at 32. Null for anything else.
static func _event(code: int) -> InputEvent:
	if code >= KEY_SPACE:
		if OS.get_keycode_string(code) == "":
			return null
		var k := InputEventKey.new()
		k.physical_keycode = code as Key
		return k
	if code in [MOUSE_BUTTON_LEFT, MOUSE_BUTTON_RIGHT, MOUSE_BUTTON_MIDDLE, MOUSE_BUTTON_XBUTTON1, MOUSE_BUTTON_XBUTTON2]:
		var b := InputEventMouseButton.new()
		b.button_index = code as MouseButton
		return b
	return null


## What was pressed, as a number to bind; 0 if it can't be bound.
static func code_of(event: InputEvent) -> int:
	var code := 0
	if event is InputEventKey:
		code = event.physical_keycode
	elif event is InputEventMouseButton:
		code = event.button_index
	return code if _usable(code) else 0


static func codes(action: String) -> Array:
	return InputMap.action_get_events(action).map(code_of)


## Bind an action to one key or button and remember it.
static func rebind(action: String, code: int) -> void:
	_bind(action, [code])
	_save()


static func reset() -> void:
	for a in ACTIONS:
		_bind(a[0], a[2])
	_save()


## Only what differs from the defaults is written, so new defaults reach everyone else.
static func _save() -> void:
	var cfg := ConfigFile.new()
	for a in ACTIONS:
		if codes(a[0]) != a[2]:
			cfg.set_value("controls", a[0], codes(a[0]))
	cfg.set_value("file", "known", ACTIONS.map(func(a): return a[0]))
	cfg.save(PATH)


## The labels of other actions on the same key.
static func also_on(action: String, code: int) -> Array:
	return ACTIONS.filter(func(a): return a[0] != action and code in codes(a[0]) and not _apart(action, a[0])).map(func(a): return a[1])


## Whether two actions never mean something at the same time.
static func _apart(a: String, b: String) -> bool:
	return (a in LIVING and b in OPEN) or (a in OPEN and b in LIVING)


## The names of an action's keys, as printed on the keyboard in use.
static func key(action: String) -> String:
	return " or ".join(codes(action).map(name_of))


static func name_of(code: int) -> String:
	match code:
		MOUSE_BUTTON_LEFT: return "LMB"
		MOUSE_BUTTON_RIGHT: return "RMB"
		MOUSE_BUTTON_MIDDLE: return "MMB"
		MOUSE_BUTTON_XBUTTON1: return "Mouse 4"
		MOUSE_BUTTON_XBUTTON2: return "Mouse 5"
	var label := KEY_NONE
	if DisplayServer.get_name() != "headless":
		label = DisplayServer.keyboard_get_label_from_physical(code as Key)
	return OS.get_keycode_string(label if label != KEY_NONE else code)


## The line at the bottom of the screen.
static func hint() -> String:
	var move := ["forward", "left", "back", "right"].map(key)
	var walk := ("" if move.all(func(k): return k.length() == 1) else " ").join(move)
	return " · ".join([
		"Click to look", walk + " move", key("up") + " jump/up", codes("down").slice(0, 1).map(name_of)[0] + " down",
		key("sprint") + " sprint", key("fly") + " fly", key("pause") + " pause", key("spectator") + " spectator",
		"%s grapple (%s reel fast)" % [key("grapple"), key("reel_fast")], key("dig") + " dig", key("fill") + " fill", key("cast") + " bolt",
		"wheel or %s, %s digging spell" % [key("hand_1"), key("hand_2")], "wheel speed when flying", key("headlamp") + " headlamp", key("lamp") + " lamp",
		key("carry_lamp") + " carry lamp", key("sun") + " move sky",
		key("collision_view") + " collision view", key("set_home") + " home", key("respawn") + " respawn",
		key("settings") + " settings", key("save") + " save", key("console") + " console", key("load") + " load",
	])
