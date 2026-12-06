# TASKS

Work one milestone per session. Tick items as they finish.

## M0 Toolchain spike
- [x] `git init`, Cargo workspace with empty crates from SPEC §15.2
- [x] Install/pin Godot 4.x, Emscripten, Rust target `wasm32-unknown-emscripten`
- [x] gdext hello-world node in `godot/`, desktop build runs
- [x] Web export runs in a local browser (note any COOP/COEP needs in README)
- [x] If web fails: record why, switch to fallback (PLAN decisions) — not needed, web works
- [x] CI skeleton: fmt, clippy, test

## M1 Content data
- [x] `tokens.ron`, `clans.ron` (REQ-CMP-02, §4)
- [x] `map.ron` provinces + flowers + coastal + capitals (§5)
- [x] Author adjacency and polygons (REQ-MAP-02 constraints)
- [x] `cards.ron`: region cards, objectives, scout, mystic, initiative, first-player
- [x] Validation tests for every data constraint

## M2 Core engine
- [x] GameState, Action, Event, PlayerView types (REQ-ARC-01..03)
- [x] Setup (REQ-SET-*) with seeded RNG
- [x] Upkeep (REQ-UPK-*)
- [x] Placement + legality (REQ-PLC-*, REQ-LEG-*, REQ-RON-01)
- [x] Resolution: raids, diplomacy, battles, successful defense (REQ-RES-*, REQ-RAD-01, REQ-DIP-01, REQ-BAT-*)
- [x] Special tokens (REQ-SPC-01)
- [x] Scoring + tie-break (REQ-SCR-*)
- [x] Property tests + golden replays (REQ-TST-02, 03)
- [x] `mockugan-sim` random-vs-random CLI

## M3 Cards and abilities
- [x] 7 clan abilities (REQ-CLN-*): `abilities.rs` + resolution (Feint, Stone Patience, Courtly Grace, Ash Sight)
- [x] 18 region cards + 4 Blight cards with sacrifice (§11.1): `cards.rs`
- [x] 12 objectives with progress functions (§11.2): `scoring::objective_progress`, `PlayerView.objective_progress`
- [x] Scout, mystic, first-player card (§11.3)
- [x] Card targeting rule REQ-SPC-02; `RuleError::NotYetImplemented` removed
- [x] `mockugan-sim` random players use cards and abilities; goldens re-locked

## M4 Easy + Medium AI
- [x] AI trait over PlayerView (REQ-AI-01, 02, 07); core `determinize` + `legal_actions_from_view`
- [x] Easy (REQ-AI-03)
- [x] Medium + pool inference (REQ-AI-04)
- [x] Tournament report: win rate per clan and per level (`docs/ai-report-m4.md`)

## M5 Godot board UI
- [x] GameSession gdext node: actions in, events + view out (REQ-ARC-05)
- [x] Board render from map polygons (REQ-UI-01, 04)
- [x] Hand + placement flow (REQ-UI-02)
- [x] Reveal and battle animations (REQ-UI-03), speed setting (REQ-SP-03)
- [x] New-game screen (REQ-SP-01, 02), end screen (REQ-SCR-03)
- [x] Event log (REQ-UI-05)

## M6 Info, Codex and interaction
- [x] My cards panel + opponent summary (REQ-INF-01, 02)
- [x] Codex generated from data + `data/codex/*.md` (REQ-WIKI-01..04)
- [x] Cross-links and hint icons (REQ-WIKI-05, 06)
- [x] Esc / menu with settings, new game, exit (REQ-UX-01)
- [x] Step prompt popover + top banner (REQ-UX-02)
- [x] Action-specific confirm steps, bluff warning with "don't show again" (REQ-UX-03)
- [x] Collapsible event log (REQ-UX-04)
- [x] Province hover panel, hand token tooltips (REQ-UX-05, 06)
- [x] Round tracker + turn-order strip (REQ-UX-07)
- [x] Cards rendered as cards with placeholder art; objective/clan cards with mechanics + live progress (REQ-CARD-01, 02)
- [x] Region-card markers + remaining-cards tray (REQ-CARD-03, 04)

## M6.5 UI and art polish
Split in two sessions: **a** = static art, map, panels; **b** = animations, battle scenes, summary.

M6.5a (done 2026-12-05, not committed):
- [x] Art direction pass: palette, pixel font, card frame, board edge (REQ-ART-01)
- [x] Region textures + light water animation (REQ-ART-02)
- [x] Clan icons with distinct shapes; control token icons over land color (REQ-ART-03)
- [x] Scorched earth and other lasting-effect overlays, static (REQ-ART-04)
- [x] Placeholder unit sprite sheet per token type (REQ-ART-05)
- [x] `docs/art-todo.md` listing every placeholder (REQ-ART-07)
- [x] Zoomable / pannable map with fit button (REQ-MAPUI-01)
- [x] Clan icons before every clan name; province/region names highlight and navigate (REQ-MAPUI-02, 03)
- [x] Threat glow + warning list with navigate buttons (REQ-THR-01, 02)
- [x] Leaderboard sorted by honor then provinces (REQ-LB-01)
- [x] Title screen: New Game / Continue / Settings / Exit; autosave for Continue (REQ-TITLE-01, REQ-SP-04 autosave)
- [x] My hand shows cards + clan ability with "playable when" (REQ-HAND-01)
- [x] Shared icon set: honor, sword, region, province, capital, clan; values top-right (REQ-ICON-01, 02)
- [x] Per-region art + hover-panel banner (REQ-ART-08)
- [x] Card layout: values top-right, art top half, rules bottom half (REQ-ART-09)
- [x] M6 leftovers: turn strip during resolution, battle popup under the log

M6.5b (UX round 3, from the M6.5a review):
- [x] "Honor" everywhere, "Attributes:" line (REQ-TERM-01)
- [x] Province hover banner: honor top-left, defense top-right; Controlled by; Status (REQ-HOV-01)
- [x] Clan hover highlights provinces + tokens; icon tooltips (REQ-HOV-02, 03)
- [x] Clan "See details" panel (REQ-CLAN-01)
- [x] Leaderboard: first-player icon, provinces, regions, visible honor (REQ-LB-02)
- [x] "Your turn" banner (REQ-TURN-01)
- [x] Hand: raise on hover, card details → Use/Cancel → targets; one sprite per card; clan ability card left of tokens, Passive label (REQ-HAND-02..04)
- [x] Glowing legal spots and playable cards (REQ-GLOW-01)
- [x] Codex: Show on map, art, icons in contents/search/glossary (REQ-WIKI-07, 08)
- [x] Scout/mystic reveal with zoom + flip + "It was a Bluff!" (REQ-ANIM-07)
- [x] Region card slots along the board edge with region icons (REQ-CARD-05)

M6.5c (animations):
- [x] Battle and capture animations (REQ-ART-06, nice to have)
- [x] Place and flip animations (REQ-ANIM-01)
- [x] Raid flames → scorched, diplomacy tea → peace, blessing water aura (REQ-ANIM-02)
- [x] Scout reveal, mystic / first-player knock-off animations (REQ-ANIM-03)
- [x] One-province-at-a-time resolution with totals over units (REQ-ANIM-04)
- [x] Skippable battle scenes + setting all / mine / off (REQ-ANIM-05)
- [x] Post-resolution summary window with Continue (REQ-ANIM-06)

M6.5d (art, animation and Codex round 4, done 2026-12-06, not committed):
- [x] Region card flip + zoom onto its effect, per card (REQ-ANIM-08)
- [x] Tiger paw, Horse horseshoe, Spider legs, telescope scout icon (REQ-ART-10)
- [x] Blessing sprite without tear pixels; harbor water (REQ-ART-11)
- [x] Bonus icons with a clear plus (REQ-ART-12)
- [x] Peace fog overlay like scorched earth (REQ-ART-13)
- [x] Special-token icons on spots they open or close, with hover text (REQ-GLOW-02)
- [x] Codex: special tokens apart, mini map, card-first pages (REQ-WIKI-09..11)
- [x] Art gallery: `scripts/gallery/build.sh` (REQ-GALLERY-01)
- [x] End screen lists players by total, winner on top (REQ-SCR-03)

All of M6.5:
- [ ] User playtest pass on look and feel

## M6.6 Dev mode
- [x] Settings toggle, Dev menu, dev-game flag in save and end screen (REQ-DEV-01)
- [x] `DevAction`s in the engine, recorded in replays (REQ-DEV-02)
- [x] Unlimited scout / mystic; force-swap an opponent's placed token (REQ-DEV-03)
- [x] Reveal-all overlay; AI intent overlay (REQ-DEV-03)
- [x] Board editor: control, special tokens, region cards, jump round, end round (REQ-DEV-03)
- [x] Replay export/import (REQ-DEV-03)
- [x] Undo to any earlier step: History tab, "Undo to here", replay of the cut action list (REQ-DEV-05)

## M8 Web release
- [x] Planning: M8 moved before M6.7 / M7; Hard shown as "coming soon" on the new-game screen (REQ-SP-01)
- [x] Save/load slots (REQ-SP-04; autosave + Continue done in M6.5a), undo on Easy (REQ-SP-05; reuses the dev undo of REQ-DEV-05: cut the action list and replay)
- [x] Touch + layout scaling (REQ-UI-06): pinch/pan, portrait hint; checked at 1280×720, 1024×600, 375×812, 740×360
- [x] Playtest pass on tuning values: sim results in `docs/release-m8.md`; no rule changes (original mechanics kept for the first playthroughs)
- [x] Release readiness: loading screen (REQ-DEP-02), release defaults (REQ-DEP-03), THIRD_PARTY complete, secret/PII scan
- [x] Deploy prep: GitHub Pages workflow + README "Deploy" section
- [x] User: pick a LICENSE (MIT, copyright papolinar, added 2026-12-06)
- [ ] User: first commit, create the GitHub repo, push, enable Pages (Source: GitHub Actions)
- [ ] README top line: `View this game at <URL>` with the live link, plus the CI check for it (REQ-DEP-01)
- [ ] Friends' playtest round; feed results into M6.7 / M7
- [ ] Later, own session: mobile pass (somewhat playable on a real phone now; bigger touch targets, phone layout, hover panel after pinch, iPhone taps)

## M6.7 Diplomacy (after M8 playtests)
- [ ] Public diplomacy state + Actions/Events, saved and replayed (REQ-DIPL-01, 07)
- [ ] Upkeep diplomacy step: propose / accept / decline / war / peace (REQ-DIPL-02, 03)
- [ ] Betrayal detection at reveal + trust (REQ-DIPL-04)
- [ ] Easy/Medium AI diplomacy and alliance-aware placement (REQ-DIPL-05)
- [ ] Diplomacy panel, ally/war icons, ally threat marks, AI reasons (REQ-DIPL-06)
- [ ] Catch-up balance report (REQ-DIPL-08)

## M7 Hard AI (after M8 playtests)
- [ ] ISMCTS with determinization (REQ-AI-05), diplomacy-aware (REQ-DIPL-05)
- [ ] Time-sliced search, no frame >50 ms (REQ-AI-08)
- [ ] Difficulty ladder test (REQ-AI-06)
