extends SceneTree
## godot --headless --path godot --script tests/sound_smoke.gd

class MockWorld:
	extends Node
	var events: Array = []
	var bolts: Array[Dictionary] = []
	var wings: Array[Dictionary] = []
	var speed := 1.0

	var living := true
	var flow := 0.0

	func is_living() -> bool:
		return living

	func current_strength() -> float:
		return flow

	func audio_speed() -> float:
		return speed

	func foot_sound() -> Dictionary:
		return {"surface": "moss", "at": Vector3.DOWN}

	func flying_sounds() -> Array[Dictionary]:
		return bolts.duplicate(true)

	func wing_sounds() -> Array[Dictionary]:
		return wings

	func take_sounds() -> Array:
		var result := events
		events = []
		return result


func _initialize() -> void:
	call_deferred("_test")


func _test() -> void:
	var player := preload("res://sound.gd").new()
	var mock := MockWorld.new()
	root.add_child(mock)
	player.world = mock
	root.add_child(player)
	for bank in [player.BANK, player.LOOPS, player.UI]:
		for clip in bank.values():
			assert(clip.get_length() > 0.0)
	for key in ["effect_apply", "effect_apply", "break/heartwood", "graft_bolt"]:
		mock.events.append({"cue": key, "at": Vector3.FORWARD})
	mock.bolts.append({"id": 1, "silk": false, "at": Vector3.FORWARD})
	mock.wings.append({"id": -4, "cue": "mayfly", "at": Vector3.UP})
	player._process(0)
	assert(player._voices.size() == 3)
	assert(player._loops.size() == 2)
	var dart: AudioStreamPlayer3D = player._loops[1]
	assert(dart.bus == &"Effects" and player._voices[0].bus == &"Effects")
	assert(player._ui.click.bus == &"UI" and player._ui.bag.bus == &"UI")
	var bus := AudioServer.get_bus_index("Effects")
	var count := AudioServer.bus_count
	player.Mixer.setup()
	assert(AudioServer.bus_count == count)
	player.Mixer.set_level("Effects", 0)
	assert(AudioServer.is_bus_mute(bus) and not AudioServer.is_bus_mute(AudioServer.get_bus_index("UI")))
	player.Mixer.set_level("Effects", 50)
	assert(not AudioServer.is_bus_mute(bus))
	assert(is_equal_approx(db_to_linear(AudioServer.get_bus_volume_db(bus)), 0.5))
	player.Mixer.set_level("Effects", 100)
	assert(dart.stream.loop_mode == AudioStreamWAV.LOOP_FORWARD)
	mock.bolts[0].at = Vector3.RIGHT
	mock.wings.clear()
	player._process(0)
	assert(player._loops.size() == 1 and player._loops[1] == dart and dart.position == Vector3.RIGHT)
	mock.bolts.clear()
	player._process(0)
	assert(player._loops.is_empty() and not dart.playing)
	for i in 12:
		mock.bolts.append({"id": i + 1, "silk": true, "at": Vector3.UP * i})
	player._process(0)
	assert(player._loops.size() == player.LOOP_LIMIT and not player._loops.has(12))
	player.pouch("canvas")
	assert(player._ui.bag.stream == player.UI.canvas)
	player.pouch("leather")
	player.click()
	assert(player._ui.bag.stream == player.UI.leather and player._ui.click.playing)
	for i in 10:
		var last: int = player._last_step.get("moss", 0)
		player.step()
		assert(player._last_step.moss != last)
	var state := {"world":"default", "life":"alive", "health":100, "mode":"walking"}
	player.player_snapshot(state, 0.1)
	assert(not player._body.playing)
	var air := state.duplicate()
	air.mode = "falling to surface"
	player.player_snapshot(air, 0.3)
	player.player_snapshot(state, 0.01)
	assert(player._body.stream == player.PERSONAL.land)
	var hit := state.duplicate()
	hit.health = 60
	player.player_snapshot(hit, 0.01)
	assert(player._body.stream == player.PERSONAL.hurt)
	var dead := state.duplicate()
	dead.life = "dead"
	dead.health = 0
	player.player_snapshot(dead, 0.01)
	assert(player._body.stream == player.PERSONAL.death)
	player.player_snapshot(state, 0.01)
	assert(player._body.stream == player.PERSONAL.rebirth)
	player._next_creak = 0
	player._process(1.0)
	assert(player._branch.playing and player._ambient.bugs.playing and player._ambient.leaves.playing)
	assert(player._loops[1].volume_db < -16.0)
	mock.flow = 1.0
	player._process(0.5)
	assert(player._ambient.wind.bus == &"Ambience" and player._ambient.wind.playing)
	assert(player._ambient.current.playing)
	mock.flow = 0.0
	player._process(1.0)
	assert(not player._ambient.current.playing)
	mock.living = false
	mock.events.append({"cue": "dig/bark", "at": Vector3.DOWN})
	mock.events.append({"cue": "dig/wood", "at": Vector3.DOWN})
	player._process(0.1)
	assert(player._loops.is_empty() and not player._ambient.wind.playing)
	assert(player._voices.filter(func(v): return v.stream in [player.BANK["dig/bark"], player.BANK["dig/wood"]]).size() == 1)
	assert(not player._body.playing and not player._branch.playing and not player._ambient.leaves.playing)
	mock.speed = 0.0
	player._process(0)
	assert(player._loops.is_empty())
	player.queue_free()
	mock.queue_free()
	await process_frame
	await create_timer(0.18).timeout
	print("Sound smoke passed")
	quit()
