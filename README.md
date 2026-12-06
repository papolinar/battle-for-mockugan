# Battle for Mockugan

View this game at https://papolinar.github.io/battle-for-mockugan/

Browser strategy game with an original setting. Rules engine in Rust, UI in Godot 4 via godot-rust (gdext), web build via WebAssembly.

Spec: [SPEC.md](SPEC.md). Milestones: [PLAN.md](PLAN.md). Checklist: [TASKS.md](TASKS.md).

## Pinned versions

| Tool | Version | Why |
|---|---|---|
| Rust (stable) | 1.100.1 (`rust-toolchain.toml`) | Desktop build, tests, CI |
| Rust (nightly, web only) | `nightly-2026-12-04` | `-Zbuild-std` for `wasm32-unknown-emscripten` |
| Godot | 4.7.2.stable + export templates | Editor, desktop run, web export |
| godot-rust (`godot` crate) | `=0.5.5` | 0.5.6 fails to compile for 32-bit wasm (variant alignment assert) |
| Emscripten (emsdk) | 4.0.11 (tested) | Godot 4.7.2 templates are built with 4.0.20; 4.0.11 works |

## Layout

```
crates/mockugan-core   rules engine (no Godot, no I/O)
crates/mockugan-data   content data + validation
crates/mockugan-ai     bots
crates/mockugan-sim    headless CLI
crates/mockugan-godot  gdext extension (cdylib): GameSession node, JSON boundary for the UI
godot/                 Godot project: scripts/main.gd (screens, panels, game loop, autosave), board.gd (map, camera), art.gd (textures, icons, theme), card_view.gd, codex_panel.gd, dev_panel.gd (Dev menu), settings.gd; art/ (generated), shaders/water.gdshader
data/                  content RON (tokens, clans, map, cards) and Codex prose (codex/*.md), embedded via include_str!
scripts/build-web.sh   web build
scripts/mapgen/        draw_grid.py draws grid.txt from the SPEC §5 border table; mapgen.py turns it into data/map.ron
scripts/art/           make_art.py generates every placeholder PNG and the pixel font in godot/art/ (see docs/art-todo.md)
scripts/gallery/       build.sh captures the art gallery into godot/build/gallery (godot/tools/gallery/ holds the capture scene)
```

## Setup (once)

```bash
rustup toolchain install nightly-2026-12-04 --profile minimal --component rust-src --target wasm32-unknown-emscripten
```

Also needed: Godot 4.7.2 on `PATH` as `godot`, its export templates (Editor > Manage Export Templates), and emsdk in `~/emsdk` (or set `EMSDK_DIR`).

## Desktop

```bash
cargo build -p mockugan-godot
```

```bash
godot --path godot
```

The new-game screen opens: pick 2-5 players, your clan, each AI's clan and level (Easy / Medium; Hard is listed as coming soon), an optional seed and the animation speed. To skip the form with default settings: `godot --path godot -- --autostart`. To open the editor instead: `godot --path godot -e`.

## Playing

- The title screen opens first: New game, Continue (the autosave), Load game, Settings, Codex, Exit game (desktop only). The game autosaves after every action to `user://autosave.json` (browser storage on the web build); a finished game clears it. In a game, Esc or the menu button opens Resume / Save game / Load game / New game / Settings / Codex / Exit to title. Save game and Load game show 3 slots (round, clans, when saved).
- Undo: when every AI is Easy, "Undo last placement" (Ctrl+Z / Cmd+Z) in the side panel takes back your latest placement in this round and the AI moves after it. Repeat to go further back, up to the start of the round's placement. A game with an undo is marked "UNDO" (top bar, Continue, slots, end screen).
- Touch: tap = click, tap and hold = province panel, drag = pan, two-finger pinch = zoom. Phones play sideways; in portrait the game asks you to turn the device ("Play anyway" skips that).
- The map zooms and pans: mouse wheel or pinch to zoom, drag to pan, the Fit button or F for the whole board. Hover a province or region name anywhere (log, cards, panels) to light it on the map; click it to fly there.
- The Honor panel (top right) ranks players by visible honor, then provinces; each row shows the first-player card, provinces, regions and honor. Hover a row (or a clan in the top strip) to light its provinces and tokens; the (i) button or a click on the strip opens the clan's public details. Below it, "Possible attacks" lists your provinces with face-down enemy tokens next to them (red: no defender yet, yellow: defended); Show only moves the camera.
- Your clan ability card sits left of your tokens ("Passive" if it always applies); your other cards sit right of them, one card each. Playable ones glow and rise on hover. Click a card to read it, then Use (pick a target, confirm) or Cancel.
- The region-card slots run down the board's left edge: a face-down card while unclaimed, the holder's mon while held, crossed out once played. Hover one to light its region.
- Each new step (objective, setup, placement, region cards, Coiled Mind) opens a short popup; the instruction then stays in the gold banner at the top.
- Placing: click a hand token (hover it for what it does), click a highlighted spot (green fits, amber is the wrong type and gets a warning; for a raid, violet with a small shinobi means no province of yours borders it, so it only triggers with your shinobi inside, and it warns first), check the preview, then press the check mark or Enter. Click another spot to move the preview; right-click or Esc clears it. Cards and abilities in the side panel work the same way.
- Hover a province for its details: the region banner shows its honor (top left) and total defense (top right) (touch: hold). The top strip shows the round and turn order (star = first player). The tray at the bottom lists the region cards held and played; "Cards" opens the full list.
- The Codex list groups pages under collapsible sections (click a section to open or close it). Region and province pages have "Show on map" while a game is open; clan pages of clans in the game have "See details".
- At game end, "View board" hides the results; the "Game results" button in the side panel brings them back.
- Keys: F1 Codex (the hovered province's page), C my cards and opponents, O objective card, K clan card, L log, F fit board, Enter confirm, Esc cancel / menu.
- Resolution plays one province at a time with the camera following: tokens flip, raids burn provinces, diplomacy brings a tea ceremony, battles show each side's total over its units, captured provinces swap control tokens. Battle scenes play for the battles chosen in Settings (default: only battles you're in); Skip / Space skips one, "Skip all this round" / Esc the rest, and "Skip to results" on the map jumps to the end. A summary stays until Continue: raids and peace (with the tokens they cancelled), newly claimed provinces, a table of battles and defenses in resolution order (Defender / Attacker(s) can sort by the strongest force; hover a combat value or a cancelled-token count for the units; click a province to move the summary aside and show it on the map, "Back to the middle" returns it; hover a province for its panel) and how the standings changed. "Round N results" links in the log reopen any round's summary. Instant speed shows only the summary. Reloading mid-resolution resumes after it and shows the summary again.
- Settings (animation speed, battle scenes, confirm mode, Codex hint icons, reset "Don't show again") are saved in `user://settings.cfg` (browser storage on the web build).
- Codex prose lives in `data/codex/*.md`; card, clan, token and map pages are generated from the RON data.

## Dev mode

Settings > "Dev mode" adds a Dev button (F9) in a game. "Use dev tools in this game" flags the game as a dev game (save, top bar, end screen), then: unlimited scouts/mystics, reveal-all, AI intent, board editor (click a province to pick it), end round / jump to round, undo to any step (History), replay export (clipboard + file) and import (paste). Every tool is a `DevAction` in the engine, so dev games replay exactly. Bots wait while the Dev menu is open.

## Art

All art in `godot/art/` is generated and original (placeholders listed in `docs/art-todo.md`, licenses in `THIRD_PARTY.md`). After changing `scripts/art/*.py`:

```bash
python3 scripts/art/make_art.py --preview /tmp/art-preview.png
```

```bash
godot --path godot --headless --import
```

Art gallery (every icon, token, unit, card and animation, captured from the game itself; opens a Godot window for about a minute):

```bash
scripts/gallery/build.sh
```

```bash
python3 -m http.server 8070 --bind 127.0.0.1 -d godot/build/gallery
```

Open http://127.0.0.1:8070/ .

## Web

```bash
scripts/build-web.sh release
```

```bash
python3 -m http.server 8060 --bind 127.0.0.1 -d godot/build/web
```

Open http://127.0.0.1:8060/ . Use `debug` instead of `release` for a debug build.

To test on a phone or tablet on the same Wi-Fi (HTTPS with a self-signed certificate, because Godot's page needs a secure context and plain `http://192.168.x.x` fails):

```bash
scripts/serve-lan.sh
```

Open the printed `https://<lan-ip>:8443/` on the phone and accept the certificate warning once.

No COOP/COEP headers are needed: the web build is single-threaded (Godot "Thread Support" off, gdext `experimental-wasm-nothreads`). Any static host works.

## Deploy

The web build is static and single-threaded, so it runs on GitHub Pages as is (no COOP/COEP headers). `.github/workflows/pages.yml` builds it on every push to `main` (Godot 4.7.2 + export templates checked by SHA-512, emsdk 4.0.11, the pinned nightly) and publishes `godot/build/web`.

One-time setup on GitHub:
1. Push the repo to GitHub (public).
2. Settings > Pages > Build and deployment > Source: **GitHub Actions**.
3. Push to `main` or run the "Pages" workflow by hand (Actions tab). The first run takes about 15 minutes (tool downloads are cached afterwards).
4. The site is at `https://<user>.github.io/<repo>/`. Put that link in the README's first line (REQ-DEP-01).

Download size: about 15 MB compressed (47 MB raw), mostly the Godot engine; browsers cache it after the first visit. The loading screen shows a progress bar meanwhile.

To check the CI install step locally (downloads about 1.3 GB, verifies checksums, installs nothing):

```bash
CHECK_ONLY=1 GODOT_VERSION=4.7.2 GODOT_SHA512=<from pages.yml> TEMPLATES_SHA512=<from pages.yml> scripts/ci/install-godot.sh
```

Web build notes:
- `.cargo/config.toml` holds the wasm rustflags from the godot-rust book, plus `-C panic=abort`. Current nightly removed `-Zemscripten-wasm-eh=false`; with unwinding on, the module imports a `__cpp_exception` tag the Godot template does not provide and fails to load.
- The wasm build uses gdext's `api-custom` feature, which runs the local Godot binary (`GODOT4_BIN`) to generate bindings. It needs libclang (Xcode Command Line Tools on macOS).

## Headless sim

Random-vs-random games with score and win-rate stats (M2 smoke test):

```bash
cargo run --release -p mockugan-sim -- --games 200 --players all
```

Flags: `--players 2-5|all`, `--seed S`, `--bluff PCT` (share of deliberate type-illegal placements), `--verbose` (one line per game).

AI tournament (Random / Easy / Medium head-to-head, all-Medium clan balance, decision times) written as a Markdown report:

```bash
cargo run --release -p mockugan-sim -- --tournament --games 500 --players all --report docs/ai-report-m4.md
```

## Checks

```bash
cargo fmt --all --check
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

```bash
cargo test --workspace
```

CI runs the same three on every push and PR (`.github/workflows/ci.yml`).
