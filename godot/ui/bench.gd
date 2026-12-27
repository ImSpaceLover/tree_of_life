class_name Bench
extends RefCounted
## `bench` in the console: looks around at the start, then flies along a fixed path,
## and reports frame times, so two machines (or two versions) can be compared.
## The world has to be the default one, loaded; you are back at the start afterwards.

const LOOK_S := 6.0
const FLY_S := 8.0
const LOAD_LIMIT_S := 90.0


static func run(hud: CanvasLayer, quick := false) -> String:
	var world: Node = hud.world
	var tree := hud.get_tree()
	var port := hud.get_viewport().get_viewport_rid()
	RenderingServer.viewport_set_measure_render_time(port, true)
	var vsync := DisplayServer.window_get_vsync_mode()
	DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	var wild: float = world.get_setting("wild")
	world.set_setting("wild", 0.0)  # nobody bites while we measure
	var pace: float = world.get_setting("pace")
	world.set_setting("pace", 25.0 / 7.5)  # along the same path as ever
	world.respawn()
	var t0 := Time.get_ticks_msec()
	var h: Dictionary = world.hud()
	while Time.get_ticks_msec() - t0 < LOAD_LIMIT_S * 1000.0:
		await tree.process_frame
		h = world.hud()
		if h["mode"] == "walking" and h["voxel_nodes"] > 0 and h["voxel_nodes"] == h["voxel_targets"] and h["uploads_pending"] == 0:
			break
	var out := PackedStringArray()
	out.append("bench: %s, %s, %s" % [
		OS.get_processor_name(), RenderingServer.get_video_adapter_name(), hud.get_viewport().get_visible_rect().size])
	out.append("  loaded in %.1f s" % ((Time.get_ticks_msec() - t0) / 1000.0))
	var share := 0.1 if quick else 1.0
	# the same number of radians and metres on every machine, however fast it is
	out.append(await _measure(tree, world, port, "look around", LOOK_S * share,
		func(dt: float) -> Dictionary: return {"yaw": TAU * dt / (LOOK_S * share)}))
	world.console("fly")
	out.append(await _measure(tree, world, port, "fly", FLY_S * share,
		func(_dt: float) -> Dictionary: return {"forward": 1.0, "up": 0.3}))
	world.console("walk")
	world.respawn()
	world.set_setting("wild", wild)
	world.set_setting("pace", pace)
	DisplayServer.window_set_vsync_mode(vsync)
	RenderingServer.viewport_set_measure_render_time(port, false)
	return "\n".join(out)


static func _measure(tree: SceneTree, world: Node, port: RID, what: String, seconds: float, input: Callable) -> String:
	var frame := PackedFloat64Array()
	var core := PackedFloat64Array()
	var cpu := PackedFloat64Array()
	var gpu := PackedFloat64Array()
	var tris := 0
	var done := 0.0
	var last := Time.get_ticks_usec()
	while done < seconds:
		await tree.process_frame
		var now := Time.get_ticks_usec()
		var ms := (now - last) / 1000.0
		last = now
		var dt := minf(ms / 1000.0, seconds - done)
		done += dt
		world.inject_input(input.call(dt))
		var h: Dictionary = world.hud()
		frame.append(ms)
		core.append(h["core_ms"])
		cpu.append(RenderingServer.viewport_get_measured_render_time_cpu(port))
		gpu.append(RenderingServer.viewport_get_measured_render_time_gpu(port))
		tris = maxi(tris, h["tris_drawn"])
	return "  %s: frame %s ms · core %s · render CPU %s · GPU %s · at most %.2fM tris, %d frames" % [
		what, _spread(frame), _spread(core), _spread(cpu), _spread(gpu), tris / 1.0e6, frame.size()]


## Median / 95th / 99th percentile.
static func _spread(x: PackedFloat64Array) -> String:
	x.sort()
	var at := func(q: float) -> float: return x[mini(int(q * x.size()), x.size() - 1)]
	return "%.1f/%.1f/%.1f" % [at.call(0.5), at.call(0.95), at.call(0.99)]
