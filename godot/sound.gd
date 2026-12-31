extends Node
## Short positional effects. Rust supplies listener-relative metres.
const LIMIT := 16
const RANGE_M := 32.0
const BANK := {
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


func _process(_delta: float) -> void:
	if not world.is_living():
		for voice in _voices:
			if voice.playing:
				voice.stop()
		return
	var heard := {}
	for event in world.take_sounds():
		var cue: String = event.cue
		var at: Vector3 = event.at
		if not BANK.has(cue) or at.length_squared() >= RANGE_M * RANGE_M:
			continue
		# A sweep through a clump should not stack identical samples.
		if heard.has(cue) and at.distance_squared_to(heard[cue]) < 2.25:
			continue
		heard[cue] = at
		_play(cue, at)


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
		voice.unit_size = 3.0
		voice.max_distance = RANGE_M
		voice.max_db = 0.0
		add_child(voice)
		_voices.append(voice)
	voice.position = at
	voice.stream = BANK[cue]
	voice.volume_db = -5.0
	voice.pitch_scale = _rng.randf_range(0.95, 1.05) if cue.contains("/") else 1.0
	voice.play()
