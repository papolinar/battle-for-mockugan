#!/usr/bin/env python3
"""Generates every placeholder art file in godot/art/ (REQ-ART-01..09).

Pure Python (no Pillow): sprites come from the ASCII maps in sprites.py, textures and
banners are drawn procedurally from fixed seeds, so the output is reproducible.
All art here is original to this project. Usage:

    python3 scripts/art/make_art.py [--preview PATH]

--preview also writes a 3x contact sheet of everything for review.
"""

import json
import os
import random
import struct
import sys
import zlib

sys.path.insert(0, os.path.dirname(__file__))
import pixel_font  # noqa: E402
import sprites  # noqa: E402

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
OUT = os.path.join(ROOT, "godot", "art")

CLAN_COLORS = {
    "Tortoise": (107, 127, 153),
    "Heron": (79, 159, 208),
    "Serpent": (79, 154, 90),
    "Tiger": (212, 160, 23),
    "Crow": (178, 67, 75),
    "Spider": (138, 107, 176),
    "Horse": (224, 138, 60),
}
PARCHMENT = (233, 220, 192)
INK = (27, 26, 31, 255)

# Region art direction: base land color and terrain (REQ-ART-02, REQ-ART-08).
REGIONS = {
    "shellwall": ("Tortoise", "hills"),
    "high_coils": ("Serpent", "mountains"),
    "amber_plains": ("Tiger", "plains"),
    "silkwood": ("Spider", "forest"),
    "windsteppe": ("Horse", "plains"),
    "pilgrim_valley": ((205, 186, 140), "hills"),
    "north_blight": ((122, 78, 66), "blight"),
    "south_blight": ((122, 78, 66), "blight"),
    "reedmarch": ("Heron", "marsh"),
    "lantern_hills": ("Crow", "hills"),
    "jade_isle": ((128, 190, 160), "forest"),
}


# --- image basics ------------------------------------------------------------

class Image:
    def __init__(self, w, h, fill=(0, 0, 0, 0)):
        self.w, self.h = w, h
        self.px = [fill] * (w * h)

    def get(self, x, y):
        return self.px[y * self.w + x]

    def set(self, x, y, rgba):
        if 0 <= x < self.w and 0 <= y < self.h:
            self.px[y * self.w + x] = rgba

    def blend(self, x, y, rgba):
        if not (0 <= x < self.w and 0 <= y < self.h):
            return
        r, g, b, a = rgba
        br, bg, bb, ba = self.get(x, y)
        fa = a / 255
        out_a = a + ba * (1 - fa)
        if out_a == 0:
            return
        mix = lambda c, d: round((c * a + d * ba * (1 - fa)) / out_a)  # noqa: E731
        self.set(x, y, (mix(r, br), mix(g, bg), mix(b, bb), round(out_a)))

    def rect(self, x, y, w, h, rgba):
        for yy in range(y, y + h):
            for xx in range(x, x + w):
                self.set(xx, yy, rgba)

    def paste(self, other, ox, oy, scale=1):
        for y in range(other.h):
            for x in range(other.w):
                c = other.get(x, y)
                if c[3]:
                    for sy in range(scale):
                        for sx in range(scale):
                            self.blend(ox + x * scale + sx, oy + y * scale + sy, c)

    def paste_region(self, other, sx, sy, w, h):
        for y in range(h):
            for x in range(w):
                self.set(x, y, other.get(sx + x, sy + y))

    def save(self, path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        raw = bytearray()
        for y in range(self.h):
            raw.append(0)
            for x in range(self.w):
                raw.extend(bytes(self.get(x, y)))
        chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)  # noqa: E731
        data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", self.w, self.h, 8, 6, 0, 0, 0))
        data += chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
        with open(path, "wb") as f:
            f.write(data)


def rgba(c, a=255):
    return (c[0], c[1], c[2], a)


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def darker(c, t=0.35):
    return lerp(c, (0, 0, 0), t)


def lighter(c, t=0.35):
    return lerp(c, (255, 255, 255), t)


def from_map(rows, clan=None):
    img = Image(len(rows[0]), len(rows))
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch == ".":
                continue
            if ch == "c" and clan:
                color = clan
            elif ch == "C" and clan:
                color = darker(clan, 0.3)
            else:
                color = sprites.PALETTE[ch]
            img.set(x, y, rgba(color))
    return img


def land_color(region):
    base, _ = REGIONS[region]
    if isinstance(base, str):
        return lerp(PARCHMENT, CLAN_COLORS[base], 0.42)
    return base


# --- sprites and icons ---------------------------------------------------------

def make_units():
    sprites.check(sprites.UNITS, 16, 16)
    sheet = Image(16 * len(sprites.UNIT_ORDER), 16)
    for i, name in enumerate(sprites.UNIT_ORDER):
        sheet.paste(from_map(sprites.UNITS[name]), i * 16, 0)
    sheet.save(os.path.join(OUT, "units.png"))
    sprites.check({"bluff_laugh": sprites.BLUFF_LAUGH}, 16, 16)
    from_map(sprites.BLUFF_LAUGH).save(os.path.join(OUT, "tokens", "bluff_laugh.png"))
    return sheet


def make_icons():
    sprites.check(sprites.ICONS, 12, 12)
    sprites.check(sprites.CLANS, 12, 12)
    out = {}
    for name, rows in sprites.ICONS.items():
        img = from_map(rows)
        img.save(os.path.join(OUT, "icons", f"{name}.png"))
        out[name] = img
    for clan, rows in sprites.CLANS.items():
        img = from_map(rows, CLAN_COLORS[clan])
        img.save(os.path.join(OUT, "clans", f"{clan.lower()}.png"))
        out[clan] = img
        # Light version for dark tokens and dark panels.
        light = from_map(rows, lighter(CLAN_COLORS[clan], 0.25))
        light.save(os.path.join(OUT, "clans", f"{clan.lower()}_light.png"))
    return out


def disc(size, fill, edge, shine):
    img = Image(size, size)
    c = (size - 1) / 2
    r = size / 2
    for y in range(size):
        for x in range(size):
            d = ((x - c) ** 2 + (y - c) ** 2) ** 0.5
            if d <= r - 0.5:
                color = fill
                if d > r - 1.6:
                    color = INK
                elif d > r - 2.6:
                    color = edge
                elif x + y < size * 0.55 and d > r * 0.45 and d < r * 0.75:
                    color = shine
                img.set(x, y, color)
    return img


def tile(size, rim, fill):
    img = Image(size, size)
    img.rect(0, 0, size, size, INK)
    img.rect(1, 1, size - 2, size - 2, rim)
    img.rect(2, 2, size - 4, size - 4, fill)
    for x, y in [(1, 1), (size - 2, 1), (1, size - 2), (size - 2, size - 2)]:
        img.set(x, y, INK)
    return img


def make_tokens():
    out = {}
    # Combat token base: neutral grey, tinted by the clan color in Godot.
    out["disc"] = disc(20, (236, 236, 236, 255), (190, 190, 190, 255), (255, 255, 255, 255))
    # Control tokens (REQ-ART-03): face-down = dark lacquer, face-up = gold rim.
    out["control_down"] = tile(16, (70, 62, 72, 255), (44, 40, 48, 255))
    up = tile(16, (240, 200, 72, 255), (255, 246, 220, 255))
    for x, y in [(2, 2), (13, 2), (2, 13), (13, 13)]:
        up.set(x, y, (176, 128, 32, 255))
    out["control_up"] = up
    for name, img in out.items():
        img.save(os.path.join(OUT, "tokens", f"{name}.png"))
    return out


# --- textures ------------------------------------------------------------------

def tileable_marks(seed, draw, count, size=32):
    img = Image(size, size)
    rng = random.Random(seed)
    for _ in range(count):
        draw(img, rng.randrange(size), rng.randrange(size), rng)
    return img


def wrap_set(img, x, y, color):
    img.blend(x % img.w, y % img.h, color)


DARK = (20, 16, 12, 70)
DARKER = (20, 16, 12, 110)
LIGHT = (255, 250, 230, 60)


def mark_tree(img, x, y, rng):
    for dx, dy in [(0, 0), (-1, 1), (0, 1), (1, 1), (-1, 2), (0, 2), (1, 2), (-2, 3), (-1, 3), (0, 3), (1, 3), (2, 3)]:
        wrap_set(img, x + dx, y + dy, DARKER)
    wrap_set(img, x, y + 4, DARK)
    wrap_set(img, x - 1, y + 1, LIGHT)


def mark_hill(img, x, y, rng):
    for dx in range(-3, 4):
        dy = -1 if abs(dx) <= 1 else 0
        wrap_set(img, x + dx, y + dy + (1 if abs(dx) == 3 else 0), DARK)
    wrap_set(img, x - 1, y - 2, LIGHT)
    wrap_set(img, x, y - 2, LIGHT)


def mark_grass(img, x, y, rng):
    wrap_set(img, x, y, DARK)
    wrap_set(img, x - 1, y - 1, DARK)
    wrap_set(img, x + 1, y - 1, DARK)
    if rng.random() < 0.5:
        wrap_set(img, x + 2, y, LIGHT)


def mark_reed(img, x, y, rng):
    for dy in range(3):
        wrap_set(img, x, y - dy, DARKER)
    wrap_set(img, x, y - 3, (90, 60, 30, 120))
    for dx in range(-2, 3):
        wrap_set(img, x + dx + 3, y + 1, (40, 90, 140, 70))


def mark_peak(img, x, y, rng):
    for i in range(4):
        wrap_set(img, x - i, y + i, DARKER)
        wrap_set(img, x + i, y + i, DARK)
    wrap_set(img, x, y + 1, LIGHT)
    wrap_set(img, x - 1, y + 2, LIGHT)


def mark_blight(img, x, y, rng):
    length = rng.randrange(2, 5)
    dx = rng.choice([-1, 1])
    for i in range(length):
        wrap_set(img, x + i * dx, y + i // 2, (30, 0, 20, 120))
    wrap_set(img, x, y - 1, (160, 60, 160, 60))


TERRAIN_MARKS = {
    "forest": (mark_tree, 14),
    "hills": (mark_hill, 10),
    "plains": (mark_grass, 18),
    "marsh": (mark_reed, 12),
    "mountains": (mark_peak, 10),
    "blight": (mark_blight, 16),
}


def make_terrain():
    out = {}
    for i, (name, (mark, count)) in enumerate(TERRAIN_MARKS.items()):
        img = tileable_marks(100 + i, mark, count)
        img.save(os.path.join(OUT, "terrain", f"{name}.png"))
        out[name] = img
    # Sea: two blues with short wave dashes; animated in Godot by a scrolling shader.
    water = Image(32, 32, rgba((140, 186, 212)))
    rng = random.Random(7)
    for _ in range(14):
        x, y = rng.randrange(32), rng.randrange(32)
        for dx in range(3):
            wrap_set(water, x + dx, y, (230, 245, 255, 150))
        wrap_set(water, x + 1, y + 1, (60, 110, 150, 90))
    for y in range(32):
        for x in range(32):
            if (x * 7 + y * 13) % 29 == 0:
                wrap_set(water, x, y, (90, 140, 180, 80))
    water.save(os.path.join(OUT, "terrain", "water.png"))
    out["water"] = water
    return out


def make_ash():
    """Scorched earth (REQ-ART-04): ash densest at the center, fading out by ~70% of the
    radius, dithered so it stays pixel art and lets the land color show through."""
    size = 64
    img = Image(size, size)
    rng = random.Random(42)
    c = (size - 1) / 2
    bayer = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
    for y in range(size):
        for x in range(size):
            d = ((x - c) ** 2 + (y - c) ** 2) ** 0.5 / (size / 2)
            density = max(0.0, 1.0 - d / 0.84)
            if density <= 0:
                continue
            threshold = (bayer[y % 4][x % 4] + 0.5) / 16
            if density ** 0.8 > threshold:
                shade = rng.choice([(48, 42, 40), (70, 62, 58), (36, 32, 32), (96, 86, 80)])
                alpha = round(120 + 110 * density)
                img.set(x, y, rgba(shade, alpha))
            elif density > 0.35 and rng.random() < 0.06:
                img.set(x, y, (240, 120, 40, 200))
    img.save(os.path.join(OUT, "overlays", "ash.png"))
    return img


def make_fog():
    """Peace (REQ-ART-13): tea steam laid out like the scorched-earth ash, thickest at
    the center and fading toward the edge, dithered and pale so the land shows through."""
    size = 64
    img = Image(size, size)
    rng = random.Random(7)
    c = (size - 1) / 2
    bayer = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]
    for y in range(size):
        for x in range(size):
            d = ((x - c) ** 2 + (y - c) ** 2) ** 0.5 / (size / 2)
            density = max(0.0, 1.0 - d / 0.9)
            if density <= 0:
                continue
            threshold = (bayer[y % 4][x % 4] + 0.5) / 16
            if density ** 0.7 > threshold:
                shade = rng.choice([(246, 250, 255), (222, 236, 246), (236, 244, 236), (210, 226, 238)])
                img.set(x, y, rgba(shade, round(70 + 130 * density)))
    img.save(os.path.join(OUT, "overlays", "fog.png"))
    return img


# --- resolution effects (REQ-ANIM-02, -03, -05) ------------------------------------

def star(size, rays, inner, outer, core, edge):
    """A burst of `rays` points: holy light (4) or a clash impact (8)."""
    import math
    img = Image(size, size)
    c = (size - 1) / 2
    for y in range(size):
        for x in range(size):
            dx, dy = x - c, y - c
            d = (dx * dx + dy * dy) ** 0.5
            angle = math.atan2(dy, dx)
            reach = inner + (outer - inner) * abs(math.cos(angle * rays / 2)) ** 6
            if d <= reach:
                img.set(x, y, rgba(core if d < reach * 0.55 else edge, 255 if d < reach * 0.8 else 190))
    return img


def puff(size, seed):
    """Tea-ceremony steam: a few overlapping soft circles, shaded at the bottom."""
    img = Image(size, size)
    rng = random.Random(seed)
    k = size / 16
    blobs = [(4.5 * k, 9.5 * k, 3.6 * k), (8.5 * k, 7 * k, 4.6 * k), (12 * k, 9 * k, 3.4 * k),
             (7 * k, 11 * k, 3.4 * k), (10.5 * k, 11 * k, 3.4 * k)]
    blobs = [(x + rng.uniform(-0.3, 0.3), y, r) for x, y, r in blobs]
    for y in range(size):
        for x in range(size):
            inside = [((x - bx) ** 2 + (y - by) ** 2) ** 0.5 / r for bx, by, r in blobs]
            near = min(inside)
            if near <= 1.0:
                shade = (250, 248, 240) if y < size * 0.6 else (214, 228, 236)
                if near > 0.82:
                    shade = (170, 196, 214)
                img.set(x, y, rgba(shade, 235))
    return img


def slash(w, h):
    """A sword-stroke crescent for the battle scene, white with a blue edge."""
    import math
    img = Image(w, h)
    for x in range(w):
        t = x / (w - 1)
        thick = math.sin(t * math.pi) ** 1.5 * (h * 0.22) + 0.4
        mid = h * 0.8 - math.sin(t * math.pi) * h * 0.55
        for y in range(h):
            d = abs(y - mid)
            if d <= thick:
                img.set(x, y, rgba((255, 255, 255), 255 if d < thick * 0.6 else 140))
    return img


def make_fx():
    maps = {"flame": sprites.FLAME, "tea": sprites.TEA_BOWL, "drop": sprites.DROP, "lens": sprites.LENS}
    sprites.check(maps, 16, 16)
    sprites.check({"tips": sprites.FLAME_TIPS + ["." * 16] * 11}, 16, 16)
    out = {}
    frames = [sprites.FLAME, [row[::-1] for row in sprites.FLAME], sprites.FLAME_TIPS + sprites.FLAME[len(sprites.FLAME_TIPS):]]
    sheet = Image(16 * len(frames), 16)
    for i, rows in enumerate(frames):
        sheet.paste(from_map(rows), i * 16, 0)
    out["flame"] = sheet
    out["tea"] = from_map(sprites.TEA_BOWL)
    out["drop"] = from_map(sprites.DROP)
    out["lens"] = from_map(sprites.LENS)
    out["holy"] = star(16, 4, 2.0, 7.5, (255, 255, 255), (210, 236, 255))
    out["impact"] = star(16, 8, 2.5, 7.5, (255, 250, 210), (255, 190, 60))
    out["puff"] = puff(16, 7)
    out["slash"] = slash(32, 12)
    for name, img in out.items():
        img.save(os.path.join(OUT, "fx", f"{name}.png"))
    return out


# --- frames (nine-slice) ---------------------------------------------------------

def frame(size, layers, fill, studs=None):
    img = Image(size, size, fill)
    for i, color in enumerate(layers):
        for k in range(i, size - i):
            for x, y in [(k, i), (k, size - 1 - i), (i, k), (size - 1 - i, k)]:
                img.set(x, y, color)
    if studs:
        for x, y in [(3, 3), (size - 4, 3), (3, size - 4), (size - 4, size - 4)]:
            img.set(x, y, studs)
            img.set(x + (1 if x < size / 2 else -1), y, darker(studs[:3], 0.3) + (255,))
    return img


def make_frames():
    out = {}
    paper = (244, 236, 218, 255)
    kinds = {
        "objective": (106, 76, 147),
        "region": (138, 109, 59),
        "blight": (107, 46, 36),
        "player": (47, 107, 107),
        "clan": (176, 128, 32),
        "initiative": (85, 89, 94),
    }
    for kind, color in kinds.items():
        img = frame(24, [INK, rgba(color), rgba(lighter(color, 0.2)), rgba(color), INK], paper,
                    studs=(240, 200, 72, 255))
        img.save(os.path.join(OUT, "frames", f"card_{kind}.png"))
        out[f"card_{kind}"] = img
    wood = (122, 78, 44)
    board = frame(24, [INK, rgba(darker(wood, 0.25)), rgba(wood), rgba(lighter(wood, 0.15)), rgba(wood),
                       rgba(wood), rgba(darker(wood, 0.15)), INK], (0, 0, 0, 0), studs=(220, 180, 90, 255))
    rng = random.Random(3)
    for _ in range(40):
        x, y = rng.randrange(24), rng.randrange(24)
        if board.get(x, y)[3] and board.get(x, y) != INK:
            board.set(x, y, rgba(darker(wood, 0.2)))
    board.save(os.path.join(OUT, "frames", "board.png"))
    out["board"] = board
    panel = frame(24, [INK, (150, 122, 70, 255), (40, 42, 48, 255), (52, 54, 60, 255)], (35, 38, 43, 245),
                  studs=(200, 160, 80, 255))
    panel.save(os.path.join(OUT, "frames", "panel.png"))
    out["panel"] = panel
    for state, (top, body) in {
        "normal": ((92, 98, 108), (64, 69, 78)),
        "hover": ((130, 122, 92), (88, 84, 70)),
        "pressed": ((60, 56, 40), (120, 100, 50)),
        "disabled": ((58, 60, 64), (46, 48, 52)),
    }.items():
        img = frame(12, [INK, rgba(top)], rgba(body))
        for x in range(2, 10):
            img.set(x, 10, rgba(darker(body, 0.3)))
        img.save(os.path.join(OUT, "frames", f"button_{state}.png"))
        out[f"button_{state}"] = img
    return out


# --- region banners and card backdrops -------------------------------------------

def silhouette(img, rng, base_y, amp, color, step, sharp=False):
    y = base_y
    for x in range(img.w):
        if x % step == 0:
            y = base_y + rng.randrange(-amp, amp + 1)
        height = y if not sharp else base_y - abs((x % (step * 2)) - step) * amp // max(step, 1)
        for yy in range(max(0, height), img.h):
            img.set(x, yy, rgba(color))


def make_banner(region, seed):
    land = land_color(region)
    _, terrain = REGIONS[region]
    w, h = 96, 32
    img = Image(w, h)
    sky_top = (120, 170, 210) if terrain != "blight" else (90, 50, 70)
    sky_low = (236, 222, 190) if terrain != "blight" else (180, 90, 70)
    for y in range(h):
        t = y / h
        for x in range(w):
            band = t + ((x + y) % 4) / 40
            img.set(x, y, rgba(lerp(sky_top, sky_low, min(1, band))))
    rng = random.Random(seed)
    far = lerp(land, sky_low, 0.45)
    if terrain == "mountains":
        silhouette(img, rng, 8, 6, darker(far, 0.1), 8, sharp=True)
        silhouette(img, rng, 16, 5, darker(land, 0.15), 6, sharp=True)
    elif terrain == "hills":
        silhouette(img, rng, 14, 2, far, 12)
        silhouette(img, rng, 20, 2, land, 9)
    else:
        silhouette(img, rng, 18, 1, far, 16)
        silhouette(img, rng, 22, 1, land, 12)
    for x in range(w):
        for y in range(24, h):
            img.set(x, y, rgba(darker(land, 0.08 * ((x + y) % 3))))
    if terrain == "forest":
        for x in range(2, w, 7):
            top = 10 + rng.randrange(6)
            for yy in range(top, 26):
                half = (yy - top) // 2
                for dx in range(-half, half + 1):
                    img.set(x + dx, yy, rgba(darker(land, 0.35 if dx < 0 else 0.25)))
            img.set(x, 26, rgba((70, 44, 30)))
    elif terrain == "plains":
        for x in range(0, w, 3):
            img.set(x, 23 + (x % 5), rgba(lighter(land, 0.3)))
    elif terrain == "marsh":
        for x in range(1, w, 4):
            top = 17 + rng.randrange(4)
            for yy in range(top, 26):
                img.set(x, yy, rgba(darker(land, 0.4)))
            img.set(x, top - 1, rgba((120, 80, 40)))
        for y in (27, 30):
            for x in range(rng.randrange(4), w, 8):
                for dx in range(4):
                    img.set(x + dx, y, rgba((150, 200, 225)))
    elif terrain == "blight":
        for x in range(0, w, 11):
            for yy in range(14 + rng.randrange(5), 26):
                img.set(x, yy, rgba((40, 20, 30)))
                if yy % 4 == 0:
                    img.set(x + 1, yy, rgba((40, 20, 30)))
    elif terrain == "hills":
        for x in range(4, w, 23):
            img.rect(x, 17, 5, 3, rgba((180, 60, 60)))  # a lantern roof on the hill
            img.rect(x + 1, 20, 3, 2, rgba((240, 220, 160)))
    elif terrain == "mountains":
        for x in range(0, w, 16):
            peak = 4 + (x * 7) % 5
            img.set(x + 8, peak + 6, rgba((250, 250, 250)))
            img.set(x + 7, peak + 7, rgba((250, 250, 250)))
            img.set(x + 9, peak + 7, rgba((250, 250, 250)))
    for x in range(w):
        img.set(x, 0, INK)
        img.set(x, h - 1, INK)
    for y in range(h):
        img.set(0, y, INK)
        img.set(w - 1, y, INK)
    img.save(os.path.join(OUT, "regions", f"{region}.png"))
    return img


def make_card_backdrops():
    out = {}
    kinds = {
        "objective": ((70, 50, 100), (200, 180, 220)),
        "player": ((30, 70, 80), (180, 220, 210)),
        "clan": ((120, 80, 20), (245, 220, 160)),
        "initiative": ((50, 52, 58), (190, 190, 196)),
    }
    for kind, (top, low) in kinds.items():
        img = Image(96, 48)
        for y in range(48):
            for x in range(96):
                t = y / 48 + ((x // 2 + y) % 4) / 30
                img.set(x, y, rgba(lerp(top, low, min(1.0, t))))
        for x in range(0, 96, 12):
            for y in range(40, 48):
                img.set((x + y) % 96, y, rgba(darker(low, 0.2)))
        img.save(os.path.join(OUT, "cards", f"{kind}.png"))
        out[kind] = img
    return out


# --- font --------------------------------------------------------------------------

def make_font():
    chars = sorted(pixel_font.GLYPHS)
    cols = 16
    cell_w, cell_h = pixel_font.WIDTH + 1, pixel_font.HEIGHT + 1
    rows_n = (len(chars) + cols - 1) // cols
    atlas = Image(cols * cell_w, rows_n * cell_h)
    lines = []
    for i, ch in enumerate(chars):
        glyph = pixel_font.rows(ch)
        cx, cy = (i % cols) * cell_w, (i // cols) * cell_h
        used = [x for x in range(pixel_font.WIDTH) if any(r[x] == "#" for r in glyph)]
        left = min(used) if used else 0
        right = max(used) if used else 2
        width = right - left + 1
        for y, row in enumerate(glyph):
            for x in range(left, right + 1):
                if row[x] == "#":
                    atlas.set(cx + x - left, cy + y, (255, 255, 255, 255))
        advance = width + 1 if ch != " " else 3
        lines.append(
            f"char id={ord(ch)} x={cx} y={cy} width={width} height={pixel_font.HEIGHT} "
            f"xoffset=0 yoffset=0 xadvance={advance} page=0 chnl=15"
        )
    atlas.save(os.path.join(OUT, "font", "mockugan_pixel.png"))
    header = [
        'info face="Mockugan Pixel" size=10 bold=0 italic=0 charset="" unicode=1 stretchH=100 smooth=0 aa=1 padding=0,0,0,0 spacing=1,1',
        f"common lineHeight=10 base={pixel_font.BASELINE} scaleW={atlas.w} scaleH={atlas.h} pages=1 packed=0",
        'page id=0 file="mockugan_pixel.png"',
        f"chars count={len(chars)}",
    ]
    with open(os.path.join(OUT, "font", "mockugan_pixel.fnt"), "w") as f:
        f.write("\n".join(header + lines) + "\n")
    return atlas


def draw_text(img, text, x, y, scale, color):
    """Pixel-font text at (x, y), `scale` screen pixels per font pixel."""
    for ch in text:
        if ch == " ":
            x += 3 * scale
            continue
        glyph = pixel_font.rows(ch)
        used = [gx for gx in range(pixel_font.WIDTH) if any(r[gx] == "#" for r in glyph)]
        left, right = (min(used), max(used)) if used else (0, 2)
        for gy, row in enumerate(glyph):
            for gx in range(left, right + 1):
                if row[gx] == "#":
                    img.rect(x + (gx - left) * scale, y + gy * scale, scale, scale, color)
        x += (right - left + 2) * scale


def text_width(text, scale):
    width = 0
    for ch in text:
        if ch == " ":
            width += 3 * scale
            continue
        glyph = pixel_font.rows(ch)
        used = [gx for gx in range(pixel_font.WIDTH) if any(r[gx] == "#" for r in glyph)]
        width += ((max(used) - min(used) + 2) if used else 4) * scale
    return width - scale


def make_splash(units, icons, banners):
    """Loading screen for the web build (the Godot boot splash, shown by the HTML
    shell with its progress bar while the game downloads)."""
    w, h = 320, 180
    img = Image(w, h, (20, 21, 25, 255))
    strip_y = h - 32
    for i, banner in enumerate(banners):
        for y in range(banner.h):
            for x in range(banner.w):
                px = i * (w // len(banners)) + x - banner.w // 2 + w // len(banners) // 2
                if 0 <= px < w and i * (w // len(banners)) <= px < (i + 1) * (w // len(banners)) + 1:
                    c = banner.get(x, y)
                    img.set(px, strip_y + y, rgba(lerp(c[:3], (20, 21, 25), 0.35)))
    clans = list(CLAN_COLORS)
    gap = 4
    row_w = len(clans) * 12 + (len(clans) - 1) * gap
    for i, clan in enumerate(clans):
        img.paste(icons[clan], (w - row_w) // 2 + i * (12 + gap), 18)
    gold = (255, 224, 138, 255)
    for line, y in (("Battle for", 42), ("Mockugan", 70)):
        tw = text_width(line, 3)
        draw_text(img, line, (w - tw) // 2 + 1, y + 1, 3, (0, 0, 0, 200))
        draw_text(img, line, (w - tw) // 2, y, 3, gold)
    names = sprites.UNIT_ORDER
    row_w = len(names) * 16 + (len(names) - 1) * 4
    for i in range(len(names)):
        unit = Image(16, 16)
        unit.paste_region(units, i * 16, 0, 16, 16)
        img.paste(unit, (w - row_w) // 2 + i * 20, 108)
    img.save(os.path.join(OUT, "splash.png"))
    return img


def write_regions_json():
    data = {
        region: {"color": "#%02x%02x%02x" % land_color(region), "terrain": terrain}
        for region, (_, terrain) in REGIONS.items()
    }
    with open(os.path.join(OUT, "regions.json"), "w") as f:
        json.dump(data, f, indent=1, sort_keys=True)
        f.write("\n")


def preview(path, parts):
    pad = 4
    scale = 3
    width = 640
    x = y = pad
    row_h = 0
    placed = []
    for img in parts:
        w, h = img.w * scale, img.h * scale
        if x + w > width:
            x = pad
            y += row_h + pad
            row_h = 0
        placed.append((img, x, y))
        x += w + pad
        row_h = max(row_h, h)
    sheet = Image(width, y + row_h + pad, (200, 190, 170, 255))
    for img, px, py in placed:
        sheet.paste(img, px, py, scale)
    sheet.save(path)


def main():
    units = make_units()
    icons = make_icons()
    tokens = make_tokens()
    terrain = make_terrain()
    ash = make_ash()
    fog = make_fog()
    fx = make_fx()
    frames = make_frames()
    banners = [make_banner(region, 900 + i) for i, region in enumerate(REGIONS)]
    cards = make_card_backdrops()
    font = make_font()
    splash = make_splash(units, icons, banners)
    write_regions_json()
    if "--preview" in sys.argv:
        out = sys.argv[sys.argv.index("--preview") + 1]
        preview(out, [units, *icons.values(), *tokens.values(), *terrain.values(), ash, fog, *fx.values(),
                      *frames.values(), *banners, *cards.values(), font, splash])
        print("preview:", out)
    print("art written to", OUT)


if __name__ == "__main__":
    main()
