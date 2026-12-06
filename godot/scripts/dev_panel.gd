## Dev menu (REQ-DEV-01..03): cheats, the board editor, reveal-all and AI intent
## overlays, and replay export/import. Every change goes to the engine as a DevAction
## (REQ-DEV-02); this panel never edits game state itself.
class_name DevPanel
extends PanelContainer

signal result_ready(text: String)       ## reply of a dev action: handle like a move
signal snapshot_ready(text: String)     ## a fresh snapshot (reveal-all toggled)
signal replay_loaded(text: String)      ## replay text to load as a game
signal undone(text: String)             ## load snapshot after an undo (REQ-DEV-05)
signal closed

const MUTED := Color("#9aa4ad")
const GOLD := Color("#ffe08a")
const DEV_PINK := Color("#dc505a")
const EDIT_TAB := 1
const HISTORY_TAB := 4
const HISTORY_SHOWN := 150              ## newest steps listed; older ones scroll off

var session: Node
var board_data: Dictionary
var view: Dictionary = {}
var overlay: Dictionary = {}
var reveal_on := false
var can_edit: Callable              ## false while animations play

var tabs: TabContainer
var tools_box: VBoxContainer
var history_box: VBoxContainer
var reveal_text: RichTextLabel
var intent_text: RichTextLabel
var replay_status: Label
var replay_input: TextEdit
var province_pick: OptionButton
var owner_pick: OptionButton
var face_down_spin: SpinBox
var face_up_spin: SpinBox
var special_pick: OptionButton
var region_pick: OptionButton
var holder_pick: OptionButton
var stack_pick: OptionButton
var token_pick: OptionButton
var edit_status: Label


func setup(game_session: Node, board: Dictionary) -> void:
	session = game_session
	board_data = board
	add_theme_stylebox_override("panel", Art.panel_style(8))
	custom_minimum_size = Vector2(340, 0)
	mouse_filter = Control.MOUSE_FILTER_STOP
	var root := VBoxContainer.new()
	root.add_theme_constant_override("separation", 6)
	add_child(root)
	var head := HBoxContainer.new()
	root.add_child(head)
	head.add_child(Art.sprite(Art.icon("dev"), 2.0))
	var title := _label("Dev tools", GOLD, 16)
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(title)
	var close := IconButton.make("cross", Color.WHITE, "Close (F9)", 28)
	close.pressed.connect(func(): closed.emit())
	head.add_child(close)
	tabs = TabContainer.new()
	tabs.size_flags_vertical = Control.SIZE_EXPAND_FILL
	tabs.tab_changed.connect(func(_i): refresh(view))
	root.add_child(tabs)
	tools_box = _tab("Tools")
	_build_edit(_tab("Edit"))
	reveal_text = _rich()
	_tab("Reveal").add_child(reveal_text)
	intent_text = _rich()
	_tab("AI").add_child(intent_text)
	history_box = _tab("History")
	_build_replay(_tab("Replay"))


## Rebuilds the panel for the latest view. Hidden info and intents are only fetched
## while their tab is open (Medium's intent costs a few milliseconds).
func refresh(new_view: Dictionary) -> void:
	view = new_view
	if not visible or view.is_empty():
		return
	overlay = _parse(session.dev_overlay())
	_refresh_tools()
	if not view.get("dev_game", false):
		for i in range(1, 5):
			tabs.set_tab_disabled(i, true)
		if tabs.current_tab in [1, 2, 3, 4]:
			tabs.current_tab = 0
		return
	for i in range(1, 5):
		tabs.set_tab_disabled(i, false)
	match tabs.current_tab:
		EDIT_TAB: _refresh_edit()
		2: _refresh_reveal()
		3: _refresh_intents()
		HISTORY_TAB: _refresh_history()


## True while the Edit tab waits for a province click on the map.
func wants_province_pick() -> bool:
	return visible and tabs.current_tab == EDIT_TAB and view.get("dev_game", false)


func pick_province(index: int) -> void:
	province_pick.select(index)
	_load_province(index)


# --- tools -----------------------------------------------------------------

func _refresh_tools() -> void:
	_clear(tools_box)
	if not view.get("dev_game", false):
		var note := _label("Dev tools change the game. Using them flags this game as a dev game, in its save and on the end screen.", MUTED)
		note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		tools_box.add_child(note)
		tools_box.add_child(_button("Use dev tools in this game", func(): _dev("Enable")))
		tools_box.add_child(_label("Replay export works without the flag.", MUTED, 11))
		return
	tools_box.add_child(_label("This is a dev game. Bots wait while this panel is open.", DEV_PINK, 11))
	var unlimited: Dictionary = overlay.get("unlimited", {})
	var scouts := _check("Unlimited scouts", unlimited.get("scouts", false))
	var mystics := _check("Unlimited mystics", unlimited.get("mystics", false))
	var send_unlimited := func(_on):
		_dev({"SetUnlimited": {"scouts": scouts.button_pressed, "mystics": mystics.button_pressed}})
	scouts.toggled.connect(send_unlimited)
	mystics.toggled.connect(send_unlimited)
	tools_box.add_child(scouts)
	tools_box.add_child(mystics)
	var reveal := _check("Reveal all face-down tokens on the board", reveal_on)
	reveal.toggled.connect(func(on):
		reveal_on = on
		snapshot_ready.emit(session.set_reveal_all(on)))
	tools_box.add_child(reveal)
	tools_box.add_child(HSeparator.new())
	var round_now := int(view.get("round", 0))
	var end := _button("End the round now", func(): _dev("EndRound"),
		"Skip the rest of placement: resolution runs with the tokens placed so far")
	end.disabled = view.get("phase", "") != "Placement"
	tools_box.add_child(end)
	var jump := HBoxContainer.new()
	tools_box.add_child(jump)
	jump.add_child(_label("Jump to round"))
	var spin := SpinBox.new()
	spin.min_value = mini(round_now + 1, 5)
	spin.max_value = 5
	spin.value = spin.min_value
	jump.add_child(spin)
	var go := _button("Go", func(): _dev({"JumpToRound": int(spin.value)}),
		"Ends each round, passes region-card turns, and stops at that round's upkeep")
	go.disabled = round_now < 1 or round_now >= 5
	jump.add_child(go)


# --- board editor ----------------------------------------------------------

func _build_edit(box: VBoxContainer) -> void:
	box.add_child(_label("Click a province on the map to pick it.", MUTED, 11))
	province_pick = _option()
	for p in board_data.provinces:
		province_pick.add_item(p.name)
	province_pick.item_selected.connect(_load_province)
	box.add_child(province_pick)
	var control := HBoxContainer.new()
	box.add_child(control)
	owner_pick = _option()
	control.add_child(owner_pick)
	face_down_spin = _spin(0, 9, "Face-down control tokens")
	face_up_spin = _spin(0, 9, "Face-up control tokens")
	control.add_child(_label("down", MUTED, 11))
	control.add_child(face_down_spin)
	control.add_child(_label("up", MUTED, 11))
	control.add_child(face_up_spin)
	box.add_child(_button("Set control", _set_control))
	var special := HBoxContainer.new()
	box.add_child(special)
	special_pick = _option()
	special_pick.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	special.add_child(special_pick)
	special.add_child(_button("Set special", _set_special))
	box.add_child(HSeparator.new())
	box.add_child(_label("Region cards", GOLD))
	region_pick = _option()
	box.add_child(region_pick)
	var holder := HBoxContainer.new()
	box.add_child(holder)
	holder_pick = _option()
	holder_pick.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	holder.add_child(holder_pick)
	holder.add_child(_button("Give", _set_region_card))
	box.add_child(HSeparator.new())
	box.add_child(_label("Swap a placed token", GOLD))
	stack_pick = _option()
	stack_pick.item_selected.connect(func(_i): _fill_tokens())
	box.add_child(stack_pick)
	var swap := HBoxContainer.new()
	box.add_child(swap)
	token_pick = _option()
	token_pick.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	swap.add_child(token_pick)
	swap.add_child(_button("Swap", _swap))
	edit_status = _label("", MUTED, 11)
	edit_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(edit_status)


func _refresh_edit() -> void:
	var players: Array = view.get("players", [])
	_fill(owner_pick, ["Nobody"] + players.map(func(p): return p.name))
	_fill(holder_pick, ["Back to its region"] + players.map(func(p): return p.name))
	var specials: Array = overlay.get("specials", [])
	_fill(special_pick, ["No special token"] + specials.map(func(s): return s.name))
	region_pick.clear()
	for r in overlay.get("regions", []):
		if r.state in ["region", "held"]:
			var at: String = "at region" if r.state == "region" else "held by %s" % players[int(r.holder)].name
			region_pick.add_item("%s: %s (%s)" % [r.name, r.card, at], int(r.index))
	stack_pick.clear()
	var me := int(view.get("me", 0))
	for s in overlay.get("reveal", {}).get("stacks", []):
		if int(s.owner) != me:
			stack_pick.add_item("%s: %s %s" % [players[int(s.owner)].name, s.face_long, s.where], int(s.stack))
	_fill_tokens()
	_load_province(maxi(province_pick.selected, 0))


func _load_province(index: int) -> void:
	var provinces: Array = view.get("provinces", [])
	if index < 0 or index >= provinces.size():
		return
	var p: Dictionary = provinces[index]
	owner_pick.select(int(p.controller) + 1)
	face_down_spin.value = int(p.face_down)
	face_up_spin.value = int(p.face_up)
	special_pick.select(0)
	var specials: Array = overlay.get("specials", [])
	for i in specials.size():
		if specials[i].name == p.special:
			special_pick.select(i + 1)


func _fill_tokens() -> void:
	token_pick.clear()
	if stack_pick.selected < 0:
		return
	var stack_id := stack_pick.get_item_id(stack_pick.selected)
	var owner := -1
	for s in overlay.reveal.stacks:
		if int(s.stack) == stack_id:
			owner = int(s.owner)
	for p in overlay.reveal.players:
		if int(p.seat) != owner:
			continue
		for t in p.hand:
			if t.kind != "blessing":
				token_pick.add_item(t.face_long, int(t.token))


func _set_control() -> void:
	var province := province_pick.selected
	var seat := owner_pick.selected - 1
	var control: Variant = null
	if seat >= 0:
		control = {"player": seat, "face_down": int(face_down_spin.value), "face_up": int(face_up_spin.value)}
	_dev({"SetControl": {"province": province, "control": control}})


func _set_special() -> void:
	var special: Variant = null
	if special_pick.selected > 0:
		special = overlay.specials[special_pick.selected - 1].id
	_dev({"SetSpecial": {"province": province_pick.selected, "special": special}})


func _set_region_card() -> void:
	if region_pick.selected < 0:
		edit_status.text = "No region card left to move."
		return
	var holder: Variant = null if holder_pick.selected <= 0 else holder_pick.selected - 1
	_dev({"SetRegionCard": {"region": region_pick.get_item_id(region_pick.selected), "holder": holder}})


func _swap() -> void:
	if stack_pick.selected < 0 or token_pick.selected < 0:
		edit_status.text = "Pick an opponent's token and a token from their hand."
		return
	_dev({"SwapPlacedToken": {"stack": stack_pick.get_item_id(stack_pick.selected),
		"token": token_pick.get_item_id(token_pick.selected)}})


# --- reveal-all and AI intent ----------------------------------------------

func _refresh_reveal() -> void:
	var reveal: Dictionary = overlay.get("reveal", {})
	var lines: PackedStringArray = []
	for p in reveal.get("players", []):
		lines.append("[b]%s[/b]" % p.name)
		lines.append("  Hand: %s" % ", ".join(p.hand.map(func(t): return t.face_long)))
		lines.append("  Pool (next first): %s" % " ".join(p.pool))
		var objective: String = p.objective if p.objective != "" else "not chosen (%s)" % " / ".join(p.objective_options)
		lines.append("  Objective: %s" % objective)
		if not p.held_cards.is_empty():
			lines.append("  Region cards: %s" % ", ".join(p.held_cards))
	var players: Array = view.get("players", [])
	lines.append("[b]Board tokens[/b]")
	for s in reveal.get("stacks", []):
		var blessed: String = "" if s.blessings.is_empty() else " +%s" % "+".join(s.blessings)
		lines.append("  %s: %s%s %s" % [players[int(s.owner)].name, s.face_long, blessed, s.where])
	lines.append("[b]Initiative deck[/b] (next first): %s" % ", ".join(reveal.get("initiative_deck", [])))
	var unclaimed: Array = reveal.get("unclaimed", [])
	if not unclaimed.is_empty():
		lines.append("[b]Region cards at their region[/b]")
		for u in unclaimed:
			lines.append("  %s: %s" % [u.region, u.card])
	reveal_text.text = "\n".join(lines)


func _refresh_intents() -> void:
	var lines: PackedStringArray = []
	for intent in overlay.get("intents", []):
		lines.append("%s [b]%s[/b] (%s)" % [Art.icon_bb("intent"), intent.name, intent.level])
		var next_label: String = "Next" if intent.get("on_turn", true) else "If it were its turn now"
		lines.append("  %s: [color=#ffe08a]%s[/color]" % [next_label, intent.chosen if intent.chosen != "" else "nothing to do"])
		for c in intent.candidates:
			lines.append("  %+.2f  %s  [color=#9aa4ad]%s[/color]" % [float(c.score), c.text, c.why])
		for note in intent.notes:
			lines.append("  [color=#9aa4ad][i]%s[/i][/color]" % note)
	if lines.is_empty():
		lines.append("No bots in this game.")
	intent_text.text = "\n".join(lines)


# --- history and undo (REQ-DEV-05) -----------------------------------------

func _refresh_history() -> void:
	_clear(history_box)
	var history := _parse(session.history_json())
	var steps: Array = history.get("steps", [])
	var floor_step := int(history.get("floor", -1))
	var note := _label("Undo to here rewinds the game to just after that step (bots, dev edits and resolutions included). Steps before dev mode was turned on can't be undone.", MUTED, 11)
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	history_box.add_child(note)
	var players: Array = view.get("players", [])
	var first := maxi(steps.size() - HISTORY_SHOWN, 0)
	for i in range(steps.size() - 1, first - 1, -1):
		var s: Dictionary = steps[i]
		var row := HBoxContainer.new()
		history_box.add_child(row)
		var seat := int(s.player)
		var color := Palette.clan_text(players[seat].clan) if seat < players.size() else Color.WHITE
		var text := _label("%d. %s: %s" % [int(s.step), s.who, s.text], color, 11)
		text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		text.clip_text = true
		text.tooltip_text = text.text
		row.add_child(text)
		var step := int(s.step)
		var undo := _button("Undo to here", func(): _undo(step), "Rewind to just after step %d" % step)
		undo.add_theme_font_size_override("font_size", 11)
		undo.disabled = step < floor_step or step == steps.size()
		row.add_child(undo)
	if first > 0:
		history_box.add_child(_label("%d older steps not listed." % first, MUTED, 11))


func _undo(step: int) -> void:
	if can_edit.is_valid() and not can_edit.call():
		return
	undone.emit(session.undo_to(step))


# --- replay export / import ------------------------------------------------

func _build_replay(box: VBoxContainer) -> void:
	var note := _label("A replay is the seed, the seats and every action (dev actions included). Loading one replays the game exactly.", MUTED, 11)
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(note)
	box.add_child(_button("Export replay", _export, "Copies the replay text and saves it as a file"))
	replay_status = _label("", MUTED, 11)
	replay_status.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(replay_status)
	replay_input = TextEdit.new()
	replay_input.placeholder_text = "Paste replay text here"
	replay_input.custom_minimum_size = Vector2(0, 90)
	replay_input.wrap_mode = TextEdit.LINE_WRAPPING_BOUNDARY
	box.add_child(replay_input)
	var row := HBoxContainer.new()
	box.add_child(row)
	row.add_child(_button("Load replay", func():
		var text := replay_input.text.strip_edges()
		if text == "":
			replay_status.text = "Paste a replay first."
			return
		replay_loaded.emit(text)))
	if OS.get_name() != "Web":
		row.add_child(_button("Paste", func(): replay_input.text = DisplayServer.clipboard_get()))


func _export() -> void:
	var text: String = session.save_json()
	if text.begins_with("{\"error\""):
		replay_status.text = text
		return
	DisplayServer.clipboard_set(text)
	var file_name := "mockugan-replay-%s.json" % str(view.get("seed", "game"))
	if OS.get_name() == "Web":
		JavaScriptBridge.download_buffer(text.to_utf8_buffer(), file_name, "application/json")
		replay_status.text = "Copied, and downloaded as %s." % file_name
		return
	DirAccess.make_dir_recursive_absolute("user://replays")
	var path := "user://replays/" + file_name
	var file := FileAccess.open(path, FileAccess.WRITE)
	if file == null:
		replay_status.text = "Copied. Saving the file failed: %s" % error_string(FileAccess.get_open_error())
		return
	file.store_string(text)
	replay_status.text = "Copied, and saved to %s." % ProjectSettings.globalize_path(path)


func show_replay_error(message: String) -> void:
	replay_status.text = "Can't load: %s" % message


# --- helpers ---------------------------------------------------------------

func _dev(action: Variant) -> void:
	if can_edit.is_valid() and not can_edit.call():
		if edit_status != null:
			edit_status.text = "Wait for the animation to finish."
		return
	var reply: String = session.dev(JSON.stringify(action))
	var parsed: Variant = JSON.parse_string(reply)
	if parsed is Dictionary and parsed.has("error"):
		if edit_status != null:
			edit_status.text = "Refused: %s" % parsed.error
	elif edit_status != null:
		edit_status.text = ""
	result_ready.emit(reply)


func _parse(text: String) -> Dictionary:
	var parsed: Variant = JSON.parse_string(text)
	return parsed if parsed is Dictionary else {}


func _tab(name: String) -> VBoxContainer:
	var scroll := ScrollContainer.new()
	scroll.name = name
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	tabs.add_child(scroll)
	var box := VBoxContainer.new()
	box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	box.add_theme_constant_override("separation", 6)
	scroll.add_child(box)
	return box


func _rich() -> RichTextLabel:
	var rich := RichTextLabel.new()
	rich.bbcode_enabled = true
	rich.fit_content = true
	rich.scroll_active = false
	rich.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rich.add_theme_font_size_override("normal_font_size", 12)
	rich.add_theme_font_size_override("bold_font_size", 12)
	return rich


func _label(text: String, color := Color.WHITE, font_size := 0) -> Label:
	var label := Label.new()
	label.text = text
	label.add_theme_color_override("font_color", color)
	if font_size > 0:
		label.add_theme_font_size_override("font_size", font_size)
	return label


func _button(text: String, action: Callable, tip := "") -> Button:
	var b := Button.new()
	b.text = text
	b.tooltip_text = tip
	b.pressed.connect(action)
	return b


func _check(text: String, on: bool) -> CheckBox:
	var box := CheckBox.new()
	box.text = text
	box.set_pressed_no_signal(on)
	return box


func _spin(low: int, high: int, tip: String) -> SpinBox:
	var spin := SpinBox.new()
	spin.min_value = low
	spin.max_value = high
	spin.tooltip_text = tip
	return spin


## Long card and token names must not widen the panel.
func _option() -> OptionButton:
	var button := OptionButton.new()
	button.fit_to_longest_item = false
	button.clip_text = true
	button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	button.custom_minimum_size.x = 80
	return button


func _fill(button: OptionButton, items: Array) -> void:
	var keep := button.selected
	button.clear()
	for item in items:
		button.add_item(str(item))
	button.select(clampi(keep, 0, items.size() - 1))


func _clear(node: Node) -> void:
	for child in node.get_children():
		node.remove_child(child)
		child.queue_free()
