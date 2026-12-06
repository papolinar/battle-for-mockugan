## A button that draws a simple vector icon (check, cross, star, info) so it needs no
## font glyphs or image assets (art comes in M6.5).
class_name IconButton
extends Button

var icon_kind := "check"
var icon_color := Color.WHITE


static func make(kind: String, color: Color, tip: String, side := 34.0) -> IconButton:
	var b := IconButton.new()
	b.icon_kind = kind
	b.icon_color = color
	b.tooltip_text = tip
	b.custom_minimum_size = Vector2(side, side)
	b.focus_mode = Control.FOCUS_NONE
	return b


func _draw() -> void:
	var c := size / 2
	var r := minf(size.x, size.y) * 0.3
	var w := maxf(2.0, r * 0.32)
	match icon_kind:
		"check":
			draw_polyline(PackedVector2Array([c + Vector2(-r, 0), c + Vector2(-r * 0.3, r * 0.7), c + Vector2(r, -r * 0.7)]), icon_color, w, true)
		"cross":
			draw_line(c + Vector2(-r, -r) * 0.8, c + Vector2(r, r) * 0.8, icon_color, w, true)
			draw_line(c + Vector2(r, -r) * 0.8, c + Vector2(-r, r) * 0.8, icon_color, w, true)
		"star":
			Glyphs.star(self, c, r * 1.1, icon_color)
		"info":
			Glyphs.info(self, c, r * 1.1, icon_color)
		"menu":
			for i in 3:
				var y := c.y + (i - 1) * r * 0.75
				draw_line(Vector2(c.x - r, y), Vector2(c.x + r, y), icon_color, w * 0.8, true)
