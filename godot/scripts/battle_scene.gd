## Battle scene (REQ-ANIM-05, REQ-ART-06): the clans in a battle appear as a ring sized
## by strength, clash into the middle, a short generic fight plays on a dark screen
## (slashes, sparks), then the winner's units appear. Skip ends this scene; "Skip all
## this round" also tells the caller to skip the rest. It shows what the engine's
## battle record says and decides nothing.
class_name BattleScene
extends Control

signal finished(skip_all: bool)

const DEFENSE_COLOR := Color("#8a8f96")
## Phase ends, in seconds at normal speed: fade in, ring, clash, fight, result, out.
const PHASES := [0.25, 1.25, 1.75, 2.65, 3.85, 4.15]

var _beat: Dictionary = {}
var _players: Array = []
var _factor := 1.0
var _t := 0.0
var _segments: Array = []      # {color, clan, total, share}
var _slashes: Array = []       # {at, angle, start}
var _result: VBoxContainer
var _title: Label
var _done := true
var _font: Font


func _ready() -> void:
	_font = ThemeDB.fallback_font
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_STOP
	texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	visible = false
	set_process(false)
	_title = Art.heading("", 3)
	_title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_title.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	_title.offset_top = 40
	_title.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_title)
	_result = VBoxContainer.new()
	_result.alignment = BoxContainer.ALIGNMENT_CENTER
	_result.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_result.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_result.add_theme_constant_override("separation", 14)
	add_child(_result)
	var buttons := HBoxContainer.new()
	buttons.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_RIGHT)
	buttons.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	buttons.grow_vertical = Control.GROW_DIRECTION_BEGIN
	buttons.offset_right = -20
	buttons.offset_bottom = -20
	buttons.add_theme_constant_override("separation", 10)
	add_child(buttons)
	var skip := Button.new()
	skip.text = "Skip"
	skip.tooltip_text = "Skip this battle (Space)"
	skip.pressed.connect(func(): _end(false))
	buttons.add_child(skip)
	var skip_all := Button.new()
	skip_all.text = "Skip all this round"
	skip_all.tooltip_text = "Skip every battle scene left this round (Esc)"
	skip_all.pressed.connect(func(): _end(true))
	buttons.add_child(skip_all)


## Plays one battle. `players` are the view's players (for clan names and colors),
## `factor` the animation speed factor (> 0). Emits `finished`.
func play(beat: Dictionary, players: Array, factor: float) -> void:
	_beat = beat
	_players = players
	_factor = maxf(factor, 0.2)
	_t = 0.0
	_done = false
	_build_segments()
	_build_slashes()
	_title.text = "Battle at %s" % beat.get("title", "")
	for child in _result.get_children():
		child.queue_free()
	visible = true
	set_process(true)
	queue_redraw()


func _clan(seat: int) -> String:
	return _players[seat].clan if seat >= 0 and seat < _players.size() else ""


func _build_segments() -> void:
	_segments.clear()
	var sides: Array = _beat.get("sides", [])
	var sum := 0.0
	for side in sides:
		sum += maxf(float(side.total), 0.0)
	for side in sides:
		var seat := int(side.seat)
		var clan := _clan(seat)
		var share := maxf(float(side.total), 0.0) / sum if sum > 0.0 else 1.0 / sides.size()
		_segments.append({
			"color": Palette.clan_color(clan) if clan != "" else DEFENSE_COLOR,
			"clan": clan,
			"total": int(side.total),
			"share": maxf(share, 0.06),
			"role": side.role,
		})
	var total_share := 0.0
	for s in _segments:
		total_share += s.share
	for s in _segments:
		s.share /= total_share


func _build_slashes() -> void:
	_slashes.clear()
	var rng := RandomNumberGenerator.new()
	rng.seed = int(_beat.get("province", 0)) * 7919 + 17
	for i in 7:
		_slashes.append({
			"at": Vector2(rng.randf_range(0.3, 0.7), rng.randf_range(0.3, 0.7)),
			"angle": rng.randf_range(-PI, PI),
			"start": PHASES[2] + i * 0.12,
		})


## Ends the scene and the rest of this round's scenes (Esc, skip to results).
func stop() -> void:
	_end(true)


func _end(skip_all: bool) -> void:
	if _done:
		return
	_done = true
	visible = false
	set_process(false)
	finished.emit(skip_all)


func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
		if _t > PHASES[4] - 0.2:
			_end(false)
		accept_event()


func _unhandled_key_input(event: InputEvent) -> void:
	if not visible or not event.pressed:
		return
	if event.keycode in [KEY_SPACE, KEY_ENTER, KEY_KP_ENTER]:
		_end(false)
		get_viewport().set_input_as_handled()


func _process(delta: float) -> void:
	var before := _t
	_t += delta / _factor
	if before < PHASES[3] and _t >= PHASES[3]:
		_show_result()
	if _t >= PHASES[5]:
		_end(false)
		return
	queue_redraw()


func _phase(i: int) -> float:
	var start: float = 0.0 if i == 0 else PHASES[i - 1]
	return clampf((_t - start) / (PHASES[i] - start), 0.0, 1.0)


func _draw() -> void:
	var fade_in := _phase(0)
	var fade_out := 1.0 - _phase(5)
	var dark := 0.78 + 0.16 * smoothstep(PHASES[1], PHASES[2], _t) * (1.0 - smoothstep(PHASES[3], PHASES[4], _t))
	draw_rect(Rect2(Vector2.ZERO, size), Color(0.02, 0.02, 0.04, dark * fade_in * fade_out))
	var center := size / 2.0
	var radius := minf(size.x, size.y) * 0.22
	if _t < PHASES[2]:
		_draw_ring(center, radius)
	elif _t < PHASES[3]:
		_draw_fight(center)
	if _t >= PHASES[1] and _t < PHASES[2] + 0.15:
		var flash := smoothstep(PHASES[2] - 0.15, PHASES[2], _t) * (1.0 - smoothstep(PHASES[2], PHASES[2] + 0.15, _t))
		draw_rect(Rect2(Vector2.ZERO, size), Color(1, 1, 1, flash * 0.8))
	_result.modulate.a = fade_out


## The ring: one wedge per side, sized by its total, sweeping in, slowly turning, then
## rushing into the middle (the clash).
func _draw_ring(center: Vector2, radius: float) -> void:
	var sweep := _ease(_phase(1) * 1.6)
	var rush := _phase(2)
	var spin := _t * 0.6
	var outer := radius * (1.0 - 0.85 * rush * rush)
	var inner := outer * 0.55 * (1.0 - rush)
	var angle := -PI / 2.0 + spin
	for s in _segments:
		var span: float = TAU * s.share * sweep
		var mid := angle + span / 2.0
		var push := Vector2(cos(mid), sin(mid)) * radius * 0.08 * (1.0 - rush)
		_wedge(center + push, inner, outer, angle, span, s.color)
		if sweep > 0.95 and rush < 0.3:
			var label_at := center + Vector2(cos(mid), sin(mid)) * (outer + 34.0)
			var a := 1.0 - rush / 0.3
			if s.clan != "":
				var icon := Art.clan_icon(s.clan, true)
				draw_texture_rect(icon, Rect2(label_at - Vector2(36, 12), Vector2(24, 24)), false, Color(1, 1, 1, a))
			else:
				draw_texture_rect(Art.icon("shield"), Rect2(label_at - Vector2(36, 12), Vector2(24, 24)), false, Color(1, 1, 1, a))
			draw_string_outline(_font, label_at + Vector2(-6, 9), str(s.total), HORIZONTAL_ALIGNMENT_LEFT, -1, 26, 6, Color(0, 0, 0, a))
			draw_string(_font, label_at + Vector2(-6, 9), str(s.total), HORIZONTAL_ALIGNMENT_LEFT, -1, 26, Color(1, 1, 1, a))
		angle += TAU * s.share * sweep


func _wedge(center: Vector2, inner: float, outer: float, from: float, span: float, color: Color) -> void:
	if span <= 0.01 or outer <= 1.0:
		return
	var steps := maxi(3, int(span * 16.0))
	var points := PackedVector2Array()
	for i in steps + 1:
		var a := from + span * i / steps
		points.append(center + Vector2(cos(a), sin(a)) * outer)
	for i in range(steps, -1, -1):
		var a := from + span * i / steps
		points.append(center + Vector2(cos(a), sin(a)) * inner)
	draw_colored_polygon(points, color)
	var edge := points.duplicate()
	edge.append(points[0])
	draw_polyline(edge, Color(0.05, 0.05, 0.07), 2.0, true)


## The generic fight: sword strokes cross the dark screen with sparks, the screen
## shaking a little.
func _draw_fight(center: Vector2) -> void:
	var shake := Vector2(sin(_t * 70.0), cos(_t * 53.0)) * 3.0
	for s in _slashes:
		var local: float = (_t - s.start) / 0.32
		if local < 0.0 or local > 1.0:
			continue
		var at: Vector2 = Vector2(s.at.x * size.x, s.at.y * size.y) + shake
		var tex := Art.fx("slash")
		var scale := 7.0 * (0.6 + local * 0.6)
		var length := tex.get_size() * scale
		draw_set_transform(at, s.angle, Vector2.ONE)
		draw_texture_rect(tex, Rect2(-length / 2.0, length), false, Color(1, 1, 1, 1.0 - local))
		draw_set_transform(Vector2.ZERO, 0.0, Vector2.ONE)
		if local < 0.5:
			var spark := Art.fx("impact")
			var size_px := spark.get_size() * 4.0 * (1.0 + local)
			draw_texture_rect(spark, Rect2(at - size_px / 2.0, size_px), false, Color(1, 1, 1, 1.0 - local * 2.0))
	var pulse := 0.5 + 0.5 * sin(_t * 18.0)
	draw_circle(center + shake, 6.0 + pulse * 6.0, Color(1.0, 0.85, 0.4, 0.5))


## The winner's units appear (or the defense holds, or nobody takes it).
func _show_result() -> void:
	var winner := int(_beat.get("winner", -1))
	var defender := int(_beat.get("defender", -1))
	var title: String = _beat.get("title", "")
	var shown_seat := winner if winner >= 0 else defender
	var side := {}
	for s in _beat.get("sides", []):
		if winner >= 0 and int(s.seat) == winner and s.role == "attack":
			side = s
		elif winner < 0 and s.role == "defend":
			side = s
	var row := HBoxContainer.new()
	row.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_theme_constant_override("separation", 12)
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_result.add_child(row)
	var units: Array = side.get("stacks", [])
	for u in units:
		if u.get("kind", "") != "":
			row.add_child(Art.sprite(Art.unit(u.kind), 5.0))
	if units.is_empty() or row.get_child_count() == 0:
		if shown_seat >= 0:
			row.add_child(Art.sprite(Art.clan_icon(_clan(shown_seat), true), 6.0))
		else:
			row.add_child(Art.sprite(Art.icon("shield"), 6.0))
	var text := "Nobody takes %s" % title
	var color := Color.WHITE
	if winner >= 0:
		text = "%s takes %s!" % [_name(winner), title]
		color = Palette.clan_text(_clan(winner)).lightened(0.3)
	elif defender >= 0:
		text = "%s holds %s" % [_name(defender), title]
		color = Palette.clan_text(_clan(defender)).lightened(0.3)
	var label := Art.heading(text, 3, color)
	label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_result.add_child(label)
	row.scale = Vector2(0.3, 0.3)
	row.resized.connect(func(): row.pivot_offset = row.size / 2.0)
	var tween := create_tween()
	tween.tween_property(row, "scale", Vector2.ONE, 0.25 * _factor).set_trans(Tween.TRANS_BACK).set_ease(Tween.EASE_OUT)


func _name(seat: int) -> String:
	return _players[seat].name if seat >= 0 and seat < _players.size() else "Defense"


func _ease(p: float) -> float:
	p = clampf(p, 0.0, 1.0)
	return 1.0 - pow(1.0 - p, 3.0)
