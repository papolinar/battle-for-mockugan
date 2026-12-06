"""Writes the art gallery page (REQ-GALLERY-01) into a capture folder.

Usage: python3 scripts/gallery/make_page.py <out-folder>

Reads the folder's manifest.json (animation sheets and cards captured from the game by
godot/tools/gallery/capture.gd), copies every PNG under godot/art into <out>/art and
writes <out>/index.html. Nothing here is hand-made art: the page only lays out what
the game ships and draws.
"""

import html
import json
import os
import shutil
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
ART = os.path.join(ROOT, "godot", "art")
sys.path.insert(0, os.path.join(ROOT, "scripts", "art"))
import sprites  # noqa: E402  (the unit sheet's frame order)

SECTIONS = [
    ("clans", "Clan icons"),
    ("icons", "Icons"),
    ("tokens", "Tokens"),
    ("fx", "Effect sprites"),
    ("overlays", "Lasting overlays"),
    ("terrain", "Terrain textures"),
    ("regions", "Region art"),
    ("cards", "Card backdrops"),
    ("frames", "Frames"),
    ("font", "Pixel font"),
]

STYLE = """
body { background: #1d1c22; color: #e8e4dc; font: 14px/1.4 system-ui, sans-serif; margin: 24px; }
h1 { color: #ffe08a; } h2 { color: #ffe08a; border-bottom: 1px solid #444; padding-bottom: 4px; }
.grid { display: flex; flex-wrap: wrap; gap: 14px; align-items: flex-end; }
figure { margin: 0; background: #2a2830; padding: 8px; border-radius: 4px; text-align: center; }
figcaption { font-size: 12px; color: #9aa4ad; margin-top: 4px; }
img, canvas { image-rendering: pixelated; }
.unit { width: 64px; height: 64px; background-size: auto 64px; image-rendering: pixelated; }
nav a { color: #7fb4e0; margin-right: 10px; }
"""

PLAYER = """
for (const c of document.querySelectorAll('canvas[data-sheet]')) {
  const img = new Image();
  const n = +c.dataset.frames, cols = +c.dataset.columns, w = +c.dataset.w, h = +c.dataset.h;
  const ctx = c.getContext('2d');
  ctx.imageSmoothingEnabled = false;
  let i = 0;
  img.onload = () => setInterval(() => {
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(img, (i % cols) * w, Math.floor(i / cols) * h, w, h, 0, 0, w, h);
    i = (i + 1) % n;
  }, 1000 / +c.dataset.fps);
  img.src = c.dataset.sheet;
}
"""


def figure(inner: str, caption: str) -> str:
    return f"<figure>{inner}<figcaption>{html.escape(caption)}</figcaption></figure>"


def copy_art(out: str) -> dict:
    """Copies godot/art PNGs into <out>/art; returns folder -> sorted file names."""
    found = {}
    for folder, _, files in os.walk(ART):
        pngs = sorted(f for f in files if f.endswith(".png"))
        if not pngs:
            continue
        rel = os.path.relpath(folder, ART)
        os.makedirs(os.path.join(out, "art", rel), exist_ok=True)
        for f in pngs:
            shutil.copyfile(os.path.join(folder, f), os.path.join(out, "art", rel, f))
        found[rel] = pngs
    return found


def animations(manifest: dict) -> str:
    fps = manifest.get("fps", 15)
    items = []
    for clip in manifest.get("clips", []):
        canvas = (
            f'<canvas width="{clip["w"]}" height="{clip["h"]}" data-sheet="{clip["file"]}" '
            f'data-frames="{clip["frames"]}" data-columns="{clip["columns"]}" '
            f'data-w="{clip["w"]}" data-h="{clip["h"]}" data-fps="{fps}"></canvas>'
        )
        items.append(figure(canvas, f'{clip["name"]} · {clip["frames"]} frames'))
    return '<div class="grid">' + "".join(items) + "</div>"


def cards(manifest: dict) -> str:
    out = []
    by_category = {}
    for card in manifest.get("cards", []):
        by_category.setdefault(card["category"], []).append(card)
    for category, entries in by_category.items():
        out.append(f"<h3>{html.escape(category)}</h3><div class=\"grid\">")
        for card in entries:
            out.append(figure(f'<img src="{card["file"]}" width="220">', card["title"]))
        out.append("</div>")
    return "".join(out)


def units() -> str:
    items = []
    for i, name in enumerate(sprites.UNIT_ORDER):
        cell = f'<div class="unit" style="background-image:url(art/units.png);background-position:-{i * 64}px 0"></div>'
        items.append(figure(cell, name))
    return '<div class="grid">' + "".join(items) + "</div>"


def art_section(folder: str, files: list) -> str:
    items = []
    for f in files:
        src = f"art/{folder}/{f}" if folder != "." else f"art/{f}"
        small = folder in ("clans", "icons", "tokens", "fx")
        width = "style=\"width:72px\"" if small and not f.startswith("flame") else ""
        if f.startswith("flame"):
            width = "style=\"width:216px\""
        items.append(figure(f'<img src="{src}" {width}>', f[:-4]))
    return '<div class="grid">' + "".join(items) + "</div>"


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("usage: make_page.py <out-folder>")
    out = sys.argv[1]
    with open(os.path.join(out, "manifest.json")) as f:
        manifest = json.load(f)
    found = copy_art(out)
    parts = ["<h2 id=\"animations\">Animations</h2>", animations(manifest),
             "<h2 id=\"cards\">Cards</h2>", cards(manifest),
             "<h2 id=\"units\">Units</h2>", units()]
    nav = ['<a href="#animations">Animations</a>', '<a href="#cards">Cards</a>', '<a href="#units">Units</a>']
    for folder, title in SECTIONS:
        if folder in found:
            parts.append(f'<h2 id="art-{folder}">{title}</h2>')
            parts.append(art_section(folder, found[folder]))
            nav.append(f'<a href="#art-{folder}">{title}</a>')
    page = (
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Battle for Mockugan art gallery</title>"
        f"<style>{STYLE}</style></head><body><h1>Battle for Mockugan: art gallery</h1>"
        "<p>Generated by scripts/gallery/build.sh from the game's own art and animation code. "
        "All art is placeholder (docs/art-todo.md).</p>"
        f"<nav>{''.join(nav)}</nav>{''.join(parts)}<script>{PLAYER}</script></body></html>"
    )
    with open(os.path.join(out, "index.html"), "w") as f:
        f.write(page)
    print("gallery page:", os.path.join(out, "index.html"))


if __name__ == "__main__":
    main()
