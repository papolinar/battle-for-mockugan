## A small board map for the Codex (REQ-WIKI-10): every province outline at a glance,
## with the page's province or region lit. Drawn from the board geometry only.
class_name MiniMap
extends Control

const SEA := Color("#26445e")
const LAND := Color("#8d8270")
const REGION := Color("#c9b98f")
const SELECTED := Color("#ffe08a")
const EDGE := Color(0.1, 0.09, 0.1, 0.9)

var _outlines: Array = []      # province index -> PackedVector2Array (board units)
var _regions: Array = []       # province index -> region index
var _bounds := Rect2()
var _selected: Array = []
var _region := -1


func setup(board_data: Dictionary) -> void:
	_outlines.clear()
	_regions.clear()
	var first := true
	for p in board_data.get("provinces", []):
		var points := PackedVector2Array()
		for xy in p.outline:
			var v := Vector2(xy[0], xy[1])
			points.append(v)
			_bounds = Rect2(v, Vector2.ZERO) if first else _bounds.expand(v)
			first = false
		_outlines.append(points)
		_regions.append(int(p.region))
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	queue_redraw()


## Lights `provinces`; `region` (or -1) tints the rest of that region.
func select(provinces: Array, region: int) -> void:
	_selected = provinces
	_region = region
	queue_redraw()


func _draw() -> void:
	if _outlines.is_empty() or _bounds.size.x <= 0.0:
		return
	draw_rect(Rect2(Vector2.ZERO, size), SEA)
	var pad := 6.0
	var scale := minf((size.x - pad * 2) / _bounds.size.x, (size.y - pad * 2) / _bounds.size.y)
	var offset := (size - _bounds.size * scale) / 2 - _bounds.position * scale
	for i in _outlines.size():
		var points := PackedVector2Array()
		for p in _outlines[i]:
			points.append(p * scale + offset)
		var fill := LAND
		if _selected.has(i):
			fill = SELECTED
		elif _regions[i] == _region:
			fill = REGION
		draw_colored_polygon(points, fill)
		points.append(points[0])
		draw_polyline(points, EDGE, 1.0, true)
