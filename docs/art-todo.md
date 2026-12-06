# Art to-do (REQ-ART-07)

Every image in `godot/art/` is a **placeholder**, drawn for this project by `scripts/art/make_art.py` (pixel maps in `scripts/art/sprites.py`, font glyphs in `scripts/art/pixel_font.py`). Nothing is taken from another game. Replace a file with final art of the same size and name and the game picks it up without code changes; then delete its row here.

Regenerate all placeholders: `python3 scripts/art/make_art.py` (add `--preview out.png` for a contact sheet), then `godot --path godot --headless --import`.

## Sprites and icons

| File | Size | Used for | Placeholder notes |
|---|---|---|---|
| `units.png` | 7 × 16×16 sheet | Unit sprite per combat token (army, navy, shinobi, raid, diplomacy, blessing, bluff), on board tokens, hand buttons, title (REQ-ART-05) | Order is fixed in `Art.UNIT_ORDER`. Simple 16 px figures; the army is a samurai in a horned kabuto and red menpo mask. |
| `clans/<clan>.png`, `clans/<clan>_light.png` | 12×12 | Clan mon before every clan name, on control tokens, token backs, leaderboard (REQ-ART-03, REQ-MAPUI-02) | Shapes: Tortoise hexagon shell, Heron wading bird, Serpent coil, Tiger paw (middle toes close together), Crow spread wings, Spider with 8 legs, Horse horseshoe (open side down). `_light` = for dark backgrounds. |
| `icons/honor.png` | 12×12 | Honor values, including each province's printed honor (REQ-ICON-01, REQ-TERM-01) | Gold five-petal mon. |
| `icons/sword.png` | 12×12 | Strength values | Katana. Not yet placed next to every strength number (see below). |
| `icons/region.png`, `icons/province.png`, `icons/capital.png`, `icons/crown.png` | 12×12 | Before region / province / capital names; crown by capitals on the map | Folded map; walled holding; holding with crown. |
| `icons/shield.png` | 12×12 | Printed and total defense | |
| `icons/dev.png`, `icons/dev_eye.png`, `icons/intent.png` | 12×12 | Dev menu button and DEV mark; dev reveal-all eye on board tokens; AI intent rows (REQ-DEV-01, 03) | Wrench; pink eye; thought bubble. |
| `icons/eye.png` | 12×12 | Scouted / peeked stacks | |
| `icons/peace.png`, `scorched.png`, `shrine.png`, `harbor.png`, `battlefield.png`, `honor_bonus.png`, `defense_bonus.png` | 12×12 | Special tokens on the map, in panels and on spots they open or close (REQ-ART-04, REQ-GLOW-02) | Bonus icons carry a white plus (REQ-ART-12); the harbor anchor stands in water. |
| `icons/scout.png`, `mystic.png`, `first_player.png`, `scroll.png`, `warning.png` | 12×12 | Hand cards, card art, threat list | The scout is a telescope on a tripod. |
| `icons/region_pilgrim_valley.png`, `region_jade_isle.png`, `region_north_blight.png`, `region_south_blight.png` | 12×12 | Region-card slots on the board edge and region icons in the Codex for the neutral regions; clan home regions use the clan mon (REQ-CARD-05) | Torii gate; island with a pine; dead tree; skull. |
| `icons/up.png`, `icons/down.png` | 12×12 | Rank change in the round summary's standings | Green / red arrows. |
| `icons/card.png`, `token.png`, `book.png` | 12×12 | General icons for Codex categories and entries: cards, tokens, rules (REQ-WIKI-08); `card` also marks region cards in the hand | Card back; token disc; open book. |
| `icons/border.png`, `pool.png`, `discard.png` | 12×12 | Glossary entries (REQ-WIKI-08) | Arrow across a border; token bag; crossed-out tokens. |
| `tokens/bluff_laugh.png` | 16×16 | "It was a Bluff!" reveal: the bluff figure laughing (REQ-ANIM-07) | Single frame, wobbled by a tween; a real 2-4 frame laugh would be better. |
| `fx/flame.png` | 3 × 16×16 sheet | Raid flames on the revealed raid token and across a burning province (REQ-ANIM-02) | Frame 2 is frame 1 mirrored; a real 4-6 frame loop would be better. |
| `fx/tea.png` | 16×16 | Tea-ceremony bowl rising over a province that gets peace (REQ-ANIM-02) | Green tea, white bowl, steam lines. |
| `fx/puff.png` | 16×16 | Tea steam settling into peace; a removed token vanishing | Code-drawn cloud. |
| `fx/drop.png`, `fx/holy.png` | 16×16 | Blessing: a water drop falls on the stack, holy-light stars circle it (REQ-ANIM-02) | Glow rings are drawn in code. |
| `fx/lens.png` | 16×16 | Scout lens closing in on the token for the scouting player (REQ-ANIM-03) | Others see the small `icons/eye.png` blink. |
| `fx/impact.png` | 16×16 | Spark: mystic / first-player knock-off, map clash, capture landing, battle-scene hits (REQ-ANIM-03, -05, REQ-ART-06) | Code-drawn 8-ray star. |
| `fx/slash.png` | 32×12 | Sword strokes in the battle scene's fight (REQ-ANIM-05) | Code-drawn crescent; rotated and scaled at runtime. |
| `tokens/disc.png` | 20×20 | Combat token base, tinted with the clan color | |
| `tokens/control_down.png`, `tokens/control_up.png` | 16×16 | Control tokens: dark lacquer face-down, gold rim face-up | |

## Textures and overlays

| File | Size | Used for | Placeholder notes |
|---|---|---|---|
| `terrain/forest.png`, `hills.png`, `plains.png`, `marsh.png`, `mountains.png`, `blight.png` | 32×32 tileable | Light terrain marks over each region's base color (REQ-ART-02) | Region → color + terrain in `regions.json` (written by the script). |
| `terrain/water.png` | 32×32 tileable | Sea, animated by `shaders/water.gdshader` (slow scroll + sway) | |
| `overlays/fog.png` | 64×64 | Peace: dithered pale tea fog, thickest at the centre, fading out (REQ-ART-13); fades in during the tea ceremony | |
| `overlays/ash.png` | 64×64 | Scorched earth: dithered ash, densest at the centre, gone by ~70% of the radius (REQ-ART-04); faded in under flames when a raid burns the province (REQ-ANIM-02) | |
| Peace overlay | (drawn) | Pale blue wash + tea-bowl icon | Could become a texture. |

## Frames and UI

| File | Size | Used for |
|---|---|---|
| `frames/card_<kind>.png` (objective, region, blight, player, clan, initiative) | 24×24 nine-slice | Card frames (REQ-ART-09) |
| `frames/board.png` | 24×24 nine-slice | Wooden board edge (REQ-ART-01) |
| `frames/panel.png` | 24×24 nine-slice | Popups, hover panel, tooltips |
| `frames/button_<state>.png` | 12×12 nine-slice | Buttons |

## Region and card art

| File | Size | Used for | Placeholder notes |
|---|---|---|---|
| `regions/<region>.png` (11) | 96×32 | Hover-panel banner behind the province name (REQ-ART-08), region-card art, title strip | Procedural landscape per terrain in the region color. |
| `cards/objective.png`, `player.png`, `clan.png`, `initiative.png` | 96×48 | Card art backdrops; a sprite or icon is drawn on top | Every card art slot is tagged "placeholder art". |

## Font

| File | Used for | Notes |
|---|---|---|
| `font/mockugan_pixel.png` + `.fnt` | Headings: title, leaderboard header, hover banner, winner line (REQ-ART-01) | Our own 5×7 bitmap font (ASCII only), scaled by whole steps. Rules text uses Godot's built-in font (see `THIRD_PARTY.md`). |

## Known gaps for the final art pass

- Sword icon not yet shown next to every strength value; strengths are a number on the token.
- Card titles use the readable font; the pixel font is too wide for small cards.
- Terrain texture density follows the zoom (marks grow when zoomed in).
- No dedicated art yet for: clan banners, the board backdrop behind the title. The battle scene's ring, darkening and winner row are drawn in code from clan colors, unit sprites and the fx sprites above; a final pass could add clan banners or larger fighter sprites.
- Codex pages scale the 16 px unit sprites, 12 px icons and 96×32 banners up by whole steps as page art (REQ-WIKI-08); final art could use larger sources.
- Glows (legal spots, playable cards) are drawn: a code-made radial gradient and a StyleBoxFlat shadow, no texture.
