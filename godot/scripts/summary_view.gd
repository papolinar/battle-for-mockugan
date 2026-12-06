## The round summary (REQ-ANIM-06), in the order things resolved: raids, peace,
## provinces claimed from nobody, a table of battles and defenses, then how the
## standings changed. Hovering a combat value (or a clan's cancelled-token count)
## opens a popup with the units behind it. The table keeps resolution order unless
## the Defender or Attacker(s) header sorts it by the strongest force. Province names
## are links (the caller moves the map and shows the province panel). It only lays out
## the engine's summary record.
class_name SummaryView
extends VBoxContainer

const MUTED := Color("#9aa4ad")
const COLUMNS := ["Province", "Defender", "Attacker(s)", "Result"]
const SORTABLE := {1: "defender", 2: "attackers"}

var make_rich: Callable        # (fit: bool, font_size: int) -> RichTextLabel with link handling
var link: Callable             # (text: String) -> String: names become links with icons
var players: Array = []        # view players (clan, name)
var width := 640.0
var sort_by := ""              # "", "defender" or "attackers": strongest force first
var _rows: Array = []
var _table: GridContainer
var _tips: Array = []          # popup contents by id: {title, units: [...], base}
var _popup: PanelContainer


## Fills the view from a summary record.
func show_summary(summary: Dictionary) -> void:
	for child in get_children():
		child.queue_free()
	_tips.clear()
	add_theme_constant_override("separation", 6)
	_raids(summary.get("raids", []))
	_peace(summary.get("peace", []))
	_claims(summary.get("claims", []))
	_rows = summary.get("battles", []).duplicate()
	_battles()
	_standings(summary.get("standings_before", []), summary.get("standings", []))


# --- helpers -----------------------------------------------------------------

func _heading(text: String) -> void:
	var l := Label.new()
	l.text = text
	l.add_theme_color_override("font_color", Art.GOLD)
	l.add_theme_font_size_override("font_size", 15)
	add_child(l)


func _rich_line(bbcode: String, min_width := 0.0) -> RichTextLabel:
	var r: RichTextLabel = make_rich.call(true, 13)
	r.custom_minimum_size.x = min_width if min_width > 0.0 else width - 24.0
	r.text = bbcode
	r.meta_hover_started.connect(func(meta): _on_tip(str(meta), true))
	r.meta_hover_ended.connect(func(meta): _on_tip(str(meta), false))
	return r


func _clan(seat: int, nobody := "Nobody") -> String:
	if seat < 0 or seat >= players.size():
		return nobody
	var clan: String = players[seat].clan
	return "%s [color=#%s]%s[/color]" % [Art.clan_bb(clan), Palette.clan_text(clan).to_html(false), players[seat].name]


func _clan_plain(seat: int) -> String:
	return players[seat].name if seat >= 0 and seat < players.size() else "Unheld"


## Registers popup contents; returns the link that opens it on hover.
func _tip(title: String, units: Array, base := 0) -> String:
	_tips.append({"title": title, "units": units, "base": base})
	return "tip/%d" % (_tips.size() - 1)


## A combat value whose units show on hover: "[sword]7".
func _value(side: Variant, title: String) -> String:
	if not side is Dictionary:
		return ""
	var page := _tip(title, side.get("stacks", []), int(side.get("base", 0)))
	return "[url=%s]%s%d[/url]" % [page, Art.icon_bb("sword"), int(side.get("total", 0))]


func _province(row: Dictionary) -> String:
	return link.call(str(row.get("title", "")))


# --- unit popup --------------------------------------------------------------

func _on_tip(meta: String, on: bool) -> void:
	if not meta.begins_with("tip/"):
		return
	if not on:
		if _popup != null:
			_popup.visible = false
		return
	var tip: Dictionary = _tips[int(meta.get_slice("/", 1))]
	if _popup == null:
		_popup = PanelContainer.new()
		_popup.top_level = true
		_popup.z_index = 10
		_popup.mouse_filter = Control.MOUSE_FILTER_IGNORE
		_popup.add_theme_stylebox_override("panel", Art.panel_style(8))
		add_child(_popup)
	for child in _popup.get_children():
		_popup.remove_child(child)
		child.queue_free()
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 4)
	_popup.add_child(box)
	var title := Label.new()
	title.text = tip.title
	title.add_theme_color_override("font_color", Art.GOLD)
	box.add_child(title)
	for u in tip.units:
		box.add_child(_unit_row(u))
	if int(tip.base) > 0:
		var row := HBoxContainer.new()
		row.add_child(Art.sprite(Art.icon("shield"), 2.0))
		row.add_child(_small("Province defense %d (printed, bonus, face-up control)" % int(tip.base)))
		box.add_child(row)
	if tip.units.is_empty() and int(tip.base) <= 0:
		box.add_child(_small("No units"))
	_popup.reset_size()
	var at := get_global_mouse_position() + Vector2(16, 16)
	var screen := get_viewport_rect().size
	_popup.global_position = Vector2(minf(at.x, screen.x - _popup.size.x - 4), minf(at.y, screen.y - _popup.size.y - 4))
	_popup.visible = true


func _unit_row(u: Dictionary) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	var seat := int(u.get("seat", -1))
	var clan: String = players[seat].clan if seat >= 0 and seat < players.size() else ""
	if clan != "":
		row.add_child(Art.sprite(Art.clan_icon(clan, true), 1.0))
	var kind: String = u.get("kind", "")
	if kind != "":
		row.add_child(Art.sprite(Art.unit(kind), 2.0))
	var face: String = u.get("face", "")
	var printed := face.substr(1) if face.length() > 1 else ""
	var text := kind.capitalize() if kind != "" else "Token"
	if printed != "":
		text += " " + printed
	if u.has("strength") and printed.is_valid_int() and int(u.strength) != int(printed):
		text += " (+%d blessing)" % (int(u.strength) - int(printed))
	var label := _small(text)
	if clan != "":
		label.add_theme_color_override("font_color", Palette.clan_text(clan))
	row.add_child(label)
	return row


func _small(text: String) -> Label:
	var l := Label.new()
	l.text = text
	l.add_theme_font_size_override("font_size", 13)
	return l


# --- sections ----------------------------------------------------------------

## Per clan, the tokens a raid or peace discarded: "[mon][token]2", units on hover.
func _cancelled(row: Dictionary, province: String) -> String:
	var by_seat := {}
	var list: Variant = row.get("cancelled")
	if list is Array:
		for t in list:
			var seat := int(t.get("seat", -1))
			if not by_seat.has(seat):
				by_seat[seat] = []
			by_seat[seat].append(t)
	if by_seat.is_empty():
		return " [color=#9aa4ad](no other tokens there)[/color]"
	var parts: Array = []
	for seat in by_seat:
		var clan: String = players[seat].clan if seat >= 0 and seat < players.size() else ""
		var page := _tip("%s tokens cancelled in %s" % [_clan_plain(seat), province], by_seat[seat])
		parts.append("%s[url=%s]%s%d[/url]" % [Art.clan_bb(clan) if clan != "" else "", page, Art.icon_bb("token"), by_seat[seat].size()])
	return "\n      Cancels: %s" % "  ".join(parts)


func _raids(raids: Array) -> void:
	if raids.is_empty():
		return
	_heading("Raids")
	for r in raids:
		var who: Array = r.get("seats", []).map(func(seat): return _clan(int(seat)))
		var text := "%s %s: scorched by %s" % [Art.icon_bb("scorched"), _province(r), ", ".join(who)]
		if int(r.get("from", -1)) >= 0:
			text += ". %s loses it." % _clan(int(r.from))
		text += _cancelled(r, str(r.get("title", "")))
		add_child(_rich_line(text))


func _peace(peace: Array) -> void:
	if peace.is_empty():
		return
	_heading("Peace")
	for d in peace:
		var who: Array = d.get("seats", []).map(func(seat): return _clan(int(seat)))
		add_child(_rich_line("%s %s: peace made by %s%s" % [
			Art.icon_bb("peace"), _province(d), ", ".join(who), _cancelled(d, str(d.get("title", "")))]))


## Provinces nobody held that an attacker took.
func _claims(claims: Array) -> void:
	if claims.is_empty():
		return
	_heading("Newly claimed")
	for c in claims:
		var to := int(c.get("to", -1))
		var title := str(c.get("title", ""))
		var winning := {}
		for a in c.get("attackers", []):
			if int(a.seat) == to:
				winning = a
		var text := "%s: claimed by %s with %s combat" % [_province(c), _clan(to), _value(winning, "%s attacks %s" % [_clan_plain(to), title])]
		var defense: Variant = c.get("defense")
		if defense is Dictionary and int(defense.get("total", 0)) > 0:
			text += " vs defense %s" % _value(defense, "Defense of %s" % title)
		var others: Array = []
		for a in c.get("attackers", []):
			if int(a.seat) != to:
				others.append("%s %s" % [_clan(int(a.seat)), _value(a, "%s attacks %s" % [_clan_plain(int(a.seat)), title])])
		if not others.is_empty():
			text += " (also attacked: %s)" % ", ".join(others)
		add_child(_rich_line(text))


func _battles() -> void:
	if _rows.is_empty():
		return
	_heading("Battles and defenses")
	var hint := Label.new()
	hint.text = "Hover a combat value to see its units. Defender / Attacker(s) sort by the strongest force (click again for resolution order). Click a province to see it on the map."
	hint.add_theme_color_override("font_color", MUTED)
	hint.add_theme_font_size_override("font_size", 11)
	hint.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	hint.custom_minimum_size.x = width - 24.0
	add_child(hint)
	_table = GridContainer.new()
	_table.columns = COLUMNS.size()
	_table.add_theme_constant_override("h_separation", 10)
	_table.add_theme_constant_override("v_separation", 6)
	add_child(_table)
	_fill_table()


func _column_width(i: int) -> float:
	var shares := [0.2, 0.24, 0.26, 0.3]
	return floorf((width - 60.0) * shares[i])


func _fill_table() -> void:
	for child in _table.get_children():
		_table.remove_child(child)
		child.queue_free()
	for i in COLUMNS.size():
		if SORTABLE.has(i):
			var b := Button.new()
			b.flat = true
			b.focus_mode = Control.FOCUS_NONE
			b.alignment = HORIZONTAL_ALIGNMENT_LEFT
			var on: bool = sort_by == SORTABLE[i]
			b.text = COLUMNS[i] + (" (strongest first)" if on else "")
			b.tooltip_text = "Back to resolution order" if on else "Sort by the strongest %s" % ("defense" if i == 1 else "attack")
			b.add_theme_color_override("font_color", Color.WHITE if on else Art.GOLD)
			b.custom_minimum_size.x = _column_width(i)
			var key: String = SORTABLE[i]
			b.pressed.connect(func(): _toggle_sort(key))
			_table.add_child(b)
		else:
			var l := Label.new()
			l.text = COLUMNS[i]
			l.add_theme_color_override("font_color", Art.GOLD)
			l.custom_minimum_size.x = _column_width(i)
			_table.add_child(l)
	for row in _sorted_rows():
		_table.add_child(_rich_line(_province(row), _column_width(0)))
		_table.add_child(_rich_line(_defender_cell(row), _column_width(1)))
		_table.add_child(_rich_line(_attackers_cell(row), _column_width(2)))
		_table.add_child(_rich_line(_result_cell(row), _column_width(3)))


func _toggle_sort(key: String) -> void:
	sort_by = "" if sort_by == key else key
	_fill_table()


## Resolution order, or the strongest defense / attack first (ties keep that order).
func _sorted_rows() -> Array:
	var rows := _rows.duplicate()
	if sort_by == "":
		return rows
	var strength := func(row: Dictionary) -> int:
		if sort_by == "defender":
			var defense: Variant = row.get("defense")
			return int(defense.get("total", 0)) if defense is Dictionary else -1
		var best := -1
		for a in row.get("attackers", []):
			best = maxi(best, int(a.get("total", 0)))
		return best
	var indexed: Array = []
	for i in rows.size():
		indexed.append([strength.call(rows[i]), i, rows[i]])
	indexed.sort_custom(func(a, b): return a[0] > b[0] or (a[0] == b[0] and a[1] < b[1]))
	return indexed.map(func(entry): return entry[2])


func _defender_cell(row: Dictionary) -> String:
	var defender := int(row.get("defender", -1))
	var defense: Variant = row.get("defense")
	var title := "Defense of %s" % row.get("title", "")
	if defender < 0:
		return "Unheld, defends %s" % _value(defense, title) if defense is Dictionary else "Unheld"
	if not defense is Dictionary:
		return "%s holds" % _clan(defender)
	return "%s defends %s" % [_clan(defender), _value(defense, "%s defends %s" % [_clan_plain(defender), row.get("title", "")])]


func _attackers_cell(row: Dictionary) -> String:
	var lines: Array = []
	for a in row.get("attackers", []):
		var seat := int(a.seat)
		lines.append("%s attacks %s" % [_clan(seat), _value(a, "%s attacks %s" % [_clan_plain(seat), row.get("title", "")])])
	return "\n".join(lines) if not lines.is_empty() else "[color=#9aa4ad]No attack[/color]"


func _result_cell(row: Dictionary) -> String:
	var to := int(row.get("to", -1))
	match row.get("result", ""):
		"taken":
			return "[b]Taken by %s![/b]" % _clan(to)
		"defended", "held":
			var n := int(row.get("face_up_added", 0))
			if n <= 0:
				return "Defended by %s (no control token left to add)" % _clan(to)
			var tokens := "a face-up control token" if n == 1 else "%d face-up control tokens" % n
			return "Defended by %s. Adds %s: +%d %s +%d %s" % [
				_clan(to), tokens, n, Art.icon_bb("honor"), n, Art.icon_bb("shield")]
		_:
			return "Not taken"


## Standings before and after this round, in the new order (REQ-LB-01).
func _standings(before: Array, after: Array) -> void:
	if after.is_empty():
		return
	_heading("Standings")
	var old := {}
	for i in before.size():
		var row: Dictionary = before[i]
		old[int(row.seat)] = {"rank": i + 1, "row": row}
	var grid := GridContainer.new()
	grid.columns = 5
	grid.add_theme_constant_override("h_separation", 14)
	grid.add_theme_constant_override("v_separation", 4)
	add_child(grid)
	for h in ["Rank", "Clan", "Honor", "Provinces", "Regions"]:
		var l := Label.new()
		l.text = h
		l.add_theme_color_override("font_color", MUTED)
		grid.add_child(l)
	for i in after.size():
		var row: Dictionary = after[i]
		var seat := int(row.seat)
		var was: Dictionary = old.get(seat, {"rank": i + 1, "row": row})
		var rank_change := int(was.rank) - (i + 1)
		var rank := "%d" % (i + 1)
		if rank_change > 0:
			rank += " [hint=\"Up %d\"]%s%d[/hint]" % [rank_change, Art.icon_bb("up"), rank_change]
		elif rank_change < 0:
			rank += " [hint=\"Down %d\"]%s%d[/hint]" % [-rank_change, Art.icon_bb("down"), -rank_change]
		grid.add_child(_rich_line(rank, 70.0))
		grid.add_child(_rich_line(_clan(seat), 150.0))
		for key in ["honor", "provinces", "regions"]:
			var now := int(row.get(key, 0))
			var diff := now - int(was.row.get(key, 0))
			var icon := Art.icon_bb({"honor": "honor", "provinces": "province", "regions": "region"}[key])
			var text := "%s%d" % [icon, now]
			if diff > 0:
				text += " [color=#7be08a](+%d)[/color]" % diff
			elif diff < 0:
				text += " [color=#ff8080](%d)[/color]" % diff
			grid.add_child(_rich_line(text, 80.0))
