extends Node
## Positional effects, interface sounds and ambient loops. Rust supplies listener-relative metres.
const Mixer := preload("res://mixer.gd")
const LIMIT := 16
const RANGE_M := 32.0
const BANK := {
	"dig/bark": preload("res://environment_audio/bark.wav"),
	"dig/wood": preload("res://environment_audio/wood.wav"),
	"dig/resin": preload("res://environment_audio/resin.wav"),
	"dig/packed": preload("res://environment_audio/fill.wav"),
	"fill": preload("res://environment_audio/fill.wav"),
	"build": preload("res://environment_audio/build.wav"),
	"gather": preload("res://environment_audio/gather.wav"),
	"pickup": preload("res://environment_audio/pickup.wav"),
	"bolt_hit": preload("res://spell_audio/Bolt-Hit.wav"),
	"silk_hit": preload("res://spell_audio/Silk-Hit.wav"),
	"sever_hit": preload("res://spell_audio/Sever-Hit.wav"),
	"effect_apply": preload("res://spell_audio/Effect-Apply.wav"),
	"attack/spider": preload("res://creature_audio/Spider-Bite.wav"),
	"attack/beetle": preload("res://creature_audio/Beetle-Ram.wav"),
	"attack/centipede": preload("res://creature_audio/Centipede-Bite.wav"),
	"attack/threadling": preload("res://creature_audio/Threadling-Bite.wav"),
	"attack/weaver": preload("res://creature_audio/Weaver-Bite.wav"),
	"creature_hit": preload("res://creature_audio/Creature-Hit.wav"),
	"web_hit": preload("res://creature_audio/Threadling-Shot-Hit.wav"),
	"step/bark-1": preload("res://steps/bark-1.wav"),
	"step/bark-2": preload("res://steps/bark-2.wav"),
	"step/bark-3": preload("res://steps/bark-3.wav"),
	"step/bark-4": preload("res://steps/bark-4.wav"),
	"step/moss-1": preload("res://steps/moss-1.wav"),
	"step/moss-2": preload("res://steps/moss-2.wav"),
	"step/moss-3": preload("res://steps/moss-3.wav"),
	"step/stone-1": preload("res://steps/stone-1.wav"),
	"step/stone-2": preload("res://steps/stone-2.wav"),
	"step/stone-3": preload("res://steps/stone-3.wav"),
	"step/stone-4": preload("res://steps/stone-4.wav"),
	"break/amber": preload("res://audio/break/amber.wav"),
	"break/bark_flake": preload("res://audio/break/bark_flake.wav"),
	"break/bast": preload("res://audio/break/bast.wav"),
	"break/fern": preload("res://audio/break/fern.wav"),
	"break/glowcap": preload("res://audio/break/glowcap.wav"),
	"break/heartwood": preload("res://audio/break/heartwood.wav"),
	"break/lichen": preload("res://audio/break/lichen.wav"),
	"break/mineral": preload("res://audio/break/mineral.wav"),
	"break/moss_stalk": preload("res://audio/break/moss_stalk.wav"),
	"break/moss_tuft": preload("res://audio/break/moss_tuft.wav"),
	"break/mushrooms": preload("res://audio/break/mushrooms.wav"),
	"break/resin_drop": preload("res://audio/break/resin_drop.wav"),
	"break/sap_blister": preload("res://audio/break/sap_blister.wav"),
	"break/sapling": preload("res://audio/break/sapling.wav"),
	"break/seedling": preload("res://audio/break/seedling.wav"),
	"break/shelf_fungus": preload("res://audio/break/shelf_fungus.wav"),
	"break/shell": preload("res://audio/break/shell.wav"),
	"break/silk_bundle": preload("res://audio/break/silk_bundle.wav"),
	"break/stuck_seed": preload("res://audio/break/stuck_seed.wav"),
	"break/twig": preload("res://audio/break/twig.wav"),
	"damage/amber": preload("res://audio/damage/amber.wav"),
	"damage/bark_flake": preload("res://audio/damage/bark_flake.wav"),
	"damage/bast": preload("res://audio/damage/bast.wav"),
	"damage/fern": preload("res://audio/damage/fern.wav"),
	"damage/glowcap": preload("res://audio/damage/glowcap.wav"),
	"damage/heartwood": preload("res://audio/damage/heartwood.wav"),
	"damage/lichen": preload("res://audio/damage/lichen.wav"),
	"damage/mineral": preload("res://audio/damage/mineral.wav"),
	"damage/moss_stalk": preload("res://audio/damage/moss_stalk.wav"),
	"damage/moss_tuft": preload("res://audio/damage/moss_tuft.wav"),
	"damage/mushrooms": preload("res://audio/damage/mushrooms.wav"),
	"damage/resin_drop": preload("res://audio/damage/resin_drop.wav"),
	"damage/sap_blister": preload("res://audio/damage/sap_blister.wav"),
	"damage/sapling": preload("res://audio/damage/sapling.wav"),
	"damage/seedling": preload("res://audio/damage/seedling.wav"),
	"damage/shelf_fungus": preload("res://audio/damage/shelf_fungus.wav"),
	"damage/shell": preload("res://audio/damage/shell.wav"),
	"damage/silk_bundle": preload("res://audio/damage/silk_bundle.wav"),
	"damage/stuck_seed": preload("res://audio/damage/stuck_seed.wav"),
	"damage/twig": preload("res://audio/damage/twig.wav"),
	"graft_bind": preload("res://spell_audio/Bind-Start.wav"),
	"graft_bolt": preload("res://spell_audio/Bolt-Cast.wav"),
	"graft_construct": preload("res://spell_audio/Construct-Pulse.wav"),
	"field_end": preload("res://spell_audio/Field-End.wav"),
	"graft_float": preload("res://spell_audio/Float-Start.wav"),
	"graft_impulse": preload("res://spell_audio/Impulse-Pulse.wav"),
	"graft_light": preload("res://spell_audio/Light-Start.wav"),
	"graft_perception": preload("res://spell_audio/Perception-Pulse.wav"),
	"graft_sail": preload("res://spell_audio/Sail-Pulse.wav"),
	"graft_sever": preload("res://spell_audio/Sever-Swing.wav"),
	"graft_silk": preload("res://spell_audio/Silk-Cast.wav"),
}

var world: Node
var _voices: Array[AudioStreamPlayer3D] = []
var _rng := RandomNumberGenerator.new()


const LOOPS := {
	"bolt": preload("res://spell_audio/Bolt-Flight.wav"),
	"silk": preload("res://spell_audio/Silk-Flight.wav"),
	"mayfly": preload("res://wings/Mayfly-Flight.wav"),
	"beetle": preload("res://wings/Beetle-Flight.wav"),
}
const UI := {
	"click": preload("res://ui_audio/Scroll.wav"),
	"leather": preload("res://ui_audio/Bag-Leather.wav"),
	"canvas": preload("res://ui_audio/Bag-Canvas.wav"),
}
const PERSONAL := {
	"land": preload("res://environment_audio/land.wav"),
	"hurt": preload("res://environment_audio/hurt.wav"),
	"death": preload("res://environment_audio/death.wav"),
	"rebirth": preload("res://environment_audio/rebirth.wav"),
}
var _body := AudioStreamPlayer.new()
var _branch := AudioStreamPlayer.new()
var _next_creak := 9.0
var _fall := 0.0
var _previous := {}
var _duck := 0.0
const AMBIENCE := {
	"leaves": preload("res://environment_audio/leaves.wav"),
	"bugs": preload("res://environment_audio/bugs.wav"),
	"wind": preload("res://environment_audio/wind.wav"),
	"current": preload("res://environment_audio/current.wav"),
}
const LOOP_LIMIT := 8
var _ambient := {}
var _cooldown := {}
var _flow := 0.0
var _sample_in := 0.0
var creatures: Node
var _loops := {}
var _streams := {}
var _last_step := {}
var _ui := {}


var _overrides := {}


func load_overrides(paths: Dictionary) -> void:
	for key in paths:
		if not (BANK.has(key) or LOOPS.has(key) or AMBIENCE.has(key) or PERSONAL.has(key) or UI.has(key) or key == "creak"):
			push_warning("Unknown mod sound: " + key)
			continue
		var clip := AudioStreamWAV.load_from_file(paths[key])
		if not clip or clip.get_length() <= 0.0:
			push_warning("Invalid mod sound: " + key)
			continue
		clip.loop_mode = AudioStreamWAV.LOOP_DISABLED
		_overrides[key] = clip


func _clip(bank: Dictionary, key: String) -> AudioStreamWAV:
	return _overrides.get(key, bank[key])


func _ready() -> void:
	Mixer.setup()
	_body.bus = &"Effects"
	add_child(_body)
	_branch.bus = &"Ambience"
	_branch.stream = _overrides.get("creak", preload("res://environment_audio/creak.wav"))
	_branch.volume_db = -14
	add_child(_branch)
	for key in AMBIENCE:
		var layer := AudioStreamPlayer.new()
		layer.bus = &"Ambience"
		layer.stream = _loop(_clip(AMBIENCE, key))
		layer.volume_db = -80.0
		add_child(layer)
		_ambient[key] = layer
	for key in LOOPS:
		_streams[key] = _loop(_clip(LOOPS, key))
	for key in ["click", "bag"]:
		var player := AudioStreamPlayer.new()
		player.bus = &"UI"
		player.volume_db = -4.0
		add_child(player)
		_ui[key] = player


func _loop(source: AudioStreamWAV) -> AudioStreamWAV:
	var stream: AudioStreamWAV = source.duplicate()
	stream.loop_mode = AudioStreamWAV.LOOP_FORWARD
	stream.loop_begin = 0
	stream.loop_end = roundi(stream.mix_rate * stream.get_length())
	return stream


# Reuse the snapshot already built for the HUD. A fatal hit plays only death.
func player_snapshot(now: Dictionary, delta: float) -> void:
	if not world.is_living() or world.audio_speed() <= 0.0:
		_previous = {}
		_fall = 0.0
		return
	var before := _previous
	_previous = now
	if before.is_empty() or before.world != now.world:
		_fall = 0.0
		return
	if before.life != now.life:
		_personal("death" if now.life == "dead" else "rebirth", -3.0)
	elif now.life == "alive":
		if now.health < before.health:
			_personal("hurt", -6.0)
		elif now.mode == "walking" and _fall >= 0.22 and _duck <= 0:
			_personal("land", lerpf(-12.0, -5.0, minf(_fall, 1.0)))
	_fall = _fall + delta if now.mode == "falling to surface" and now.life == "alive" else 0.0


func _personal(key: String, gain: float) -> void:
	_body.stream = _clip(PERSONAL, key)
	_body.volume_db = gain
	_body.pitch_scale = _rng.randf_range(0.96, 1.04) if key in ["land", "hurt"] else 1.0
	_body.play()
	_duck = 0.0 if key == "land" else minf(_body.stream.get_length(), 0.85)


func _environment(delta: float, active: bool) -> void:
	if not active:
		_branch.stop()
		_body.stop()
		_duck = 0.0
		_sample_in = 0.0
		for layer in _ambient.values():
			if layer.playing:
				layer.stop()
				layer.volume_db = -80.0
		return
	_sample_in -= delta
	if _sample_in <= 0.0:
		_sample_in = 0.1
		_flow = clampf(world.current_strength(), 0.0, 1.0)
	_next_creak -= delta
	if _next_creak <= 0.0:
		_next_creak = _rng.randf_range(17.0, 42.0)
		_branch.pitch_scale = _rng.randf_range(0.82, 1.1)
		if _duck <= 0:
			_branch.play()
	var bed := 0.4 if _duck > 0 else 1.0
	_fade(_ambient.wind, 0.14 * bed, delta)
	_fade(_ambient.current, 0.30 * _flow * bed, delta)
	_fade(_ambient.leaves, (0.13 + 0.09 * _flow) * bed, delta)
	_fade(_ambient.bugs, 0.11 * (1.0 - _flow) * bed, delta)


func _fade(layer: AudioStreamPlayer, target: float, delta: float) -> void:
	var gain := move_toward(layer.volume_linear, target, delta * 0.46)
	if gain <= 0.0002:
		if layer.playing:
			layer.stop()
		layer.volume_db = -80.0
		return
	layer.volume_linear = gain
	if not layer.playing:
		layer.play()


func click() -> void:
	_ui.click.stream = _clip(UI, "click")
	_ui.click.play()


func pouch(material: String) -> void:
	_ui.bag.stream = _clip(UI, material if material in ["canvas", "leather"] else "leather")
	_ui.bag.play()


func step() -> void:
	if not world.is_living() or world.audio_speed() <= 0.0:
		return
	var contact: Dictionary = world.foot_sound()
	var surface: String = contact.surface
	var count := 3 if surface == "moss" else 4
	var index := _rng.randi_range(1, count)
	if _last_step.has(surface):
		index = 1 + (int(_last_step[surface]) - 1 + _rng.randi_range(1, count - 1)) % count
	_last_step[surface] = index
	_play("step/%s-%d" % [surface, index], contact.at)


func _process(delta: float) -> void:
	var living: bool = world.is_living()
	var speed: float = world.audio_speed()
	_duck = maxf(0.0, _duck - delta)
	_environment(delta, living and speed > 0.0)
	if speed <= 0.0:
		_cooldown.clear()
		_sync([], 0.0)
		for voice in _voices:
			if voice.playing:
				voice.stop()
		return
	for key in _cooldown.keys():
		_cooldown[key] -= delta
		if _cooldown[key] <= 0.0:
			_cooldown.erase(key)
	# Hand digging runs in the sandbox, where spell and wing loops are absent.
	var sources: Array = world.flying_sounds() if living else []
	for item in sources:
		item.cue = "silk" if item.silk else "bolt"
	if living:
		sources.append_array(world.wing_sounds())
	_sync(sources, speed)
	var heard := {}
	var events: Array = world.take_sounds()
	events.sort_custom(_nearer)
	for event in events:
		var cue: String = event.cue
		var at: Vector3 = event.at
		if not BANK.has(cue) or at.length_squared() >= RANGE_M * RANGE_M:
			continue
		# Fast tools can make a terrain edit every tick. Limit the sound, never the tool.
		var group := "scoop" if cue.begins_with("dig/") or cue == "fill" else cue
		if group in ["scoop", "pickup"]:
			if _cooldown.has(group):
				continue
			_cooldown[group] = 0.10 if group == "scoop" else 0.075
		var positions: Array = heard.get(cue, [])
		if positions.size() >= 3 or positions.any(func(p: Vector3): return p.distance_squared_to(at) < 2.25):
			continue
		positions.append(at)
		heard[cue] = positions
		_play(cue, at)


func _nearer(a: Dictionary, b: Dictionary) -> bool:
	return a.at.length_squared() < b.at.length_squared()


func _sync(sources: Array, speed: float) -> void:
	sources.sort_custom(_nearer)
	var keep := {}
	for item in sources:
		if keep.size() >= LOOP_LIMIT or item.at.length_squared() >= RANGE_M * RANGE_M:
			break
		keep[item.id] = item
	for id in _loops.keys():
		var old: AudioStreamPlayer3D = _loops[id]
		if not keep.has(id) or old.stream != _streams[keep[id].cue]:
			old.stop()
			old.queue_free()
			_loops.erase(id)
	for id in keep:
		var item: Dictionary = keep[id]
		var voice: AudioStreamPlayer3D = _loops.get(id)
		if not voice:
			voice = AudioStreamPlayer3D.new()
			voice.bus = &"Effects"
			voice.stream = _streams[item.cue]
			voice.unit_size = 2.0
			voice.max_distance = RANGE_M
			voice.max_db = -5.0
			add_child(voice)
			_loops[id] = voice
		var crowd := 10.0 * log(maxf(1.0, keep.size() / 2.0)) / log(10.0)
		voice.volume_db = -11.0 - crowd - (6.0 if _duck > 0 else 0.0)
		voice.position = item.at
		voice.pitch_scale = speed
		if not voice.playing:
			var offset := 0.0
			if id < 0 and creatures and creatures.rigs.has(-id - 1):
				offset = creatures.rigs[-id - 1].beat_seconds()
			voice.play(offset)


func _play(cue: String, at: Vector3) -> void:
	var voice: AudioStreamPlayer3D
	for candidate in _voices:
		if not candidate.playing:
			voice = candidate
			break
	if not voice:
		if _voices.size() >= LIMIT:
			return
		voice = AudioStreamPlayer3D.new()
		voice.bus = &"Effects"
		voice.unit_size = 3.0
		voice.max_distance = RANGE_M
		voice.max_db = 0.0
		add_child(voice)
		_voices.append(voice)
	voice.position = at
	voice.stream = _clip(BANK, cue)
	voice.volume_db = -8.0 if cue.begins_with("step/") else -5.0
	voice.volume_db -= minf(6.0, 0.6 * _voices.filter(func(v): return v.playing).size())
	voice.pitch_scale = _rng.randf_range(0.95, 1.05) if cue.contains("/") or cue in ["pickup", "gather", "fill", "build"] else 1.0
	voice.play()
