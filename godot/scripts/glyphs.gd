## Small vector glyphs drawn on any CanvasItem (stars, info marks).
## Shapes are placeholders until the M6.5 art pass.
class_name Glyphs
extends RefCounted

const INK := Color("#2a2622")


static func star(item: CanvasItem, c: Vector2, r: float, color: Color) -> void:
	var pts := PackedVector2Array()
	for i in 10:
		var rr := r if i % 2 == 0 else r * 0.45
		var ang := -PI / 2 + i * PI / 5
		pts.append(c + Vector2(cos(ang), sin(ang)) * rr)
	item.draw_colored_polygon(pts, color)
	pts.append(pts[0])
	item.draw_polyline(pts, INK, 1.0, true)


static func info(item: CanvasItem, c: Vector2, r: float, color: Color) -> void:
	item.draw_circle(c, r, color)
	item.draw_arc(c, r, 0, TAU, 20, INK, 1.0, true)
	item.draw_circle(c + Vector2(0, -r * 0.45), r * 0.16, Color.WHITE)
	item.draw_line(c + Vector2(0, -r * 0.12), c + Vector2(0, r * 0.55), Color.WHITE, maxf(1.5, r * 0.28))
