#!/usr/bin/env bash
# Builds the local art gallery (REQ-GALLERY-01) into godot/build/gallery (git-ignored):
# the desktop extension, a capture run of the game's own animation code (it opens a
# window for a minute; it needs a real renderer), then the HTML page.
# Usage: scripts/gallery/build.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
OUT="$ROOT/godot/build/gallery"
GODOT="${GODOT4_BIN:-$(command -v godot)}"

cd "$ROOT"
cargo build -p mockugan-godot
rm -rf "$OUT"
mkdir -p "$OUT"
(cd godot && "$GODOT" --headless --import >/dev/null 2>&1)
"$GODOT" --path godot --fixed-fps 30 --resolution 1280x720 res://tools/gallery/capture.tscn -- --out="$OUT"
python3 scripts/gallery/make_page.py "$OUT"
echo "Gallery ready: serve with  python3 -m http.server 8070 --bind 127.0.0.1 -d godot/build/gallery"
