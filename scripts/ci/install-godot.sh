#!/usr/bin/env bash
# CI helper (Linux x86_64): downloads Godot and its export templates, checks their
# SHA-512, puts `godot` on PATH and installs the templates where Godot looks for them.
# Env: GODOT_VERSION, GODOT_SHA512, TEMPLATES_SHA512. Downloads are kept in
# $GODOT_DL (default ~/godot-dl) so a cache can reuse them.
set -euo pipefail

: "${GODOT_VERSION:?}" "${GODOT_SHA512:?}" "${TEMPLATES_SHA512:?}"
DL="${GODOT_DL:-$HOME/godot-dl}"
BIN_DIR="${GODOT_BIN_DIR:-$HOME/.local/bin}"
TEMPLATES_DIR="${GODOT_TEMPLATES_DIR:-$HOME/.local/share/godot/export_templates}/${GODOT_VERSION}.stable"
BASE="https://github.com/godotengine/godot/releases/download/${GODOT_VERSION}-stable"
EDITOR_ZIP="Godot_v${GODOT_VERSION}-stable_linux.x86_64.zip"
TEMPLATES_TPZ="Godot_v${GODOT_VERSION}-stable_export_templates.tpz"

sha512() {
  if command -v sha512sum >/dev/null; then sha512sum "$1"; else shasum -a 512 "$1"; fi | cut -d' ' -f1
}

fetch() {
  local name="$1" want="$2"
  if [ ! -f "$DL/$name" ] || [ "$(sha512 "$DL/$name")" != "$want" ]; then
    curl --fail --location --retry 3 --retry-all-errors --max-time 600 -o "$DL/$name" "$BASE/$name"
  fi
  local got
  got="$(sha512 "$DL/$name")"
  if [ "$got" != "$want" ]; then
    echo "checksum mismatch for $name: $got" >&2
    exit 1
  fi
}

mkdir -p "$DL" "$BIN_DIR" "$TEMPLATES_DIR"
fetch "$EDITOR_ZIP" "$GODOT_SHA512"
fetch "$TEMPLATES_TPZ" "$TEMPLATES_SHA512"
if [ "${CHECK_ONLY:-0}" = 1 ]; then
  echo "downloads verified in $DL"
  exit 0
fi

unzip -o -q "$DL/$EDITOR_ZIP" -d "$DL/editor"
install -m 755 "$DL/editor/Godot_v${GODOT_VERSION}-stable_linux.x86_64" "$BIN_DIR/godot"
# The .tpz is a zip with a top-level templates/ folder; only the web ones are needed.
unzip -o -q "$DL/$TEMPLATES_TPZ" 'templates/version.txt' 'templates/web_*' -d "$DL/tpz"
cp "$DL/tpz/templates/"* "$TEMPLATES_DIR/"
if [ -n "${GITHUB_PATH:-}" ]; then
  echo "$BIN_DIR" >> "$GITHUB_PATH"
fi
"$BIN_DIR/godot" --headless --version
