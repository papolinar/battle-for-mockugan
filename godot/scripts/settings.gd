## Player settings, saved in user://settings.cfg (browser storage on the web build).
## Holds animation speed, battle scenes, confirm mode, Codex hints, the log panel state, which
## popups the player chose not to see again and dev mode (REQ-UX-01, REQ-UX-04, REQ-WIKI-06,
## REQ-DEV-01).
class_name Settings
extends RefCounted

const PATH := "user://settings.cfg"
const CONFIRM_ALWAYS := 0
const CONFIRM_BOARD_ONLY := 1

var speed := 1
var confirm_mode := CONFIRM_ALWAYS
var codex_hints := false
var log_expanded := false
var hidden_popups: Dictionary = {}
var battle_scenes := 1              # ResolutionPlayer.MODE_*: all / only mine / off (REQ-ANIM-05)
var dev_mode := false              # Dev menu button + F9 (REQ-DEV-01)
var unseen_summary := ""            # "seed:round" of a resolution whose summary wasn't closed yet


func load_saved() -> void:
	var file := ConfigFile.new()
	if file.load(PATH) != OK:
		return
	speed = clampi(int(file.get_value("game", "speed", speed)), 0, 3)
	confirm_mode = clampi(int(file.get_value("game", "confirm_mode", confirm_mode)), 0, 1)
	battle_scenes = clampi(int(file.get_value("game", "battle_scenes", battle_scenes)), 0, 2)
	unseen_summary = str(file.get_value("game", "unseen_summary", unseen_summary))
	codex_hints = bool(file.get_value("ui", "codex_hints", codex_hints))
	log_expanded = bool(file.get_value("ui", "log_expanded", log_expanded))
	dev_mode = bool(file.get_value("dev", "dev_mode", dev_mode))
	var hidden: Variant = file.get_value("ui", "hidden_popups", {})
	hidden_popups = hidden if hidden is Dictionary else {}


func save() -> void:
	var file := ConfigFile.new()
	file.set_value("game", "speed", speed)
	file.set_value("game", "confirm_mode", confirm_mode)
	file.set_value("game", "battle_scenes", battle_scenes)
	file.set_value("game", "unseen_summary", unseen_summary)
	file.set_value("ui", "codex_hints", codex_hints)
	file.set_value("ui", "log_expanded", log_expanded)
	file.set_value("ui", "hidden_popups", hidden_popups)
	file.set_value("dev", "dev_mode", dev_mode)
	var error := file.save(PATH)
	if error != OK:
		push_warning("settings not saved: %s" % error_string(error))


func is_hidden(popup: String) -> bool:
	return hidden_popups.get(popup, false)


func hide_popup(popup: String) -> void:
	hidden_popups[popup] = true
	save()


func reset_popups() -> void:
	hidden_popups = {}
	save()
