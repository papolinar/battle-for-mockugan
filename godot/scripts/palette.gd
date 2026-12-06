## Clan and token colors shared by the board and the panels.
class_name Palette
extends RefCounted

const CLANS := {
	"Tortoise": Color("#6b7f99"),
	"Heron": Color("#4f9fd0"),
	"Serpent": Color("#4f9a5a"),
	"Tiger": Color("#d4a017"),
	"Crow": Color("#b2434b"),
	"Spider": Color("#8a6bb0"),
	"Horse": Color("#e08a3c"),
}

const KINDS := {
	"army": Color("#8c3b2f"),
	"navy": Color("#2f5f8c"),
	"shinobi": Color("#3d3d4a"),
	"blessing": Color("#b8952a"),
	"diplomacy": Color("#3f8c6a"),
	"raid": Color("#6a3f8c"),
	"bluff": Color("#6b6b6b"),
}


static func clan_color(clan: String) -> Color:
	return CLANS.get(clan, Color("#999999"))


static func kind_color(kind: String) -> Color:
	return KINDS.get(kind, Color("#777777"))


## Clan color lightened until it reads on the dark panels (Tortoise slate was too dark).
static func clan_text(clan: String) -> Color:
	var color := clan_color(clan)
	var steps := 0
	while color.get_luminance() < 0.62 and steps < 10:
		color = color.lightened(0.12)
		steps += 1
	return color
