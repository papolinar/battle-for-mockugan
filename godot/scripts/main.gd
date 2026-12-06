## Screens, panels and the game loop. Talks to the Rust GameSession node through JSON;
## it only shows the human's view and sends back the index of a legal action it was
## offered (REQ-ARC-04, REQ-ARC-05). Bots run one action per tick so frames never stall.
## Every committing action goes through a preview + confirm step (REQ-UX-03).
## The game autosaves after every action (REQ-SP-04); Continue on the title resumes it.
## Three manual slots sit beside the autosave; undo (Easy only, REQ-SP-05) reloads the
## game with the human's last placement cut off.
extends Control

const SPEEDS := ["Slow", "Normal", "Fast", "Instant"]
const SPEED_FACTOR := [1.8, 1.0, 0.4, 0.0]
const BATTLE_SCENES := ["All battles", "Only battles I'm in", "Off"]
const CONFIRM_MODES := ["Confirm every action", "Confirm board actions only"]
const CLAN_NAMES := ["Tortoise", "Heron", "Serpent", "Tiger", "Crow", "Spider", "Horse"]
const SIDE_WIDTH := 250
const AUTOSAVE_PATH := "user://autosave.json"
const SLOT_PATH := "user://slot_%d.json"
const SLOT_COUNT := 3
const LEVELS := ["Easy", "Medium", "Hard (coming soon)"]
const LOG_COLLAPSED_LINES := 3
const MUTED := Color("#9aa4ad")
const GOLD := Color("#ffe08a")
const PANEL := Color("#25292d")
const BAR := Color("#2a2e33")

var session: Node
var board_data: Dictionary
var clans: Array = []
var codex_data: Dictionary = {}
var settings := Settings.new()

var snap: Dictionary = {}          # last applied snapshot (view, choices, actor)
var pending: Variant = null        # snapshot to apply once events are animated
var queue: Array = []              # events left to animate
var wait := 0.0
var bot_timer := 0.0
var running := false

# what the player is doing right now
var selected_token := ""           # hand token id being placed
var active_play: Dictionary = {}   # card or ability being targeted
var pick_options: Dictionary = {}  # board key -> option, while picking a target
var commit: Dictionary = {}        # {action, text, key}: waiting for Confirm
var last_step := ""                # step key the popover was last shown for
var hovered_kind := ""
var hovered_key := ""
var hover_pinned := false          # long-press panel stays until the next tap
var log_lines: Array = []
var save_due := false              # autosave at the end of this frame

# UI nodes
var board: Board
var round_box: HBoxContainer
var turn_strip: HBoxContainer
var phase_label: Label
var prompt_text: RichTextLabel
var error_label: Label
var leaderboard_box: VBoxContainer
var threats_box: VBoxContainer
var actions_box: VBoxContainer
var ability_box: HBoxContainer
var hand_box: HBoxContainer
var hand_cards_box: HBoxContainer
var tray_text: RichTextLabel
var log_panel: PanelContainer
var log_text: RichTextLabel
var log_toggle: Button
var confirm_bar: PanelContainer
var confirm_label: Label
var hover_panel: PanelContainer
var hover_banner: TextureRect
var hover_title: Label
var hover_honor: HBoxContainer
var hover_defense: HBoxContainer
var hover_text: RichTextLabel
var continue_button: Button
var overlay_layer: Control
var banner: Label
var turn_band: PanelContainer
var reveal_layer: Control
var reveal_tween: Tween
var card_layer: CardPlayOverlay
var card_camera: Array = []      # camera before a run of card plays; restored after
var card_generation := 0
var last_actor := ""
var battle_scene: BattleScene
var resolver: ResolutionPlayer
var skip_button: Button            # "Skip to results" while a resolution plays
var summaries: Dictionary = {}     # round -> resolution summary, reopened from the log
var summary_live := false          # the open summary is the one resolution waits on
var summary_shown: Dictionary = {} # the summary on screen
var summary_docked := false        # moved aside so the map shows a province
var summary_view: SummaryView
var codex_panel: CodexPanel
var dev_panel: DevPanel
var dev_button: Button
var dev_flag: HBoxContainer        # "Dev game" mark in the top bar (REQ-DEV-01)
var undo_flag: Label               # "Undo used" mark in the top bar (REQ-SP-05)
var modals: Dictionary = {}        # name -> PanelContainer (inside a dim + center)
var modal_order: Array = []        # open modals, last on top

# new-game form
var ng_players: OptionButton
var ng_clan: OptionButton
var ng_rows: Array = []
var ng_seed: LineEdit
var ng_speed: OptionButton
var ng_error: Label


func _ready() -> void:
	theme = Art.make_theme()
	texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	set_anchors_preset(Control.PRESET_FULL_RECT)
	settings.load_saved()
	session = ClassDB.instantiate("GameSession")
	if session == null:
		_fatal("Rust extension not loaded (GameSession missing)")
		return
	add_child(session)
	board_data = JSON.parse_string(session.board_json())
	Art.setup(board_data)
	clans = JSON.parse_string(session.clans_json())
	codex_data = JSON.parse_string(session.codex_json())
	_build_ui()
	_show_title()
	# Dev shortcut: `godot --path godot -- --autostart` skips the form with default settings.
	if OS.get_cmdline_user_args().has("--autostart"):
		_start_game()


func _fatal(message: String) -> void:
	var label := Label.new()
	label.text = message
	label.set_anchors_preset(Control.PRESET_CENTER)
	add_child(label)


# --- small builders --------------------------------------------------------

func _label(text: String, color := Color.WHITE, font_size := 0) -> Label:
	var l := Label.new()
	l.text = text
	if color != Color.WHITE:
		l.add_theme_color_override("font_color", color)
	if font_size > 0:
		l.add_theme_font_size_override("font_size", font_size)
	return l


func _rich(fit: bool, font_size := 0) -> RichTextLabel:
	var r := RichTextLabel.new()
	r.bbcode_enabled = true
	r.fit_content = fit
	r.scroll_active = not fit
	r.selection_enabled = false
	r.meta_underlined = true
	if font_size > 0:
		r.add_theme_font_size_override("normal_font_size", font_size)
		r.add_theme_font_size_override("bold_font_size", font_size)
	r.meta_clicked.connect(func(meta): _on_link(str(meta)))
	r.meta_hover_started.connect(func(meta): _on_link_hover(str(meta), true))
	r.meta_hover_ended.connect(func(meta): _on_link_hover(str(meta), false))
	return r


func _button(text: String, action: Callable, tip := "") -> Button:
	var b := Button.new()
	b.text = text
	b.tooltip_text = tip
	b.focus_mode = Control.FOCUS_NONE
	b.pressed.connect(action)
	return b


func _style(color: Color, margin := 6, radius := 0) -> StyleBoxFlat:
	var s := StyleBoxFlat.new()
	s.bg_color = color
	s.set_content_margin_all(margin)
	s.set_corner_radius_all(radius)
	return s


func _panel_box(box: BoxContainer, color: Color) -> BoxContainer:
	var panel := PanelContainer.new()
	var style := _style(color, 4)
	style.content_margin_left = 8
	style.content_margin_right = 8
	panel.add_theme_stylebox_override("panel", style)
	box.add_theme_constant_override("separation", 8)
	panel.add_child(box)
	return box


func _option_button(items: Array, selected: int) -> OptionButton:
	var b := OptionButton.new()
	for item in items:
		b.add_item(item)
	b.select(selected)
	return b


func _clear(node: Node) -> void:
	for child in node.get_children():
		node.remove_child(child)
		child.queue_free()


## Links names and puts the shared icons before them (REQ-ICON-01, REQ-MAPUI-02).
func _link(text: String) -> String:
	return Art.decorate(session.linkify(text))


## Province and region names navigate the map (REQ-MAPUI-03); everything else opens
## its Codex page.
func _on_link(page: String) -> void:
	if page.begins_with("summary/"):
		_reopen_summary(int(page.get_slice("/", 1)))
		return
	if page.begins_with("tip/"):
		return
	var provinces := _link_provinces(page)
	if provinces.is_empty() or not running:
		_open_codex(page)
		return
	if _is_open("summary"):
		_summary_show_provinces(provinces)
		return
	# The round summary stays open while its province links move the map behind it.
	for name in modals:
		if name not in ["objective", "summary"]:
			_open(name, false)
	board.highlight_for(provinces, 1.6)
	board.navigate_to_provinces(provinces)


func _on_link_hover(page: String, on: bool) -> void:
	if running and _top_modal() == "summary":
		_summary_hover(page, on)
	if running:
		board.highlight(_link_provinces(page) if on else [])
		board.highlighted_region = -1
		if on and page.begins_with("region/"):
			for r in board_data.regions.size():
				if board_data.regions[r].page == page:
					board.highlighted_region = r


## Provinces a link names: the province itself, or every province of a region.
func _link_provinces(page: String) -> Array:
	var found: Array = []
	if page.begins_with("province/"):
		for i in board_data.provinces.size():
			if board_data.provinces[i].page == page:
				found.append(i)
	elif page.begins_with("region/"):
		for r in board_data.regions.size():
			if board_data.regions[r].page == page:
				for i in board_data.provinces.size():
					if int(board_data.provinces[i].region) == r:
						found.append(i)
	return found


func _clan_text(clan: String) -> String:
	return Palette.clan_text(clan).to_html(false)


# --- layout ----------------------------------------------------------------

func _build_ui() -> void:
	var bg := ColorRect.new()
	bg.color = Color("#17191c")
	bg.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(bg)
	var root := VBoxContainer.new()
	root.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.add_theme_constant_override("separation", 0)
	add_child(root)
	_build_top_bar(root)
	_build_banner(root)

	var middle := HBoxContainer.new()
	middle.size_flags_vertical = Control.SIZE_EXPAND_FILL
	middle.add_theme_constant_override("separation", 0)
	root.add_child(middle)
	board = Board.new()
	board.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	board.size_flags_vertical = Control.SIZE_EXPAND_FILL
	board.key_clicked.connect(_on_board_key)
	board.cancelled.connect(_cancel)
	board.missed.connect(_on_missed)
	board.hovered.connect(_on_hover)
	board.long_pressed.connect(_on_long_press)
	board.codex_requested.connect(_open_codex)
	board.camera_moved.connect(_on_camera_moved)
	board.set_hints(settings.codex_hints)
	middle.add_child(board)
	_build_side(middle)
	_build_bottom(root)
	_build_log()
	_build_confirm_bar()
	_build_camera_buttons()
	_build_dev_panel()

	overlay_layer = Control.new()
	overlay_layer.set_anchors_preset(Control.PRESET_FULL_RECT)
	overlay_layer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(overlay_layer)
	banner = _label("", Color.WHITE, 40)
	banner.add_theme_color_override("font_outline_color", Color.BLACK)
	banner.add_theme_constant_override("outline_size", 8)
	banner.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	banner.mouse_filter = Control.MOUSE_FILTER_IGNORE
	banner.modulate.a = 0.0
	overlay_layer.add_child(banner)
	_build_turn_band()
	reveal_layer = Control.new()
	reveal_layer.set_anchors_preset(Control.PRESET_FULL_RECT)
	reveal_layer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	reveal_layer.visible = false
	overlay_layer.add_child(reveal_layer)
	card_layer = CardPlayOverlay.new()
	overlay_layer.add_child(card_layer)
	_build_hover_panel()
	_build_resolution()

	for name in ["title", "new_game", "objective", "options", "end", "cards", "card", "tray", "clan",
			"menu", "settings", "codex", "step", "warning", "abandon", "notice", "summary", "slots"]:
		modals[name] = _modal()
	# The map stays visible behind the round summary: its province links move it.
	(modals.summary.get_parent().get_parent() as ColorRect).color = Color(0, 0, 0, 0.3)
	_build_title()
	_build_new_game()
	_build_menu()
	_build_settings()
	codex_panel = CodexPanel.new()
	codex_panel.setup(codex_data, board_data)
	codex_panel.closed.connect(func(): _open("codex", false))
	codex_panel.show_on_map.connect(_codex_show_on_map)
	codex_panel.clan_details.connect(_codex_clan_details)
	modals.codex.add_child(codex_panel)
	_build_rotate_hint()


## Portrait phones (REQ-UI-06): the 1280×720 layout only fits sideways, so a hint
## covers the game until the device turns; "Play anyway" hides it.
func _build_rotate_hint() -> void:
	# Its own canvas layer keeps it above every modal, whatever opens later.
	var layer := CanvasLayer.new()
	layer.layer = 100
	add_child(layer)
	var dim := ColorRect.new()
	dim.color = Color("#141519")
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.theme = theme
	layer.add_child(dim)
	var center := CenterContainer.new()
	center.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.add_child(center)
	var box := VBoxContainer.new()
	box.alignment = BoxContainer.ALIGNMENT_CENTER
	box.add_theme_constant_override("separation", 24)
	center.add_child(box)
	var text := _label("Turn your device sideways\nto play.", GOLD, 56)
	text.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(text)
	var anyway := _button("Play anyway", func():
		dim.set_meta("dismissed", true)
		dim.visible = false)
	anyway.add_theme_font_size_override("font_size", 40)
	box.add_child(anyway)
	var update := func():
		var view := get_viewport_rect().size
		dim.visible = view.y > view.x and not dim.get_meta("dismissed", false)
	get_viewport().size_changed.connect(update)
	update.call()


func _build_top_bar(root: VBoxContainer) -> void:
	var top := _panel_box(HBoxContainer.new(), BAR)
	root.add_child(top.get_parent())
	var menu := IconButton.make("menu", Color.WHITE, "Menu (Esc)", 30)
	menu.pressed.connect(_toggle_menu)
	top.add_child(menu)
	top.add_child(_label("Round", MUTED))
	round_box = HBoxContainer.new()
	round_box.add_theme_constant_override("separation", 3)
	top.add_child(round_box)
	top.add_child(VSeparator.new())
	turn_strip = HBoxContainer.new()
	turn_strip.add_theme_constant_override("separation", 4)
	top.add_child(turn_strip)
	phase_label = _label("", MUTED)
	phase_label.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	phase_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	phase_label.clip_text = true
	top.add_child(phase_label)
	top.add_child(_button("My cards", _show_my_cards, "Your tokens, cards and the opponents (C)"))
	top.add_child(_button("Objective", _show_objective_card, "Your secret objective card (O)"))
	top.add_child(_button("Clan", _show_clan_card, "Your clan card (K)"))
	top.add_child(_button("Codex", func(): _open_codex(""), "Rules and every card (F1)"))
	dev_flag = HBoxContainer.new()
	dev_flag.tooltip_text = "Dev game: dev tools were used in this game"
	dev_flag.add_child(Art.sprite(Art.icon("dev"), 2.0, dev_flag.tooltip_text))
	dev_flag.add_child(_label("DEV", Color("#dc505a")))
	dev_flag.visible = false
	top.add_child(dev_flag)
	undo_flag = _label("UNDO", Color("#e0b060"))
	undo_flag.tooltip_text = "Undo was used in this game"
	undo_flag.mouse_filter = Control.MOUSE_FILTER_STOP
	undo_flag.visible = false
	top.add_child(undo_flag)
	dev_button = _button("Dev", _toggle_dev_panel, "Dev tools (F9)")
	dev_button.icon = Art.icon("dev")
	dev_button.visible = settings.dev_mode
	top.add_child(dev_button)


func _build_banner(root: VBoxContainer) -> void:
	var row := _panel_box(HBoxContainer.new(), Color("#3a3320"))
	root.add_child(row.get_parent())
	prompt_text = _rich(true, 14)
	prompt_text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	prompt_text.autowrap_mode = TextServer.AUTOWRAP_OFF
	prompt_text.add_theme_color_override("default_color", GOLD)
	row.add_child(prompt_text)
	error_label = _label("", Color("#ff8080"))
	row.add_child(error_label)


func _build_side(middle: HBoxContainer) -> void:
	var side := _panel_box(VBoxContainer.new(), PANEL)
	var side_panel := side.get_parent() as Control
	side_panel.custom_minimum_size.x = SIDE_WIDTH
	middle.add_child(side_panel)
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	side.add_child(scroll)
	var inner := VBoxContainer.new()
	inner.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(inner)
	inner.add_child(Art.heading("Honor", 2))
	leaderboard_box = VBoxContainer.new()
	leaderboard_box.add_theme_constant_override("separation", 2)
	inner.add_child(leaderboard_box)
	inner.add_child(HSeparator.new())
	threats_box = VBoxContainer.new()
	threats_box.add_theme_constant_override("separation", 2)
	inner.add_child(threats_box)
	actions_box = VBoxContainer.new()
	inner.add_child(actions_box)


func _build_bottom(root: VBoxContainer) -> void:
	var bottom := _panel_box(HBoxContainer.new(), BAR)
	bottom.get_parent().custom_minimum_size.y = 64
	root.add_child(bottom.get_parent())
	ability_box = HBoxContainer.new()
	bottom.add_child(ability_box)
	bottom.add_child(VSeparator.new())
	hand_box = HBoxContainer.new()
	hand_box.add_theme_constant_override("separation", 4)
	bottom.add_child(hand_box)
	bottom.add_child(VSeparator.new())
	hand_cards_box = HBoxContainer.new()
	hand_cards_box.add_theme_constant_override("separation", 3)
	bottom.add_child(hand_cards_box)
	bottom.add_child(VSeparator.new())
	var tray_button := _button("Cards", _show_tray, "Region cards and player cards still in the game")
	bottom.add_child(tray_button)
	tray_text = _rich(false, 12)
	tray_text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	tray_text.scroll_active = false
	tray_text.custom_minimum_size.y = 50
	bottom.add_child(tray_text)


func _build_log() -> void:
	log_panel = PanelContainer.new()
	log_panel.add_theme_stylebox_override("panel", _style(Color(0.09, 0.1, 0.11, 0.86), 6, 6))
	log_panel.mouse_filter = Control.MOUSE_FILTER_STOP
	board.add_child(log_panel)
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 2)
	log_panel.add_child(box)
	log_toggle = _button("", _toggle_log, "Expand or collapse the log (L)")
	log_toggle.alignment = HORIZONTAL_ALIGNMENT_LEFT
	log_toggle.flat = true
	log_toggle.add_theme_font_size_override("font_size", 12)
	box.add_child(log_toggle)
	log_text = _rich(false, 12)
	log_text.size_flags_vertical = Control.SIZE_EXPAND_FILL
	log_text.scroll_following = true
	log_text.add_theme_color_override("default_color", Color("#dcd8d0"))
	box.add_child(log_text)
	board.resized.connect(_layout_log)
	_layout_log()


func _build_confirm_bar() -> void:
	confirm_bar = PanelContainer.new()
	var style := _style(Color(0.1, 0.1, 0.12, 0.94), 6, 6)
	style.border_color = Board.PICKED
	style.set_border_width_all(2)
	confirm_bar.add_theme_stylebox_override("panel", style)
	confirm_bar.visible = false
	board.add_child(confirm_bar)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	confirm_bar.add_child(row)
	confirm_label = _label("", Color.WHITE, 13)
	row.add_child(confirm_label)
	var ok := IconButton.make("check", Color("#4fd07a"), "Confirm (Enter)")
	ok.pressed.connect(_confirm)
	row.add_child(ok)
	var no := IconButton.make("cross", Color("#ff7070"), "Cancel (Esc or right-click)")
	no.pressed.connect(_cancel)
	row.add_child(no)


## Province hover panel (REQ-UX-05) with the region's art as a banner behind the
## province name (REQ-ART-08); the banner carries the province's honor top-left and
## its total defense top-right (REQ-HOV-01).
func _build_hover_panel() -> void:
	hover_panel = PanelContainer.new()
	hover_panel.add_theme_stylebox_override("panel", Art.panel_style(8))
	hover_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	hover_panel.visible = false
	overlay_layer.add_child(hover_panel)
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 6)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	hover_panel.add_child(box)
	var banner_frame := Control.new()
	banner_frame.custom_minimum_size = Vector2(276, 64)
	banner_frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	box.add_child(banner_frame)
	hover_banner = TextureRect.new()
	hover_banner.set_anchors_preset(Control.PRESET_FULL_RECT)
	hover_banner.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	hover_banner.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	hover_banner.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	hover_banner.mouse_filter = Control.MOUSE_FILTER_IGNORE
	banner_frame.add_child(hover_banner)
	hover_title = Art.heading("", 2, Color.WHITE)
	hover_title.position = Vector2(8, 36)
	hover_title.mouse_filter = Control.MOUSE_FILTER_IGNORE
	banner_frame.add_child(hover_title)
	hover_honor = _banner_value("honor")
	hover_honor.position = Vector2(6, 4)
	banner_frame.add_child(hover_honor)
	hover_defense = _banner_value("shield")
	hover_defense.set_anchors_preset(Control.PRESET_TOP_RIGHT)
	hover_defense.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	hover_defense.offset_right = -6
	hover_defense.offset_top = 4
	banner_frame.add_child(hover_defense)
	hover_text = _rich(true, 13)
	hover_text.custom_minimum_size.x = 276
	hover_text.mouse_filter = Control.MOUSE_FILTER_IGNORE
	box.add_child(hover_text)


## Icon + big number on the hover banner (REQ-ICON-02).
func _banner_value(icon: String) -> HBoxContainer:
	var box := HBoxContainer.new()
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	box.add_theme_constant_override("separation", 3)
	var back := PanelContainer.new()
	back.mouse_filter = Control.MOUSE_FILTER_IGNORE
	back.add_theme_stylebox_override("panel", _style(Color(0.08, 0.08, 0.1, 0.72), 3, 4))
	var row := HBoxContainer.new()
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_theme_constant_override("separation", 3)
	back.add_child(row)
	row.add_child(Art.sprite(Art.icon(icon), 2.0))
	var number := _label("", GOLD if icon == "honor" else Color.WHITE, 18)
	number.add_theme_color_override("font_outline_color", Color.BLACK)
	number.add_theme_constant_override("outline_size", 4)
	number.name = "Value"
	row.add_child(number)
	box.add_child(back)
	return box


func _set_banner_value(box: HBoxContainer, value: int) -> void:
	(box.find_child("Value", true, false) as Label).text = str(value)


## Zoom in / out and "fit board" (REQ-MAPUI-01), bottom-right over the sea (the
## region-card slots run down the left edge).
## Dev tools drawer at the board's top-left (REQ-DEV-01). Bots wait while it is open.
func _build_dev_panel() -> void:
	dev_panel = DevPanel.new()
	dev_panel.setup(session, board_data)
	dev_panel.can_edit = _can_edit
	dev_panel.visible = false
	board.add_child(dev_panel)
	dev_panel.closed.connect(func(): _show_dev_panel(false))
	dev_panel.result_ready.connect(_on_dev_result)
	dev_panel.snapshot_ready.connect(func(text):
		var s: Variant = JSON.parse_string(text)
		if s is Dictionary and not s.has("error") and _can_edit():
			_apply_snapshot(s))
	dev_panel.replay_loaded.connect(_load_replay)
	dev_panel.undone.connect(_on_undone)
	board.province_picked.connect(func(index): dev_panel.pick_province(index))
	var place := func():
		dev_panel.position = Vector2(6, 6)
		dev_panel.size = Vector2(dev_panel.custom_minimum_size.x, board.size.y - 12)
	board.resized.connect(place)
	place.call()


func _toggle_dev_panel() -> void:
	_show_dev_panel(not dev_panel.visible)


func _show_dev_panel(open: bool) -> void:
	if dev_panel == null:
		return
	dev_panel.visible = open and running and settings.dev_mode
	if dev_panel.visible and not snap.is_empty():
		dev_panel.refresh(snap.view)


## Dev edits wait until animations finish, so the board never shows a half-applied turn.
func _can_edit() -> bool:
	return queue.is_empty() and pending == null and not resolver.playing


func _on_dev_result(text: String) -> void:
	var result: Variant = JSON.parse_string(text)
	if result is Dictionary and result.has("error"):
		_show_error(result.error)
		return
	_handle_result(text)


func _build_camera_buttons() -> void:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 4)
	board.add_child(row)
	for entry in [["+", func(): board.zoom_step(1.4), "Zoom in (mouse wheel)"],
			["-", func(): board.zoom_step(1.0 / 1.4), "Zoom out (mouse wheel)"],
			["Fit", func(): board.fit_board(), "Show the whole board (F)"]]:
		var b := _button(entry[0], entry[1], entry[2])
		b.custom_minimum_size = Vector2(34, 30)
		row.add_child(b)
	var place := func():
		row.position = Vector2(board.size.x - row.size.x - 8, board.size.y - row.size.y - 8)
	board.resized.connect(place)
	row.resized.connect(place)


## Keeps the confirm bar next to its spot while the camera moves.
func _on_camera_moved() -> void:
	if not commit.is_empty() and commit.get("key", "") != "":
		_place_confirm_bar(commit.key)


func _modal() -> PanelContainer:
	var dim := ColorRect.new()
	dim.color = Color(0, 0, 0, 0.55)
	dim.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.visible = false
	add_child(dim)
	var center := CenterContainer.new()
	center.set_anchors_preset(Control.PRESET_FULL_RECT)
	dim.add_child(center)
	var panel := PanelContainer.new()
	panel.add_theme_stylebox_override("panel", Art.panel_style(16))
	center.add_child(panel)
	return panel


func _open(name: String, open: bool) -> void:
	var dim: Control = modals[name].get_parent().get_parent()
	dim.visible = open
	modal_order.erase(name)
	if open:
		modal_order.append(name)
		move_child(dim, -1)
		hover_panel.visible = false


func _is_open(name: String) -> bool:
	return modals[name].get_parent().get_parent().visible


func _top_modal() -> String:
	for i in range(modal_order.size() - 1, -1, -1):
		if _is_open(modal_order[i]):
			return modal_order[i]
	return ""


## A simple modal body: title, then content added by the caller.
func _modal_box(name: String, title: String) -> VBoxContainer:
	_clear(modals[name])
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 10)
	modals[name].add_child(box)
	if title != "":
		var heading := _label(title, GOLD, 20)
		heading.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.7))
		heading.add_theme_constant_override("outline_size", 3)
		box.add_child(heading)
	return box


func _layout_log() -> void:
	log_toggle.text = ("Hide log" if settings.log_expanded else "Show full log") + " (L)"
	log_text.scroll_active = settings.log_expanded
	# Collapsed: one row per entry (clipped), so the last lines always show.
	log_text.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART if settings.log_expanded else TextServer.AUTOWRAP_OFF
	_render_log()


## Top-right: the board's open sea, so the collapsed log hides no province.
func _place_log() -> void:
	var width := minf(280.0, board.size.x * 0.4)
	var height := board.size.y * 0.5 if settings.log_expanded else 34.0 + LOG_COLLAPSED_LINES * 17.0
	log_panel.size = Vector2(width, height)
	log_panel.position = Vector2(board.size.x - width - 6, 6)


# --- title, menu, settings -------------------------------------------------

## Title screen (REQ-TITLE-01): New Game / Continue / Settings / Exit Game, plus the
## Codex. Continue resumes the autosave and is disabled without one.
func _build_title() -> void:
	var dim: ColorRect = modals.title.get_parent().get_parent()
	dim.color = Color("#141519")
	var strip := HBoxContainer.new()
	strip.set_anchors_preset(Control.PRESET_BOTTOM_WIDE)
	strip.offset_top = -96
	strip.add_theme_constant_override("separation", 0)
	strip.mouse_filter = Control.MOUSE_FILTER_IGNORE
	for region in board_data.regions:
		var banner := TextureRect.new()
		banner.texture = Art.region_banner(region.id)
		banner.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		banner.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
		banner.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
		banner.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		banner.modulate = Color(0.75, 0.75, 0.8)
		banner.mouse_filter = Control.MOUSE_FILTER_IGNORE
		strip.add_child(banner)
	dim.add_child(strip)
	dim.move_child(strip, 0)
	var box := _modal_box("title", "")
	box.alignment = BoxContainer.ALIGNMENT_CENTER
	var mons := HBoxContainer.new()
	mons.alignment = BoxContainer.ALIGNMENT_CENTER
	mons.add_theme_constant_override("separation", 10)
	for clan in CLAN_NAMES:
		var mon := Art.sprite(Art.clan_icon(clan), 3.0)
		mon.tooltip_text = clan
		mons.add_child(mon)
	box.add_child(mons)
	var title := Art.heading("Battle for\nMockugan", 5)
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(title)
	var units := HBoxContainer.new()
	units.alignment = BoxContainer.ALIGNMENT_CENTER
	units.add_theme_constant_override("separation", 6)
	for kind in Art.UNIT_ORDER:
		units.add_child(Art.sprite(Art.unit(kind), 3.0))
	box.add_child(units)
	var tagline := _label("A game of hidden armies for 2-5 players", MUTED)
	tagline.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(tagline)
	var buttons := VBoxContainer.new()
	buttons.add_theme_constant_override("separation", 8)
	var center := CenterContainer.new()
	center.add_child(buttons)
	box.add_child(center)
	continue_button = _button("Continue", _continue_game, "Resume the autosaved game")
	var entries := [["New game", _show_new_game, ""], ["Continue", null, ""],
		["Load game", func(): _show_slots(false), "Load one of the %d save slots" % SLOT_COUNT],
		["Settings", func(): _show_settings(), ""],
		["Codex", func(): _open_codex("rules/01-overview"), "Rules and every card"]]
	if OS.get_name() != "Web":
		entries.append(["Exit game", func(): get_tree().quit(), ""])
	for entry in entries:
		var b: Button = continue_button if entry[1] == null else _button(entry[0], entry[1], entry[2])
		b.custom_minimum_size = Vector2(280, 40)
		buttons.add_child(b)
	var version := _label(session.engine_banner(), Color("#6d767e"), 11)
	version.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(version)


func _show_title() -> void:
	running = false
	board.set_threats([])
	continue_button.disabled = not FileAccess.file_exists(AUTOSAVE_PATH)
	continue_button.tooltip_text = "Resume the autosaved game" if not continue_button.disabled else "No saved game yet"
	continue_button.text = "Continue" + _save_marks(_read_json(AUTOSAVE_PATH))
	_show_dev_panel(false)
	_open("title", true)


# --- autosave (REQ-SP-04) --------------------------------------------------

## Writes the replay-based save (seats, seed, every action; versioned in Rust). A
## finished game deletes it. The newest snapshot may still wait behind the reveal
## animations (`pending`), so that one decides.
func _autosave() -> void:
	save_due = false
	var latest: Dictionary = pending if pending != null else snap
	if not running or latest.is_empty():
		return
	if latest.get("actor", "") == "none":
		DirAccess.remove_absolute(ProjectSettings.globalize_path(AUTOSAVE_PATH))
		return
	var file := FileAccess.open(AUTOSAVE_PATH, FileAccess.WRITE)
	if file == null:
		push_warning("autosave failed: %s" % error_string(FileAccess.get_open_error()))
		return
	file.store_string(session.save_json())


func _read_json(path: String) -> Variant:
	if not FileAccess.file_exists(path):
		return null
	return JSON.parse_string(FileAccess.get_file_as_string(path))


## " (dev game)" / " (undo used)": saves carry the dev-game flag (REQ-DEV-01) and the
## undo count (REQ-SP-05), so Continue and the slot list say so.
func _save_marks(save: Variant) -> String:
	if not save is Dictionary:
		return ""
	var marks: Array = []
	if save.get("dev_game", false):
		marks.append("dev game")
	if int(save.get("undos", 0)) > 0:
		marks.append("undo used")
	return "" if marks.is_empty() else " (%s)" % ", ".join(marks)


# --- save slots (REQ-SP-04) ------------------------------------------------

## The slot list: Save (in a game) or Load (title and menu) per slot. A slot file is
## the save plus its list summary, written by Rust (`slot_json`).
func _show_slots(saving: bool) -> void:
	var box := _modal_box("slots", "Save game" if saving else "Load game")
	var grid := GridContainer.new()
	grid.columns = 3
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 8)
	box.add_child(grid)
	for slot in range(1, SLOT_COUNT + 1):
		var path := SLOT_PATH % slot
		var data: Variant = _read_json(path)
		grid.add_child(_label("Slot %d" % slot, GOLD))
		var info := _label(_slot_text(data), Color.WHITE if data is Dictionary else MUTED, 13)
		info.custom_minimum_size.x = 320
		info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		grid.add_child(info)
		var row := HBoxContainer.new()
		grid.add_child(row)
		if saving:
			row.add_child(_button("Overwrite" if data is Dictionary else "Save", func(): _save_slot(slot)))
		else:
			var load_button := _button("Load", func(): _load_slot(slot))
			load_button.disabled = not data is Dictionary
			row.add_child(load_button)
		if data is Dictionary:
			row.add_child(_button("Delete", func():
				DirAccess.remove_absolute(ProjectSettings.globalize_path(path))
				_show_slots(saving)))
	if saving:
		box.add_child(_label("The autosave keeps running beside these slots.", MUTED, 12))
	box.add_child(_button("Close", func(): _open("slots", false)))
	_open("slots", true)


func _slot_text(data: Variant) -> String:
	if not data is Dictionary:
		return "Empty"
	var round_text := "Game over" if data.get("over", false) else "Round %d" % int(data.get("round", 0))
	return "%s · %s%s\n%s" % [round_text, ", ".join(data.get("players", [])), _save_marks(data),
		str(data.get("saved_at", ""))]


func _save_slot(slot: int) -> void:
	var stamp := Time.get_datetime_string_from_system(false, true).left(16)
	var text: String = session.slot_json(stamp)
	var file := FileAccess.open(SLOT_PATH % slot, FileAccess.WRITE)
	if file == null:
		_show_error("Save failed: %s" % error_string(FileAccess.get_open_error()))
		return
	file.store_string(text)
	file.close()
	_show_slots(true)


func _load_slot(slot: int) -> void:
	var file := FileAccess.open(SLOT_PATH % slot, FileAccess.READ)
	if file == null:
		return
	var result: Variant = JSON.parse_string(session.load(file.get_as_text()))
	if result == null or result.has("error"):
		var box := _modal_box("notice", "Can't load")
		box.add_child(_label("Slot %d could not be loaded:\n%s" % [slot, result.error if result is Dictionary else "unreadable save"]))
		box.add_child(_button("OK", func(): _open("notice", false)))
		_open("notice", true)
		return
	_resume(result, "[b]Loaded slot %d[/b]" % slot)


## Player undo (REQ-SP-05): reloads the game without the last own placement.
func _undo_last() -> void:
	if not running or resolver.playing:
		return
	var result: Variant = JSON.parse_string(session.undo_last())
	if not result is Dictionary or result.has("error"):
		_show_error(result.error if result is Dictionary else "undo failed")
		return
	_resume(result, "[b]Undid your last placement[/b]")


func _continue_game() -> void:
	var file := FileAccess.open(AUTOSAVE_PATH, FileAccess.READ)
	if file == null:
		continue_button.disabled = true
		return
	var result: Variant = JSON.parse_string(session.load(file.get_as_text()))
	if result == null or result.has("error"):
		var message: String = result.error if result is Dictionary else "unreadable save"
		var box := _modal_box("notice", "Can't continue")
		box.add_child(_label("The autosave could not be loaded:\n%s" % message))
		box.add_child(_button("OK", func(): _open("notice", false)))
		_open("notice", true)
		return
	_resume(result, "[b]Game resumed[/b]")


## Loads pasted replay text (REQ-DEV-03); it replaces the current game and its autosave.
func _load_replay(text: String) -> void:
	var result: Variant = JSON.parse_string(session.load(text))
	if result == null or result.has("error"):
		dev_panel.show_replay_error(result.error if result is Dictionary else "not a replay")
		return
	_resume(result, "[b]Replay loaded[/b]")
	_show_dev_panel(true)


## A dev undo (REQ-DEV-05) reloads the cut game like a save; the autosave follows.
func _on_undone(text: String) -> void:
	var result: Variant = JSON.parse_string(text)
	if not result is Dictionary or result.has("error"):
		_show_error(result.error if result is Dictionary else "undo failed")
		return
	_resume(result, "[b]Undone to step %d[/b]" % _step_count())
	_show_dev_panel(true)


func _step_count() -> int:
	var history: Variant = JSON.parse_string(session.history_json())
	return history.steps.size() if history is Dictionary else 0


func _resume(result: Dictionary, last_line: String) -> void:
	_begin(result)
	for summary in result.get("summaries", []):
		summaries[int(summary.round)] = summary
	for line in result.get("log", []):
		_log(str(line))
		_maybe_summary_link(str(line))
	_log(last_line)
	save_due = true
	# Saved mid-resolution: the game resumes after it, so show what happened.
	var all: Array = result.get("summaries", [])
	if not all.is_empty() and settings.unseen_summary == _summary_key(result.view, int(all[-1].round)):
		_show_summary(all[-1], false)


func _build_menu() -> void:
	var box := _modal_box("menu", "Menu")
	for entry in [["Resume", func(): _open("menu", false)],
			["Save game", func(): _show_slots(true)],
			["Load game", func(): _show_slots(false)],
			["New game", func(): _ask_abandon(_show_new_game)],
			["Settings", func(): _show_settings()],
			["Codex", func(): _open_codex("")],
			["Exit to title", func(): _exit_to_title()]]:
		var b := _button(entry[0], entry[1])
		b.custom_minimum_size = Vector2(240, 38)
		box.add_child(b)


func _toggle_menu() -> void:
	if not running:
		return
	_open("menu", not _is_open("menu"))


func _ask_abandon(then: Callable) -> void:
	_open("menu", false)
	if not running or snap.get("actor", "") == "none":
		then.call()
		return
	var box := _modal_box("abandon", "Start a new game?")
	box.add_child(_label("Your game is autosaved, but a new game replaces that save."))
	var row := HBoxContainer.new()
	box.add_child(row)
	row.add_child(_button("New game", func():
		_open("abandon", false)
		then.call()))
	row.add_child(_button("Keep playing", func(): _open("abandon", false)))
	_open("abandon", true)


func _exit_to_title() -> void:
	resolver.cancel()
	skip_button.visible = false
	for name in modals:
		_open(name, false)
	_show_title()


func _build_settings() -> void:
	var box := _modal_box("settings", "Settings")
	var grid := GridContainer.new()
	grid.columns = 2
	grid.add_theme_constant_override("h_separation", 12)
	grid.add_theme_constant_override("v_separation", 8)
	box.add_child(grid)
	grid.add_child(_label("Animation speed"))
	var speed := _option_button(SPEEDS, settings.speed)
	speed.item_selected.connect(func(i):
		settings.speed = i
		settings.save())
	grid.add_child(speed)
	grid.add_child(_label("Battle scenes"))
	var scenes := _option_button(BATTLE_SCENES, settings.battle_scenes)
	scenes.tooltip_text = "Which battles play a short battle scene during resolution"
	scenes.item_selected.connect(func(i):
		settings.battle_scenes = i
		settings.save())
	grid.add_child(scenes)
	grid.add_child(_label("Confirm mode"))
	var confirm_mode := _option_button(CONFIRM_MODES, settings.confirm_mode)
	confirm_mode.tooltip_text = "Board actions (placing, card targets) always show a preview first.\nThis decides whether buttons like Pass also ask."
	confirm_mode.item_selected.connect(func(i):
		settings.confirm_mode = i
		settings.save())
	grid.add_child(confirm_mode)
	var hints := CheckBox.new()
	hints.text = "Show Codex hints: (i) marks on the board open the Codex"
	hints.button_pressed = settings.codex_hints
	hints.toggled.connect(func(on):
		settings.codex_hints = on
		settings.save()
		board.set_hints(on))
	box.add_child(hints)
	var dev := CheckBox.new()
	dev.text = "Dev mode: Dev menu (F9) with cheats, board editor and replays"
	dev.tooltip_text = "A game where dev tools are used is flagged as a dev game"
	dev.button_pressed = settings.dev_mode
	dev.toggled.connect(func(on):
		settings.dev_mode = on
		settings.save()
		dev_button.visible = on
		if not on:
			_show_dev_panel(false))
	box.add_child(dev)
	var reset_row := HBoxContainer.new()
	box.add_child(reset_row)
	var reset_label := _label("")
	reset_row.add_child(_button("Reset \"Don't show again\"", func():
		settings.reset_popups()
		reset_label.text = "All popups will show again.", "Shows the bluff warning and step popups again"))
	reset_row.add_child(reset_label)
	box.add_child(_button("Close", func(): _open("settings", false)))


func _show_settings() -> void:
	_build_settings()
	_open("settings", true)


# --- new game --------------------------------------------------------------

func _build_new_game() -> void:
	var box := _modal_box("new_game", "New game")
	var grid := GridContainer.new()
	grid.columns = 3
	grid.add_theme_constant_override("h_separation", 10)
	box.add_child(grid)
	grid.add_child(_label("Players"))
	ng_players = _option_button(["2", "3", "4", "5"], 2)
	ng_players.item_selected.connect(func(_i): _update_seat_rows())
	grid.add_child(ng_players)
	grid.add_child(Control.new())
	grid.add_child(_label("Your clan"))
	ng_clan = _option_button(["Random"] + CLAN_NAMES, 0)
	grid.add_child(ng_clan)
	grid.add_child(_button("Clans in the Codex", func(): _open_codex("home")))
	for seat in range(1, 5):
		var label := _label("AI %d" % seat)
		var clan := _option_button(["Random"] + CLAN_NAMES, 0)
		var level := _option_button(LEVELS, 1)
		level.set_item_disabled(2, true)
		level.tooltip_text = "Easy allows undo of your last placement. Hard arrives after the first playtests."
		grid.add_child(label)
		grid.add_child(clan)
		grid.add_child(level)
		ng_rows.append({"label": label, "clan": clan, "level": level})
	grid.add_child(_label("Seed"))
	ng_seed = LineEdit.new()
	ng_seed.placeholder_text = "random"
	ng_seed.custom_minimum_size.x = 140
	grid.add_child(ng_seed)
	grid.add_child(Control.new())
	grid.add_child(_label("Speed"))
	ng_speed = _option_button(SPEEDS, settings.speed)
	grid.add_child(ng_speed)
	grid.add_child(Control.new())
	box.add_child(_label("You are seat 1; turn order follows the seats. Clans are unique.", MUTED))
	ng_error = _label("", Color("#ff7070"))
	box.add_child(ng_error)
	var buttons := HBoxContainer.new()
	box.add_child(buttons)
	buttons.add_child(_button("Start game", _start_game))
	buttons.add_child(_button("Back", func():
		_open("new_game", false)
		if not running:
			_show_title()))
	_update_seat_rows()


func _update_seat_rows() -> void:
	var players := ng_players.selected + 2
	for i in ng_rows.size():
		for key in ["label", "clan", "level"]:
			ng_rows[i][key].visible = i < players - 1


func _show_new_game() -> void:
	ng_error.text = ""
	ng_speed.select(settings.speed)
	_open("title", false)
	_open("new_game", true)


func _start_game() -> void:
	var seats := [{"clan": _clan_choice(ng_clan), "level": ""}]
	for i in ng_players.selected + 1:
		var row: Dictionary = ng_rows[i]
		seats.append({"clan": _clan_choice(row.clan), "level": row.level.get_item_text(row.level.selected)})
	var setup := {"seats": seats, "seed": ng_seed.text, "fallback_seed": randi()}
	var result: Variant = JSON.parse_string(session.start(JSON.stringify(setup)))
	if result == null or result.has("error"):
		ng_error.text = "Can't start: %s" % (result.error if result else "bad reply")
		return
	settings.speed = ng_speed.selected
	settings.save()
	_begin(result)
	_log("New game, seed %s" % result.view.seed)
	save_due = true


## Shows a started or resumed game.
func _begin(result: Dictionary) -> void:
	resolver.cancel()
	skip_button.visible = false
	# A load or dev undo can land mid-animation: drop what the old game was showing.
	if reveal_tween != null and reveal_tween.is_valid():
		reveal_tween.kill()
	reveal_layer.visible = false
	for child in card_layer.get_children():
		child.queue_free()
	dev_panel.reveal_on = false
	summaries.clear()
	summary_live = false
	for name in modals:
		_open(name, false)
	log_lines.clear()
	queue.clear()
	pending = null
	last_actor = ""
	wait = 0.0
	last_step = ""
	error_label.text = ""
	var colors: Array = []
	var names: Array = []
	for p in result.view.players:
		colors.append(Palette.clan_color(p.clan))
		names.append(p.clan)
	board.setup(board_data, colors, names)
	running = true
	_apply_snapshot(result)


func _clan_choice(button: OptionButton) -> String:
	return "" if button.selected == 0 else button.get_item_text(button.selected)


# --- game loop -------------------------------------------------------------

func _process(delta: float) -> void:
	_follow_mouse()
	if save_due:
		_autosave()
	if not running:
		return
	var factor: float = SPEED_FACTOR[settings.speed]
	var guard := 0
	while guard < 200:
		guard += 1
		if resolver.playing:
			return
		if wait > 0.0:
			wait -= delta
			return
		if not queue.is_empty():
			wait = _animate(queue.pop_front()) * factor
			delta = 0.0
			continue
		if pending != null:
			_apply_snapshot(pending)
			pending = null
			continue
		break
	board.pick_provinces = dev_panel.wants_province_pick()
	if snap.get("actor", "") != "bot" or _top_modal() != "" or dev_panel.visible:
		return
	if factor == 0.0:
		_run_bots_instantly()
		return
	bot_timer += delta
	var base := 0.5 if snap.view.phase == "Placement" else 0.2
	if bot_timer >= base * factor:
		bot_timer = 0.0
		_handle_result(session.step())


## Instant speed: as many bot actions as fit in a few milliseconds, so a frame never stalls.
func _run_bots_instantly() -> void:
	var deadline := Time.get_ticks_usec() + 8000
	while snap.get("actor", "") == "bot" and Time.get_ticks_usec() < deadline and not resolver.playing:
		_handle_result(session.step())
		while not queue.is_empty() and not resolver.playing:
			_animate(queue.pop_front())
		if pending != null and queue.is_empty() and not resolver.playing:
			_apply_snapshot(pending)
			pending = null


func _handle_result(result_text: String) -> void:
	var result: Variant = JSON.parse_string(result_text)
	if result == null:
		_show_error("bad reply from engine")
		return
	if result.has("error"):
		_show_error(result.error)
		return
	if result.has("idle"):
		_apply_snapshot(JSON.parse_string(session.snapshot()))
		return
	save_due = true
	var events: Array = result.get("events", [])
	if events.any(func(e): return e.kind == "resolution"):
		queue.append_array(events)
		pending = result
		_clear_choice()
		_show_prompt("Resolution: tokens are revealed and battles fought...")
		_show_resolving()
		for b in _hand_buttons():
			b.disabled = true
	else:
		_apply_snapshot(result)
		queue.append_array(events)


## While resolution plays, nobody is acting: the turn strip shows that instead of the
## last placer (M6 rough edge).
func _show_resolving() -> void:
	phase_label.text = "Resolution"
	board.set_threats([])
	_clear(threats_box)
	for row in leaderboard_box.get_children():
		var row_style: StyleBox = row.get_theme_stylebox("panel")
		if row_style is StyleBoxFlat:
			var plain := (row_style as StyleBoxFlat).duplicate()
			plain.set_border_width_all(0)
			row.add_theme_stylebox_override("panel", plain)
	for chip in turn_strip.get_children():
		var style: StyleBox = chip.get_theme_stylebox("panel")
		if style is StyleBoxFlat:
			var flat := (style as StyleBoxFlat).duplicate()
			flat.set_border_width_all(0)
			chip.add_theme_stylebox_override("panel", flat)


func _show_error(message: String) -> void:
	error_label.text = message
	_log("[color=#ff7070]Error: %s[/color]" % message)


func _act(index: int) -> void:
	if index < 0 or not _can_act():
		return
	_clear_choice()
	_handle_result(session.act(index))


func _can_act() -> bool:
	return queue.is_empty() and pending == null and snap.get("actor", "") == "human"


func _apply_snapshot(s: Dictionary) -> void:
	snap = s
	board.set_view(s.view)
	_clear_choice()
	_refresh()


func _log(line: String) -> void:
	log_lines.append(_link(line))
	if log_lines.size() > 600:
		log_lines.pop_front()
	_render_log()


func _render_log() -> void:
	if log_text == null:
		return
	var lines := log_lines
	if not settings.log_expanded:
		lines = log_lines.slice(maxi(0, log_lines.size() - LOG_COLLAPSED_LINES))
	log_text.text = "\n".join(lines)
	_place_log()


func _toggle_log() -> void:
	settings.log_expanded = not settings.log_expanded
	settings.save()
	_layout_log()


## Plays one event; returns how long to wait before the next (at normal speed).
## A round's resolution is one record that the resolution player takes over.
func _animate(event: Dictionary) -> float:
	var text: String = event.get("text", "")
	var province := int(event.get("province", -1))
	var factor: float = SPEED_FACTOR[settings.speed]
	match event.kind:
		"resolution":
			_start_resolution(event)
			return 0.0
		"remove":
			_log(text)
			if event.has("reveal") and factor > 0.0:
				var total := _show_reveal(event, province)
				_knock_after(event.stacks, total * factor)
				return total + 0.7
			board.remove_stacks(event.stacks)
			if province >= 0:
				board.focus(province, Color("#ff9040"), 0.5)
			return 0.35
		"province":
			_log(text)
			if province >= 0:
				board.focus(province, Color("#ffffff"), 0.4)
			return 0.15
		"round":
			_log("[b]%s[/b]" % text)
			_show_banner("Round %d" % int(event.round))
			return 0.9
		"game_over":
			_log("[b]%s[/b]" % text)
			return 0.6
		"peek":
			_log(text)
			var key: String = event.get("stack", "")
			# Only the scouting player's event carries the face (REQ-ANIM-03, -07).
			if event.has("reveal") and factor > 0.0:
				board.fx.add({"type": "lens", "key": key, "dur": 0.9 * factor})
				return _show_reveal(event, province)
			if factor > 0.0 and key != "":
				board.fx.add({"type": "eye", "key": key, "dur": 0.8 * factor})
			if province >= 0:
				board.focus(province, Color("#7fb4e0"), 0.6)
			return 0.4
		"placed":
			_log(text)
			_animate_placed(event, factor)
			return 0.1
		"card_played":
			_log(text)
			if factor <= 0.0 or not event.has("card"):
				return 0.0
			return _show_card_play(event, factor)
		_:
			_log(text)
			return 0.0


## REQ-ANIM-01: a placed token drops onto its spot; a blessing gets a water drop and
## holy light on the stack it joins (REQ-ANIM-02).
func _animate_placed(event: Dictionary, factor: float) -> void:
	var key: String = event.get("stack", "")
	var s := board.stack_data(key)
	if factor <= 0.0 or s.is_empty():
		return
	if event.get("blessing", false):
		board.fx.add({"type": "aura", "key": key, "dur": 1.0 * factor})
		return
	var face: String = s.get("face", "")
	var kind: String = s.get("kind", "")
	if face == "" and s.get("peeked", "") != "":
		kind = s.get("peeked_kind", "")
	board.fx.add({
		"type": "drop", "key": key, "seat": int(s.owner), "kind": kind, "label": face,
		"known": face != "", "hide": [key], "dur": 0.32 * factor,
	})


## REQ-ANIM-08: a played region card appears face down, flips, then flies toward
## what it changed while the camera zooms there (provinces and tokens), or the clans'
## leaderboard rows pulse for cards that only change a hand. The engine's record says
## what the card touched. Returns the time the next event waits, at normal speed.
func _show_card_play(event: Dictionary, factor: float) -> float:
	var f := maxf(factor, 0.3)
	var focus: Dictionary = event.get("focus", {})
	var provinces: Array = focus.get("provinces", [])
	var keys: Array = focus.get("stacks", [])
	var seats: Array = focus.get("seats", [])
	if card_camera.is_empty():
		card_camera = board.camera_state()
	card_generation += 1
	var middle := board.global_position + board.size / 2
	var target := middle
	if not provinces.is_empty():
		target = board.province_screen_pos(int(provinces[0]))
	elif not keys.is_empty() and board.stack_pos(keys[0]) != Vector2.INF:
		target = board.stack_pos(keys[0])
	var seat := int(event.get("seat", -1))
	var caption: String = "%s plays" % snap.view.players[seat].name if seat >= 0 else ""
	card_layer.play(_region_card_data(event.card), caption, middle, target, factor,
		func(): _focus_card_effect(provinces, keys, seats, f))
	var total := CardPlayOverlay.DURATION + 0.7
	_restore_card_camera_after((total + 1.4) * f, card_generation)
	return total


func _focus_card_effect(provinces: Array, keys: Array, seats: Array, f: float) -> void:
	if not provinces.is_empty() or not keys.is_empty():
		board.follow(provinces, keys)
		board.highlight_clan(provinces, keys, GOLD)
	var rows := leaderboard_box.get_children()
	var order: Array = snap.view.get("leaderboard", [])
	for seat in seats:
		var index := order.find(int(seat))
		if index < 0 or index >= rows.size():
			continue
		var row: Control = rows[index]
		var pulse := row.create_tween()
		for i in 3:
			pulse.tween_property(row, "modulate", Color(1.6, 1.5, 1.0), 0.18 * f)
			pulse.tween_property(row, "modulate", Color.WHITE, 0.18 * f)


## One camera restore after a run of card plays; a newer card play takes over.
func _restore_card_camera_after(delay: float, generation: int) -> void:
	await get_tree().create_timer(delay).timeout
	if generation != card_generation or card_camera.is_empty():
		return
	board.highlight_clan([], [], Color.WHITE)
	if resolver.playing:
		card_camera = []
		return
	board.restore_camera(card_camera)
	card_camera = []


## REQ-ANIM-03: after the mystic / first-player reveal, the token is knocked off.
func _knock_after(keys: Array, delay: float) -> void:
	await get_tree().create_timer(delay).timeout
	var dir := 1.0
	for key in keys:
		var s := board.stack_data(key)
		var at := board.stack_pos(key)
		if s.is_empty() or at == Vector2.INF:
			continue
		var face: String = s.get("face", "")
		board.fx.add({
			"type": "knock", "at": board.to_board(at), "seat": int(s.owner), "kind": s.get("kind", ""),
			"label": face, "known": face != "", "dir": dir, "dur": 0.8 * maxf(SPEED_FACTOR[settings.speed], 0.3),
		})
		dir = -dir
	board.remove_stacks(keys)


# --- resolution (REQ-ANIM-02..06) -------------------------------------------

func _build_resolution() -> void:
	battle_scene = BattleScene.new()
	overlay_layer.add_child(battle_scene)
	resolver = ResolutionPlayer.new()
	resolver.board = board
	resolver.scene = battle_scene
	resolver.log_line = _log_beat
	resolver.show_summary = _show_summary
	add_child(resolver)
	skip_button = _button("Skip to results >>", func():
		skip_button.visible = false
		resolver.skip_to_summary(), "Skip the rest of this round's animations")
	skip_button.visible = false
	board.add_child(skip_button)
	var place := func():
		skip_button.position = Vector2(8, board.size.y - skip_button.size.y - 8)
	board.resized.connect(place)
	skip_button.resized.connect(place)


func _start_resolution(event: Dictionary) -> void:
	var factor: float = SPEED_FACTOR[settings.speed]
	var final_view: Dictionary = pending.view if pending != null else snap.view
	# A game saved now resumes after this resolution; Continue then shows its summary.
	settings.unseen_summary = _summary_key(snap.view, int(event.round))
	settings.save()
	reveal_layer.visible = false
	skip_button.visible = factor > 0.0
	summaries[int(event.round)] = event.get("summary", {})
	resolver.play(event, snap.view, final_view, factor, settings.battle_scenes)


func _summary_key(view: Dictionary, round: int) -> String:
	return "%s:%d" % [str(view.seed), round]


func _log_beat(line: String, kind: String) -> void:
	match kind:
		"reveal":
			_log("[b]%s[/b]" % line)
		"end":
			_log("[b]%s[/b]" % line)
			_maybe_summary_link(line)
		"raid":
			_log("[color=#d79cff]%s[/color]" % line)
		"peace":
			_log("[color=#8fe3b0]%s[/color]" % line)
		"battle":
			_log("[color=#ffd27a]%s[/color]" % line if line.begins_with("Battle at") else line)
		_:
			_log(line)


## REQ-ANIM-06: the round's raids, peace, claims, battles and standings. `live` = the
## resolution waits on it: only Continue closes it then.
func _show_summary(summary: Dictionary, live := true, docked := false) -> void:
	skip_button.visible = false
	var sort := summary_view.sort_by if is_instance_valid(summary_view) and summary_shown == summary else ""
	summary_live = live
	summary_shown = summary
	summary_docked = docked
	var round := int(summary.get("round", 0))
	var box := _modal_box("summary", "Round %d results" % round)
	var scroll := ScrollContainer.new()
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var width := _summary_dock_width() if docked else minf(760.0, size.x - 80.0)
	scroll.custom_minimum_size = Vector2(width, minf(460.0, size.y - 160.0))
	box.add_child(scroll)
	summary_view = SummaryView.new()
	summary_view.make_rich = _rich
	summary_view.link = _link
	summary_view.players = snap.view.players
	summary_view.width = width
	summary_view.sort_by = sort
	summary_view.show_summary(summary)
	scroll.add_child(summary_view)
	var row := HBoxContainer.new()
	row.alignment = BoxContainer.ALIGNMENT_END
	row.add_theme_constant_override("separation", 8)
	box.add_child(row)
	if docked:
		row.add_child(_button("Back to the middle", func(): _show_summary(summary_shown, summary_live, false), "Move the results back to the middle of the screen"))
	row.add_child(_button("Continue" if live else "Close", _close_summary))
	if live:
		_show_prompt("Round %d resolved. [url=summary/%d]Show the results[/url] and press Continue to go on." % [round, round])
	_place_summary(docked)
	_open("summary", true)


func _summary_dock_width() -> float:
	return clampf(size.x * 0.42, 400.0, 560.0)


## Docked: the summary sits at the right edge and the map shows through on the left.
func _place_summary(docked: bool) -> void:
	var center: Control = modals.summary.get_parent()
	var dim: ColorRect = center.get_parent()
	dim.color = Color(0, 0, 0, 0.0 if docked else 0.3)
	center.anchor_left = 1.0 - (_summary_dock_width() + 40.0) / size.x if docked else 0.0
	center.offset_left = 0.0
	if docked:
		_fit_dock.call_deferred()


## The docked panel's real width is known after layout; keep it fully on screen.
func _fit_dock() -> void:
	if not summary_docked:
		return
	var center: Control = modals.summary.get_parent()
	var panel_width: float = modals.summary.get_combined_minimum_size().x
	center.anchor_left = clampf(1.0 - (panel_width + 16.0) / size.x, 0.0, 1.0)


## A province link in the summary: move the summary aside and show the province in the
## part of the map left uncovered.
func _summary_show_provinces(provinces: Array) -> void:
	if not summary_docked:
		_show_summary(summary_shown, summary_live, true)
	board.highlight_for(provinces, 1.6)
	_navigate_beside_summary.call_deferred(provinces)


func _navigate_beside_summary(provinces: Array) -> void:
	var free: float = size.x * modals.summary.get_parent().anchor_left - board.global_position.x
	board.navigate_into(provinces, Rect2(Vector2.ZERO, Vector2(minf(board.size.x, free), board.size.y)))


func _close_summary() -> void:
	_open("summary", false)
	hover_panel.visible = false
	if not summary_live:
		return
	summary_live = false
	settings.unseen_summary = ""
	settings.save()
	resolver.finish()


## Opens a past round's summary (from the log or the prompt).
func _reopen_summary(round: int) -> void:
	if not summaries.has(round):
		return
	if _is_open("summary"):
		return
	_show_summary(summaries[round], resolver.playing)


## After "Round N ends" in the log: a link that reopens that round's summary.
func _maybe_summary_link(line: String) -> void:
	var words := line.split(" ")
	if words.size() < 3 or words[0] != "Round" or not words[1].is_valid_int() or words[2] != "ends":
		return
	var round := int(words[1])
	if not summaries.has(round):
		return
	log_lines.append("[url=summary/%d]%s Round %d results[/url]" % [round, Art.icon_bb("scroll"), round])
	_render_log()


## Hovering a province name in the summary shows its panel above the summary, with
## the state the map now shows.
func _summary_hover(page: String, on: bool) -> void:
	var provinces := _link_provinces(page) if page.begins_with("province/") else []
	if not on or provinces.is_empty():
		hover_panel.visible = false
		return
	move_child(overlay_layer, -1)
	_show_hover("province", str(provinces[0]), true)


## "Your turn" band across the middle of the screen (REQ-TURN-01). It ignores the
## mouse and fades out on its own.
func _build_turn_band() -> void:
	turn_band = PanelContainer.new()
	var style := _style(Color(0.08, 0.07, 0.05, 0.82), 10)
	style.border_color = Color(GOLD, 0.8)
	style.border_width_top = 2
	style.border_width_bottom = 2
	turn_band.add_theme_stylebox_override("panel", style)
	turn_band.mouse_filter = Control.MOUSE_FILTER_IGNORE
	turn_band.visible = false
	var label := Art.heading("Your turn", 4)
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.mouse_filter = Control.MOUSE_FILTER_IGNORE
	turn_band.add_child(label)
	overlay_layer.add_child(turn_band)


func _show_turn_band() -> void:
	turn_band.visible = true
	turn_band.size = Vector2(size.x, 0)
	turn_band.reset_size()
	turn_band.size.x = size.x
	turn_band.position = Vector2(0, board.global_position.y + board.size.y / 2 - turn_band.size.y / 2)
	turn_band.modulate.a = 0.0
	var hold := 0.8 * maxf(SPEED_FACTOR[settings.speed], 0.5)
	var tween := turn_band.create_tween()
	tween.tween_property(turn_band, "modulate:a", 1.0, 0.15)
	tween.tween_interval(hold)
	tween.tween_property(turn_band, "modulate:a", 0.0, 0.35)
	tween.tween_callback(func(): turn_band.visible = false)


## The band shows when the human must act after someone else did (not for the
## objective choice, which opens its own cards).
func _maybe_turn_band(choices: Dictionary) -> void:
	var actor: String = snap.actor
	var now_mine := actor == "human" and last_actor != "human"
	last_actor = actor
	if now_mine and not _is_open("step") and choices.kind in ["setup_control", "placement", "region_cards", "return_token"]:
		_show_turn_band()


func _show_banner(text: String) -> void:
	banner.text = text
	banner.reset_size()
	banner.position = board.global_position + board.size / 2 - banner.size / 2
	var tween := create_tween()
	banner.modulate.a = 1.0
	tween.tween_interval(0.6 * maxf(SPEED_FACTOR[settings.speed], 0.3))
	tween.tween_property(banner, "modulate:a", 0.0, 0.4)


## Scout / mystic reveal with suspense (REQ-ANIM-07): the camera closes in on the
## token, a large token shows its back, flips to its unit sprite and value; a bluff
## gets "It was a Bluff!" with the bluff figure laughing. Returns its length at normal
## speed (the caller scales the wait; the tweens here use the same factor).
func _show_reveal(event: Dictionary, province: int) -> float:
	var reveal: Dictionary = event.reveal
	var is_bluff: bool = reveal.bluff
	var factor: float = SPEED_FACTOR[settings.speed]
	var camera := board.camera_state()
	if event.get("stack", "") != "" and event.kind == "peek":
		board.navigate_to_keys([event.stack])
	elif province >= 0:
		board.navigate_to_provinces([province])
	if reveal_tween != null and reveal_tween.is_valid():
		reveal_tween.kill()
	_clear(reveal_layer)
	reveal_layer.visible = true
	var panel := PanelContainer.new()
	panel.add_theme_stylebox_override("panel", Art.panel_style(14))
	panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	reveal_layer.add_child(panel)
	var box := VBoxContainer.new()
	box.alignment = BoxContainer.ALIGNMENT_CENTER
	box.add_theme_constant_override("separation", 8)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	panel.add_child(box)
	var owner := int(reveal.owner)
	var owner_clan: String = snap.view.players[owner].clan if owner >= 0 else ""
	var source: String = event.get("source", reveal.get("source", "Reveal"))
	var who: String = snap.view.players[int(event.seat)].name if event.has("seat") else ""
	var by := " by %s" % who if who != "" else ""
	var caption := _label("%s%s on a %s token" % [source, by, owner_clan], MUTED, 14)
	caption.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(caption)
	var coin_row := CenterContainer.new()
	coin_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	box.add_child(coin_row)
	var coin := Control.new()
	coin.custom_minimum_size = Vector2(112, 112)
	coin.mouse_filter = Control.MOUSE_FILTER_IGNORE
	coin_row.add_child(coin)
	var disc := TextureRect.new()
	disc.texture = Art.tex("tokens/disc")
	disc.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	disc.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	disc.set_anchors_preset(Control.PRESET_FULL_RECT)
	disc.modulate = Palette.clan_color(owner_clan).darkened(0.3)
	coin.add_child(disc)
	var face := TextureRect.new()
	face.texture = Art.clan_icon(owner_clan, true)
	face.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	face.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	face.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	face.set_anchors_preset(Control.PRESET_FULL_RECT)
	face.offset_left = 28
	face.offset_top = 28
	face.offset_right = -28
	face.offset_bottom = -28
	coin.add_child(face)
	var value := _label("", Color.WHITE, 26)
	value.add_theme_color_override("font_outline_color", Color.BLACK)
	value.add_theme_constant_override("outline_size", 6)
	value.position = Vector2(78, 70)
	coin.add_child(value)
	var result := Art.heading(" ", 2, Color.WHITE)
	result.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(result)
	var laugh_row := HBoxContainer.new()
	laugh_row.alignment = BoxContainer.ALIGNMENT_CENTER
	laugh_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	laugh_row.add_theme_constant_override("separation", 10)
	laugh_row.visible = false
	var laugh := Art.sprite(Art.tex("tokens/bluff_laugh"), 4.0)
	laugh_row.add_child(laugh)
	var ha := Art.heading("It was a\nBluff!", 3)
	laugh_row.add_child(ha)
	if is_bluff:
		box.add_child(laugh_row)
	# Left of the token (the camera centers it), growing with its content so the
	# bluff row fits; anchors keep it placed while the containers settle.
	var middle := board.global_position + board.size / 2
	panel.anchor_left = (middle.x - 40) / size.x
	panel.anchor_right = panel.anchor_left
	panel.anchor_top = middle.y / size.y
	panel.anchor_bottom = panel.anchor_top
	panel.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	panel.grow_vertical = Control.GROW_DIRECTION_BOTH
	coin.pivot_offset = Vector2(56, 56)
	laugh.pivot_offset = laugh.custom_minimum_size / 2
	var f := maxf(factor, 0.3)
	var tween := reveal_layer.create_tween()
	reveal_tween = tween
	panel.modulate.a = 0.0
	tween.tween_interval(0.3 * f)
	tween.tween_property(panel, "modulate:a", 1.0, 0.2 * f)
	tween.tween_interval(0.5 * f)
	tween.tween_property(coin, "scale:x", 0.0, 0.16 * f).set_trans(Tween.TRANS_SINE)
	tween.tween_callback(func():
		disc.modulate = Palette.clan_color(owner_clan)
		face.texture = Art.unit(reveal.kind)
		face.offset_left = 20
		face.offset_top = 16
		face.offset_right = -20
		face.offset_bottom = -24
		value.text = str(int(reveal.strength)) if reveal.has_strength else ""
		result.text = reveal.face_long)
	tween.tween_property(coin, "scale:x", 1.0, 0.16 * f).set_trans(Tween.TRANS_SINE)
	var total := 0.3 + 0.2 + 0.5 + 0.32 + 1.0 + 0.25
	if is_bluff:
		tween.tween_callback(func():
			laugh_row.visible = true
			laugh.scale = Vector2(0.4, 0.4))
		tween.tween_property(laugh, "scale", Vector2.ONE, 0.15 * f).set_trans(Tween.TRANS_BACK).set_ease(Tween.EASE_OUT)
		for i in 4:
			tween.tween_property(laugh, "rotation", 0.18 if i % 2 == 0 else -0.18, 0.12 * f)
		tween.tween_property(laugh, "rotation", 0.0, 0.1 * f)
		total += 0.15 + 0.58
	tween.tween_interval(1.0 * f)
	tween.tween_property(panel, "modulate:a", 0.0, 0.25 * f)
	tween.tween_callback(func():
		reveal_layer.visible = false
		board.restore_camera(camera))
	return total


func _clamp_to_screen(pos: Vector2, box: Vector2) -> Vector2:
	return Vector2(clampf(pos.x, 4, size.x - box.x - 4), clampf(pos.y, 4, size.y - box.y - 4))


# --- panels ----------------------------------------------------------------

func _refresh() -> void:
	var view: Dictionary = snap.view
	var choices: Dictionary = snap.choices
	phase_label.text = view.phase
	_refresh_round(view)
	_refresh_turn_strip(view)
	_show_prompt(choices.prompt)
	_refresh_leaderboard(view)
	_refresh_threats(view)
	_refresh_hand(view, choices)
	_refresh_hand_cards(view, choices)
	_refresh_actions(choices)
	_refresh_tray(view)
	if choices.kind == "objective" and snap.actor == "human":
		_show_objectives(choices.objectives)
	else:
		_open("objective", false)
	_set_idle_targets()
	if hover_panel.visible and not hover_pinned:
		_show_hover(hovered_kind, hovered_key)
	if view.result != null:
		_show_end(view)
	elif snap.actor == "human":
		_maybe_step_popover(view, choices)
	_maybe_turn_band(choices)
	dev_flag.visible = view.get("dev_game", false)
	undo_flag.visible = int(snap.get("undo", {}).get("used", 0)) > 0
	dev_panel.refresh(view)


func _show_prompt(text: String) -> void:
	prompt_text.text = _link(text)


func _refresh_round(view: Dictionary) -> void:
	_clear(round_box)
	var current := int(view.round)
	for r in range(1, 6):
		var pip := _label(str(r), Color.WHITE if r == current else MUTED, 12)
		pip.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		pip.custom_minimum_size = Vector2(20, 20)
		var color := Color("#6b5a20") if r < current else (Color("#c89b2c") if r == current else Color("#3a3f45"))
		pip.add_theme_stylebox_override("normal", _style(color, 1, 4))
		pip.tooltip_text = "Round %d of 5" % r + (" (now)" if r == current else "")
		pip.mouse_filter = Control.MOUSE_FILTER_STOP
		round_box.add_child(pip)


## Turn order from the first player (REQ-UX-07): star = first player, bright border =
## acting now.
func _refresh_turn_strip(view: Dictionary) -> void:
	_clear(turn_strip)
	var players: Array = view.players
	var n := players.size()
	var first := int(view.first_player)
	for i in n:
		var p: Dictionary = players[(first + i) % n]
		var chip := PanelContainer.new()
		var style := _style(Palette.clan_color(p.clan).darkened(0.45), 3, 4)
		if p.to_act:
			style.border_color = Color.WHITE
			style.set_border_width_all(2)
		chip.add_theme_stylebox_override("panel", style)
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 3)
		chip.add_child(row)
		if p.first:
			var star := StarMark.new()
			star.custom_minimum_size = Vector2(14, 14)
			star.tooltip_text = "First Player"
			row.add_child(star)
		row.add_child(Art.sprite(Art.clan_icon(p.clan, true)))
		var name: String = p.name
		var label := _label(name, Palette.clan_text(p.clan), 12)
		if p.out:
			label.modulate.a = 0.5
		row.add_child(label)
		var tip := "%s%s" % [p.clan, " (you)" if p.human else ""]
		if p.first:
			tip += "\nFirst player this round"
		if p.to_act:
			tip += "\nActing now"
		if p.ronin:
			tip += "\nRonin this round"
		if p.out:
			tip += "\nNo placements left this round"
		chip.tooltip_text = tip + "\nClick: see details"
		var seat := int(p.seat)
		_hook_clan_hover(chip, seat)
		chip.gui_input.connect(func(event):
			if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
				_show_clan_details(seat))
		turn_strip.add_child(chip)


## Leaderboard (REQ-LB-01, REQ-LB-02): one row per player, sorted in Rust by visible
## honor then provinces. Columns: clan, first-player card, provinces, regions, honor.
## My row also hints what my secret objective would add; opponents' stay hidden.
## Hovering a row lights the clan's provinces and tokens (REQ-HOV-02); the (i) button
## opens its public details (REQ-CLAN-01).
func _refresh_leaderboard(view: Dictionary) -> void:
	_clear(leaderboard_box)
	for seat in view.leaderboard:
		var p: Dictionary = view.players[int(seat)]
		var row := PanelContainer.new()
		var style := _style(Color(Palette.clan_color(p.clan), 0.18) if p.human else Color(1, 1, 1, 0.04), 4, 3)
		if p.to_act:
			style.border_color = Color(1, 1, 1, 0.7)
			style.set_border_width_all(1)
		row.add_theme_stylebox_override("panel", style)
		row.mouse_filter = Control.MOUSE_FILTER_STOP
		row.tooltip_text = "%s%s\nHover: light its provinces and tokens. (i): details." % [
			p.clan, " (you)" if p.human else " · %s AI" % p.level]
		_hook_clan_hover(row, int(seat))
		leaderboard_box.add_child(row)
		var line := HBoxContainer.new()
		line.add_theme_constant_override("separation", 3)
		row.add_child(line)
		line.add_child(Art.sprite(Art.clan_icon(p.clan, true), 1.0, p.clan))
		var name := _label(p.name, Palette.clan_text(p.clan), 13)
		name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		name.clip_text = true
		line.add_child(name)
		var first := Art.sprite(Art.icon("first_player"), 1.0, "First Player")
		first.modulate.a = 1.0 if p.first else 0.0
		first.mouse_filter = Control.MOUSE_FILTER_PASS if p.first else Control.MOUSE_FILTER_IGNORE
		line.add_child(first)
		line.add_child(_stat("province", int(p.provinces), "Provinces controlled", 16))
		line.add_child(_stat("region", int(p.regions), "Regions controlled: +5 honor each (Blight doesn't count)", 10))
		var honor := _stat("honor", int(p.honor), "Visible honor", 22)
		(honor.get_child(1) as Label).add_theme_color_override("font_color", GOLD)
		line.add_child(honor)
		var info := IconButton.make("info", Color("#7fb4e0"), "See details: public info about %s" % p.clan, 20)
		info.pressed.connect(func(): _show_clan_details(int(seat)))
		line.add_child(info)
		if p.human and view.objective != null:
			var hint := _label("+%d if objective met%s" % [int(view.objective.honor), " (met now)" if view.objective.met else ""], MUTED, 11)
			hint.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
			var box := VBoxContainer.new()
			box.add_theme_constant_override("separation", 0)
			row.remove_child(line)
			box.add_child(line)
			box.add_child(hint)
			row.add_child(box)
	var note := _label("Visible honor; secret objectives score at the end.", Color("#7d868e"), 10)
	note.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	leaderboard_box.add_child(note)


## Icon + number with a tooltip on the pair (REQ-HOV-03).
func _stat(icon: String, value: int, tip: String, width: int) -> HBoxContainer:
	var box := HBoxContainer.new()
	box.add_theme_constant_override("separation", 1)
	box.tooltip_text = tip
	box.mouse_filter = Control.MOUSE_FILTER_PASS
	box.add_child(Art.sprite(Art.icon(icon)))
	var number := _label(str(value), Color.WHITE, 13)
	number.custom_minimum_size.x = width
	box.add_child(number)
	return box


## Hovering a clan (leaderboard row, turn chip) lights its provinces and tokens on the
## map (REQ-HOV-02). Leaving to a child of the same control keeps the light on.
func _hook_clan_hover(control: Control, seat: int) -> void:
	control.mouse_entered.connect(func(): _highlight_clan(seat))
	control.mouse_exited.connect(func():
		if not control.get_global_rect().has_point(control.get_global_mouse_position()):
			board.highlight_clan([], [], Color.WHITE))


func _highlight_clan(seat: int) -> void:
	if not running or snap.is_empty():
		return
	var provinces: Array = []
	var view: Dictionary = snap.view
	for i in view.provinces.size():
		if int(view.provinces[i].controller) == seat:
			provinces.append(i)
	var keys: Array = []
	for s in board.stacks:
		if int(s.owner) == seat:
			keys.append(s.key)
	board.highlight_clan(provinces, keys, Palette.clan_text(view.players[seat].clan))


## A clan's public details (REQ-CLAN-01): cards still held, regions and provinces,
## honor, ability, clan token and the tokens not seen yet. Nothing hidden: the data
## comes from the human's PlayerView only.
func _show_clan_details(seat: int) -> void:
	if not running or snap.is_empty():
		return
	var view: Dictionary = snap.view
	var p: Dictionary = view.players[seat]
	var d: Dictionary = p.details
	var box := _modal_box("clan", "")
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 8)
	head.add_child(Art.sprite(Art.clan_icon(p.clan, true), 3.0, p.clan))
	var title := _label("%s%s" % [p.clan, " (you)" if p.human else " · %s AI" % p.level], Palette.clan_text(p.clan), 22)
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(title)
	var honor := _stat("honor", int(p.honor), "Visible honor", 28)
	(honor.get_child(1) as Label).add_theme_font_size_override("font_size", 20)
	(honor.get_child(1) as Label).add_theme_color_override("font_color", GOLD)
	head.add_child(honor)
	box.add_child(head)
	var text := _rich(true, 13)
	text.custom_minimum_size.x = minf(560, size.x - 80)
	# Names are linked (with their icons) only in the prose parts; the count lines
	# carry their own icons, so they skip linkify to avoid doubled icons.
	var linked := []
	if d.theme != "":
		linked.append("[i]%s[/i]" % d.theme)
	var regions := []
	for r in d.regions:
		regions.append(r.name)
	linked.append("[b]Regions held:[/b] %s" % (", ".join(regions) if not regions.is_empty() else "none"))
	var ability: Variant = d.ability
	if ability != null:
		linked.append("\n[b]Clan ability: %s[/b]%s" % [ability.name, "  [color=#9aa4ad](Passive)[/color]" if ability.passive else ""])
		linked.append(ability.text)
		linked.append("[color=#9aa4ad]When: %s · Used this round: %s[/color]" % [ability.when, "yes" if p.ability_used else "no"])
	var plain := []
	plain.append("%s %d provinces · %s %d regions · %s %d honor visible" % [
		Art.icon_bb("province"), int(p.provinces), Art.icon_bb("region"), int(p.regions),
		Art.icon_bb("honor"), int(p.honor)])
	plain.append("[b]Cards held:[/b] %s Scouts %d   %s Mystic %d   %s Region cards %d (face down)" % [
		Art.icon_bb("scout"), int(p.scouts), Art.icon_bb("mystic"), int(p.mystics),
		Art.icon_bb("card"), int(p.cards)])
	if p.holds_first_card:
		plain.append("%s First Player card: %s" % [Art.icon_bb("first_player"),
			"used this round" if view.first_player_card.used else "ready this round"])
	plain.append("[b]Clan token:[/b] %s" % d.clan_token)
	var unseen := []
	var unseen_total := 0
	for u in d.unseen:
		unseen.append("%s %s ×%d" % [Art.unit_bb(u.kind), u.face, int(u.count)])
		unseen_total += int(u.count)
	var tokens := []
	if p.human:
		tokens.append("[b]Your pool (%d):[/b]" % unseen_total)
	else:
		tokens.append("[b]Not seen yet (%d):[/b] hand %d + pool %d + face-down on the board" % [
			unseen_total, int(p.hand), int(p.pool)])
	tokens.append("   ".join(unseen) if not unseen.is_empty() else "none")
	tokens.append("[b]Discard pile (%d, public):[/b] %s" % [p.discard.size(), ", ".join(p.discard) if not p.discard.is_empty() else "empty"])
	text.text = "\n".join(plain) + "\n" + _link("\n".join(linked)) + "\n\n" + "\n".join(tokens)
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size = Vector2(text.custom_minimum_size.x + 16, minf(420, size.y - 170))
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(text)
	box.add_child(scroll)
	var row := HBoxContainer.new()
	row.add_child(_button("Codex page", func():
		_open("clan", false)
		_open_codex(p.page)))
	row.add_child(_button("Close", func(): _open("clan", false)))
	box.add_child(row)
	_open("clan", true)


## Threat warnings (REQ-THR-01, 02): my provinces with face-down enemy tokens that
## could attack them. Red = no defender of mine inside yet, yellow = defended. The
## buttons only move the camera; they never pick or place anything.
func _refresh_threats(view: Dictionary) -> void:
	_clear(threats_box)
	var threats: Array = view.threats if view.phase == "Placement" else []
	board.set_threats(threats)
	if threats.is_empty():
		return
	var head := HBoxContainer.new()
	head.add_child(Art.sprite(Art.icon("warning")))
	head.add_child(_label("Possible attacks (%d)" % threats.size(), Color("#ffb070"), 13))
	threats_box.add_child(head)
	for t in threats:
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 4)
		var dot := ColorRect.new()
		dot.color = Board.THREAT_DEFENDED if t.defended else Board.THREAT_OPEN
		dot.custom_minimum_size = Vector2(8, 8)
		dot.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(dot)
		var text := _rich(true, 12)
		text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		text.text = _link("%s: %d token%s%s" % [t.name, t.keys.size(), "" if t.keys.size() == 1 else "s",
			"" if t.defended else ", no defender"])
		row.add_child(text)
		var province := int(t.province)
		var keys: Array = t.keys
		var show := _button("Show", func():
			board.highlight_for([province], 1.6)
			board.navigate_to_keys(keys + ["p%d" % province]), "Pan to the tokens (may be bluffs)")
		show.add_theme_font_size_override("font_size", 11)
		row.add_child(show)
		threats_box.add_child(row)
	threats_box.add_child(HSeparator.new())


func _refresh_hand(view: Dictionary, choices: Dictionary) -> void:
	_clear(hand_box)
	var returns := {}
	for r in choices.returns:
		returns[str(int(r.token))] = r
	for token in view.hand:
		var id := str(int(token.token))
		var b := Button.new()
		b.text = token.face.right(1) if token.face.right(1).is_valid_int() else ""
		b.icon = Art.unit(token.kind)
		b.expand_icon = true
		b.add_theme_constant_override("icon_max_width", 32)
		b.add_theme_font_size_override("font_size", 13)
		b.add_theme_color_override("font_outline_color", Color.BLACK)
		b.add_theme_constant_override("outline_size", 4)
		b.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
		b.focus_mode = Control.FOCUS_NONE
		b.custom_minimum_size = Vector2(54, 46)
		b.toggle_mode = true
		b.button_pressed = id == selected_token
		var options: Array = choices.place.get(id, [])
		var fitting := options.filter(func(o): return o.legal).size()
		var tip: String = token.tip
		if choices.kind == "placement":
			tip += "\nSpots now: %d that fit, %d more as a bluff." % [fitting, options.size() - fitting]
			var needs := options.filter(func(o): return o.legal and o.get("needs_shinobi", false)).size()
			if needs > 0:
				tip += "\n%d of the fitting spots need your shinobi inside to trigger (violet)." % needs
		b.tooltip_text = tip
		var style := StyleBoxFlat.new()
		style.bg_color = Palette.clan_color(view.players[int(view.me)].clan).darkened(0.25)
		style.border_color = Art.INK
		style.set_border_width_all(2)
		style.set_corner_radius_all(23)
		style.set_content_margin_all(2)
		b.add_theme_stylebox_override("normal", style)
		b.add_theme_stylebox_override("disabled", style)
		var pressed := style.duplicate()
		pressed.border_color = GOLD
		pressed.set_border_width_all(3)
		b.add_theme_stylebox_override("pressed", pressed)
		b.add_theme_stylebox_override("hover", pressed)
		b.add_theme_stylebox_override("hover_pressed", pressed)
		if choices.kind == "return_token" and snap.actor == "human":
			b.disabled = not returns.has(id)
			b.pressed.connect(func(): _pick_return(returns.get(id, {}), b))
		else:
			b.disabled = options.is_empty()
			b.pressed.connect(func(): _select_token(id))
		if b.disabled:
			b.modulate = Color(1, 1, 1, 0.45)
		hand_box.add_child(_in_hand(b, not b.disabled, false))
	var me: Dictionary = view.players[int(view.me)]
	for face in me.set_aside:
		var l := _label("%s (set aside)" % face, MUTED)
		l.tooltip_text = "Discarded during placement; back in play next round."
		l.mouse_filter = Control.MOUSE_FILTER_STOP
		hand_box.add_child(l)


## Pass, plus any play that has no card in My hand (cards and abilities are played
## from the hand, REQ-HAND-01).
func _refresh_actions(choices: Dictionary) -> void:
	_clear(actions_box)
	var human: bool = snap.actor == "human"
	var in_hand := {}
	for card in choices.hand_cards:
		in_hand[card.label] = true
	for play in choices.plays:
		if in_hand.has(play.label):
			continue
		var b := _button("%s (%d)" % [play.label, play.options.size()], func(): _start_play(play))
		b.tooltip_text = play.text
		b.disabled = not human
		actions_box.add_child(b)
	# After "View board" on the end screen, this brings the results back.
	if snap.view.result != null:
		var results := _button("Game results", func(): _show_end(snap.view), "Show the final scores again")
		results.custom_minimum_size.y = 34
		actions_box.add_child(results)
	if snap.get("undo", {}).get("allowed", false):
		var undo := _button("Undo last placement", _undo_last, "Take back your last placement and the AI moves after it (Ctrl+Z or Cmd+Z). Easy only; the game is marked as undone.")
		undo.custom_minimum_size.y = 34
		actions_box.add_child(undo)
	if int(choices.pass) >= 0:
		var pass_button := _button("Pass", func(): _propose(int(choices.pass), "Pass in this region-card round?", "", false))
		pass_button.custom_minimum_size.y = 34
		actions_box.add_child(pass_button)


## My hand's cards (REQ-HAND-01, 03): one card sprite per card, so two scouts are two
## cards. The clan ability is its own card left of the tokens (REQ-HAND-04). Playable
## ones glow and rise on hover (REQ-GLOW-01, REQ-HAND-02); a click opens the card with
## Use / Cancel, and Use starts target selection.
func _refresh_hand_cards(view: Dictionary, choices: Dictionary) -> void:
	_clear(hand_cards_box)
	_clear(ability_box)
	var me: Dictionary = view.players[int(view.me)]
	for card in choices.hand_cards:
		var play: Dictionary = {}
		for p in choices.plays:
			if p.label == card.label:
				play = p
		if card.kind == "ability":
			ability_box.add_child(_hand_card(card, play, me.clan))
			continue
		for copy in int(card.count):
			hand_cards_box.add_child(_hand_card(card, play, me.clan))


func _hand_card(card: Dictionary, play: Dictionary, clan: String) -> Control:
	var playable: bool = card.playable and snap.actor == "human"
	var passive: bool = card.get("passive", false)
	var b := Button.new()
	b.focus_mode = Control.FOCUS_NONE
	b.custom_minimum_size = Vector2(40, 54)
	b.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	b.icon = _hand_card_icon(card, clan)
	b.expand_icon = true
	b.add_theme_constant_override("icon_max_width", 24)
	b.icon_alignment = HORIZONTAL_ALIGNMENT_CENTER
	b.vertical_icon_alignment = VERTICAL_ALIGNMENT_CENTER
	if card.kind == "ability":
		b.custom_minimum_size = Vector2(48, 54)
		b.vertical_icon_alignment = VERTICAL_ALIGNMENT_TOP
		b.text = "Passive" if passive else ("Ready" if card.status != "Used this round" else "Used")
		b.add_theme_font_size_override("font_size", 10)
		b.add_theme_color_override("font_color", Color.WHITE)
		b.add_theme_color_override("font_outline_color", Color.BLACK)
		b.add_theme_constant_override("outline_size", 3)
	var style := Art.nine("frames/card_%s" % _hand_card_frame(card.kind), 6, 3)
	if not playable and not passive:
		style.modulate_color = Color(0.55, 0.55, 0.58)
	for state in ["normal", "hover", "pressed", "disabled", "hover_pressed"]:
		b.add_theme_stylebox_override(state, style)
	var hover := style.duplicate()
	hover.modulate_color = Color(1.25, 1.2, 0.9) if playable else style.modulate_color.lightened(0.15)
	b.add_theme_stylebox_override("hover", hover)
	if passive:
		b.tooltip_text = "%s (Passive)\n%s\nClick for the full text." % [card.label, card.get("summary", "")]
	elif card.kind == "ability":
		b.tooltip_text = "%s\n%s\n%s" % [card.label, card.get("summary", ""), card.status]
	else:
		b.tooltip_text = "%s\n%s" % [card.label, card.status]
	b.gui_input.connect(func(event):
		if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_RIGHT:
			_show_hand_card(card, play))
	b.pressed.connect(func(): _show_hand_card(card, play))
	return _in_hand(b, playable or passive, playable)


## Holds a hand token or card so it can rise on hover, like drawing it from the hand
## (REQ-HAND-02), with a pulsing glow behind playable ones (REQ-GLOW-01). The glow
## pulses through a tween on its alpha, which does not redraw anything else.
func _in_hand(item: Control, can_raise: bool, glowing: bool) -> Control:
	var holder := Control.new()
	holder.custom_minimum_size = item.custom_minimum_size + Vector2(0, 6)
	holder.mouse_filter = Control.MOUSE_FILTER_IGNORE
	if glowing:
		var glow := Panel.new()
		var style := StyleBoxFlat.new()
		style.bg_color = Color(1, 0.85, 0.35, 0.25)
		style.set_corner_radius_all(6)
		style.shadow_color = Color(1, 0.82, 0.3, 0.85)
		style.shadow_size = 7
		glow.add_theme_stylebox_override("panel", style)
		glow.mouse_filter = Control.MOUSE_FILTER_IGNORE
		glow.position = Vector2(1, 7)
		glow.size = item.custom_minimum_size - Vector2(2, 2)
		holder.add_child(glow)
		var tween := glow.create_tween().set_loops()
		tween.tween_property(glow, "modulate:a", 0.35, 0.8).set_trans(Tween.TRANS_SINE)
		tween.tween_property(glow, "modulate:a", 1.0, 0.8).set_trans(Tween.TRANS_SINE)
	item.position = Vector2(0, 6)
	holder.add_child(item)
	if can_raise:
		item.mouse_entered.connect(func(): _raise(item, 0.0))
		item.mouse_exited.connect(func(): _raise(item, 6.0))
	return holder


func _raise(item: Control, y: float) -> void:
	var tween := item.create_tween()
	tween.tween_property(item, "position:y", y, 0.09)


func _hand_card_frame(kind: String) -> String:
	return {"region": "region", "ability": "clan", "first_player": "initiative"}.get(kind, "player")


func _hand_card_icon(card: Dictionary, clan: String) -> Texture2D:
	match card.kind:
		"ability":
			return Art.clan_icon(clan)
		"region":
			return Art.icon("card")
		_:
			return Art.icon(card.kind)


## The full card (REQ-HAND-02): Use / Cancel when it can be played now, else Close.
func _show_hand_card(card: Dictionary, play: Dictionary) -> void:
	var view: Dictionary = snap.view
	var data: Dictionary
	match card.kind:
		"ability":
			data = _clan_card_data(view)
		"region":
			data = {"kind": "region", "title": card.label, "text": ""}
			for c in view.my_cards:
				if c.name == card.label:
					data = _region_card_data(c)
		"scout", "mystic":
			data = _player_card_data("card/" + card.kind, int(card.count))
		_:
			data = _player_card_data("card/first-player", 1)
	data.footer = "%s\n[b]%s[/b]" % [data.get("footer", ""), card.status]
	_single_card(data, play if card.playable and snap.actor == "human" else {})


## Bottom tray (REQ-CARD-04): public counts. The per-region card slots sit on the
## board's left edge (REQ-CARD-05).
func _refresh_tray(view: Dictionary) -> void:
	var held := []
	for p in view.players:
		if int(p.cards) > 0:
			held.append("%s %d" % [p.name, int(p.cards)])
	var played := {}
	for play in view.card_plays:
		played[play.card] = int(played.get(play.card, 0)) + 1
	var played_text := []
	for card in played:
		played_text.append(card + (" x%d" % played[card] if played[card] > 1 else ""))
	var on_board: int = view.region_cards.filter(func(m): return m.state == "board").size()
	var lines := [
		"Region cards: %d on the board · held %s" % [on_board, ", ".join(held) if not held.is_empty() else "none"],
		"Played: %s" % (", ".join(played_text) if not played_text.is_empty() else "nothing yet"),
	]
	tray_text.text = _link("\n".join(lines))


# --- prompts (REQ-UX-02) ---------------------------------------------------

func _maybe_step_popover(view: Dictionary, choices: Dictionary) -> void:
	var kind: String = choices.kind
	if choices.help == "" or kind == "wait":
		return
	var step := kind if kind in ["objective", "setup_control"] else "%s:%d" % [kind, int(view.round)]
	if step == last_step:
		return
	last_step = step
	var key := "step:" + kind
	if settings.is_hidden(key):
		return
	var box := _modal_box("step", choices.prompt)
	var text := _rich(true, 15)
	text.custom_minimum_size.x = 440
	text.text = _link(choices.help)
	box.add_child(text)
	var row := HBoxContainer.new()
	box.add_child(row)
	var never := CheckBox.new()
	never.text = "Don't show this again"
	never.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(never)
	var ok := _button("OK", func():
		if never.button_pressed:
			settings.hide_popup(key)
		_open("step", false))
	ok.custom_minimum_size.x = 90
	row.add_child(ok)
	_open("step", true)


# --- choosing and confirming (REQ-UX-03) -----------------------------------

## Targets shown while nothing is selected (setup control provinces).
func _set_idle_targets() -> void:
	if snap.is_empty():
		return
	if snap.choices.kind == "setup_control" and snap.actor == "human":
		var t := {}
		for p in snap.choices.provinces:
			t[p.key] = "province"
		board.set_targets(t)
	else:
		board.set_targets({})


func _clear_choice() -> void:
	selected_token = ""
	active_play = {}
	pick_options = {}
	_clear_commit()
	_set_idle_targets()
	if not snap.is_empty():
		_show_prompt(snap.choices.prompt)
	for b in _hand_buttons():
		b.button_pressed = false


## The token buttons in the hand (each sits in a holder that lets it rise on hover).
func _hand_buttons() -> Array:
	var buttons: Array = []
	for holder in hand_box.get_children():
		for child in holder.get_children():
			if child is Button:
				buttons.append(child)
	return buttons


func _clear_commit() -> void:
	commit = {}
	confirm_bar.visible = false
	board.set_preview({})
	board.set_picked({})


## Shows the confirm bar for `action`. Board actions always ask; button actions ask
## unless the player chose "Confirm board actions only".
func _propose(action: int, text: String, key: String, board_action := true) -> void:
	if not _can_act():
		return
	if not board_action and settings.confirm_mode == Settings.CONFIRM_BOARD_ONLY:
		_act(action)
		return
	commit = {"action": action, "text": text, "key": key}
	hover_panel.visible = false
	confirm_label.text = text
	if key != "":
		_show_prompt("Check the preview, then confirm (Enter). Click another highlighted spot to move it; Esc or right-click cancels.")
	else:
		_show_prompt("Confirm with the check mark (Enter), or cancel with the cross (Esc).")
	confirm_bar.visible = true
	confirm_bar.reset_size()
	_place_confirm_bar(key)


## Beside the previewed spot, or top-centre for button actions.
func _place_confirm_bar(key: String) -> void:
	var at: Vector2
	if key != "":
		at = board.key_screen_pos(key) + Vector2(board.token_radius() * 2.0, -confirm_bar.size.y / 2)
		if at.x + confirm_bar.size.x > board.size.x - 6:
			at.x = board.key_screen_pos(key).x - board.token_radius() * 2.0 - confirm_bar.size.x
	else:
		at = Vector2((board.size.x - confirm_bar.size.x) / 2, 12)
	confirm_bar.position = Vector2(clampf(at.x, 6, board.size.x - confirm_bar.size.x - 6),
		clampf(at.y, 6, board.size.y - confirm_bar.size.y - 6))


func _confirm() -> void:
	if commit.is_empty():
		return
	_act(int(commit.action))


## Esc / right-click / the cross: drop the preview first, then the selection.
func _cancel() -> void:
	if not commit.is_empty():
		_clear_commit()
		if not pick_options.is_empty() or selected_token != "":
			_show_prompt(_selection_prompt())
		elif not active_play.is_empty():
			active_play = {}
			_set_idle_targets()
			_show_prompt(snap.choices.prompt)
		return
	_clear_choice()


func _selection_prompt() -> String:
	if selected_token != "":
		if _hand_token(selected_token).get("kind", "") == "raid":
			return "Click a highlighted spot (green fits, violet needs your shinobi inside to trigger, amber is a bluff). Right-click or Esc to cancel."
		return "Click a highlighted spot (green fits, amber is a bluff). Right-click or Esc to cancel."
	if not active_play.is_empty():
		return "%s: click a highlighted target. Right-click or Esc to cancel." % active_play.label
	return snap.choices.prompt


func _on_missed() -> void:
	if selected_token != "" or not pick_options.is_empty() or snap.choices.kind == "setup_control":
		_show_prompt("[color=#ff9b70]Not a highlighted spot.[/color] " + _selection_prompt())


func _select_token(id: String) -> void:
	if not _can_act():
		return
	if selected_token == id:
		_clear_choice()
		return
	_clear_choice()
	selected_token = id
	var t := {}
	var needs := {}
	for option in snap.choices.place.get(id, []):
		t[option.key] = bool(option.legal)
		if option.get("needs_shinobi", false):
			needs[option.key] = true
	board.set_targets(t, needs, snap.view.get("special_spots", []))
	_show_prompt(_selection_prompt())
	var buttons := _hand_buttons()
	for b in buttons:
		b.button_pressed = false
	var index := 0
	for token in snap.view.hand:
		if str(int(token.token)) == id and index < buttons.size():
			buttons[index].button_pressed = true
		index += 1


func _hand_token(id: String) -> Dictionary:
	for token in snap.view.hand:
		if str(int(token.token)) == id:
			return token
	return {}


func _on_board_key(key: String) -> void:
	if not _can_act():
		return
	var choices: Dictionary = snap.choices
	if choices.kind == "setup_control" and selected_token == "" and pick_options.is_empty():
		for p in choices.provinces:
			if p.key == key:
				board.set_preview({"key": key, "control": true, "seat": int(snap.view.me), "legal": true})
				_propose(int(p.action), "Place a control token in %s?" % p.name, key)
		return
	if not pick_options.is_empty():
		var option: Variant = pick_options.get(key)
		if option != null:
			_preview_play(active_play, option)
		return
	if selected_token != "":
		for option in choices.place.get(selected_token, []):
			if option.key == key:
				if not option.legal and not settings.is_hidden("bluff_warning"):
					_warn_bluff(option)
				elif option.legal and option.get("needs_shinobi", false) and not settings.is_hidden("raid_shinobi_warning"):
					_warn_raid(option)
				else:
					_preview_place(option)
				return


func _preview_place(option: Dictionary) -> void:
	var token := _hand_token(selected_token)
	board.set_preview({"key": option.key, "label": token.get("face", ""), "seat": int(snap.view.me),
		"legal": bool(option.legal)})
	var text := "Place %s %s?" % [token.get("face_long", "token"), option.get("where", "")]
	if not option.legal:
		text += " (bluff: discarded at reveal)"
	elif option.get("needs_shinobi", false):
		text += " (needs your shinobi there)"
	_propose(int(option.action), text, option.key)


func _warn_bluff(option: Dictionary) -> void:
	var token := _hand_token(selected_token)
	var box := _modal_box("warning", "This token can't legally go there")
	var text := _rich(true, 14)
	text.custom_minimum_size.x = 420
	text.text = _link("%s %s is the wrong type for that spot. At reveal it is shown and discarded, like a bluff.\n\nPlace it there anyway?" % [token.get("face_long", "This token"), option.get("where", "")])
	box.add_child(text)
	var never := CheckBox.new()
	never.text = "Don't show this again"
	box.add_child(never)
	var row := HBoxContainer.new()
	box.add_child(row)
	row.add_child(_button("OK", func():
		if never.button_pressed:
			settings.hide_popup("bluff_warning")
		_open("warning", false)
		_preview_place(option)))
	row.add_child(_button("Cancel", func(): _open("warning", false)))
	_open("warning", true)


## A raid with no province of yours next to it only triggers if you also have a
## shinobi inside by reveal (REQ-RAD-01); say so before it is placed.
func _warn_raid(option: Dictionary) -> void:
	var box := _modal_box("warning", "This raid needs a shinobi")
	var text := _rich(true, 14)
	text.custom_minimum_size.x = 420
	text.text = _link("A raid %s only scorches the province if, at reveal, you control a province next to it (not at peace) or have a shinobi of yours inside it. Right now you have neither, so without a shinobi there it fizzles.\n\nPlace it anyway?" % option.get("where", "there"))
	box.add_child(text)
	var never := CheckBox.new()
	never.text = "Don't show this again"
	box.add_child(never)
	var row := HBoxContainer.new()
	box.add_child(row)
	row.add_child(_button("OK", func():
		if never.button_pressed:
			settings.hide_popup("raid_shinobi_warning")
		_open("warning", false)
		_preview_place(option)))
	row.add_child(_button("Cancel", func(): _open("warning", false)))
	_open("warning", true)


func _pick_return(option: Dictionary, button: Button) -> void:
	if option.is_empty():
		return
	for b in _hand_buttons():
		b.button_pressed = b == button
	_propose(int(option.action), "Coiled Mind: return %s to your pool?" % option.label, "")


func _start_play(play: Dictionary) -> void:
	if not _can_act():
		return
	_clear_choice()
	active_play = play
	var keys := {}
	var board_pick := true
	for option in play.options:
		if option["keys"].size() != 1 or keys.has(option["keys"][0]):
			board_pick = false
			break
		keys[option["keys"][0]] = option
	if play.options.size() == 1 and play.options[0]["keys"].is_empty():
		_preview_play(play, play.options[0])
	elif board_pick:
		pick_options = keys
		var t := {}
		for key in keys:
			t[key] = "pick"
		board.set_targets(t)
		_show_prompt(_selection_prompt())
	else:
		_show_options(play)


## Marks the chosen target(s) on the board and asks for Confirm.
func _preview_play(play: Dictionary, option: Dictionary) -> void:
	var picked := {}
	var keys: Array = option["keys"]
	for i in keys.size():
		picked[keys[i]] = play.label if i == 0 else ""
	board.set_picked(picked)
	var target: String = option.label
	var text: String = play.label if target == "" or target == "Play" else "%s: %s" % [play.label, target]
	_propose(int(option.action), text + "?", keys[0] if not keys.is_empty() else "")


func _show_options(play: Dictionary) -> void:
	var box := _modal_box("options", play.label)
	var text := _rich(true, 13)
	text.custom_minimum_size.x = 440
	text.text = _link(play.text)
	box.add_child(text)
	box.add_child(_label("Pick one; you confirm on the board next.", MUTED, 12))
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size = Vector2(440, mini(play.options.size() * 36 + 8, int(size.y * 0.5)))
	box.add_child(scroll)
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(list)
	for option in play.options:
		var b := _button(option.label, func():
			_open("options", false)
			_preview_play(play, option))
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		var option_keys: Array = option["keys"]
		b.mouse_entered.connect(func():
			var p := {}
			for k in option_keys:
				p[k] = ""
			board.set_picked(p))
		list.add_child(b)
	box.add_child(_button("Cancel", func():
		_open("options", false)
		_clear_choice()))
	_open("options", true)


func _show_objectives(objectives: Array) -> void:
	if _is_open("objective"):
		return
	var box := _modal_box("objective", "Choose your secret objective")
	box.add_child(_label("Click a card, then Confirm. Only you will know which one you kept.", MUTED))
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 16)
	box.add_child(row)
	var confirm := _button("Confirm", func(): pass)
	confirm.disabled = true
	var chosen := {"action": -1}
	var cards := []
	for o in objectives:
		var card := CardView.make({
			"kind": "objective", "title": o.name,
			"values": [{"icon": "honor", "text": int(o.honor)}],
			"art": {"sprite": Art.icon("scroll")},
			"type_line": "Secret objective",
			"text": _link(o.text),
			"footer": "[url=%s]Codex page[/url]" % o.page,
		}, minf(220.0, (size.y - 200.0) / 1.4))
		card.selectable = true
		card.link_clicked.connect(_on_link)
		cards.append(card)
		card.chosen.connect(func():
			for c in cards:
				c.selected = c == card
			chosen.action = int(o.action)
			confirm.disabled = false)
		row.add_child(card)
	confirm.pressed.connect(func(): _act(int(chosen.action)))
	confirm.custom_minimum_size = Vector2(160, 36)
	box.add_child(confirm)
	_open("objective", true)


# --- cards (REQ-CARD-01, 02) and the info panels (REQ-INF-01, 02) ------------

func _objective_card_data(view: Dictionary) -> Dictionary:
	var o: Variant = view.get("objective")
	if o == null:
		return {"kind": "objective", "title": "No objective yet", "type_line": "Secret objective",
			"text": "You choose it at the start of the game.", "art": {"sprite": Art.icon("scroll")}}
	var status := "[color=#2f8f50][b]Met now[/b][/color]" if o.met else "[b]Not met yet[/b]"
	return {
		"kind": "objective", "title": o.name,
		"values": [{"icon": "honor", "text": int(o.honor)}],
		"art": {"sprite": Art.icon("scroll")},
		"type_line": "Secret objective",
		"text": _link(o.text),
		"progress": {"current": o.current, "target": o.target, "met": o.met},
		"footer": "%s: %s\nChecked at game end." % [status, o.progress],
	}


func _clan_card_data(view: Dictionary) -> Dictionary:
	var a: Variant = view.get("ability")
	if a == null:
		return {"kind": "clan", "title": "Clan", "text": ""}
	var color := Color("#2f8f50") if a.status != "Used this round" else Color("#a04040")
	return {
		"kind": "clan", "color": Palette.clan_color(a.clan),
		"title": a.name,
		"art": {"sprite": Art.clan_icon(a.clan)},
		"type_line": _link("%s clan ability · %s · clan token %s" % [a.clan, a.theme, a.token]),
		"text": _link(a.text),
		"footer": "[b]When:[/b] %s\n[color=#%s][b]%s[/b][/color]" % [a.when, color.to_html(false), a.status],
	}


func _region_card_data(card: Dictionary) -> Dictionary:
	var region_id := ""
	for r in board_data.regions:
		if r.name == card.region:
			region_id = r.id
	return {
		"kind": "blight" if card.when.begins_with("Start") else "region",
		"title": card.name,
		"art": {"background": "regions/" + region_id} if region_id != "" else {},
		"type_line": _link("Region card · %s" % card.region),
		"text": _link(card.text),
		"footer": "[b]Play:[/b] %s" % card.when,
	}


func _player_card_data(page: String, count: int) -> Dictionary:
	var p: Dictionary = codex_panel.pages.get(page, {})
	var text := ""
	for line in p.get("body", "").split("\n"):
		if line.strip_edges() != "" and not line.begins_with("{art:"):
			text = line
			break
	var icon_name: String = {"card/scout": "scout", "card/mystic": "mystic"}.get(page, "first_player")
	return {"kind": "player", "title": p.get("title", page), "type_line": "Player card · you hold %d" % count,
		"art": {"sprite": Art.icon(icon_name)},
		"text": text, "footer": "Play at the start of your placement turn."}


## One card, big. With `play`, Use starts its target selection (REQ-HAND-02).
func _single_card(data: Dictionary, play := {}) -> void:
	var box := _modal_box("card", "")
	var card := CardView.make(data, minf(260.0, (size.y - 130.0) / 1.4))
	card.link_clicked.connect(_on_link)
	card.link_hovered.connect(_on_link_hover)
	box.add_child(card)
	var row := HBoxContainer.new()
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	box.add_child(row)
	if not play.is_empty():
		var use := _button("Use", func():
			_open("card", false)
			_start_play(play), "Pick its target next, then confirm")
		use.custom_minimum_size.x = 90
		row.add_child(use)
		row.add_child(_button("Cancel", func(): _open("card", false)))
	else:
		row.add_child(_button("Close", func(): _open("card", false)))
	_open("card", true)


func _show_objective_card() -> void:
	if running and not snap.is_empty():
		_single_card(_objective_card_data(snap.view))


func _show_clan_card() -> void:
	if running and not snap.is_empty():
		_single_card(_clan_card_data(snap.view))


func _show_my_cards() -> void:
	if not running or snap.is_empty():
		return
	var view: Dictionary = snap.view
	var box := _modal_box("cards", "")
	var tabs := TabContainer.new()
	tabs.custom_minimum_size = Vector2(minf(940, size.x - 60), minf(560, size.y - 110))
	box.add_child(tabs)
	tabs.add_child(_my_cards_tab(view))
	tabs.add_child(_opponents_tab(view))
	box.add_child(_button("Close (Esc)", func(): _open("cards", false)))
	_open("cards", true)


func _my_cards_tab(view: Dictionary) -> Control:
	var scroll := ScrollContainer.new()
	scroll.name = "My cards"
	var box := VBoxContainer.new()
	box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	box.add_theme_constant_override("separation", 10)
	scroll.add_child(box)
	var flow := HFlowContainer.new()
	flow.add_theme_constant_override("h_separation", 10)
	flow.add_theme_constant_override("v_separation", 10)
	box.add_child(flow)
	var width := 170.0
	var datas := [_objective_card_data(view), _clan_card_data(view)]
	for c in view.my_cards:
		datas.append(_region_card_data(c))
	var me: Dictionary = view.players[int(view.me)]
	if int(me.scouts) > 0:
		datas.append(_player_card_data("card/scout", int(me.scouts)))
	if int(me.mystics) > 0:
		datas.append(_player_card_data("card/mystic", int(me.mystics)))
	if me.first and view.first_player_card.in_game:
		var fp := _player_card_data("card/first-player", 1)
		fp.type_line = "First player · %s" % ("used this round" if view.first_player_card.used else "ready")
		datas.append(fp)
	for d in datas:
		var card := CardView.make(d, width)
		card.link_clicked.connect(_on_link)
		card.link_hovered.connect(_on_link_hover)
		flow.add_child(card)
	var tokens := _rich(true, 13)
	tokens.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var hand := []
	for t in view.hand:
		hand.append(t.face_long)
	var pool := []
	var pool_total := 0
	for entry in view.pool:
		pool.append("%s x%d" % [entry.face, int(entry.count)])
		pool_total += int(entry.count)
	var lines := [
		"[b]Hand (%d):[/b] %s" % [hand.size(), ", ".join(hand)],
		"[b]Set aside until next round:[/b] %s" % (", ".join(me.set_aside) if not me.set_aside.is_empty() else "none"),
		"[b]Pool (%d, drawn at random):[/b] %s" % [pool_total, ", ".join(pool)],
		"[b]Discard pile (%d, public):[/b] %s" % [me.discard.size(), ", ".join(me.discard) if not me.discard.is_empty() else "empty"],
		"[b]Scouts:[/b] %d   [b]Mystic:[/b] %d   [b]Next draw up to:[/b] %d tokens" % [int(me.scouts), int(me.mystics), int(me.hand_limit)],
	]
	tokens.text = _link("\n".join(lines))
	box.add_child(tokens)
	return scroll


func _opponents_tab(view: Dictionary) -> Control:
	var scroll := ScrollContainer.new()
	scroll.name = "Opponents"
	var text := _rich(true, 13)
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(text)
	var known := {}
	for k in view.known_objectives:
		known[k.name] = k.objective
	var lines := []
	for p in view.players:
		if p.human:
			continue
		lines.append("[font_size=17][color=#%s][b][url=%s]%s[/url][/b][/color][/font_size]  %s AI%s" % [
			_clan_text(p.clan), p.page, p.clan, p.level, "  [color=#ffd54a]first player[/color]" if p.first else ""])
		lines.append("Visible honor %s · provinces %d · regions %d · control tokens on board %d" % [
			Art.honor_bb(int(p.honor)), int(p.provinces), int(p.regions), int(p.control_tokens)])
		lines.append("Hand %d · pool %d · scouts %d · mystic %d · region cards held %d (which ones is hidden) · played %d" % [
			int(p.hand), int(p.pool), int(p.scouts), int(p.mystics), int(p.cards), int(p.cards_played)])
		lines.append("Discard pile (%d): %s" % [p.discard.size(), ", ".join(p.discard) if not p.discard.is_empty() else "empty"])
		if not p.set_aside.is_empty():
			lines.append("Set aside: %s" % ", ".join(p.set_aside))
		lines.append("Clan ability used this round: %s" % ("yes" if p.ability_used else "no"))
		lines.append("Secret objective: %s\n" % (known[p.clan] if known.has(p.clan) else "hidden"))
	text.text = _link("\n".join(lines))
	return scroll


func _show_tray() -> void:
	if not running or snap.is_empty():
		return
	var view: Dictionary = snap.view
	var box := _modal_box("tray", "Cards still in the game")
	var text := _rich(true, 13)
	text.custom_minimum_size = Vector2(minf(620, size.x - 80), 0)
	var lines := ["[b]Region cards[/b] (one per region; which card is hidden until played)"]
	for m in view.region_cards:
		var card: String = " (%s)" % m.card if m.card != "" else ""
		lines.append("  %s: %s%s" % [m.region, m.text.replace(m.card, "").strip_edges(), card])
	lines.append("\n[b]Held per player[/b]")
	for p in view.players:
		lines.append("  %s: region cards %d, scouts %d, mystic %d" % [p.name, int(p.cards), int(p.scouts), int(p.mystics)])
	lines.append("\n[b]Supply[/b]: scouts %d, mystic %d" % [int(view.scout_supply), int(view.mystic_supply)])
	var fp: Dictionary = view.first_player_card
	if fp.in_game:
		lines.append("[b]First Player[/b] card: %s" % ("used this round" if fp.used else "ready this round"))
	lines.append("[b]Initiative cards[/b]: %d left; revealed %s" % [int(view.initiative.left),
		", ".join(view.initiative.revealed) if not view.initiative.revealed.is_empty() else "none"])
	lines.append("\n[b]Played so far[/b]")
	if view.card_plays.is_empty():
		lines.append("  nothing yet")
	for play in view.card_plays:
		lines.append("  Round %d: %s played %s" % [int(play.round), play.who, play.card])
	text.text = _link("\n".join(lines))
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size = Vector2(text.custom_minimum_size.x + 20, minf(460, size.y - 140))
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.add_child(text)
	box.add_child(scroll)
	box.add_child(_button("Close", func(): _open("tray", false)))
	_open("tray", true)


func _show_end(view: Dictionary) -> void:
	var box := _modal_box("end", "")
	var names := []
	for w in view.result.winners:
		names.append(view.players[int(w)].name)
	box.add_child(Art.heading("Winner: %s" % " and ".join(names), 3))
	var grid := GridContainer.new()
	grid.columns = 8
	grid.add_theme_constant_override("h_separation", 14)
	box.add_child(grid)
	for h in ["Player", "Province honor", "Face-up", "Regions", "Bonus", "Objective", "Obj.", "Total"]:
		grid.add_child(_label(h, MUTED))
	for s in view.result.scores:
		var clan: String = view.players[int(s.seat)].clan
		var who := HBoxContainer.new()
		who.add_child(Art.sprite(Art.clan_icon(clan, true)))
		who.add_child(_label(s.name, Palette.clan_text(clan)))
		grid.add_child(who)
		grid.add_child(_label(str(int(s.flowers))))
		grid.add_child(_label(str(int(s.face_up))))
		grid.add_child(_label("%d (%d)" % [int(s.region_honor), int(s.regions)]))
		grid.add_child(_label(str(int(s.bonus))))
		var objective := _rich(true)
		objective.custom_minimum_size.x = 190
		objective.text = _link(s.objective) + (" (met)" if s.objective_met else " (missed)")
		objective.tooltip_text = s.objective_text
		grid.add_child(objective)
		grid.add_child(_label(str(int(s.objective_honor))))
		var total := HBoxContainer.new()
		total.add_child(Art.sprite(Art.icon("honor")))
		total.add_child(_label(str(int(s.total)), Color.WHITE, 16))
		grid.add_child(total)
	box.add_child(_label("Regions column: honor (regions held). Tie-break: most regions, then most provinces.", MUTED, 11))
	if view.get("dev_game", false):
		var flag := HBoxContainer.new()
		flag.add_child(Art.sprite(Art.icon("dev"), 2.0))
		flag.add_child(_label("Dev game: dev tools were used, so this result doesn't count as a normal game.", Color("#dc505a")))
		box.add_child(flag)
	var undos := int(snap.get("undo", {}).get("used", 0))
	if undos > 0:
		box.add_child(_label("Undo used %d time%s in this game." % [undos, "" if undos == 1 else "s"], Color("#e0b060")))
	var buttons := HBoxContainer.new()
	box.add_child(buttons)
	buttons.add_child(_button("New game", _show_new_game))
	buttons.add_child(_button("View board", func(): _open("end", false), "Look at the final board; \"Game results\" in the side panel reopens this"))
	buttons.add_child(_button("Exit to title", _exit_to_title))
	_open("end", true)


# --- Codex (REQ-WIKI-01, 05) -----------------------------------------------

## Opens the Codex at `page`; "" opens the page for what is under the cursor, or the
## last page read.
func _open_codex(page: String) -> void:
	if page == "":
		if hovered_kind == "province":
			page = board_data.provinces[int(hovered_key)].page
		elif hovered_kind == "region":
			page = board_data.regions[int(hovered_key)].page
		elif codex_panel.current != "":
			page = codex_panel.current
		else:
			page = "home"
	codex_panel.fit(size)
	codex_panel.game_on = running and not snap.is_empty()
	codex_panel.game_clans = []
	if codex_panel.game_on:
		for p in snap.view.players:
			codex_panel.game_clans.append(p.clan)
	codex_panel.open(page)
	_open("codex", true)


## "Show on map" from a region or province page (REQ-WIKI-07).
func _codex_show_on_map(page: String) -> void:
	var provinces := _link_provinces(page)
	if provinces.is_empty() or not running:
		return
	for name in modals:
		if name != "objective":
			_open(name, false)
	board.highlight_for(provinces, 2.5)
	board.navigate_to_provinces(provinces)


func _codex_clan_details(clan: String) -> void:
	if not running or snap.is_empty():
		return
	for p in snap.view.players:
		if p.clan == clan:
			_open("codex", false)
			_show_clan_details(int(p.seat))
			return


# --- hover panel (REQ-UX-05) -----------------------------------------------

func _on_hover(kind: String, key: String) -> void:
	# A region-card slot lights its region on the map (REQ-CARD-05).
	if kind == "region":
		board.highlight(_link_provinces(board_data.regions[int(key)].page))
	elif hovered_kind == "region":
		board.highlight([])
	hovered_kind = kind
	hovered_key = key
	if hover_pinned:
		return
	_show_hover(kind, key)


func _on_long_press(kind: String, key: String) -> void:
	hover_pinned = kind != ""
	_show_hover(kind, key)


func _show_hover(kind: String, key: String, over_modal := false) -> void:
	# The confirm bar matters more than the hover panel while a preview is up.
	if snap.is_empty() or kind == "" or (_top_modal() != "" and not over_modal) or not commit.is_empty():
		hover_panel.visible = false
		return
	var text := ""
	match kind:
		"province":
			text = _province_info(int(key))
		"stack":
			for s in board.stacks:
				if s.key == key:
					text = _stack_info(s)
		"special_spot":
			for mark in board.special_spots:
				if mark.key == key:
					text = "%s %s" % [Art.icon_bb(Art.SPECIAL_ICON.get(mark.special, "warning")), mark.text]
		"region":
			var m: Dictionary = snap.view.region_cards[int(key)]
			text = "%s [b]Region card[/b]: %s\n[color=#9aa4ad]Click for the region's Codex page.[/color]" % [
				Art.img(Art.region_icon_path(board_data.regions[int(key)].id)), m.text]
	if text == "":
		hover_panel.visible = false
		return
	var province := int(key) if kind == "province" else -1
	hover_banner.get_parent().visible = province >= 0 or kind == "region"
	hover_honor.visible = province >= 0
	hover_defense.visible = province >= 0
	if province >= 0:
		var info: Dictionary = board_data.provinces[province]
		hover_banner.texture = Art.region_banner(board_data.regions[int(info.region)].id)
		hover_title.text = info.name
		_set_banner_value(hover_honor, int(info.flowers))
		_set_banner_value(hover_defense, int(board.province_state(province).get("defense_total", 0)))
	elif kind == "region":
		hover_banner.texture = Art.region_banner(board_data.regions[int(key)].id)
		hover_title.text = board_data.regions[int(key)].name
	hover_text.text = text
	hover_panel.visible = true
	hover_panel.reset_size()
	_follow_mouse()


func _follow_mouse() -> void:
	if hover_panel == null or not hover_panel.visible or hover_pinned:
		return
	var mouse := get_global_mouse_position()
	var box := hover_panel.size
	var pos := mouse + Vector2(18, 18)
	if pos.x + box.x > size.x - 4:
		pos.x = mouse.x - box.x - 14
	if pos.y + box.y > size.y - 4:
		pos.y = mouse.y - box.y - 14
	hover_panel.position = _clamp_to_screen(pos, box)


## Body of the province panel (REQ-HOV-01): region, "Controlled by", "Status" when a
## special token lies there, then "Attributes" (REQ-TERM-01). Honor and defense are on
## the banner.
func _province_info(index: int) -> String:
	var view: Dictionary = snap.view
	var info: Dictionary = board_data.provinces[index]
	# What the map shows: during a resolution that is already the province's new state.
	var state: Dictionary = board.province_state(index)
	var region: Dictionary = board_data.regions[int(info.region)]
	var lines := ["%s %s region" % [Art.icon_bb("region"), region.name]]
	var controller := int(state.controller)
	if controller >= 0:
		var p: Dictionary = view.players[controller]
		lines.append("Controlled by: %s[color=#%s]%s[/color]" % [Art.clan_bb(p.clan), _clan_text(p.clan), p.name])
	else:
		lines.append("Controlled by: nobody")
	if state.special != "":
		lines.append("Status: %s [b]%s[/b]" % [Art.icon_bb(Art.SPECIAL_ICON.get(state.special, "warning")), state.special])
	var attributes: String = info.attributes
	if info.capital_of != "":
		attributes = "%s %s" % [Art.icon_bb("capital"), attributes]
	lines.append("Attributes: %s" % attributes)
	var marker: Dictionary = view.region_cards[int(info.region)]
	lines.append("[color=#c8ccd0]Region card: %s[/color]" % marker.text)
	var names := []
	for n in info.neighbors:
		names.append(board_data.provinces[int(n)].name)
	lines.append("[color=#9aa4ad]Borders: %s[/color]" % _link(", ".join(names)))
	lines.append("[color=#6d767e]F1: Codex page[/color]")
	return "\n".join(lines)


func _stack_info(s: Dictionary) -> String:
	var owner: Dictionary = snap.view.players[int(s.owner)]
	var face: String = s.get("face_long", "")
	if face == "" and s.get("face", "") != "":
		face = s.face
	var text := "%s[b]%s token[/b]" % [Art.clan_bb(owner.clan), "Your" if owner.human else owner.clan]
	if face != "":
		text += ": " + face
	elif s.get("peeked", "") != "":
		text += ": scouted, " + s.peeked
	else:
		text += ": face-down"
	if not s.get("blessings", []).is_empty():
		text += "\nBlessings: " + ", ".join(s.blessings)
	return text


# --- keys ------------------------------------------------------------------

func _input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed and hover_pinned:
		hover_pinned = false
		hover_panel.visible = false
	if not (event is InputEventKey and event.pressed and not event.echo):
		return
	match event.keycode:
		KEY_ESCAPE:
			get_viewport().set_input_as_handled()
			_escape()
		KEY_F9:
			if settings.dev_mode and running and _top_modal() == "":
				get_viewport().set_input_as_handled()
				_toggle_dev_panel()
		KEY_F1:
			get_viewport().set_input_as_handled()
			if _is_open("codex"):
				_open("codex", false)
			else:
				_open_codex("")
		KEY_ENTER, KEY_KP_ENTER:
			if _top_modal() == "" and not commit.is_empty():
				get_viewport().set_input_as_handled()
				_confirm()


func _unhandled_key_input(event: InputEvent) -> void:
	if not (event is InputEventKey and event.pressed and not event.echo) or not running:
		return
	if _top_modal() not in ["", "cards", "card"]:
		return
	match event.keycode:
		KEY_C:
			if _is_open("cards"):
				_open("cards", false)
			else:
				_show_my_cards()
		KEY_O:
			_show_objective_card()
		KEY_K:
			_show_clan_card()
		KEY_L:
			_toggle_log()
		KEY_F:
			board.fit_board()
		KEY_Z:
			# Ctrl or Cmd: the web build on a Mac reports Ctrl as plain Ctrl, not "command".
			if event.ctrl_pressed or event.meta_pressed:
				_undo_last()


## Esc closes the top popup, else drops the preview or selection, else opens the menu.
func _escape() -> void:
	if battle_scene.visible:
		battle_scene.stop()
		return
	var top := _top_modal()
	if top == "summary" and not summary_live:
		_close_summary()
		return
	if top in ["title", "new_game", "end", "summary"]:
		return
	if top == "objective":
		return
	if top != "":
		_open(top, false)
		if top == "options":
			_clear_choice()
		return
	if not commit.is_empty() or selected_token != "" or not active_play.is_empty():
		_cancel()
		return
	_toggle_menu()


## Gold star used for the first-player marker in the turn strip.
class StarMark extends Control:
	func _draw() -> void:
		Glyphs.star(self, size / 2, minf(size.x, size.y) * 0.5, Color("#ffd54a"))

