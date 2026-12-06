// Sea under the board (REQ-ART-02): the water tile scrolls slowly with a small
// sideways sway, snapped to the texel grid so it stays pixel art. Runs on the GPU,
// so the board itself never redraws for it.
shader_type canvas_item;

uniform sampler2D water : repeat_enable, filter_nearest;
uniform vec2 tiles = vec2(10.0, 7.0);

void fragment() {
	vec2 uv = UV * tiles;
	uv.x += TIME * 0.03 + sin(TIME * 0.6 + floor(uv.y * 8.0) * 0.7) * 0.02;
	uv.y += TIME * 0.01;
	uv = floor(uv * 32.0) / 32.0;
	vec4 base = texture(water, uv);
	vec4 drift = texture(water, uv * 0.5 + vec2(0.37, TIME * 0.015));
	COLOR = vec4(mix(base.rgb, drift.rgb, 0.25), 1.0);
}
