## Records what the game draws into images (REQ-GALLERY-01). Built to be reused: the
## art gallery uses it now, screenshot-style integration tests can later drive the
## same calls. Needs a real renderer (not `--headless`); run with `--fixed-fps` so
## every run steps the same frames and timing stays repeatable.
class_name FrameCapture
extends Node


## The visible viewport, cropped to `rect` (in viewport coordinates, not pixels:
## HiDPI windows render more pixels than the canvas size).
func grab(rect: Rect2) -> Image:
	await RenderingServer.frame_post_draw
	var image := get_viewport().get_texture().get_image()
	var ratio := Vector2(image.get_size()) / get_viewport().get_visible_rect().size
	var pixels := Rect2i(Vector2i(rect.position * ratio), Vector2i(rect.size * ratio))
	pixels = pixels.intersection(Rect2i(Vector2i.ZERO, image.get_size()))
	var out := image.get_region(pixels)
	out.convert(Image.FORMAT_RGBA8)
	if out.get_size() != Vector2i(rect.size):
		out.resize(int(rect.size.x), int(rect.size.y), Image.INTERPOLATE_NEAREST)
	return out


## `frames` images of `rect`, one every `step` rendered frames.
func record(rect: Rect2, frames: int, step := 2) -> Array[Image]:
	var out: Array[Image] = []
	for i in frames:
		for skip in step - 1:
			await RenderingServer.frame_post_draw
		out.append(await grab(rect))
	return out


## Lays frames out in a grid (`columns` wide) so long clips stay under texture size
## limits; returns the column count used.
static func save_sheet(frames: Array[Image], path: String, scale := 1.0) -> int:
	if frames.is_empty():
		return 0
	var size := Vector2i(Vector2(frames[0].get_size()) * scale)
	var columns := mini(frames.size(), maxi(1, 8192 / maxi(size.x, 1)))
	var rows := ceili(frames.size() / float(columns))
	var sheet := Image.create(size.x * columns, size.y * rows, false, Image.FORMAT_RGBA8)
	for i in frames.size():
		var frame := frames[i]
		if scale != 1.0:
			frame = frame.duplicate()
			frame.resize(size.x, size.y, Image.INTERPOLATE_BILINEAR)
		sheet.blit_rect(frame, Rect2i(Vector2i.ZERO, size), Vector2i(i % columns, i / columns) * size)
	var error := sheet.save_png(path)
	assert(error == OK, "can't write %s" % path)
	return columns
