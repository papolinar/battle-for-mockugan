## A card drawn as a card (REQ-CARD-01, REQ-ART-09): pixel frame, title bar with the
## key values top-right (icon + number, REQ-ICON-02), art in the top half, a type line,
## rules text in the bottom half and an optional footer (live objective progress,
## ability status). Text arrives as BBCode with links; link clicks are re-emitted.
class_name CardView
extends PanelContainer

signal link_clicked(page: String)
signal link_hovered(page: String, on: bool)
signal chosen

const FRAMES := {
	"objective": Color("#6a4c93"),
	"region": Color("#8a6d3b"),
	"blight": Color("#6b2e24"),
	"player": Color("#2f6b6b"),
	"clan": Color("#b08020"),
	"initiative": Color("#55595e"),
}

var selectable := false
var selected := false:
	set(value):
		selected = value
		_restyle()
var dimmed := false:
	set(value):
		dimmed = value
		modulate = Color(1, 1, 1, 0.55) if value else Color.WHITE
var _frame := Color.GRAY
var _kind := ""


## `data`: kind, title, type_line, text, footer, progress {current, target, met}, color,
## values [{icon, text}] (top-right), art {background, sprite (Texture2D), scale}.
static func make(data: Dictionary, width := 200.0) -> CardView:
	var card := CardView.new()
	card._build(data, width)
	return card


## CardView data from a Codex page's `card` (REQ-WIKI-11): textures are named there,
## loaded here.
static func data_from_codex(card: Dictionary) -> Dictionary:
	var art := {}
	if card.has("background"):
		art["background"] = card.background
	if card.has("sprite"):
		art["sprite"] = Art.icon(card.sprite)
	return {
		"kind": card.get("kind", "player"),
		"title": card.get("title", ""),
		"type_line": Art.decorate(card.get("type_line", "")),
		"text": Art.decorate(card.get("text", "")),
		"footer": card.get("footer", ""),
		"values": card.get("values", []),
		"art": art,
	}


func _build(data: Dictionary, width: float) -> void:
	_kind = data.get("kind", "initiative")
	_frame = data.get("color", FRAMES.get(_kind, Color.GRAY))
	custom_minimum_size = Vector2(width, width * 1.4)
	mouse_filter = Control.MOUSE_FILTER_STOP
	texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 3)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(box)
	box.add_child(_title_bar(data, width))
	box.add_child(_art(data.get("art", {}), width))
	var type_line := _rich(data.get("type_line", ""), 11)
	type_line.add_theme_color_override("default_color", _frame.darkened(0.35))
	box.add_child(type_line)
	var rule := ColorRect.new()
	rule.mouse_filter = Control.MOUSE_FILTER_IGNORE
	rule.color = Color(_frame, 0.6)
	rule.custom_minimum_size.y = 1
	box.add_child(rule)
	var text := _rich(data.get("text", ""), int(clampf(width / 15.0, 11, 14)))
	text.size_flags_vertical = Control.SIZE_EXPAND_FILL
	box.add_child(text)
	var progress: Variant = data.get("progress", null)
	if progress is Dictionary and int(progress.get("target", 0)) > 0:
		var bar := ProgressBar.new()
		bar.max_value = maxi(int(progress.target), 1)
		bar.value = mini(int(progress.current), int(progress.target))
		bar.show_percentage = false
		bar.custom_minimum_size.y = 8
		var fill := StyleBoxFlat.new()
		fill.bg_color = Color("#3fa060") if progress.get("met", false) else _frame
		bar.add_theme_stylebox_override("fill", fill)
		box.add_child(bar)
	var footer: String = data.get("footer", "")
	if footer != "":
		box.add_child(_rich(footer, 12))
	_restyle()


func _title_bar(data: Dictionary, width: float) -> Control:
	var bar := PanelContainer.new()
	bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var style := StyleBoxFlat.new()
	style.bg_color = _frame.darkened(0.2)
	style.border_color = Art.INK
	style.border_width_bottom = 2
	style.set_content_margin_all(4)
	bar.add_theme_stylebox_override("panel", style)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 4)
	bar.add_child(row)
	var title := Label.new()
	title.text = data.get("title", "")
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	title.add_theme_font_size_override("font_size", int(clampf(width / 13.0, 11, 18)))
	title.add_theme_color_override("font_color", Color.WHITE)
	title.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.7))
	title.add_theme_constant_override("outline_size", 3)
	title.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	row.add_child(title)
	for value in data.get("values", []):
		var chip := HBoxContainer.new()
		chip.add_theme_constant_override("separation", 1)
		chip.add_child(Art.sprite(Art.icon(value.icon), 1.0 if width < 200 else 2.0))
		var number := Label.new()
		number.text = str(value.text)
		number.add_theme_font_size_override("font_size", int(clampf(width / 12.0, 12, 20)))
		number.add_theme_color_override("font_color", Art.GOLD)
		number.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.8))
		number.add_theme_constant_override("outline_size", 3)
		chip.add_child(number)
		row.add_child(chip)
	return bar


## Art in the top half: a backdrop (region banner or kind backdrop) and a sprite.
## Placeholders say so (REQ-ART-07).
func _art(art: Dictionary, width: float) -> Control:
	var frame := PanelContainer.new()
	var style := StyleBoxFlat.new()
	style.bg_color = _frame.lerp(Art.PAPER, 0.5)
	style.border_color = Art.INK
	style.set_border_width_all(1)
	frame.add_theme_stylebox_override("panel", style)
	frame.custom_minimum_size = Vector2(0, width * 0.5)
	frame.clip_contents = true
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var background := TextureRect.new()
	background.texture = Art.tex(art.get("background", "cards/%s" % ("player" if _kind in ["region", "blight"] else _kind)))
	background.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	background.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	background.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	background.mouse_filter = Control.MOUSE_FILTER_IGNORE
	frame.add_child(background)
	var sprite: Variant = art.get("sprite", null)
	if sprite is Texture2D:
		var holder := CenterContainer.new()
		holder.mouse_filter = Control.MOUSE_FILTER_IGNORE
		holder.add_child(Art.sprite(sprite, float(art.get("scale", maxf(2.0, floorf(width * 0.3 / sprite.get_size().y))))))
		frame.add_child(holder)
	var tag := Label.new()
	tag.text = "placeholder art"
	tag.add_theme_font_size_override("font_size", 9)
	tag.add_theme_color_override("font_color", Color(1, 1, 1, 0.75))
	tag.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.6))
	tag.add_theme_constant_override("outline_size", 2)
	tag.size_flags_vertical = Control.SIZE_SHRINK_END
	tag.size_flags_horizontal = Control.SIZE_SHRINK_END
	frame.add_child(tag)
	return frame


func _rich(bbcode: String, font_size: int) -> RichTextLabel:
	var r := RichTextLabel.new()
	r.bbcode_enabled = true
	r.fit_content = true
	r.scroll_active = false
	r.meta_underlined = true
	r.mouse_filter = Control.MOUSE_FILTER_PASS
	r.add_theme_font_size_override("normal_font_size", font_size)
	r.add_theme_font_size_override("bold_font_size", font_size)
	r.add_theme_color_override("default_color", Color("#2a2622"))
	r.text = Art.decorate(bbcode, false)
	r.meta_clicked.connect(func(meta): link_clicked.emit(str(meta)))
	r.meta_hover_started.connect(func(meta): link_hovered.emit(str(meta), true))
	r.meta_hover_ended.connect(func(meta): link_hovered.emit(str(meta), false))
	return r


func _restyle() -> void:
	var path := "frames/card_%s" % (_kind if FRAMES.has(_kind) else "initiative")
	var style := Art.nine(path, 6, 9)
	if selected:
		style.modulate_color = Color(1.25, 1.2, 0.8)
		style.expand_margin_left = 3
		style.expand_margin_right = 3
		style.expand_margin_top = 3
		style.expand_margin_bottom = 3
	add_theme_stylebox_override("panel", style)


func _gui_input(event: InputEvent) -> void:
	if selectable and event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
		chosen.emit()
		accept_event()
