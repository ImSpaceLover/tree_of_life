class_name Worlds
## The worlds you have. Each is a folder: its newest save, the one you made yourself,
## earlier ones, a picture, and what the list says about it.

const ROOT := "user://worlds/"
static var _root := ROOT


# Never open a world whose item names the current registry cannot resolve.
static func select_profile(info: Dictionary) -> void:
	_root = ROOT
	if not info.packs.is_empty():
		var signature: String = info.packs + "|" + info.items
		_root = "user://mod_worlds/" + signature.sha256_text() + "/"
		print("Active mods: ", info.packs, "  Worlds: ", _root)

const NOW := "now.tol"
const HAND := "hand.tol"
## How the world was before you went back to an earlier save.
const BEFORE := "before.tol"
const ABOUT := "about.cfg"
const PICTURE := "picture.png"
## Earlier saves have the time they were made in their name. So many are kept, at least so
## far apart (s).
const EARLIER := "earlier-%d.tol"
const MOST_EARLIER := 3
const APART_S := 1200
## Made when a save did not load whole, or got new trees. These are never thrown away.
const KEPT := "kept-%d.tol"
const PICTURE_SIZE := Vector2i(528, 196)
const LONGEST_NAME := 24


static func dir(id: String) -> String:
	return _root + id + "/"


static func path(id: String, file := NOW) -> String:
	return dir(id) + file


static func now() -> int:
	return int(Time.get_unix_time_from_system())


## What is known about a world: name, seed, when it was made and last saved, how long you
## have played it (s), when you saved it yourself.
static func about(id: String) -> Dictionary:
	var cfg := ConfigFile.new()
	cfg.load(path(id, ABOUT))
	var all := {"id": id, "name": "Tree " + id, "seed": -1, "made": 0, "last": 0, "played": 0.0, "hand": 0, "before": 0}
	for key in all:
		# a damaged file must not cost you the world
		var v = cfg.get_value("world", key, all[key])
		if typeof(v) == typeof(all[key]):
			all[key] = v
	all["id"] = id
	return all


static func tell(id: String, news: Dictionary) -> bool:
	var all := about(id)
	all.merge(news, true)
	var cfg := ConfigFile.new()
	for key in all:
		cfg.set_value("world", key, all[key])
	var tmp := path(id, ABOUT + ".tmp")
	return cfg.save(tmp) == OK and DirAccess.rename_absolute(tmp, path(id, ABOUT)) == OK


## All worlds that can be opened, the one you played last first.
static func all() -> Array:
	var found := []
	if not DirAccess.dir_exists_absolute(_root):
		return found
	for id in DirAccess.get_directories_at(_root):
		if not saves(id).is_empty():
			found.append(about(id))
	found.sort_custom(func(a, b): return a["last"] > b["last"] or (a["last"] == b["last"] and a["id"].naturalnocasecmp_to(b["id"]) > 0))
	return found


## A folder for a new world. "" if there can't be one.
static func make(name: String) -> String:
	var n := 1
	while DirAccess.dir_exists_absolute(dir(str(n))):
		n += 1
	var id := str(n)
	if DirAccess.make_dir_recursive_absolute(dir(id)) != OK or not tell(id, {"name": name, "made": now(), "last": now()}):
		return ""
	return id


## A name no world has yet.
static func free_name(like := "Tree") -> String:
	var taken := all().map(func(w): return w["name"].to_lower())
	var n := 1
	while (like + " %d" % n).to_lower() in taken:
		n += 1
	return like + " %d" % n


## The saves of a world, newest first: [file, when it was made].
static func saves(id: String) -> Array:
	var info := about(id)
	var found := []
	for file in DirAccess.get_files_at(dir(id)):
		if file == NOW:
			found.append([file, info["last"]])
		elif file == HAND:
			found.append([file, info["hand"]])
		elif file == BEFORE:
			found.append([file, info["before"]])
		elif file.get_extension() == "tol" and "-" in file:
			found.append([file, file.get_basename().get_slice("-", 1).to_int()])
	found.sort_custom(func(a, b): return a[1] > b[1] or (a[1] == b[1] and a[0] == NOW))
	return found


## Copy, but never leave half a file under the new name.
static func _copy(from: String, to: String) -> bool:
	return DirAccess.copy_absolute(from, to + ".tmp") == OK and DirAccess.rename_absolute(to + ".tmp", to) == OK


## Before a new save takes the place of the newest one: keep that as an earlier save, if
## the last of those is long enough ago.
static func _rotate(id: String) -> bool:
	if not FileAccess.file_exists(path(id)):
		return true
	var made: int = about(id)["last"]
	var before := func(): return saves(id).filter(func(s): return s[0].begins_with("earlier-"))
	var had: Array = before.call()
	if not had.is_empty() and made - had[0][1] < APART_S:
		return true
	if not _copy(path(id), path(id, EARLIER % made)):
		return false
	for s in before.call().slice(MOST_EARLIER):
		DirAccess.remove_absolute(path(id, s[0]))
	return true


## Copy one of a world's saves under another name.
static func keep_as(id: String, file: String, name: String) -> bool:
	if not _copy(path(id, file), path(id, name)):
		return false
	return name != BEFORE or tell(id, {"before": about(id)["last"]})


## Save what `world` holds as the newest save, and as your own too if you asked for it.
static func save(id: String, world: Node, played: float, by_hand := false, rotate := true) -> bool:
	if (rotate and not _rotate(id)) or not world.save_world(path(id)):
		return false
	var news := {"last": now(), "played": played, "seed": int(world.get_setting("seed"))}
	if by_hand:
		if not _copy(path(id), path(id, HAND)):
			return false
		news["hand"] = news["last"]
	return tell(id, news)


## A small picture of the middle of what you see, where no interface is.
static func picture(id: String, view: Viewport) -> void:
	if DisplayServer.get_name() == "headless":
		return
	var im := view.get_texture().get_image()
	if im == null or im.is_empty():
		return
	var share := minf(im.get_width() / 16.0, im.get_height() / 9.0) * 16.0 * 0.8 / PICTURE_SIZE.x
	var part := Vector2i(PICTURE_SIZE * share)
	im = im.get_region(Rect2i((im.get_size() - part) / 2, part))
	im.resize(PICTURE_SIZE.x, PICTURE_SIZE.y, Image.INTERPOLATE_BILINEAR)
	im.save_png(path(id, PICTURE))


static func copy(id: String) -> bool:
	var info := about(id)
	var new := make(free_name(info["name"].left(LONGEST_NAME - 4)))
	if new == "":
		return false
	for file in DirAccess.get_files_at(dir(id)):
		if file != ABOUT and not file.ends_with(".tmp") and not _copy(path(id, file), path(new, file)):
			remove(new)
			return false
	info.erase("id")
	info.erase("name")
	return tell(new, info)


## Into the trash of the computer. False if there is none.
static func throw_away(id: String) -> bool:
	return OS.move_to_trash(ProjectSettings.globalize_path(dir(id)).trim_suffix("/")) == OK


## For good.
static func remove(id: String) -> bool:
	for file in DirAccess.get_files_at(dir(id)):
		DirAccess.remove_absolute(path(id, file))
	return DirAccess.remove_absolute(dir(id)) == OK


## Saves from before there were worlds: each becomes a world of its own.
static func adopt() -> void:
	if _root != ROOT:
		return
	var old := {"autosave.tol": "Old trees", "world.tol": "Saved trees", "autosave.tol.unread": "Unread trees"}
	for file in DirAccess.get_files_at("user://"):
		var n := file.trim_prefix("trees-").trim_suffix(".tol")
		if n.is_valid_int() and file == "trees-%s.tol" % n:
			old[file] = "Trees you left " + n
	for file in old:
		var from: String = "user://" + file
		if not FileAccess.file_exists(from):
			continue
		var made := int(FileAccess.get_modified_time(from))
		var id := make(old[file])
		if id != "" and tell(id, {"made": made, "last": made}):
			DirAccess.rename_absolute(from, path(id))


## When something was, in few words.
static func ago(when: int) -> String:
	var s := now() - when
	if when <= 0:
		return "Long ago"
	if s < 90:
		return "Just now"
	if s < 5400:
		return "%d minutes ago" % roundi(s / 60.0)
	if s < 129600:
		return "%d hours ago" % roundi(s / 3600.0)
	if s < 86400 * 30:
		return "%d days ago" % roundi(s / 86400.0)
	return Time.get_date_string_from_unix_time(when)


static func day(when: int) -> String:
	if when <= 0:
		return "Long ago"
	var off: int = Time.get_time_zone_from_system()["bias"] * 60
	return Time.get_datetime_string_from_unix_time(when + off, true).left(16)


static func long(seconds: float) -> String:
	if seconds < 5400.0:
		return "%d min" % ceili(seconds / 60.0)
	return "%.1f h" % (seconds / 3600.0)
