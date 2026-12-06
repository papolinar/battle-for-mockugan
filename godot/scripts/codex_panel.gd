## The Codex browser (REQ-WIKI-01, 05): search box, page tree (a collapsible section
## per category with its entries indented below it),
## page view with links and a back button. Pages come from GameSession.codex_json(),
## which is built from the content data only, never from game state (REQ-WIKI-03).
## Every entry carries its icon (REQ-WIKI-08). With a game on screen, region and
## province pages offer "Show on map" (REQ-WIKI-07) and clan pages of clans in play
## "See details" (REQ-CLAN-01); main.gd answers both from the human's view.
class_name CodexPanel
extends PanelContainer

signal closed
signal show_on_map(page: String)
signal clan_details(clan: String)

var pages: Dictionary = {}       # id -> page
var order: Array = []            # page ids, grouped by category
var categories: Array = []
var history: Array = []
var current := ""
var game_on := false                 # a game is on screen behind the Codex
var game_clans: Array = []           # clans in that game

var _search: LineEdit
var _list: Tree
var _expanded: Dictionary = {"Rules": true}   # category -> open, kept across refills
var _syncing := false                # selecting the current page in code, not a click
var _title: Label
var _body: RichTextLabel
var _back: Button
var _map_button: Button
var _details_button: Button
var _side: VBoxContainer          # the card itself, or the mini map (REQ-WIKI-10, -11)
var _mini: MiniMap
var _board_data: Dictionary = {}


func setup(codex: Dictionary, board_data := {}) -> void:
	_board_data = board_data
	categories = codex.get("categories", [])
	for page in codex.get("pages", []):
		pages[page.id] = page
	for category in categories:
		for page in codex.get("pages", []):
			if page.category == category and page.id != "home":
				order.append(page.id)
	_build()
	_fill_list("")


func _build() -> void:
	add_theme_stylebox_override("panel", Art.panel_style(12))
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	add_child(row)
	var left := VBoxContainer.new()
	left.custom_minimum_size.x = 220
	row.add_child(left)
	_search = LineEdit.new()
	_search.placeholder_text = "Search the Codex"
	_search.clear_button_enabled = true
	_search.text_changed.connect(_fill_list)
	_search.text_submitted.connect(func(_t): _open_first_result())
	left.add_child(_search)
	_list = Tree.new()
	_list.hide_root = true
	_list.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	_list.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_list.add_theme_constant_override("item_margin", 18)
	_list.item_selected.connect(_on_item_selected)
	_list.item_collapsed.connect(_on_item_collapsed)
	left.add_child(_list)
	var right := VBoxContainer.new()
	right.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(right)
	var head := HBoxContainer.new()
	right.add_child(head)
	_back = Button.new()
	_back.text = "Back"
	_back.pressed.connect(_go_back)
	head.add_child(_back)
	var home := Button.new()
	home.text = "Contents"
	home.pressed.connect(func(): open("home"))
	head.add_child(home)
	_title = Label.new()
	_title.add_theme_font_size_override("font_size", 22)
	_title.add_theme_color_override("font_color", Color("#ffe08a"))
	_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_title.clip_text = true
	head.add_child(_title)
	_map_button = Button.new()
	_map_button.text = "Show on map"
	_map_button.tooltip_text = "Close the Codex and light this place on the board"
	_map_button.pressed.connect(func(): show_on_map.emit(current))
	head.add_child(_map_button)
	_details_button = Button.new()
	_details_button.text = "See details"
	_details_button.tooltip_text = "This clan in the current game (public info only)"
	_details_button.pressed.connect(func(): clan_details.emit(current.trim_prefix("clan/")))
	head.add_child(_details_button)
	var close := Button.new()
	close.text = "Close (Esc)"
	close.pressed.connect(func(): closed.emit())
	head.add_child(close)
	_body = RichTextLabel.new()
	_body.bbcode_enabled = true
	_body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_body.add_theme_color_override("default_color", Color("#e8e4dc"))
	_body.meta_underlined = true
	_body.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	_body.meta_clicked.connect(func(meta): open(str(meta)))
	var content := HBoxContainer.new()
	content.size_flags_vertical = Control.SIZE_EXPAND_FILL
	content.add_theme_constant_override("separation", 12)
	right.add_child(content)
	_side = VBoxContainer.new()
	_side.visible = false
	content.add_child(_side)
	_mini = MiniMap.new()
	_mini.custom_minimum_size = Vector2(200, 150)
	_mini.setup(_board_data)
	_side.add_child(_mini)
	_body.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.add_child(_body)


func fit(viewport: Vector2) -> void:
	custom_minimum_size = Vector2(minf(900, viewport.x - 40), minf(600, viewport.y - 40))


## Opens a page by id; unknown ids fall back to the contents page.
func open(id: String) -> void:
	if not pages.has(id):
		id = "home"
	if current != "" and current != id:
		history.append(current)
	_show(id)


func focus_search() -> void:
	_search.grab_focus()
	_search.select_all()


func _go(id: String) -> void:
	if id != "":
		open(id)


func _go_back() -> void:
	if history.is_empty():
		return
	_show(history.pop_back())


func _show(id: String) -> void:
	current = id
	var page: Dictionary = pages[id]
	_title.text = page.title
	var body: String = "[color=#9aa4ad]%s[/color]\n%s" % [page.category, page.body] if id != "home" else page.body
	_body.text = Art.decorate(body)
	_body.scroll_to_line(0)
	_back.disabled = history.is_empty()
	_map_button.visible = game_on and (id.begins_with("province/") or id.begins_with("region/"))
	_details_button.visible = game_on and id.begins_with("clan/") and game_clans.has(id.trim_prefix("clan/"))
	_show_side(id, page)
	_select_in_tree(id)


## Card pages show the card first (REQ-WIKI-11); province and region pages show where
## they are on a small board map (REQ-WIKI-10).
func _show_side(id: String, page: Dictionary) -> void:
	for child in _side.get_children():
		if child != _mini:
			child.queue_free()
	_mini.visible = false
	var card: Variant = page.get("card", null)
	if card is Dictionary:
		var view := CardView.make(CardView.data_from_codex(card), 200.0)
		view.link_clicked.connect(open)
		_side.add_child(view)
		_side.move_child(view, 0)
		_side.visible = true
		return
	var lit := _map_provinces(id)
	_side.visible = not lit.is_empty()
	if lit.is_empty():
		return
	_mini.visible = true
	_mini.select(lit, _region_of(id, lit))
	var caption := Label.new()
	caption.text = "Where it lies"
	caption.add_theme_color_override("font_color", Color("#9aa4ad"))
	caption.add_theme_font_size_override("font_size", 12)
	_side.add_child(caption)
	_side.move_child(caption, 0)


func _map_provinces(id: String) -> Array:
	var found: Array = []
	var provinces: Array = _board_data.get("provinces", [])
	var regions: Array = _board_data.get("regions", [])
	if id.begins_with("province/"):
		for i in provinces.size():
			if provinces[i].page == id:
				found.append(i)
	elif id.begins_with("region/"):
		for r in regions.size():
			if regions[r].page == id:
				for i in provinces.size():
					if int(provinces[i].region) == r:
						found.append(i)
	return found


func _region_of(id: String, lit: Array) -> int:
	var provinces: Array = _board_data.get("provinces", [])
	if lit.is_empty() or provinces.is_empty():
		return -1
	return int(provinces[int(lit[0])].region)


## A click on an entry opens it; a click on a section header opens or closes it.
func _on_item_selected() -> void:
	if _syncing:
		return
	var item := _list.get_selected()
	if item == null:
		return
	var meta: Variant = item.get_metadata(0)
	if meta is String and meta.begins_with("section:"):
		item.collapsed = not item.collapsed
		item.deselect(0)
		return
	if meta != null:
		_go(str(meta))


func _on_item_collapsed(item: TreeItem) -> void:
	var meta: Variant = item.get_metadata(0)
	if meta is String and meta.begins_with("section:") and _search.text.strip_edges() == "":
		_expanded[meta.trim_prefix("section:")] = not item.collapsed


## Marks the open page in the tree and opens its section.
func _select_in_tree(id: String) -> void:
	var root := _list.get_root()
	if root == null:
		return
	for section in root.get_children():
		for entry in section.get_children():
			if entry.get_metadata(0) == id:
				_syncing = true
				section.collapsed = false
				entry.select(0)
				_list.scroll_to_item(entry)
				_syncing = false
				return
	_list.deselect_all()


func _section(root: TreeItem, category: String, open: bool) -> TreeItem:
	var header := _list.create_item(root)
	header.set_text(0, category.to_upper())
	header.set_icon(0, Art.category_icon(category))
	header.set_icon_max_width(0, 16)
	header.set_custom_color(0, Color("#c8b878"))
	header.set_metadata(0, "section:" + category)
	header.collapsed = not open
	return header


func _entry(section: TreeItem, id: String, text: String) -> void:
	var item := _list.create_item(section)
	item.set_text(0, text)
	item.set_icon(0, Art.page_icon(id))
	item.set_icon_max_width(0, 16)
	item.set_metadata(0, id)


## Without a query: every section, opened as the player left it. With one: only the
## matching pages, title matches first, under their (open) sections.
func _fill_list(query: String) -> void:
	_list.clear()
	var root := _list.create_item()
	var words: Array = Array(query.strip_edges().to_lower().split(" ", false))
	var sections := {}
	if words.is_empty():
		for id in order:
			var category: String = pages[id].category
			if not sections.has(category):
				sections[category] = _section(root, category, _expanded.get(category, false))
			_entry(sections[category], id, pages[id].title)
		_select_in_tree(current)
		return
	var title_hits := []
	var body_hits := []
	for id in order:
		var page: Dictionary = pages[id]
		if not words.all(func(w): return page.search.contains(w)):
			continue
		if words.all(func(w): return page.title.to_lower().contains(w)):
			title_hits.append(id)
		else:
			body_hits.append(id)
	for id in title_hits + body_hits:
		var category: String = pages[id].category
		if not sections.has(category):
			sections[category] = _section(root, category, true)
		_entry(sections[category], id, pages[id].title)
	if sections.is_empty():
		var none := _list.create_item(root)
		none.set_text(0, "No pages match")
		none.set_selectable(0, false)


func _open_first_result() -> void:
	for section in _list.get_root().get_children():
		for entry in section.get_children():
			open(str(entry.get_metadata(0)))
			return
