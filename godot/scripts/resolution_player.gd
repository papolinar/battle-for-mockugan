## Plays a round's resolution from the engine's `resolution` record (REQ-ANIM-02..06):
## the reveal flip, then one beat per province with the camera following (raid fire,
## tea ceremony, battles with totals over the units and an optional battle scene,
## capture), then the summary window. Each province shows its final state from the
## engine's view as its beat plays; nothing here judges rules (REQ-ARC-05).
class_name ResolutionPlayer
extends Node

signal done

const MODE_ALL := 0
const MODE_MINE := 1
const MODE_OFF := 2

var board: Board
var scene: BattleScene
var log_line: Callable          # (text: String, kind: String) -> void
var show_summary: Callable      # (summary: Dictionary) -> void; calls `finish()` on Continue
var playing := false
var _factor := 1.0
var _fast := false              # skip to the summary
var _skip_scenes := false       # "Skip all this round"
var _generation := 0
var _final: Array = []          # province states after the batch
var _players: Array = []
var _me := 0
var _mode := MODE_MINE


## Starts playing `record`. `final_view` is the view after the whole batch; `view` the
## one on screen. `factor` 0 (Instant) skips straight to the summary.
func play(record: Dictionary, view: Dictionary, final_view: Dictionary, factor: float, mode: int) -> void:
	_generation += 1
	playing = true
	_factor = factor
	_fast = factor <= 0.0
	_skip_scenes = mode == MODE_OFF
	_mode = mode
	_final = final_view.get("provinces", [])
	_players = view.get("players", [])
	_me = int(view.get("me", 0))
	_run(record, _generation)


## Stops at once (new game, exit to title); no summary.
func cancel() -> void:
	_generation += 1
	playing = false
	_fast = true
	if scene.visible:
		scene.stop()
	board.fx.clear()


## Fast-forwards to the summary (the map's Skip button).
func skip_to_summary() -> void:
	_fast = true
	_skip_scenes = true
	if scene.visible:
		scene.stop()
	board.fx.clear()


func finish() -> void:
	playing = false
	done.emit()


func _run(record: Dictionary, generation: int) -> void:
	var camera := board.camera_state()
	var previous := ""
	for beat in record.get("beats", []):
		if generation != _generation:
			return
		for line in beat.get("log", []):
			log_line.call(str(line), beat.kind)
		if _fast:
			_apply_now(beat)
		else:
			await _play_beat(beat, previous, generation)
		previous = beat.kind
	if generation != _generation:
		return
	board.fx.clear()
	if camera != board.camera_state():
		board.restore_camera(camera)
	show_summary.call(record.get("summary", {}))


## Instant / skipped: the beat's end state without animation.
func _apply_now(beat: Dictionary) -> void:
	match beat.kind:
		"reveal":
			board.show_revealed(beat.get("stacks", []))
		_:
			board.remove_stacks(beat.get("removed", []))
	if beat.has("province"):
		_settle(int(beat.province))


func _settle(province: int) -> void:
	if province >= 0 and province < _final.size():
		board.override_province(province, _final[province])


## Waits `seconds` at normal speed, scaled by the speed setting; returns early when
## skipped or cancelled.
func _pause(seconds: float, generation: int) -> void:
	var left := seconds * _factor
	while left > 0.0 and not _fast and generation == _generation:
		await get_tree().process_frame
		left -= get_process_delta_time()


func _d(seconds: float) -> float:
	return seconds * maxf(_factor, 0.05)


func _play_beat(beat: Dictionary, previous: String, generation: int) -> void:
	match beat.kind:
		"reveal":
			await _reveal(beat, generation)
		"remove", "discard":
			_vanish(beat.get("removed", []))
			await _pause(0.45 if beat.kind == "remove" else 0.35, generation)
		"raid":
			await _raid(beat, generation)
		"peace":
			await _peace(beat, generation)
		"battle":
			await _battle(beat, generation)
		"defense":
			if previous != "defense":
				board.fit_board()
				await _pause(0.35, generation)
			_settle(int(beat.province))
			board.fx.add({"type": "shield", "province": int(beat.province), "dur": _d(0.6)})
			await _pause(0.3, generation)
	if _fast:
		_apply_now(beat)


## REQ-ANIM-01, -02: every token flips (staggered), raids catch fire, blessings glow.
func _reveal(beat: Dictionary, generation: int) -> void:
	var stacks: Array = beat.get("stacks", [])
	board.show_revealed(stacks)
	var keys: Array = stacks.map(func(s): return s.key)
	var stagger := minf(0.6 / maxf(stacks.size(), 1.0), 0.05)
	for i in stacks.size():
		var s: Dictionary = stacks[i]
		board.fx.add({
			"type": "flip", "key": s.key, "seat": int(s.owner), "kind": s.get("kind", ""),
			"label": s.get("face", ""), "dur": _d(0.32), "delay": _d(stagger * i),
			"keep": true, "tag": "reveal", "hide": [s.key],
		})
	await _pause(0.32 + stagger * stacks.size() + 0.15, generation)
	board.fx.release("reveal")
	board.set_hidden(keys, false)
	var effects := 0
	for s in stacks:
		if s.get("kind", "") == "raid":
			board.fx.add({"type": "flames", "key": s.key, "dur": _d(0.9)})
			effects += 1
		if not s.get("blessings", []).is_empty():
			board.fx.add({"type": "aura", "key": s.key, "dur": _d(1.1)})
			effects += 1
	await _pause(1.1 if effects > 0 else 0.4, generation)


## Removed tokens vanish in a puff where they stood.
func _vanish(keys: Array) -> void:
	for key in keys:
		var at := board.stack_pos(key)
		var s := board.stack_data(key)
		if at != Vector2.INF and not s.is_empty():
			var face: String = s.get("face", "")
			board.fx.add({
				"type": "puff", "at": board.to_board(at), "seat": int(s.owner), "kind": s.get("kind", ""),
				"label": face, "known": face != "", "dur": _d(0.45),
			})
	board.remove_stacks(keys)


## REQ-ANIM-02: the raid token burns, the province burns into scorched earth, its
## control token leaves.
func _raid(beat: Dictionary, generation: int) -> void:
	var province := int(beat.province)
	board.follow([province], beat.get("stacks", []))
	await _pause(0.4, generation)
	for key in beat.get("stacks", []):
		board.fx.add({"type": "flames", "key": key, "dur": _d(0.7)})
	await _pause(0.55, generation)
	_vanish(beat.get("removed", []))
	board.fx.add({"type": "burn", "province": province, "points": _burn_points(province), "dur": _d(1.3)})
	await _pause(1.2, generation)
	await _settle_with_capture(beat, generation)


## Board-unit points inside a province where flames rise.
func _burn_points(province: int) -> Array:
	var points: Array = []
	var poly := board.screen_poly(province)
	var anchor := board.province_screen_pos(province)
	points.append(board.to_board(anchor))
	for i in range(0, poly.size(), maxi(1, poly.size() / 5)):
		points.append(board.to_board(anchor.lerp(poly[i], 0.55)))
	return points


## REQ-ANIM-02: the tea ceremony; the steam settles into the peace token.
func _peace(beat: Dictionary, generation: int) -> void:
	var province := int(beat.province)
	board.follow([province], beat.get("stacks", []))
	await _pause(0.4, generation)
	board.fx.add({"type": "tea", "province": province, "dur": _d(1.5)})
	await _pause(0.6, generation)
	_vanish(beat.get("removed", []))
	await _pause(0.9, generation)
	_settle(province)
	await _pause(0.25, generation)


## REQ-ANIM-04, -05, REQ-ART-06: totals over each side's units, an optional battle
## scene (or a clash on the map), then the capture or the defense.
func _battle(beat: Dictionary, generation: int) -> void:
	var province := int(beat.province)
	var sides: Array = beat.get("sides", [])
	var keys: Array = []
	var badge_sides: Array = []
	var winner := int(beat.get("winner", -1))
	var mine := false
	for side in sides:
		var side_keys: Array = side.get("stacks", []).map(func(s): return s.key)
		keys.append_array(side_keys)
		var won: bool = (winner >= 0 and side.role == "attack" and int(side.seat) == winner) \
			or (winner < 0 and side.role == "defend")
		badge_sides.append({"keys": side_keys, "total": int(side.total), "seat": int(side.seat), "role": side.role, "winner": won})
		mine = mine or int(side.seat) == _me
	board.follow([province], keys)
	await _pause(0.45, generation)
	board.fx.add({"type": "totals", "province": province, "sides": badge_sides, "dur": _d(0.3), "keep": true, "tag": "battle"})
	await _pause(0.7, generation)
	var show_scene := not _skip_scenes and (_mode == MODE_ALL or (_mode == MODE_MINE and mine))
	if show_scene and not _fast:
		scene.play(beat, _players, _factor)
		var skip_all: bool = await scene.finished
		if generation != _generation:
			return
		_skip_scenes = _skip_scenes or skip_all
	else:
		board.fx.add({"type": "clash", "province": province, "keys": keys, "hide": keys, "dur": _d(0.6)})
		await _pause(0.65, generation)
	board.fx.mark("battle", "won", true)
	await _pause(0.5, generation)
	await _settle_with_capture(beat, generation)
	await _pause(0.3, generation)
	board.fx.release("battle")


## Shows the province's new state; a change of owner animates the old control tile
## leaving and the new one arriving (REQ-ART-06), a hold raises a shield.
func _settle_with_capture(beat: Dictionary, generation: int) -> void:
	var province := int(beat.province)
	if not beat.get("changed", false):
		_settle(province)
		if beat.kind == "battle" and int(beat.get("to", -1)) >= 0:
			board.fx.add({"type": "shield", "province": province, "dur": _d(0.6)})
			await _pause(0.4, generation)
		return
	var before: Dictionary = board.overrides.get(province, board.view.provinces[province])
	_settle(province)
	board.fx.add({
		"type": "capture", "province": province, "from": int(beat.get("from", -1)),
		"to": int(beat.get("to", -1)), "from_up": int(before.get("face_up", 0)) > 0 and int(before.get("face_down", 0)) == 0,
		"hide_control": province, "dur": _d(0.9),
	})
	await _pause(0.95, generation)
