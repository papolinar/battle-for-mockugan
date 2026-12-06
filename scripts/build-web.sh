#!/usr/bin/env bash
# Builds the Rust extension for wasm and exports the Godot web build to godot/build/web.
# Usage: scripts/build-web.sh [debug|release]
set -euo pipefail

PROFILE="${1:-debug}"
NIGHTLY="${NIGHTLY:-nightly-2026-12-04}"
EMSDK_DIR="${EMSDK_DIR:-$HOME/emsdk}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"

case "$PROFILE" in
  debug) CARGO_PROFILE_FLAG=(); EXPORT_FLAG=--export-debug ;;
  release) CARGO_PROFILE_FLAG=(--release); EXPORT_FLAG=--export-release ;;
  *) echo "usage: $0 [debug|release]" >&2; exit 2 ;;
esac

# shellcheck disable=SC1091
source "$EMSDK_DIR/emsdk_env.sh" >/dev/null 2>&1
export GODOT4_BIN="${GODOT4_BIN:-$(command -v godot)}"

cd "$ROOT"
cargo "+$NIGHTLY" build -p mockugan-godot --features nothreads \
  -Zbuild-std=std,panic_abort --target wasm32-unknown-emscripten ${CARGO_PROFILE_FLAG[@]+"${CARGO_PROFILE_FLAG[@]}"}

mkdir -p godot/build/web
# Keeps Godot from importing the build output as project assets (and packing it).
touch godot/build/.gdignore
cd godot
godot --headless --import >/dev/null 2>&1
godot --headless "$EXPORT_FLAG" "Web" build/web/index.html
echo "Web build ready: godot/build/web (serve with: python3 -m http.server 8060 -d godot/build/web)"
