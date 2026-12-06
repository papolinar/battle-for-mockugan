## Token and resolution animations drawn over the board (REQ-ANIM-01..04, REQ-ART-06):
## drop on place, flip on reveal, raid flames and burn, tea-ceremony steam, blessing
## aura, scout lens, knock-off, totals over units, clash and capture. Each effect lives
## a fraction of a second; this layer redraws every frame only while one is alive, so
## the board itself never redraws per frame (web performance). Effects follow stack
## keys or board units, so a gliding camera keeps them in place. Purely visual: what
## happens comes from the engine's events (REQ-ARC-05).
class_name BoardFx
extends Control

const SHIELD := Color("#e8eef2")

var board: Board
var _effects: Array = []
var _font: Font


func _ready() -> void:
	_font = ThemeDB.fallback_font
	set_process(false)


## Starts an effect. Common fields: `type`, `dur` (seconds), optional `delay`, `keep`
## (hold the last frame until `release(tag)`), `tag`, `hide` (stack keys the board
## stops drawing meanwhile), `hide_control` (a province whose control tiles it draws).
func add(effect: Dictionary) -> void:
	effect["t"] = -float(effect.get("delay", 0.0))
	effect["dur"] = maxf(float(effect.get("dur", 0.5)), 0.01)
	if effect.has("hide"):
		board.set_hidden(effect.hide, true)
	if effect.has("hide_control"):
		board.hide_control(int(effect.hide_control), true)
	_effects.append(effect)
	set_process(true)


## Ends every kept effect with this tag.
func release(tag: String) -> void:
	for e in _effects.filter(func(e): return e.get("tag", "") == tag):
		_finish(e)
	_effects = _effects.filter(func(e): return e.get("tag", "") != tag)
	queue_redraw()


func clear() -> void:
	for e in _effects:
		_finish(e)
	_effects.clear()
	queue_redraw()


func is_busy() -> bool:
	return not _effects.is_empty()


## Sets a field on live effects with this tag (e.g. the winner's badge lights up).
func mark(tag: String, key: String, value: Variant) -> void:
	for e in _effects:
		if e.get("tag", "") == tag:
			e[key] = value


func _finish(e: Dictionary) -> void:
	if e.has("hide"):
		board.set_hidden(e.hide, false)
	if e.has("hide_control"):
		board.hide_control(int(e.hide_control), false)


func _process(delta: float) -> void:
	if _effects.is_empty():
		set_process(false)
		queue_redraw()
		return
	var alive: Array = []
	for e in _effects:
		e.t += delta
		if e.get("won", false):
			e["won_t"] = e.get("won_t", 0.0) + delta
		if e.t >= e.dur and not e.get("keep", false):
			_finish(e)
		else:
			alive.append(e)
	_effects = alive
	queue_redraw()


func _draw() -> void:
	if board == null:
		return
	for e in _effects:
		if e.t < 0.0 and e.type != "flip":
			continue
		var p := clampf(e.t / e.dur, 0.0, 1.0)
		match e.type:
			"drop": _draw_drop(e, p)
			"flip": _draw_flip(e, p)
			"flames": _draw_flames(e, p)
			"burn": _draw_burn(e, p)
			"tea": _draw_tea(e, p)
			"aura": _draw_aura(e, p)
			"lens": _draw_lens(e, p)
			"eye": _draw_eye(e, p)
			"knock": _draw_knock(e, p)
			"puff": _draw_puff(e, p)
			"capture": _draw_capture(e, p)
			"shield": _draw_shield(e, p)
			"clash": _draw_clash(e, p)
			"totals": _draw_totals(e, p)
	draw_set_transform(Vector2.ZERO, 0.0, Vector2.ONE)


# --- helpers -----------------------------------------------------------------

func _pos(e: Dictionary) -> Vector2:
	if e.has("key"):
		var at := board.stack_pos(e.key)
		if at != Vector2.INF:
			return at
	if e.has("at"):
		return board.to_screen(e.at)
	if e.has("province"):
		return board.province_screen_pos(int(e.province))
	return size / 2


func _sprite(texture: Texture2D, c: Vector2, scale: float, alpha := 1.0, rotation := 0.0) -> void:
	if texture == null:
		return
	var s := texture.get_size() * scale
	draw_set_transform(c, rotation, Vector2.ONE)
	draw_texture_rect(texture, Rect2(-s / 2.0, s), false, Color(1, 1, 1, alpha))
	draw_set_transform(Vector2.ZERO, 0.0, Vector2.ONE)


## Whole-step pixel scale for a 16 px sprite about `px` pixels tall; never under 2×
## so effects read at the fit zoom.
func _step(px: float) -> float:
	return maxf(2.0, floorf(px / 12.0))


func _token(e: Dictionary, at: Vector2, scale: Vector2, alpha := 1.0, rotation := 0.0, known := true) -> void:
	draw_set_transform(at, rotation, scale)
	board.paint_token(self, Vector2.ZERO, board.token_radius(), int(e.seat), e.get("kind", ""), e.get("label", ""), known and e.get("known", true), alpha)
	draw_set_transform(Vector2.ZERO, 0.0, Vector2.ONE)


func _ease_out(p: float) -> float:
	return 1.0 - (1.0 - p) * (1.0 - p)


# --- effects -----------------------------------------------------------------

## REQ-ANIM-01: the token falls onto its spot with a shadow that firms up.
func _draw_drop(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var at := _pos(e)
	var fall := 1.0 - _ease_out(p)
	draw_circle(at + Vector2(1.5, 2), r * (0.5 + 0.5 * p), Color(0, 0, 0, 0.3 * p))
	var bounce := sin(clampf((p - 0.75) / 0.25, 0.0, 1.0) * PI) * r * 0.15
	_token(e, at - Vector2(0, fall * r * 4.0 + bounce), Vector2.ONE * (1.0 + fall * 0.5), minf(1.0, p * 3.0))


## REQ-ANIM-01: a coin flip from the clan back to the face, lifted off the board.
func _draw_flip(e: Dictionary, p: float) -> void:
	var at := _pos(e) - Vector2(0, sin(p * PI) * board.token_radius() * 0.6)
	var front := p >= 0.5
	var sx := absf(cos(p * PI))
	_token(e, at, Vector2(maxf(sx, 0.06), 1.0), 1.0, 0.0, front)


## Flames flicker on a token or across a province (REQ-ANIM-02).
func _draw_flames(e: Dictionary, p: float) -> void:
	var frame := int(e.t * 10.0) % 3
	var r := board.token_radius()
	var alpha := minf(1.0, p * 5.0) * minf(1.0, (1.0 - p) * 4.0)
	var at := _pos(e) - Vector2(0, r * 0.7)
	_sprite(Art.fx_frame("flame", frame), at, _step(r * 2.4) * (1.0 + 0.08 * sin(e.t * 30.0)), alpha)


## The province burns into scorched earth: an orange flash, flames over the land and
## the ash overlay growing in (REQ-ANIM-02, REQ-ART-04).
func _draw_burn(e: Dictionary, p: float) -> void:
	var index := int(e.province)
	draw_colored_polygon(board.screen_poly(index), Color(1.0, 0.45, 0.1, 0.35 * (1.0 - p)))
	board.paint_ash(self, index, smoothstep(0.15, 0.85, p))
	var r := board.token_radius()
	var step := _step(r * 1.8)
	var points: Array = e.get("points", [])
	for i in points.size():
		var local := clampf(p * 1.4 - i * 0.07, 0.0, 1.0)
		var alpha := minf(1.0, local * 4.0) * minf(1.0, (1.0 - local) * 3.0)
		if alpha <= 0.0:
			continue
		var frame := (int(e.t * 10.0) + i) % 3
		_sprite(Art.fx_frame("flame", frame), board.to_screen(points[i]) - Vector2(0, r * 0.5), step, alpha)


## Tea ceremony: the bowl steams, puffs drift out and settle as the peace fog
## (REQ-ANIM-02).
func _draw_tea(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var at := board.province_screen_pos(int(e.province))
	var step := _step(r * 2.2)
	board.paint_fog(self, int(e.province), 0.7 * smoothstep(0.45, 1.0, p))
	var bowl_alpha := minf(1.0, p * 5.0) * minf(1.0, (1.0 - p) * 3.0)
	_sprite(Art.fx("tea"), at - Vector2(0, r * 0.4 + p * r * 0.8), step, bowl_alpha)
	for i in 4:
		var local := clampf(p * 1.5 - i * 0.12, 0.0, 1.0)
		if local <= 0.0:
			continue
		var angle := -PI / 2.0 + (i - 1.5) * 0.6
		var drift := Vector2(cos(angle), sin(angle)) * r * 2.2 * _ease_out(local)
		var alpha := minf(1.0, local * 4.0) * (1.0 - smoothstep(0.55, 1.0, local))
		_sprite(Art.fx("puff"), at + drift - Vector2(0, r), step * (0.6 + local * 0.9), alpha * 0.9)


## Blessing: a drop of water falls onto the stack, then holy light rings it
## (REQ-ANIM-02).
func _draw_aura(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var at := _pos(e)
	var step := _step(r * 1.6)
	if p < 0.4:
		var fall := p / 0.4
		_sprite(Art.fx("drop"), at - Vector2(0, (1.0 - fall * fall) * r * 3.5 + r * 0.3), step)
	var glow := smoothstep(0.3, 0.5, p) * (1.0 - smoothstep(0.75, 1.0, p))
	if glow > 0.0:
		for i in 4:
			draw_circle(at, r * (1.15 + i * 0.28), Color(1.0, 0.97, 0.8, 0.22 * glow * (1.0 - i * 0.2)))
		draw_arc(at, r * 1.2, 0, TAU, 28, Color(0.82, 0.93, 1.0, glow), 2.0, true)
		for i in 3:
			var a: float = e.t * 2.5 + i * TAU / 3.0
			_sprite(Art.fx("holy"), at + Vector2(cos(a), sin(a)) * r * 1.5, step * 0.75, glow, a)


## Scout: a lens closes in on the token for the scouting player (REQ-ANIM-03).
func _draw_lens(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var at := _pos(e)
	var grow := smoothstep(0.0, 0.3, p) * (1.0 - smoothstep(0.8, 1.0, p))
	draw_arc(at, r * (1.2 + 1.6 * (1.0 - grow)), 0, TAU, 32, Color(0.6, 0.85, 1.0, 0.8 * grow), 3.0, true)
	_sprite(Art.fx("lens"), at - Vector2(0, r * 1.8), _step(r * 2.0) * grow, grow)


## Someone else scouted this token: a small eye blinks over it.
func _draw_eye(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var alpha := sin(p * PI)
	_sprite(Art.icon("eye"), _pos(e) - Vector2(0, r * 1.5), maxf(2.0, floorf(r / 6.0)) * (0.8 + 0.4 * alpha), alpha)


## Mystic / first-player card: the token is struck and flies off the board
## (REQ-ANIM-03).
func _draw_knock(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var start := board.to_screen(e.at)
	var dir := float(e.get("dir", 1.0))
	var at := start + Vector2(dir * p * r * 9.0, -sin(p * PI) * r * 4.0 + p * p * r * 7.0)
	if p < 0.3:
		_sprite(Art.fx("impact"), start, _step(r * 2.5) * (1.0 + p * 2.0), 1.0 - p / 0.3)
	_token(e, at, Vector2.ONE * (1.0 - p * 0.35), 1.0 - p * p * p, dir * p * TAU * 1.5)


## A removed token vanishes in a small puff.
func _draw_puff(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var at := board.to_screen(e.at)
	if p < 0.35 and e.has("seat"):
		_token(e, at, Vector2.ONE * (1.0 - p), 1.0 - p / 0.35)
	_sprite(Art.fx("puff"), at, _step(r * 1.6) * (0.6 + p), (1.0 - p) * 0.9)


## REQ-ART-06: the old owner's control tile lifts away, the new one drops in.
func _draw_capture(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var at := board.control_pos(int(e.province))
	var loser := int(e.get("from", -1))
	var gainer := int(e.get("to", -1))
	if loser >= 0 and p < 0.5:
		var q := p / 0.5
		board.paint_control(self, at + Vector2(q * r * 1.2, -q * r * 2.6), loser, e.get("from_up", false), 1.0 - q)
	if gainer >= 0 and p >= 0.4:
		var q := (p - 0.4) / 0.6
		var fall := 1.0 - _ease_out(minf(q * 1.4, 1.0))
		draw_set_transform(at - Vector2(0, fall * r * 3.5), 0.0, Vector2.ONE * (1.0 + fall * 0.6))
		board.paint_control(self, Vector2.ZERO, gainer, false, minf(1.0, q * 3.0))
		draw_set_transform(Vector2.ZERO, 0.0, Vector2.ONE)
		if q > 0.65:
			var flash := (q - 0.65) / 0.35
			_sprite(Art.fx("impact"), at, _step(r * 2.6) * (1.0 + flash), 1.0 - flash)
			draw_arc(at, r * (1.0 + flash * 2.0), 0, TAU, 28, Color(board.seat_color(gainer).lightened(0.4), 1.0 - flash), 3.0, true)


## A successful defense: a shield rises over the control tiles.
func _draw_shield(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var at := board.control_pos(int(e.province))
	var alpha := sin(p * PI)
	_sprite(Art.icon("shield"), at - Vector2(0, r * (0.6 + p)), maxf(2.0, floorf(r / 6.0)) * (1.0 + 0.3 * p), alpha)
	draw_arc(at, r * (1.1 + p), 0, TAU, 28, Color(SHIELD, alpha * 0.8), 2.0, true)


## The fighting tokens lunge at the province and back, with a spark where they meet.
func _draw_clash(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var target := board.province_screen_pos(int(e.province))
	var lunge := sin(p * PI)
	for key in e.get("keys", []):
		var s := board.stack_data(key)
		var at := board.stack_pos(key)
		if s.is_empty() or at == Vector2.INF:
			continue
		var offset := (target - at).limit_length(r * 1.2) * lunge
		var face: String = s.get("face", "")
		var info := {"seat": s.owner, "kind": s.get("kind", ""), "label": face, "known": face != ""}
		_token(info, at + offset, Vector2.ONE)
	if p > 0.35 and p < 0.85:
		var q := (p - 0.35) / 0.5
		_sprite(Art.fx("impact"), target, _step(r * 2.5) * (0.8 + q), 1.0 - q, q)


## REQ-ANIM-04: each side's total above its units; the winner's badge lights up once
## `won` is set.
func _draw_totals(e: Dictionary, p: float) -> void:
	var r := board.token_radius()
	var alpha := minf(1.0, p * 3.0)
	var lit: bool = e.get("won", false)
	for side in e.get("sides", []):
		var points: Array = []
		for key in side.get("keys", []):
			var at := board.stack_pos(key)
			if at != Vector2.INF:
				points.append(at)
		var anchor := board.control_pos(int(e.province))
		if not points.is_empty():
			anchor = Vector2.ZERO
			var top := INF
			for at in points:
				anchor += at
				top = minf(top, at.y)
			anchor /= points.size()
			anchor.y = top
		var text := str(int(side.total))
		var font_size := int(clampf(r * 0.9, 12.0, 20.0))
		var w := _font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x + font_size + 14.0
		var h := font_size + 8.0
		var winner: bool = lit and bool(side.get("winner", false))
		var c := anchor - Vector2(0, r * 1.6 + h / 2.0)
		var grow := 1.0 + (0.15 * sin(clampf(e.get("won_t", 0.0) * 6.0, 0.0, PI)) if winner else 0.0)
		var box := Rect2(c - Vector2(w, h) * grow / 2.0, Vector2(w, h) * grow)
		var seat := int(side.seat)
		var edge: Color = Art.GOLD if winner else (board.seat_color(seat) if seat >= 0 else SHIELD)
		draw_rect(box, Color(0.08, 0.08, 0.1, 0.88 * alpha))
		draw_rect(box, Color(edge, alpha), false, 3.0 if winner else 2.0)
		var icon_size := Vector2(12, 12)
		draw_texture_rect(Art.icon("sword" if side.role == "attack" else "shield"), Rect2(box.position + Vector2(5, (box.size.y - 12) / 2.0), icon_size), false, Color(1, 1, 1, alpha))
		draw_string(_font, Vector2(box.position.x + 20, box.get_center().y + font_size * 0.35), text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, Color(1, 1, 1, alpha))
