extends RefCounted
## Percentages belong to the player. The buses are shared across world loads.
const CHANNELS := ["Master", "UI", "Effects", "Ambience", "Music"]


static func setup() -> void:
	for channel in CHANNELS:
		if AudioServer.get_bus_index(channel) >= 0:
			continue
		var index := AudioServer.bus_count
		AudioServer.add_bus()
		AudioServer.set_bus_name(index, channel)
		AudioServer.set_bus_send(index, "Master")


static func set_level(channel: String, percent: float) -> void:
	var index := AudioServer.get_bus_index(channel)
	var level := clampf(percent, 0.0, 100.0)
	AudioServer.set_bus_mute(index, level == 0.0)
	if level > 0.0:
		AudioServer.set_bus_volume_db(index, linear_to_db(level / 100.0))
