## A played region card (REQ-ANIM-08): it appears face down over the board, flips to
## its face, then flies toward what it changed and fades. Pure presentation; the
## caller decides where the card goes and what happens when it gets there.
class_name CardPlayOverlay
extends Control

## Seconds the animation takes at normal speed (before `factor`).
const DURATION := 0.25 + 0.25 + 0.3 + 1.1 + 0.4


func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE


## Plays one card. `data` is CardView data; `center` and `target` are positions in
## this overlay's space. `on_fly` runs as the card starts flying to `target`.
func play(data: Dictionary, caption: String, center: Vector2, target: Vector2, factor: float, on_fly: Callable) -> void:
	for child in get_children():
		child.queue_free()
	var f := maxf(factor, 0.3)
	var width := minf(200.0, (get_viewport_rect().size.y - 160.0) / 1.4)
	var holder := Control.new()
	holder.mouse_filter = Control.MOUSE_FILTER_IGNORE
	holder.custom_minimum_size = Vector2(width, width * 1.4)
	holder.size = holder.custom_minimum_size
	holder.position = center - holder.size / 2
	holder.pivot_offset = holder.size / 2
	add_child(holder)
	var front := CardView.make(data, width)
	front.mouse_filter = Control.MOUSE_FILTER_IGNORE
	front.visible = false
	holder.add_child(front)
	var back := _card_back(holder.size, CardView.FRAMES.get(data.get("kind", "region"), Color.GRAY))
	holder.add_child(back)
	var who := Label.new()
	who.text = caption
	who.add_theme_font_size_override("font_size", 16)
	who.add_theme_color_override("font_color", Color.WHITE)
	who.add_theme_color_override("font_outline_color", Color.BLACK)
	who.add_theme_constant_override("outline_size", 6)
	who.position = Vector2(0, -26)
	holder.add_child(who)
	holder.modulate.a = 0.0
	holder.scale = Vector2(0.7, 0.7)
	var tween := create_tween()
	tween.tween_property(holder, "modulate:a", 1.0, 0.2 * f)
	tween.parallel().tween_property(holder, "scale", Vector2.ONE, 0.25 * f).set_trans(Tween.TRANS_BACK).set_ease(Tween.EASE_OUT)
	tween.tween_interval(0.25 * f)
	tween.tween_property(holder, "scale:x", 0.0, 0.15 * f).set_trans(Tween.TRANS_SINE)
	tween.tween_callback(func():
		back.visible = false
		front.visible = true)
	tween.tween_property(holder, "scale:x", 1.0, 0.15 * f).set_trans(Tween.TRANS_SINE)
	tween.tween_interval(1.1 * f)
	tween.tween_callback(on_fly)
	tween.tween_property(holder, "position", target - holder.size * 0.1, 0.4 * f).set_trans(Tween.TRANS_SINE).set_ease(Tween.EASE_IN)
	tween.parallel().tween_property(holder, "scale", Vector2(0.2, 0.2), 0.4 * f).set_trans(Tween.TRANS_SINE).set_ease(Tween.EASE_IN)
	tween.parallel().tween_property(holder, "modulate:a", 0.0, 0.4 * f)
	tween.tween_callback(holder.queue_free)


## A face-down card: the frame color with the card-back icon.
func _card_back(card_size: Vector2, frame: Color) -> Control:
	var back := PanelContainer.new()
	back.mouse_filter = Control.MOUSE_FILTER_IGNORE
	back.custom_minimum_size = card_size
	back.size = card_size
	var style := StyleBoxFlat.new()
	style.bg_color = frame.darkened(0.25)
	style.border_color = Art.INK
	style.set_border_width_all(2)
	style.set_corner_radius_all(6)
	back.add_theme_stylebox_override("panel", style)
	var icon := Art.sprite(Art.icon("card"), card_size.x / 30.0)
	icon.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	icon.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	back.add_child(icon)
	return back
