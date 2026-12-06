## Draws the map and everything on it from the static board data and the human's view.
## Pure view: it reports clicks and hovers; main.gd decides what they mean.
## The map zooms and pans (REQ-MAPUI-01); every position goes through `_to_screen`, so
## tokens, targets and overlays follow the camera. Art comes from `Art` (REQ-ART-*).
## Static things (land, tokens, slots) draw on the board itself and redraw only when
## something changes; pulsing glows, previews and focus pulses draw on two small
## overlay layers that redraw per frame only while one is showing (REQ-GLOW-01, cheap
## on the web build).
class_name Board
extends Control

signal key_clicked(key: String)
signal cancelled
signal missed
signal hovered(kind: String, key: String)
signal long_pressed(kind: String, key: String)
signal codex_requested(page: String)
signal camera_moved
signal province_picked(index: int)   ## dev board editor (REQ-DEV-03)

const INK := Color("#1b1a1f")
const LEGAL := Color("#2fbf5b")
const WARN := Color("#f0a020")
const RAID_NEEDS := Color("#b07cff")   # a raid here needs a shinobi of yours to trigger
const FOCUS := Color("#ff3d7f")
const PICKED := Color("#ffd54a")
const THREAT_OPEN := Color("#ff3030")
const THREAT_DEFENDED := Color("#ffd030")
const LONG_PRESS_SECONDS := 0.45
const DRAG_START := 8.0
const MIN_ZOOM := 1.0
const MAX_ZOOM := 4.0
const FRAME_WIDTH := 10.0
const TERRAIN_UNITS := 16.0          # board units per terrain tile
const SLOT_STRIP := 30.0             # board units: the region-card column left of the map
const SLOT_SIZE := Vector2(18, 26)   # board units per region-card slot (REQ-CARD-05)

var pick_provinces := false   # dev board editor: a click picks a province
var board: Dictionary = {}
var clan_colors: Array = []          # by seat
var clan_names: Array = []           # by seat
var view: Dictionary = {}
var stacks: Array = []               # stacks on display (view stacks, or revealed ones)
var targets: Dictionary = {}         # key -> legal (bool): highlighted pick targets
var raid_needs: Dictionary = {}      # target keys where a raid needs your shinobi (REQ-RAD-01)
var special_spots: Array = []        # spots a special token opens or closes (REQ-GLOW-02)
var focus_province := -1
var focus_color := FOCUS
var focus_left := 0.0
## Token or control token shown where the player is about to commit (REQ-UX-03):
## {key, label, kind, seat, legal, control}. Empty = none.
var preview: Dictionary = {}
var picked: Dictionary = {}          # key -> caption: chosen card/ability target before Confirm
var hints := false                   # Codex (i) icons (REQ-WIKI-06)
var threats: Array = []              # [{province, keys, defended}] (REQ-THR-01)
var highlighted: Array = []          # provinces lit by a hovered name (REQ-MAPUI-03)
var highlighted_stacks: Array = []   # stack keys lit by a hovered clan (REQ-HOV-02)
var highlight_color := Color("#fff4b0")
var highlighted_region := -1         # slot lit while its region is highlighted

var zoom := 1.0
var center := Vector2.ZERO           # board point at the middle of the view

var _polys: Array = []               # PackedVector2Array per province, board units
var _land: Array = []                # Color per province
var _terrain: Array = []             # Texture2D per province
var _fit_scale := 1.0
var _scale := 1.0
var _origin := Vector2.ZERO
var _font: Font
var _hover_kind := ""
var _hover_key := ""
var _slot_rects: Array = []          # Rect2 per region, board units (REQ-CARD-05)
var _cv: CanvasItem = self           # where the draw helpers draw (board or an overlay)
var _glow: Control                   # pulsing target glows (linear filtering)
var _fx: Control                     # previews, picked targets, focus pulses
var _glow_texture: GradientTexture2D
var _press_pos := Vector2.ZERO
var _press_time := -1.0
var _press_consumed := false
var _dragging := false
var _drag_button := MOUSE_BUTTON_NONE
var _touches: Dictionary = {}      # finger index -> position, for two-finger pinch
var _pinch_distance := 0.0
var _camera_tween: Tween
var _water: ColorRect
var _frame_box: StyleBoxTexture
var _highlight_left := 0.0
var _camera_slack := Vector2.ZERO    # board units the camera may go past the map edge
var fx: BoardFx                      # token / resolution animations (REQ-ANIM-01..04)
var hidden_keys: Dictionary = {}     # stacks an animation is drawing instead of the board
var hidden_control: Dictionary = {}  # provinces whose control tiles an animation draws
var overrides: Dictionary = {}       # province index -> state shown before the view catches up


func _ready() -> void:
	_font = ThemeDB.fallback_font
	mouse_filter = Control.MOUSE_FILTER_STOP
	clip_contents = true
	texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	texture_repeat = CanvasItem.TEXTURE_REPEAT_ENABLED
	_frame_box = Art.nine("frames/board", 8, 0)
	_water = ColorRect.new()
	_water.show_behind_parent = true
	_water.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var material := ShaderMaterial.new()
	material.shader = load("res://shaders/water.gdshader")
	material.set_shader_parameter("water", Art.terrain("water"))
	_water.material = material
	add_child(_water)
	_glow = _overlay(CanvasItem.TEXTURE_FILTER_LINEAR, _draw_glow)
	_fx = _overlay(CanvasItem.TEXTURE_FILTER_NEAREST, _draw_fx)
	fx = BoardFx.new()
	fx.board = self
	fx.mouse_filter = Control.MOUSE_FILTER_IGNORE
	fx.set_anchors_preset(Control.PRESET_FULL_RECT)
	fx.texture_filter = CanvasItem.TEXTURE_FILTER_NEAREST
	add_child(fx)
	var gradient := Gradient.new()
	gradient.set_color(0, Color(1, 1, 1, 0.9))
	gradient.set_color(1, Color(1, 1, 1, 0))
	_glow_texture = GradientTexture2D.new()
	_glow_texture.gradient = gradient
	_glow_texture.fill = GradientTexture2D.FILL_RADIAL
	_glow_texture.fill_from = Vector2(0.5, 0.5)
	_glow_texture.fill_to = Vector2(1.0, 0.5)
	_glow_texture.width = 64
	_glow_texture.height = 64
	resized.connect(_layout)
	mouse_exited.connect(_clear_hover)


func _overlay(filter: CanvasItem.TextureFilter, painter: Callable) -> Control:
	var layer := Control.new()
	layer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.set_anchors_preset(Control.PRESET_FULL_RECT)
	layer.texture_filter = filter
	layer.draw.connect(painter)
	add_child(layer)
	return layer


## Redraws the overlays only (glows, preview, picked): the board stays as drawn.
func _redraw_overlays() -> void:
	_glow.queue_redraw()
	_fx.queue_redraw()


func _clear_hover() -> void:
	if _hover_kind != "":
		_hover_kind = ""
		_hover_key = ""
		hovered.emit("", "")
		queue_redraw()


func setup(static_board: Dictionary, colors: Array, names: Array) -> void:
	board = static_board
	clan_colors = colors
	clan_names = names
	_polys.clear()
	_land.clear()
	_terrain.clear()
	for province in board.provinces:
		var points := PackedVector2Array()
		for p in province.outline:
			points.append(Vector2(p[0], p[1]))
		_polys.append(points)
		var style := Art.region_style(board.regions[int(province.region)].id)
		_land.append(style.color)
		_terrain.append(Art.terrain(style.terrain))
	_place_slots()
	zoom = 1.0
	center = _extent().get_center()
	_layout()


## Board units the camera shows: the map plus the region-card column on its left.
func _extent() -> Rect2:
	return Rect2(-SLOT_STRIP, 0, float(board.width) + SLOT_STRIP, float(board.height))


## One face-down card slot per region down the board's left edge, like the region
## cards beside the physical board (REQ-CARD-05).
func _place_slots() -> void:
	_slot_rects.clear()
	var count: int = board.regions.size()
	var pitch := float(board.height) / maxf(count, 1)
	var size_units := Vector2(SLOT_SIZE.x, minf(SLOT_SIZE.y, pitch - 3.0))
	for i in count:
		var c := Vector2(-SLOT_STRIP / 2.0, pitch * (i + 0.5))
		_slot_rects.append(Rect2(c - size_units / 2.0, size_units))


## Lights a clan's provinces and tokens (REQ-HOV-02); empty arrays clear it.
func highlight_clan(provinces: Array, stack_keys: Array, color: Color) -> void:
	_highlight_left = 0.0
	highlighted = provinces
	highlighted_stacks = stack_keys
	highlight_color = color
	queue_redraw()


func set_view(new_view: Dictionary) -> void:
	view = new_view
	stacks = view.get("stacks", []).duplicate(true)
	overrides.clear()
	hidden_keys.clear()
	hidden_control.clear()
	queue_redraw()


# --- animation hooks (REQ-ANIM-01..04, REQ-ART-06) ------------------------------
# The resolution player shows a province's new state (from the engine's final view) as
# soon as its beat plays; the full view replaces these once the batch is done.

func set_hidden(keys: Array, hidden: bool) -> void:
	for key in keys:
		if hidden:
			hidden_keys[key] = true
		else:
			hidden_keys.erase(key)
	queue_redraw()


func hide_control(province: int, hidden: bool) -> void:
	if hidden:
		hidden_control[province] = true
	else:
		hidden_control.erase(province)
	queue_redraw()


func override_province(index: int, state: Dictionary) -> void:
	overrides[index] = state
	queue_redraw()


## A province's state as drawn (with any resolution override).
func province_state(index: int) -> Dictionary:
	return _province_state(index)


func stack_data(key: String) -> Dictionary:
	for s in stacks:
		if s.key == key:
			return s
	return {}


## Screen position of a stack now, or Vector2.INF when it is not on display.
func stack_pos(key: String) -> Vector2:
	var positions := _stack_positions()
	return positions.get(key, Vector2.INF)


func screen_poly(index: int) -> PackedVector2Array:
	return _screen_poly(index)


func to_screen(p: Vector2) -> Vector2:
	return _to_screen(p)


func to_board(p: Vector2) -> Vector2:
	return _to_board(p)


func seat_clan(seat: int) -> String:
	return _seat_clan(seat)


func seat_color(seat: int) -> Color:
	return _seat_color(seat)


func paint_token(canvas: CanvasItem, pos: Vector2, r: float, seat: int, kind: String, label: String, known: bool, alpha := 1.0) -> void:
	_cv = canvas
	_draw_token(pos, r, seat, kind, label, known, alpha)
	_cv = self


func paint_control(canvas: CanvasItem, c: Vector2, seat: int, face_up: bool, alpha: float) -> void:
	_cv = canvas
	_draw_control_tile(c, token_radius() * 0.95, seat, 1, face_up, alpha)
	_cv = self


func paint_ash(canvas: CanvasItem, index: int, alpha: float) -> void:
	_cv = canvas
	_draw_spread(index, _screen_poly(index), "overlays/ash", alpha)
	_cv = self


func paint_fog(canvas: CanvasItem, index: int, alpha: float) -> void:
	_cv = canvas
	_draw_spread(index, _screen_poly(index), "overlays/fog", alpha)
	_cv = self


## Camera follows resolution: the province and the tokens fighting over it.
func follow(provinces: Array, keys: Array) -> void:
	var points: Array = []
	for i in provinces:
		if int(i) >= 0 and int(i) < _polys.size():
			for p in _polys[int(i)]:
				points.append(p)
	var positions := _stack_positions()
	for key in keys:
		if positions.has(key):
			points.append(_to_board(positions[key]))
	if points.is_empty() or board.is_empty():
		return
	var box := Rect2(points[0], Vector2.ZERO)
	for p in points:
		box = box.expand(p)
	box = box.grow(26.0)
	var fit := minf(size.x / (box.size.x * _fit_scale), size.y / (box.size.y * _fit_scale))
	_glide_to(clampf(fit, MIN_ZOOM, 2.0), box.get_center())


func show_revealed(revealed: Array) -> void:
	stacks = []
	for s in revealed:
		var shown: Dictionary = s.duplicate(true)
		shown["mine"] = int(s.owner) == int(view.get("me", 0))
		shown["revealed"] = true
		stacks.append(shown)
	queue_redraw()


func remove_stacks(keys: Array) -> void:
	stacks = stacks.filter(func(s): return not keys.has(s.key))
	queue_redraw()


func focus(province: int, color: Color, seconds: float) -> void:
	focus_province = province
	focus_color = color
	focus_left = seconds
	_redraw_overlays()


## `specials`: the view's special_spots, marked while a token is being placed.
func set_targets(new_targets: Dictionary, needs_shinobi := {}, specials := []) -> void:
	targets = new_targets
	raid_needs = needs_shinobi
	special_spots = specials
	queue_redraw()
	_redraw_overlays()


func set_preview(new_preview: Dictionary) -> void:
	preview = new_preview
	queue_redraw()
	_redraw_overlays()


func set_picked(new_picked: Dictionary) -> void:
	picked = new_picked
	_redraw_overlays()


func set_hints(on: bool) -> void:
	hints = on
	queue_redraw()


func set_threats(new_threats: Array) -> void:
	threats = new_threats
	queue_redraw()


func highlight(provinces: Array) -> void:
	_highlight_left = 0.0
	if provinces != highlighted or not highlighted_stacks.is_empty():
		highlighted = provinces
		highlighted_stacks = []
		highlight_color = Color("#fff4b0")
		queue_redraw()


## Lights provinces for a moment (after a name click or a threat "Show").
func highlight_for(provinces: Array, seconds: float) -> void:
	highlight(provinces)
	_highlight_left = seconds


## Screen position (board-local) of a key: a spot, stack or province; for an empty
## province spot, the slot the next token would take.
func key_screen_pos(key: String) -> Vector2:
	var positions := _stack_positions()
	if key.begins_with("p") and preview.get("key", "") == key and not preview.get("control", false):
		return _province_token_row(int(key.substr(1)), _stacks_in(int(key.substr(1))))
	if key.begins_with("p") and preview.get("control", false):
		return province_screen_pos(int(key.substr(1)))
	return _key_pos(key, positions)


func _stacks_in(index: int) -> int:
	var n := 0
	for s in stacks:
		if s.spot == "p%d" % index:
			n += 1
	return n


func token_radius() -> float:
	return clampf(5.0 * _scale, 9.0, 24.0)


func province_screen_pos(index: int) -> Vector2:
	if board.is_empty() or index < 0 or index >= board.provinces.size():
		return size / 2
	var a: Array = board.provinces[index].anchor
	return _to_screen(Vector2(a[0], a[1]))


func _process(delta: float) -> void:
	if not targets.is_empty() or not preview.is_empty() or not picked.is_empty():
		_redraw_overlays()
	if _press_time >= 0.0 and not _press_consumed and not _dragging:
		if Time.get_ticks_msec() / 1000.0 - _press_time >= LONG_PRESS_SECONDS:
			_press_consumed = true
			_update_hover(_press_pos)
			long_pressed.emit(_hover_kind, _hover_key)
	if _highlight_left > 0.0:
		_highlight_left -= delta
		if _highlight_left <= 0.0:
			highlight([])
	if focus_left > 0.0:
		focus_left -= delta
		if focus_left <= 0.0:
			focus_province = -1
		_fx.queue_redraw()


# --- camera (REQ-MAPUI-01) -------------------------------------------------

func _layout() -> void:
	if board.is_empty():
		return
	var w := _extent().size.x
	var h := _extent().size.y
	var margin := FRAME_WIDTH * 2.0 + 8.0
	_fit_scale = maxf(minf((size.x - margin) / w, (size.y - margin) / h), 0.1)
	_apply_camera()


func _apply_camera() -> void:
	zoom = clampf(zoom, MIN_ZOOM, MAX_ZOOM)
	var board_size := Vector2(board.width, board.height)
	var extent := _extent()
	center = center.clamp(extent.position - _camera_slack, extent.end + _camera_slack)
	if zoom <= MIN_ZOOM + 0.001:
		center = extent.get_center()
	_scale = _fit_scale * zoom
	_origin = size / 2.0 - center * _scale
	_water.position = _origin
	_water.size = board_size * _scale
	var tile := 32.0 * maxf(1.0, roundf(_scale / 2.0))
	(_water.material as ShaderMaterial).set_shader_parameter("tiles", _water.size / tile)
	queue_redraw()
	_redraw_overlays()
	camera_moved.emit()


func _zoom_at(screen: Vector2, factor: float) -> void:
	_stop_camera_tween()
	var before := _to_board(screen)
	zoom = clampf(zoom * factor, MIN_ZOOM, MAX_ZOOM)
	_scale = _fit_scale * zoom
	center = before - (screen - size / 2.0) / _scale
	_apply_camera()


func _pan(screen_delta: Vector2) -> void:
	_stop_camera_tween()
	center -= screen_delta / _scale
	_apply_camera()


func _stop_camera_tween() -> void:
	if _camera_tween != null and _camera_tween.is_valid():
		_camera_tween.kill()


## Back to the whole board (the "fit board" button).
func fit_board() -> void:
	_glide_to(MIN_ZOOM, _extent().get_center())


## Camera as [zoom, center], to return to it after a reveal closes in (REQ-ANIM-07).
func camera_state() -> Array:
	return [zoom, center]


func restore_camera(state: Array) -> void:
	_glide_to(float(state[0]), state[1])


func zoom_step(factor: float) -> void:
	_zoom_at(size / 2.0, factor)


## Pans/zooms so every listed province is in view (REQ-MAPUI-03, REQ-THR-02).
func navigate_to_provinces(indices: Array) -> void:
	var points: Array = []
	for i in indices:
		if int(i) >= 0 and int(i) < _polys.size():
			for p in _polys[int(i)]:
				points.append(p)
	_navigate_to_points(points)


## Pans/zooms to stacks or spots by key (threat warnings).
func navigate_to_keys(keys: Array) -> void:
	var points: Array = []
	var positions := _stack_positions()
	for key in keys:
		points.append(_to_board(_key_pos(key, positions)))
	_navigate_to_points(points)


## Pans/zooms so the provinces sit in the middle of `view_rect` (board-local), e.g.
## the part of the map a docked panel leaves uncovered.
func navigate_into(indices: Array, view_rect: Rect2) -> void:
	var points: Array = []
	for i in indices:
		if int(i) >= 0 and int(i) < _polys.size():
			for p in _polys[int(i)]:
				points.append(p)
	if points.is_empty() or board.is_empty() or view_rect.size.x < 40.0:
		return
	var box := Rect2(points[0], Vector2.ZERO)
	for p in points:
		box = box.expand(p)
	box = box.grow(18.0)
	var fit := minf(view_rect.size.x / (box.size.x * _fit_scale), view_rect.size.y / (box.size.y * _fit_scale))
	var target_zoom := clampf(fit, 1.4, 2.6)
	var offset := (view_rect.get_center() - size / 2.0) / (_fit_scale * target_zoom)
	# The map may slide past its edge so a province near it still lands in view_rect.
	_glide_to(target_zoom, box.get_center() - offset, offset.abs())


func _navigate_to_points(points: Array) -> void:
	if points.is_empty() or board.is_empty():
		return
	var box := Rect2(points[0], Vector2.ZERO)
	for p in points:
		box = box.expand(p)
	box = box.grow(18.0)
	var fit := minf(size.x / (box.size.x * _fit_scale), size.y / (box.size.y * _fit_scale))
	_glide_to(clampf(fit, MIN_ZOOM, 2.6), box.get_center())


func _glide_to(target_zoom: float, target_center: Vector2, slack := Vector2.ZERO) -> void:
	_stop_camera_tween()
	_camera_slack = slack
	var from_zoom := zoom
	var from_center := center
	_camera_tween = create_tween().set_trans(Tween.TRANS_SINE).set_ease(Tween.EASE_IN_OUT)
	_camera_tween.tween_method(func(t: float):
		zoom = lerpf(from_zoom, target_zoom, t)
		center = from_center.lerp(target_center, t)
		_apply_camera(), 0.0, 1.0, 0.35)


func _to_screen(p: Vector2) -> Vector2:
	return _origin + p * _scale


func _to_board(p: Vector2) -> Vector2:
	return (p - _origin) / _scale


# --- positions -------------------------------------------------------------

func _spot_pos(key: String) -> Vector2:
	if key.begins_with("p"):
		return _province_token_row(int(key.substr(1)), -1)
	var p: Array = board.spots.get(key, [0, 0])
	return _to_screen(Vector2(p[0], p[1]))


## Screen position of the `slot`-th token inside a province (-1 = the row centre).
func _province_token_row(index: int, slot: int) -> Vector2:
	var r := token_radius()
	var centre := province_screen_pos(index) + Vector2(0, r * 1.7)
	if slot < 0:
		return centre
	var inside := _stacks_in(index)
	if preview.get("key", "") == "p%d" % index and not preview.get("control", false):
		inside += 1
	var per_row := 4
	var row := slot / per_row
	var in_row := mini(inside - row * per_row, per_row)
	var col := slot % per_row
	return centre + Vector2((col - (in_row - 1) / 2.0) * r * 2.15, row * r * 2.15)


func _stack_positions() -> Dictionary:
	var positions := {}
	var slots := {}
	for s in stacks:
		var spot: String = s.spot
		if spot.begins_with("p"):
			var index := int(spot.substr(1))
			var slot: int = slots.get(index, 0)
			slots[index] = slot + 1
			positions[s.key] = _province_token_row(index, slot)
		else:
			positions[s.key] = _spot_pos(spot)
	return positions


func _key_pos(key: String, positions: Dictionary) -> Vector2:
	if key.begins_with("k"):
		return positions.get(key, Vector2.ZERO)
	return _spot_pos(key)


func _province_at(screen: Vector2) -> int:
	var p := _to_board(screen)
	for i in _polys.size():
		if Geometry2D.is_point_in_polygon(p, _polys[i]):
			return i
	return -1


# --- input -----------------------------------------------------------------

## Left clicks act on release so a long press (touch: tap-and-hold) can show the
## province panel instead (REQ-UX-05); a left drag pans the map. A click off every
## target does nothing but report `missed`: it never drops the player's selection.
func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseMotion:
		_on_motion(event)
	elif event is InputEventMouseButton:
		_on_button(event)
	elif event is InputEventMagnifyGesture:
		_zoom_at(event.position, event.factor)
		accept_event()
	elif event is InputEventPanGesture:
		_pan(-event.delta * 12.0)
		accept_event()
	elif event is InputEventScreenTouch or event is InputEventScreenDrag:
		_on_touch(event)


## Two fingers pinch-zoom and pan the map (REQ-UI-06). One finger arrives as an
## emulated mouse (tap, hold, drag), so only the second finger starts a pinch; it also
## cancels the first finger's pending tap.
func _on_touch(event: InputEvent) -> void:
	if event is InputEventScreenTouch:
		if event.pressed:
			_touches[event.index] = event.position
		else:
			_touches.erase(event.index)
		_pinch_distance = _finger_spread()
		if _touches.size() >= 2:
			_press_consumed = true
			_press_time = -1.0
		return
	var two := _touches.size() >= 2
	var old_center := _finger_center() if two else Vector2.ZERO
	_touches[event.index] = event.position
	if not two:
		return
	var new_center := _finger_center()
	_pan(new_center - old_center)
	var spread := _finger_spread()
	if _pinch_distance > 0.0 and spread > 0.0:
		_zoom_at(new_center, spread / _pinch_distance)
	_pinch_distance = spread
	accept_event()


func _finger_spread() -> float:
	var points: Array = _touches.values()
	return (points[0] as Vector2).distance_to(points[1]) if points.size() >= 2 else 0.0


func _finger_center() -> Vector2:
	var points: Array = _touches.values()
	return ((points[0] as Vector2) + (points[1] as Vector2)) / 2.0


func _on_motion(event: InputEventMouseMotion) -> void:
	if _drag_button != MOUSE_BUTTON_NONE:
		if not _dragging and event.position.distance_to(_press_pos) > DRAG_START:
			_dragging = true
			_press_time = -1.0
		if _dragging and _touches.size() < 2:
			_pan(event.relative)
			accept_event()
			return
	_update_hover(event.position)


func _on_button(event: InputEventMouseButton) -> void:
	match event.button_index:
		MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN:
			if event.pressed:
				var step := 1.15 if event.button_index == MOUSE_BUTTON_WHEEL_UP else 1.0 / 1.15
				_zoom_at(event.position, pow(step, maxf(event.factor, 1.0)))
			accept_event()
		MOUSE_BUTTON_RIGHT:
			if event.pressed:
				cancelled.emit()
			accept_event()
		MOUSE_BUTTON_MIDDLE:
			_drag_button = MOUSE_BUTTON_MIDDLE if event.pressed else MOUSE_BUTTON_NONE
			_dragging = event.pressed
			_press_pos = event.position
			accept_event()
		MOUSE_BUTTON_LEFT:
			if event.pressed:
				_press_pos = event.position
				_press_time = Time.get_ticks_msec() / 1000.0
				_press_consumed = false
				_dragging = false
				_drag_button = MOUSE_BUTTON_LEFT
			else:
				var was_press := _press_time >= 0.0 and not _press_consumed and not _dragging
				_press_time = -1.0
				_dragging = false
				_drag_button = MOUSE_BUTTON_NONE
				if was_press:
					_click(event.position)
			accept_event()


func _click(screen: Vector2) -> void:
	if pick_provinces:
		var province := _province_at(screen)
		if province >= 0:
			province_picked.emit(province)
			return
	var key := _target_at(screen)
	if key != "":
		key_clicked.emit(key)
		return
	if hints:
		var page := _hint_at(screen)
		if page != "":
			codex_requested.emit(page)
			return
	if targets.is_empty():
		var region := _marker_at(screen)
		if region >= 0:
			codex_requested.emit(board.regions[region].page)
		return
	missed.emit()


func _marker_at(screen: Vector2) -> int:
	var p := _to_board(screen)
	for i in _slot_rects.size():
		if (_slot_rects[i] as Rect2).grow(1.5).has_point(p):
			return i
	return -1


## Map icon height: whole multiples of the 12 px art, growing with the zoom.
func _icon_px() -> float:
	return 12.0 * maxf(1.0, floorf(token_radius() / 11.0))


func _name_size() -> int:
	return int(clampf(5.6 * _scale, 11.0, 20.0))


## The (i) mark sits just right of the province name.
func _hint_pos(index: int) -> Vector2:
	var r := token_radius()
	var width := _font.get_string_size(board.provinces[index].name, HORIZONTAL_ALIGNMENT_LEFT, -1, _name_size()).x
	return province_screen_pos(index) + Vector2(width / 2.0 + r * 0.7, -r * 1.75)


func _hint_at(screen: Vector2) -> String:
	for i in board.provinces.size():
		if screen.distance_to(_hint_pos(i)) < token_radius() * 0.6:
			return board.provinces[i].page
	return ""


func _target_at(screen: Vector2) -> String:
	var positions := _stack_positions()
	var reach := token_radius() * 1.35
	var best := ""
	var best_distance := INF
	for key in targets:
		if key.begins_with("p") and not _spot_is_token_target(key):
			continue
		var d := screen.distance_to(_key_pos(key, positions))
		if d < reach and d < best_distance:
			best = key
			best_distance = d
	if best != "":
		return best
	var province := _province_at(screen)
	if province >= 0 and targets.has("p%d" % province):
		return "p%d" % province
	return ""


## Province keys are spots for tokens during placement; elsewhere (setup, cards) the
## whole province is the target.
func _spot_is_token_target(key: String) -> bool:
	return targets.get(key, null) is bool


func _update_hover(screen: Vector2) -> void:
	var kind := ""
	var key := ""
	var positions := _stack_positions()
	for s in stacks:
		if screen.distance_to(positions[s.key]) < token_radius() * 1.1:
			kind = "stack"
			key = s.key
	if kind == "" and not targets.is_empty():
		for mark in special_spots:
			if screen.distance_to(_special_mark_pos(mark, positions)) < token_radius() * 0.9:
				kind = "special_spot"
				key = mark.key
	if kind == "":
		var region := _marker_at(screen)
		if region >= 0:
			kind = "region"
			key = str(region)
	if kind == "":
		var province := _province_at(screen)
		if province >= 0:
			kind = "province"
			key = str(province)
	if kind != _hover_kind or key != _hover_key:
		_hover_kind = kind
		_hover_key = key
		hovered.emit(kind, key)
		queue_redraw()


# --- drawing ---------------------------------------------------------------

func _province_state(index: int) -> Dictionary:
	if overrides.has(index):
		return overrides[index]
	var provinces: Array = view.get("provinces", [])
	if index < provinces.size():
		return provinces[index]
	return {}


func _screen_poly(index: int) -> PackedVector2Array:
	var points := PackedVector2Array()
	for p in _polys[index]:
		points.append(_to_screen(p))
	return points


func _seat_color(seat: int) -> Color:
	return clan_colors[seat] if seat >= 0 and seat < clan_colors.size() else Color.GRAY


func _seat_clan(seat: int) -> String:
	return clan_names[seat] if seat >= 0 and seat < clan_names.size() else ""


func _draw() -> void:
	if board.is_empty():
		return
	var extent := _extent()
	var outer := Rect2(_to_screen(extent.position), extent.size * _scale)
	_cv.draw_style_box(_frame_box, outer.grow(FRAME_WIDTH))
	_draw_slot_strip()
	for i in _polys.size():
		_draw_land(i)
	_draw_edges()
	for i in _polys.size():
		_draw_province_marks(i)
	for i in _polys.size():
		_draw_province_info(i)
	_draw_slots()
	if hints:
		for i in _polys.size():
			Glyphs.info(_cv, _hint_pos(i), token_radius() * 0.45, Color("#3c6e9e"))
	var positions := _stack_positions()
	_draw_threats(positions)
	for s in stacks:
		if not hidden_keys.has(s.key):
			_draw_stack(s, positions[s.key])
	_draw_clan_highlight(positions)


## Pulsing glow on every legal spot and target (REQ-GLOW-01), on its own layer.
func _draw_glow() -> void:
	if board.is_empty() or targets.is_empty():
		return
	_cv = _glow
	var positions := _stack_positions()
	_draw_targets(positions)
	_draw_special_spots(positions)
	_cv = self


## Picked targets, the placement preview and focus pulses, on their own layer.
func _draw_fx() -> void:
	if board.is_empty():
		return
	_cv = _fx
	if focus_province >= 0:
		var pulse := 0.25 + 0.2 * sin(Time.get_ticks_msec() / 90.0)
		_cv.draw_colored_polygon(_screen_poly(focus_province), Color(focus_color, pulse))
	_draw_picked(_stack_positions())
	_draw_preview()
	_cv = self


## Land keeps its region color under a light terrain texture (REQ-ART-02); lasting
## effects lie over it (REQ-ART-04). Owners never recolor land (REQ-ART-03).
func _draw_land(index: int) -> void:
	var points := _screen_poly(index)
	var land: Color = _land[index]
	if _hover_kind == "province" and _hover_key == str(index):
		land = land.lightened(0.15)
	_cv.draw_colored_polygon(points, land)
	var uvs := PackedVector2Array()
	for p in _polys[index]:
		uvs.append(p / TERRAIN_UNITS)
	_cv.draw_colored_polygon(points, Color.WHITE, uvs, _terrain[index])
	match _province_state(index).get("special", ""):
		"Scorched earth":
			_draw_spread(index, points, "overlays/ash")
		"Peace":
			_draw_spread(index, points, "overlays/fog")
	if highlighted.has(index):
		_cv.draw_colored_polygon(points, Color(1, 1, 0.8, 0.28))
	if targets.has("p%d" % index) and not _spot_is_token_target("p%d" % index):
		_cv.draw_colored_polygon(points, Color(1, 1, 1, 0.16))


## A lasting overlay (scorched ash, peace fog) densest at the label and fading out:
## the texture covers ~70% of its radius, and the radius reaches the province's
## farthest corner (REQ-ART-04, REQ-ART-13).
func _draw_spread(index: int, points: PackedVector2Array, texture: String, alpha := 1.0) -> void:
	var a: Array = board.provinces[index].anchor
	var anchor := Vector2(a[0], a[1])
	var radius := 1.0
	for p in _polys[index]:
		radius = maxf(radius, anchor.distance_to(p))
	radius *= 0.82
	var uvs := PackedVector2Array()
	for p in _polys[index]:
		uvs.append(((p - anchor) / radius * 0.5 + Vector2(0.5, 0.5)).clamp(Vector2.ZERO, Vector2.ONE))
	_cv.draw_colored_polygon(points, Color(1, 1, 1, alpha), uvs, Art.tex(texture))


func _draw_province_marks(index: int) -> void:
	if highlighted.has(index):
		var ring := _screen_poly(index)
		ring.append(ring[0])
		_cv.draw_polyline(ring, highlight_color, 3.0, true)


## A clan's tokens ringed in its color while its leaderboard row is hovered (REQ-HOV-02).
func _draw_clan_highlight(positions: Dictionary) -> void:
	var r := token_radius()
	for key in highlighted_stacks:
		if positions.has(key):
			_cv.draw_arc(positions[key], r * 1.35, 0, TAU, 28, highlight_color, 3.0, true)


func _draw_slot_strip() -> void:
	var top := _to_screen(Vector2(-SLOT_STRIP, 0))
	var bottom := _to_screen(Vector2(0, float(board.height)))
	var strip := Rect2(top, bottom - top)
	_cv.draw_rect(strip, Color("#3a2a1c"))
	_cv.draw_line(Vector2(strip.end.x, strip.position.y), strip.end, INK, 2.0)


## Region-card slots (REQ-CARD-05, states as REQ-CARD-03): a face-down card in its
## slot, an empty slot with the holder's mon while held, a crossed slot once played.
func _draw_slots() -> void:
	var markers: Array = view.get("region_cards", [])
	for i in mini(markers.size(), _slot_rects.size()):
		var m: Dictionary = markers[i]
		var box: Rect2 = _slot_rects[i]
		var rect := Rect2(_to_screen(box.position), box.size * _scale)
		var region_id: String = board.regions[i].id
		var state: String = m.get("state", "none")
		_cv.draw_rect(rect.grow(2), Color("#1f160e"))
		var icon_h := maxf(12.0, floorf(rect.size.x * 0.75 / 12.0) * 12.0)
		match state:
			"board":
				_cv.draw_rect(rect, Color("#6b4a26"))
				_cv.draw_rect(rect.grow(-3), Color("#c9a45c"), false, 1.0)
				_icon(Art.region_icon(region_id), rect.get_center(), icon_h)
			"mine", "held":
				_cv.draw_rect(rect, Color(_seat_color(int(m.holder)), 0.35))
				_icon(Art.region_icon(region_id), rect.get_center() - Vector2(0, rect.size.y * 0.2), icon_h, Color(1, 1, 1, 0.5))
				_icon(Art.clan_icon(_seat_clan(int(m.holder)), true), rect.get_center() + Vector2(0, rect.size.y * 0.24), 12.0)
			"played":
				_icon(Art.region_icon(region_id), rect.get_center(), icon_h, Color(1, 1, 1, 0.3))
				_cv.draw_line(rect.position, rect.end, Color("#c8c0b0", 0.7), 2.0, true)
				_cv.draw_line(Vector2(rect.end.x, rect.position.y), Vector2(rect.position.x, rect.end.y), Color("#c8c0b0", 0.7), 2.0, true)
			_:
				_icon(Art.region_icon(region_id), rect.get_center(), icon_h, Color(1, 1, 1, 0.2))
		_cv.draw_rect(rect, INK, false, 1.0)
		if (_hover_kind == "region" and _hover_key == str(i)) or highlighted_region == i:
			_cv.draw_rect(rect.grow(2), Color.WHITE, false, 2.0)


func _draw_picked(positions: Dictionary) -> void:
	var r := token_radius()
	var pulse := 0.6 + 0.4 * sin(Time.get_ticks_msec() / 150.0)
	for key in picked:
		if key.begins_with("p"):
			var ring := _screen_poly(int(key.substr(1)))
			ring.append(ring[0])
			_cv.draw_polyline(ring, Color(PICKED, pulse), 4.0, true)
			_caption(province_screen_pos(int(key.substr(1))) + Vector2(0, r * 3.3), picked[key])
		else:
			var pos := _key_pos(key, positions)
			_cv.draw_arc(pos, r * 1.45, 0, TAU, 28, Color(PICKED, pulse), 4.0, true)
			_caption(pos + Vector2(0, r * 2.3), picked[key])


func _caption(pos: Vector2, text: String) -> void:
	if text == "":
		return
	var font_size := 12
	var w := _font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x + 10
	var rect := Rect2(pos - Vector2(w / 2, 9), Vector2(w, 18))
	_cv.draw_rect(rect, Color(0.1, 0.1, 0.12, 0.85))
	_cv.draw_rect(rect, PICKED, false, 1.0)
	_text(pos, text, font_size, Color.WHITE, false)


func _draw_preview() -> void:
	if preview.is_empty():
		return
	var key: String = preview.key
	var r := token_radius()
	var seat := int(preview.get("seat", 0))
	var pulse := 0.6 + 0.25 * sin(Time.get_ticks_msec() / 140.0)
	var ring := LEGAL if preview.get("legal", true) else WARN
	var pos := key_screen_pos(key)
	if preview.get("control", false):
		_draw_control_tile(pos, r * 0.95, seat, 1, false, pulse)
		_cv.draw_arc(pos, r * 1.6, 0, TAU, 28, ring, 3.0, true)
		return
	if key.begins_with("k"):
		var bpos := pos + Vector2(r * 0.95, r * 0.35)
		_cv.draw_circle(bpos, r * 0.6, Color("#fff6d6", pulse + 0.2))
		_text(bpos, preview.get("label", ""), int(r * 0.8), INK, false)
		_cv.draw_arc(bpos, r * 0.75, 0, TAU, 20, ring, 2.5, true)
		return
	if key.begins_with("b"):
		_draw_arrow(pos, key, _seat_color(seat).darkened(0.3))
	_draw_token(pos, r, seat, preview.get("kind", ""), preview.get("label", ""), true, pulse)
	_cv.draw_arc(pos, r * 1.25, 0, TAU, 28, ring, 3.0, true)


func _draw_edges() -> void:
	var widths := {"province": 1.0, "region": clampf(1.3 * _scale, 2.0, 4.0), "coast": 2.0, "frame": 2.0}
	var colors := {
		"province": Color(INK, 0.35), "region": Color(INK, 0.9), "coast": Color("#24506a"), "frame": INK,
	}
	for edge in board.edges:
		var a := _to_screen(Vector2(edge.a[0], edge.a[1]))
		var b := _to_screen(Vector2(edge.b[0], edge.b[1]))
		_cv.draw_line(a, b, colors[edge.kind], widths[edge.kind], true)


func _text(pos: Vector2, text: String, font_size: int, color: Color, outline := true) -> void:
	var width := _font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
	var at := Vector2(pos.x - width / 2.0, pos.y + font_size * 0.35)
	if outline:
		_cv.draw_string_outline(_font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, 4, Color(1, 1, 1, 0.8))
	_cv.draw_string(_font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, color)


## Pixel icon centered at `c`, scaled by whole steps so it stays crisp.
func _icon(texture: Texture2D, c: Vector2, height: float, modulate := Color.WHITE) -> void:
	if texture == null:
		return
	var tex_size := texture.get_size()
	var step := maxf(1.0, floorf(height / tex_size.y))
	var s := tex_size * step
	_cv.draw_texture_rect(texture, Rect2((c - s / 2.0).round(), s), false, modulate)


func _draw_province_info(index: int) -> void:
	var info: Dictionary = board.provinces[index]
	var state := _province_state(index)
	var r := token_radius()
	var anchor := province_screen_pos(index)
	var name_size := _name_size()
	var name_pos := anchor + Vector2(0, -r * 1.75)
	_text(name_pos, info.name, name_size, INK)
	if info.capital_of != "":
		var name_width := _font.get_string_size(info.name, HORIZONTAL_ALIGNMENT_LEFT, -1, name_size).x
		_icon(Art.icon("crown"), name_pos + Vector2(-name_width / 2.0 - _icon_px() * 0.75, 0), _icon_px())
	var px := _icon_px()
	var unit := r * 0.95
	for item in _info_row(index, state):
		var c: Vector2 = item.c
		match item.type:
			"flowers":
				for f in item.n:
					_icon(Art.icon("honor"), Vector2(item.x + px / 2.0 + f * (px + 1.0), c.y), px)
			"defense":
				_icon(Art.icon("shield"), c, px)
				_text(c - Vector2(0, px * 0.08), str(item.n), int(px * 0.8), Color.WHITE, false)
			"control":
				if not hidden_control.has(index):
					_draw_control_tile(c, unit, item.seat, item.n, item.up, 1.0)
			"special":
				_icon(Art.icon(Art.SPECIAL_ICON.get(item.name, "warning")), c, px * 1.5)


## The row at a province's centre: honor (flowers), printed defense, control tokens,
## special token; each item gets its left edge `x` and centre `c` on screen.
func _info_row(index: int, state: Dictionary) -> Array:
	var info: Dictionary = board.provinces[index]
	var items: Array = []
	if int(info.flowers) > 0:
		items.append({"type": "flowers", "n": int(info.flowers)})
	if int(info.defense) > 0:
		items.append({"type": "defense", "n": int(info.defense)})
	var controller := int(state.get("controller", -1))
	if controller >= 0:
		if int(state.face_down) > 0:
			items.append({"type": "control", "n": int(state.face_down), "up": false, "seat": controller})
		if int(state.face_up) > 0:
			items.append({"type": "control", "n": int(state.face_up), "up": true, "seat": controller})
	var special: String = state.get("special", "")
	if special != "":
		items.append({"type": "special", "name": special})
	var r := token_radius()
	var unit := r * 0.95
	var px := _icon_px()
	var total := 0.0
	for item in items:
		var w := px * 1.3
		if item.type == "flowers":
			w = (px + 1.0) * item.n
		elif item.type == "control":
			w = maxf(unit * 2.0, px * 1.4)
		item["w"] = w
		total += w + 3.0
	var anchor := province_screen_pos(index)
	var x := anchor.x - total / 2.0
	var y := anchor.y - r * 0.25
	for item in items:
		item["x"] = x
		item["c"] = Vector2(x + item.w / 2.0, y)
		x += item.w + 3.0
	return items


## Where a province's first control tile sits, or its label when it has none.
func control_pos(index: int) -> Vector2:
	for item in _info_row(index, _province_state(index)):
		if item.type == "control":
			return item.c
	return province_screen_pos(index) - Vector2(0, token_radius() * 0.25)


## A control token (REQ-ART-03): a square tile with the clan mon. Face-down is dark
## lacquer with a muted mon; face-up has a gold rim and a bright mon.
func _draw_control_tile(c: Vector2, half: float, seat: int, n: int, face_up: bool, alpha: float) -> void:
	var tile := Art.tex("tokens/control_up" if face_up else "tokens/control_down")
	var side := maxf(16.0, roundf(half * 2.0 / 16.0) * 16.0)
	var rect := Rect2((c - Vector2(side, side) / 2.0).round(), Vector2(side, side))
	_cv.draw_texture_rect(tile, rect, false, Color(1, 1, 1, alpha))
	var mon := Art.clan_icon(_seat_clan(seat), not face_up)
	_icon(mon, c, side * 0.75, Color(1, 1, 1, alpha if face_up else alpha * 0.85))
	if n > 1:
		var badge := rect.end - Vector2(2, 2)
		_cv.draw_circle(badge, 6.0, INK)
		_text(badge + Vector2(0, -0.5), str(n), 10, Color.WHITE, false)


## A combat token: a disc in the owner's clan color with the unit sprite when its face
## is known to me (REQ-ART-05), else the clan mon (the token's back).
func _draw_token(pos: Vector2, r: float, seat: int, kind: String, label: String, known: bool, alpha := 1.0) -> void:
	var color := _seat_color(seat)
	if not known:
		color = color.darkened(0.35)
	_cv.draw_circle(pos + Vector2(1.5, 2), r, Color(0, 0, 0, 0.3 * alpha))
	var disc := Art.tex("tokens/disc")
	_cv.draw_texture_rect(disc, Rect2(pos - Vector2(r, r), Vector2(r, r) * 2), false, Color(color, alpha))
	if known and kind != "":
		var sprite := Art.unit(kind)
		var step := maxf(1.0, floorf(r * 1.6 / 16.0))
		var s := Vector2(16, 16) * step
		_cv.draw_texture_rect(sprite, Rect2((pos - s / 2.0 - Vector2(0, r * 0.08)).round(), s), false, Color(1, 1, 1, alpha))
		var number := label.right(1) if label.length() > 1 and label.right(1).is_valid_int() else ""
		if number != "":
			var at := pos + Vector2(r * 0.62, r * 0.55)
			_cv.draw_circle(at, maxf(5.5, r * 0.36), Color(INK, alpha))
			_text(at + Vector2(0, -0.5), number, int(clampf(r * 0.6, 9, 14)), Color(1, 1, 1, alpha), false)
	else:
		_icon(Art.clan_icon(_seat_clan(seat), true), pos, r * 1.3, Color(1, 1, 1, 0.75 * alpha))


func _draw_threats(positions: Dictionary) -> void:
	var r := token_radius()
	for t in threats:
		var color := THREAT_DEFENDED if t.defended else THREAT_OPEN
		for key in t.get("keys", []):
			if not positions.has(key):
				continue
			var pos: Vector2 = positions[key]
			_cv.draw_circle(pos, r * 1.55, Color(color, 0.22))
			_cv.draw_arc(pos, r * 1.4, 0, TAU, 28, Color(color, 0.9), 2.5, true)


## Legal spots glow (REQ-GLOW-01): a soft pulsing halo on empty spots, a glowing ring
## around target tokens, a glowing outline around target provinces.
func _draw_targets(positions: Dictionary) -> void:
	var r := token_radius()
	var pulse := 0.65 + 0.35 * sin(Time.get_ticks_msec() / 260.0)
	for key in targets:
		var legal: bool = targets[key] if targets[key] is bool else true
		var color := LEGAL if legal else WARN
		if legal and raid_needs.has(key):
			color = RAID_NEEDS
		if key.begins_with("p") and not _spot_is_token_target(key):
			var ring := _screen_poly(int(key.substr(1)))
			ring.append(ring[0])
			_cv.draw_polyline(ring, Color(color.lightened(0.3), 0.18 * pulse), 10.0, true)
			_cv.draw_polyline(ring, Color(color.lightened(0.3), 0.35 * pulse), 6.0, true)
			_cv.draw_polyline(ring, color.lightened(0.2), 2.5, true)
			continue
		var pos := _key_pos(key, positions)
		if key.begins_with("k"):
			for i in 4:
				_cv.draw_arc(pos, r * (1.2 + i * 0.16), 0, TAU, 32, Color(color.lightened(0.35), (0.75 - i * 0.17) * pulse), maxf(2.0, r * 0.22), true)
			_cv.draw_arc(pos, r * 1.15, 0, TAU, 32, color.lightened(0.2), 2.5, true)
			continue
		var halo := r * (2.6 + 0.3 * pulse)
		_cv.draw_texture_rect(_glow_texture, Rect2(pos - Vector2(halo, halo), Vector2(halo, halo) * 2), false, Color(color.lightened(0.35), 0.75 * pulse))
		_cv.draw_circle(pos, r * 0.95, Color(color, 0.4))
		_cv.draw_arc(pos, r * 1.05, 0, TAU, 28, color.lightened(0.25), 2.0, true)
		if key.begins_with("b"):
			_draw_arrow(pos, key, color)
		if legal and raid_needs.has(key):
			# A small shinobi beside the spot: this raid only triggers with one inside.
			var at := pos + Vector2(r * 1.15, -r * 1.15)
			_cv.draw_circle(at, r * 0.7, Color(RAID_NEEDS, 0.9))
			_icon(Art.unit("shinobi"), at, 16.0)


## REQ-GLOW-02: a special token's icon where it changes placement. A spot it closes
## shows the icon struck through where the glow would have been; a spot it opens
## carries the icon beside its glow.
func _draw_special_spots(positions: Dictionary) -> void:
	var r := token_radius()
	for mark in special_spots:
		var icon := Art.icon(Art.SPECIAL_ICON.get(mark.special, "warning"))
		var at := _special_mark_pos(mark, positions)
		if mark.opens:
			_cv.draw_circle(at, r * 0.7, Color(LEGAL, 0.9))
			_icon(icon, at, r * 1.0)
			continue
		_cv.draw_circle(at, r * 0.8, Color(0.1, 0.08, 0.08, 0.55))
		_icon(icon, at, r * 1.1, Color(1, 1, 1, 0.85))
		var d := Vector2(r * 0.6, -r * 0.6)
		_cv.draw_line(at - d, at + d, Color(WARN, 0.9), maxf(2.0, r * 0.14), true)
		_cv.draw_arc(at, r * 0.82, 0, TAU, 24, Color(WARN, 0.9), maxf(1.5, r * 0.1), true)


func _special_mark_pos(mark: Dictionary, positions: Dictionary) -> Vector2:
	var pos := _key_pos(mark.key, positions)
	if mark.opens and targets.has(mark.key):
		var r := token_radius()
		return pos + Vector2(-r * 1.15, -r * 1.15)
	return pos


func _draw_arrow(pos: Vector2, border_key: String, color: Color) -> void:
	var to := int(border_key.split("_")[1])
	var dir := (province_screen_pos(to) - pos).normalized()
	var r := token_radius()
	var tip := pos + dir * r * 1.9
	var side := dir.orthogonal() * r * 0.45
	_cv.draw_colored_polygon(PackedVector2Array([tip, tip - dir * r * 0.7 + side, tip - dir * r * 0.7 - side]), color)
	_cv.draw_polyline(PackedVector2Array([tip, tip - dir * r * 0.7 + side, tip - dir * r * 0.7 - side, tip]), INK, 1.0, true)


func _draw_stack(s: Dictionary, pos: Vector2) -> void:
	var r := token_radius()
	var seat := int(s.owner)
	var face: String = s.get("face", "")
	var peeked: String = s.get("peeked", "")
	if s.spot.begins_with("b"):
		_draw_arrow(pos, s.spot, _seat_color(seat).darkened(0.3))
	var kind: String = s.get("kind", "")
	if face == "" and peeked != "":
		kind = s.get("peeked_kind", "")
	_draw_token(pos, r, seat, kind, face if face != "" else peeked, face != "" or (peeked != "" and kind != ""))
	if peeked != "":
		var eye := "dev_eye" if s.get("dev_revealed", false) else "eye"
		_icon(Art.icon(eye), pos + Vector2(-r * 0.75, -r * 0.75), 12.0)
	var blessings: Array = s.get("blessings", [])
	for i in blessings.size():
		var bpos := pos + Vector2(r * 1.0, -r * 0.45 + i * r * 0.8)
		_cv.draw_circle(bpos, r * 0.5, Color("#fff6d6"))
		_cv.draw_arc(bpos, r * 0.5, 0, TAU, 12, INK, 1.0, true)
		_text(bpos, blessings[i], int(clampf(r * 0.7, 9, 13)), INK, false)
	if _hover_kind == "stack" and _hover_key == s.key:
		_cv.draw_arc(pos, r * 1.2, 0, TAU, 28, Color.WHITE, 2.0, true)
