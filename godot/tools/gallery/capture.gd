## Captures the art gallery's animations and cards from the game's own code
## (REQ-GALLERY-01): a seeded game is played to the middle of its first placement,
## then every board effect, the battle scene and a card play run on that real board
## and are recorded as frame sheets; every card in the Codex is rendered as a still.
## Run by `scripts/gallery/build.sh`; writes `manifest.json` next to the images.
extends FrameCapture

const FPS := 30
const STEP := 2                 # every 2nd frame: 15 fps playback
const CLIP_SIZE := Vector2(360, 240)
const SEED := "7"

var out_dir := ""
var session: Node
var board: Board
var view: Dictionary
var manifest := {"fps": FPS / STEP, "clips": [], "cards": []}


func _ready() -> void:
	out_dir = _arg("--out=")
	assert(out_dir != "", "usage: ... -- --out=<folder>")
	for sub in ["clips", "cards"]:
		DirAccess.make_dir_recursive_absolute(out_dir.path_join(sub))
	session = ClassDB.instantiate("GameSession")
	assert(session != null, "Rust extension not loaded: build mockugan-godot first")
	add_child(session)
	var board_data: Dictionary = JSON.parse_string(session.board_json())
	Art.setup(board_data)
	view = _play_to_placement()
	board = Board.new()
	board.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(board)
	var colors: Array = []
	var names: Array = []
	for p in view.players:
		colors.append(Palette.clan_color(p.clan))
		names.append(p.clan)
	board.setup(board_data, colors, names)
	board.set_view(view)
	await _frames(10)
	await _board_clips()
	await _battle_scene()
	await _card_play()
	await _cards()
	var file := FileAccess.open(out_dir.path_join("manifest.json"), FileAccess.WRITE)
	file.store_string(JSON.stringify(manifest, " "))
	file.close()
	print("gallery capture: %d clips, %d cards" % [manifest.clips.size(), manifest.cards.size()])
	get_tree().quit()


func _arg(prefix: String) -> String:
	for a in OS.get_cmdline_user_args():
		if a.begins_with(prefix):
			return a.trim_prefix(prefix)
	return ""


func _frames(count: int) -> void:
	for i in count:
		await get_tree().process_frame


## A seeded 4-clan game, every seat taking its first legal action, until 8 tokens
## stand on the board in the first placement round.
func _play_to_placement() -> Dictionary:
	var setup := {"seats": [
		{"clan": "Tiger", "level": ""}, {"clan": "Crow", "level": "Easy"},
		{"clan": "Spider", "level": "Easy"}, {"clan": "Horse", "level": "Easy"},
	], "seed": SEED, "fallback_seed": 7}
	session.start(JSON.stringify(setup))
	for i in 3000:
		var snap: Dictionary = JSON.parse_string(session.snapshot())
		if snap.view.phase == "Placement" and snap.view.stacks.size() >= 8:
			return snap.view
		if snap.actor == "human":
			session.act(0)
		elif snap.actor == "bot":
			session.step()
		else:
			break
	assert(false, "the seeded game never reached placement")
	return {}


# --- clips ---------------------------------------------------------------------

func _board_clips() -> void:
	var stacks: Array = view.stacks
	var mine: Dictionary = stacks.filter(func(s): return s.mine)[0]
	var theirs: Dictionary = stacks.filter(func(s): return not s.mine)[0]
	var me := int(view.me)
	var held := -1
	for i in view.provinces.size():
		if int(view.provinces[i].controller) == me:
			held = i
			break
	var resolver := ResolutionPlayer.new()
	resolver.board = board
	add_child(resolver)
	var token := func(s: Dictionary, extra: Dictionary) -> Dictionary:
		var e := {"key": s.key, "seat": int(s.owner), "kind": s.kind, "label": s.face, "known": s.face != ""}
		e.merge(extra, true)
		return e
	var at := func(s: Dictionary) -> Vector2:
		return board.to_board(board.stack_pos(s.key))
	await _stack_clip("drop", mine, [token.call(mine, {"type": "drop", "hide": [mine.key], "dur": 0.32})])
	await _stack_clip("flip", theirs, [token.call(mine, {"type": "flip", "key": theirs.key, "seat": int(theirs.owner), "hide": [theirs.key], "dur": 0.32})])
	await _stack_clip("raid_flames", mine, [{"type": "flames", "key": mine.key, "dur": 0.9}])
	await _stack_clip("blessing_aura", mine, [{"type": "aura", "key": mine.key, "dur": 1.1}])
	await _stack_clip("scout_lens", theirs, [{"type": "lens", "key": theirs.key, "dur": 0.9}])
	await _stack_clip("scout_eye", theirs, [{"type": "eye", "key": theirs.key, "dur": 0.8}])
	await _stack_clip("knock_off", mine, [token.call(mine, {"type": "knock", "at": at.call(mine), "dir": 1.0, "hide": [mine.key], "dur": 0.8})])
	await _stack_clip("puff", mine, [token.call(mine, {"type": "puff", "at": at.call(mine), "hide": [mine.key], "dur": 0.45})])
	await _province_clip("scorched_burn", held, [{"type": "burn", "province": held, "points": resolver._burn_points(held), "dur": 1.3}])
	await _province_clip("peace_tea", held, [{"type": "tea", "province": held, "dur": 1.5}])
	await _province_clip("capture", held, [{"type": "capture", "province": held, "from": me, "to": int(theirs.owner),
		"from_up": false, "hide_control": held, "dur": 0.9}])
	await _province_clip("defense_shield", held, [{"type": "shield", "province": held, "dur": 0.6}])
	await _province_clip("battle_clash", held, [{"type": "clash", "province": held, "keys": [mine.key, theirs.key],
		"hide": [mine.key, theirs.key], "dur": 0.6}])
	await _totals_clip(held, mine, theirs)
	resolver.queue_free()


func _stack_clip(name: String, s: Dictionary, effects: Array) -> void:
	board.navigate_to_keys([s.key])
	await _frames(45)
	await _clip(name, board.stack_pos(s.key), effects)


func _province_clip(name: String, province: int, effects: Array) -> void:
	board.navigate_to_provinces([province])
	await _frames(45)
	await _clip(name, board.province_screen_pos(province), effects)


## Runs `effects` on the board and records them, centered on `center`.
func _clip(name: String, center: Vector2, effects: Array) -> void:
	board.fx.clear()
	var longest := 0.0
	for e in effects:
		board.fx.add(e)
		longest = maxf(longest, float(e.dur) + float(e.get("delay", 0.0)))
	var frames := await record(_rect_at(center), ceili((longest + 0.35) * FPS / STEP), STEP)
	_save_clip(name, frames)


## Battle totals over each side's units; the winner's badge lights up.
func _totals_clip(province: int, mine: Dictionary, theirs: Dictionary) -> void:
	board.navigate_to_provinces([province])
	await _frames(45)
	board.fx.clear()
	board.fx.add({"type": "totals", "province": province, "dur": 0.3, "keep": true, "tag": "battle", "sides": [
		{"keys": [mine.key], "total": 5, "seat": int(mine.owner), "role": "attack", "winner": true},
		{"keys": [theirs.key], "total": 3, "seat": int(theirs.owner), "role": "defend", "winner": false},
	]})
	var rect := _rect_at(board.province_screen_pos(province))
	var frames := await record(rect, ceili(0.9 * FPS / STEP), STEP)
	board.fx.mark("battle", "won", true)
	frames.append_array(await record(rect, ceili(0.9 * FPS / STEP), STEP))
	board.fx.release("battle")
	_save_clip("battle_totals", frames)


func _battle_scene() -> void:
	var scene := BattleScene.new()
	add_child(scene)
	scene.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	var beat := {"title": "the gallery", "winner": 0, "sides": [
		{"seat": 0, "role": "attack", "total": 6, "stacks": [{"kind": "army"}, {"kind": "shinobi"}]},
		{"seat": 1, "role": "defend", "total": 4, "stacks": [{"kind": "army"}]},
	]}
	scene.play(beat, view.players, 1.0)
	var frames := await record(Rect2(Vector2.ZERO, get_viewport().get_visible_rect().size), ceili(5.5 * FPS / STEP), STEP)
	_save_clip("battle_scene", frames, 0.25)
	scene.queue_free()


func _card_play() -> void:
	board.fit_board()
	await _frames(45)
	var codex: Dictionary = JSON.parse_string(session.codex_json())
	var card: Dictionary = {}
	for page in codex.pages:
		if page.category == "Region cards" and page.card is Dictionary:
			card = page.card
			break
	var overlay := CardPlayOverlay.new()
	add_child(overlay)
	var province := 0
	var screen := get_viewport().get_visible_rect().size
	overlay.play(CardView.data_from_codex(card), "%s plays" % view.players[int(view.me)].name, screen / 2,
		board.province_screen_pos(province), 1.0, func():
			board.navigate_to_provinces([province])
			board.highlight_clan([province], [], Color("#ffe08a")))
	var frames := await record(Rect2(Vector2.ZERO, screen), ceili((CardPlayOverlay.DURATION + 0.9) * FPS / STEP), STEP)
	_save_clip("region_card_play", frames, 0.5)
	overlay.queue_free()
	board.highlight_clan([], [], Color.WHITE)


func _rect_at(center: Vector2) -> Rect2:
	var screen := get_viewport().get_visible_rect().size
	var corner := (center - CLIP_SIZE / 2).clamp(Vector2.ZERO, screen - CLIP_SIZE)
	return Rect2(corner, CLIP_SIZE)


func _save_clip(name: String, frames: Array[Image], scale := 1.0) -> void:
	var file := "clips/%s.png" % name
	var columns := save_sheet(frames, out_dir.path_join(file), scale)
	var size := Vector2(frames[0].get_size()) * scale
	manifest.clips.append({"name": name, "file": file, "frames": frames.size(), "columns": columns,
		"w": int(size.x), "h": int(size.y)})


# --- cards -----------------------------------------------------------------------

## Every card the Codex shows, rendered by CardView (REQ-WIKI-11).
func _cards() -> void:
	board.visible = false
	var codex: Dictionary = JSON.parse_string(session.codex_json())
	for page in codex.pages:
		if not page.card is Dictionary:
			continue
		var card := CardView.make(CardView.data_from_codex(page.card), 220.0)
		card.position = Vector2(20, 20)
		add_child(card)
		await _frames(3)
		var image := await grab(Rect2(card.position, card.size))
		var file := "cards/%s.png" % page.id.replace("/", "_")
		image.save_png(out_dir.path_join(file))
		manifest.cards.append({"id": page.id, "title": page.title, "category": page.category, "file": file})
		card.queue_free()
