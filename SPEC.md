# Battle for Mockugan: Game Spec

Version 0.1 (2026-12-04). Working title.

A short (about 45 minutes) territory-control game for 2-5 players with hidden, simultaneous-reveal combat tokens. It uses the same core mechanics as *Battle for Rokugan* (FFG, 2017, out of print). The setting, faction names, map, card names, art and text are original.

Phase 1 (this spec's build plan): single player against 1-4 AI opponents (Easy / Medium / Hard), in the browser.
Phase 2 (later session): online multiplayer. The engine is designed for it now (see §15).

Research notes and sources: `~/ai-notes/battle-for-mockugan/2026-12-04-rules-research.md`.

---

## 1. IP rules for this project

- **REQ-IP-01** No names, art, card text, logos or map art from *Battle for Rokugan* or *Legend of the Five Rings*. Mechanics (rules) are reused; expression is original.
- **REQ-IP-02** Factions, provinces, regions and cards use the original names in this spec.
- **REQ-IP-03** "Mockugan" is a working title. Rename before any public release.

Values marked **(tuning)** were not found in public sources or are our own design. They live in data files so playtesting can change them without code changes.

---

## 2. Glossary

| Term | Meaning |
|---|---|
| Province | Smallest map space. Holds control tokens, defending tokens, at most 1 special token. |
| Region | Group of provinces (the original calls these territories). Controlling every non-scorched province of a region scores 5 honor and claims its region card. |
| Border | Edge between two adjacent provinces (land border) or between a province and the sea (coastal border). Holds at most 1 combat token. |
| Combat token | Hidden token placed during Placement: army, navy, shinobi, blessing, diplomacy, raid, bluff. |
| Control token | Shows who owns a province. Face-down = plain control. Face-up = +1 defense and +1 honor at game end. |
| Honor | Victory points. |
| Capital | One province per clan with a printed defense bonus. |
| Blight | Two single-province regions in the southwest. No region honor, no face-up honor. |

---

## 3. Components (digital)

- **REQ-CMP-01** 7 clans, each with: 27 combat tokens (26 base + 1 clan token), 30 control tokens, 1 capital, 1 home region, 1 clan ability.
- **REQ-CMP-02** Base combat token mix per clan **(tuning)**:

| Type | Strengths × count | Total |
|---|---|---|
| Army | 1×4, 2×3, 3×2, 4×1, 5×1 | 11 |
| Navy | 1×2, 2×2, 3×1 | 5 |
| Shinobi | 1×2, 2×1 | 3 |
| Blessing | +1×2, +2×1 | 3 |
| Diplomacy | — | 1 |
| Raid | — | 2 |
| Bluff | 0 | 1 (never in the pool) |
| Clan token | see §4 | 1 |

- **REQ-CMP-03** Shared supplies: 15 peace, 15 scorched earth, 4 honor bonus (+2 honor), 4 defense bonus (+2 defense, +1 honor), 1 shrine, 1 harbor, 1 battlefield.
- **REQ-CMP-04** Cards: 22 region cards (§11.1), 12 secret objectives (§11.2), 10 scout cards, 5 mystic cards, 7 clan initiative cards + 3 neutral initiative cards, 1 first-player card.
- **REQ-CMP-05** Control tokens per player are effectively unlimited for gameplay; hitting 30 on board is legal-capped (no more placements; log a warning).

---

## 4. Clans

All seven are selectable in any player count. Unused clans' capitals still keep their printed defense.

| # | Clan | Theme | Home region | Clan token | Ability (tuning) |
|---|---|---|---|---|---|
| 1 | **Tortoise** | Wall-builders | Shellwall | Army 4 | **Stone Patience**: once per round, when you successfully defend a province in Shellwall, place 2 face-up control tokens instead of 1. |
| 2 | **Heron** | Courtiers | Reedmarch | Diplomacy (2nd) | **Courtly Grace**: you win ties in any battle you take part in (as attacker or defender, including a tie with another attacker for highest). Does not apply to end-of-game tie-breaks. |
| 3 | **Serpent** | Mystics | High Coils | Blessing +3 | **Coiled Mind**: once per round, during your upkeep draw, draw 1 extra token, then return any 1 token from your hand face-down to your pool. |
| 4 | **Tiger** | Warriors | Amber Plains | Army 6 | **Feint**: your bluff placed in a province you control is not discarded at reveal; it defends with strength 1, then returns to your hand. A Feint in an unattacked province is not a successful defense. |
| 5 | **Crow** | Scholars | Lantern Hills | Navy 4 | **Ash Sight**: when you attack a capital, ignore its printed capital defense (face-up tokens and bonus tokens still count). |
| 6 | **Spider** | Spies | Silkwood | Shinobi 3 | **Many Eyes**: once per round, at the start of one of your placement turns, look at 1 face-down enemy combat token (not blessed). |
| 7 | **Horse** | Riders | Windsteppe | Raid (3rd) | **Swift Rotation**: once per round, at the start of one of your placement turns, swap the positions of 2 of your own non-blessed combat tokens already on the board (never one from your hand). Each must be legal in its new spot at reveal, or it is discarded in resolution step 2. |

- **REQ-CLN-01** Each clan's ability is implemented exactly as written above and has a named test.
- **REQ-CLN-02** Blessed stacks are immune to clan abilities and cards (Spider peek, Horse swap, mystic, etc.).
- **REQ-CLN-03** Ability resolution order inside a phase: first player first, then clockwise.

---

## 5. Map

One large Mainland with its coast on the east and south, plus Jade Isle, a 3-province island out in the sea. 11 regions, 30 provinces.

**The border graph matches the original board** (read from photos on 2026-12-05) so game balance carries over: same province count per region, same flowers, same printed defense, same coastal provinces, same borders. Names, shapes and art are our own. All borders were confirmed by the user against a physical board on 2026-12-05.

Original-to-ours mapping: Dragon → Serpent, Phoenix → Crow, Lion → Tiger, Unicorn → Horse, Scorpion → Spider, Crane → Heron, Crab → Tortoise, the neutral pagoda territory → Pilgrim Valley, the island → Jade Isle, Shadowlands → Blight.

Legend: **C** = coastal, **L** = landlocked, ✿ = flowers (printed honor), ★ = capital (defense 2), ☠ = Blight (defense 1).

### Provinces

| Region | Owner | Provinces |
|---|---|---|
| High Coils | Serpent | Coilspire ★ L ✿2 · Cloudstep L ✿1 · Thunder Gap L ✿3 |
| Lantern Hills | Crow | Emberkeep ★ L ✿2 · Inkstone L ✿2 · Kitewatch C ✿1 |
| Amber Plains | Tiger | Pridehold ★ L ✿2 · Goldfield L ✿2 · Riverbend C ✿2 |
| Windsteppe | Horse | Hoofrest ★ L ✿2 · Longgrass L ✿3 · Dustwall L ✿1 |
| Silkwood | Spider | Webheart ★ L ✿2 · Shadowfen L ✿3 · Mothglade L ✿1 |
| Reedmarch | Heron | Silverpond ★ C ✿2 · Stillwater C ✿2 · Moonbridge C ✿3 |
| Shellwall | Tortoise | Ironmouth ★ C ✿2 · Watchfire L ✿1 · Ironwood L ✿3 · Greyfield L ✿2 |
| Pilgrim Valley | Neutral | Cedar Road L ✿3 · Lotus Steps C ✿2 · Bell Hollow C ✿3 |
| North Blight | Neutral | Gravefen ☠ L ✿0 |
| South Blight | Neutral | Ashmaw ☠ C ✿0 |
| Jade Isle | Neutral | Jade Gate C ✿2 · Tidepearl C ✿1 · Lighthouse C ✿1 |

Rough placement (for drawing only): Horse and Serpent across the north-west and north; Crow in the north-east corner; Tiger down the middle to the east coast; Spider centre-west; Heron on the east coast below Tiger; Tortoise in the west and south-west; Blight on the far south-west; Pilgrim Valley a south-east peninsula; Jade Isle offshore to the south-east. Map edges on the north and west are land's end, not sea.

### Land borders (64)

| Province | Borders |
|---|---|
| Cloudstep | Hoofrest, Coilspire, Goldfield |
| Coilspire | Cloudstep, Emberkeep, Goldfield, Thunder Gap |
| Thunder Gap | Coilspire, Emberkeep, Riverbend, Pridehold, Goldfield (short) |
| Emberkeep | Coilspire, Thunder Gap, Inkstone, Riverbend |
| Inkstone | Emberkeep, Kitewatch, Riverbend |
| Kitewatch | Inkstone, Riverbend (short) |
| Goldfield | Cloudstep, Coilspire, Thunder Gap, Pridehold, Hoofrest, Longgrass, Shadowfen |
| Pridehold | Goldfield, Thunder Gap, Riverbend, Silverpond, Stillwater, Shadowfen, Webheart |
| Riverbend | Thunder Gap, Emberkeep, Inkstone, Kitewatch, Pridehold, Silverpond |
| Hoofrest | Cloudstep, Goldfield, Longgrass, Dustwall |
| Longgrass | Hoofrest, Goldfield, Dustwall, Mothglade, Shadowfen |
| Dustwall | Hoofrest, Longgrass, Mothglade, Watchfire |
| Mothglade | Longgrass, Dustwall, Shadowfen, Webheart, Watchfire, Ironwood |
| Shadowfen | Goldfield, Longgrass, Mothglade, Webheart, Pridehold |
| Webheart | Mothglade, Shadowfen, Pridehold, Stillwater, Moonbridge, Ironwood |
| Silverpond | Pridehold, Riverbend, Stillwater |
| Stillwater | Silverpond, Pridehold, Webheart, Moonbridge |
| Moonbridge | Stillwater, Webheart, Ironwood, Cedar Road, Lotus Steps |
| Watchfire | Dustwall, Mothglade, Ironwood, Greyfield, Gravefen |
| Ironwood | Watchfire, Mothglade, Webheart, Moonbridge, Greyfield, Cedar Road (short) |
| Greyfield | Watchfire, Ironwood, Cedar Road, Ironmouth, Gravefen, Bell Hollow |
| Ironmouth | Greyfield, Bell Hollow, Gravefen, Ashmaw |
| Cedar Road | Moonbridge, Ironwood, Greyfield, Lotus Steps, Bell Hollow |
| Lotus Steps | Moonbridge, Cedar Road, Bell Hollow |
| Bell Hollow | Cedar Road, Lotus Steps, Ironmouth, Greyfield |
| Gravefen | Watchfire, Greyfield, Ironmouth, Ashmaw |
| Ashmaw | Gravefen, Ironmouth |
| Jade Gate / Tidepearl / Lighthouse | each other only |

Coastal (12): Kitewatch, Riverbend, Silverpond, Stillwater, Moonbridge, Ironmouth, Lotus Steps, Bell Hollow, Ashmaw, Jade Gate, Tidepearl, Lighthouse. Horse, Serpent and Spider have no coast.

- **REQ-MAP-01** Map is data (`data/map.ron`): provinces (id, name, region, coastal, flowers, printed defense), the land border list, polygon outlines for rendering.
- **REQ-MAP-02** The border list and coastal list in `map.ron` equal the tables above exactly (a test compares them). Derived checks: symmetric; Mainland is one land component; Jade Isle is a separate component of 3 mutually adjacent provinces; every region is land-connected; Blight borders only Tortoise provinces and each other.
- **REQ-MAP-04** In the drawn outlines, every listed border is a shared edge (at least one grid unit), every unlisted pair shares no edge (corner touches allowed), and coastal flags match edges on open sea. A test checks outlines against the border list.
- **REQ-MAP-03** Map art is original (stylized ink-wash look, flat regions colored per clan).

---

## 6. Setup

- **REQ-SET-01** Setup steps, in order:
  1. For each region, pick 1 of its 2 region cards at random and place it face-down at that region. The other goes out of the game.
  2. Each player takes their clan. Bluff goes to hand. The other 26 tokens form that player's face-down pool, shuffled.
  3. Deal each player 2 scout cards and 1 mystic card.
  4. Deal each player 2 secret objectives; each keeps 1 (AI picks via its policy). Others leave the game unseen.
  5. Each player places 1 face-down control token in their capital.
  6. Set-aside control tokens per player: 2p **11**, 3p **7**, 4p **5**, 5p **4**.
  7. Shuffle the initiative cards of the clans in play. Reveal one: that clan is first player and takes the first-player card. Remove that card. Add neutral initiative cards so the deck is 4 cards (2p: 3, 3p: 2, 4p: 1, 5p: 0), shuffle.
  8. Starting with the first player, clockwise, each places 1 set-aside control token face-down in any province with no control token (capitals and Blight allowed). Repeat until all are placed.
- **REQ-SET-02** A seeded RNG drives every random step. Same seed + same actions = same game.

---

## 7. Round structure

5 rounds. Each round: **Upkeep → Placement → Resolution**.

### 7.1 Upkeep
- **REQ-UPK-01** (Skip in round 1.) Reveal the top initiative card. Clan card: that clan's player becomes first player. Neutral card: the player who leads its stat becomes first. Ties: the current first player is dropped from the tie if anyone else is tied with them; among the rest, the one seated closest to the current first player's right (counter-clockwise, i.e. previous in turn order) wins. A sole leader who is already first player stays first. Neutral cards: **Rising Dynasty** (most region cards held or played), **Steward's Seal** (most provinces), **General's Baton** (most control tokens on board). If the revealed clan isn't in play, first player doesn't change.
- **REQ-UPK-02** Ronin check: a player with 0 control tokens on the board is ronin this round (§8.3).
- **REQ-UPK-03** Each player draws from their pool until they hold 6 tokens (bluff and any saved token count). Empty pool → hold fewer.
- **REQ-UPK-04** (Skip in round 1.) Starting with first player, clockwise, each player plays 1 region card or passes. Passing doesn't lock you out. Phase ends when every player passes in a row. Blight cards can't be played here.

### 7.2 Placement
- **REQ-PLC-01** From first player, clockwise, each turn a player places exactly 1 token face-down (blessings face-up), until each player has 1 token left. Normal hand of 6 → 5 placements.
- **REQ-PLC-02** At the start of their turn, before placing, a player may play any number of: scout cards, their mystic card, a Blight card, the first-player card, the Spider ability.
- **REQ-PLC-03** A player with fewer tokens than needed skips turns once they reach 1 token in hand.

### 7.3 Resolution
- **REQ-RES-01** Steps, in order:
  1. Reveal all tokens.
  2. Discard bluffs (back to owner's hand; Tiger exception) and illegal tokens (including a whole blessing stack whose base is a raid, diplomacy or bluff).
  3. Resolve raids.
  4. Resolve diplomacy.
  5. Resolve battles, all simultaneously.
  6. Claim region cards; region cards of lost regions return if unplayed.
  7. Advance the round. After round 5, score (§12).
- **REQ-RES-02** Discarded combat tokens go to the owner's public discard pile. They never return to the pool (except via card T18).
- **REQ-RES-03** The token a player kept in hand stays for next round.
- **REQ-RES-04** A bluff discarded during placement (by mystic, first-player card or a card effect) returns to its owner's hand but is set aside until next round; it can't be placed again this round. The UI shows it face-up beside that player's hand.

---

## 8. Placement legality

Legality is checked at **reveal** against the board state at that moment.

| Token | Where | Role |
|---|---|---|
| Army | Land border of a province you control (attacks the other side), or inside a province you control | Attack / defend |
| Navy | Any coastal border (no adjacency needed), or inside a coastal province you control | Attack / defend |
| Shinobi | Inside any province only (on a border it is illegal) | Defends if you control it, otherwise attacks |
| Blessing | Face-up on top of your own face-down token. Legal only on army, navy or shinobi; on raid, diplomacy or bluff the whole stack is illegal | Adds strength |
| Diplomacy | Inside a province you control | Becomes peace |
| Raid | Inside a province you don't control (enemy or empty) | Becomes scorched earth if triggered |
| Bluff | Anywhere a non-blessing token can go | Strength 0, returns to hand |

- **REQ-LEG-01** One combat token per border (a blessing stack counts as one). Unlimited tokens inside a province, including several shinobi from the same player. A stack may hold several blessings. Blessings can't go on face-up tokens.
- **REQ-LEG-02** No tokens in, or on borders of, peace or scorched-earth provinces. No enemy tokens in or on borders of a shrine province. No diplomacy or raid in a battlefield province.
- **REQ-LEG-03** The UI only offers spots that pass position rules *right now* (REQ-LEG-05); placement can still turn illegal at reveal (e.g., a raid removed your province). Engine must handle that.
- **REQ-LEG-04** A peace province's controller can't attack out of it (no army from its borders).
- **REQ-LEG-05** Deliberate illegal placement is allowed as a bluff, but only at spots where *some* token type could legally go for that player right now (position rules: adjacency, coast, no peace/scorched/shrine). Example: a raid in your own province, or a navy on a land border you could attack with an army. The type mismatch is caught at reveal and the token is discarded. The UI lets any hand token go to any such spot and marks type-illegal choices with a warning (human only).
- **REQ-LEG-06** A peace province gives no adjacency for placement or raid triggering. It still counts as adjacent for secret objectives.

### 8.1 Raid
- **REQ-RAD-01** Triggers only if the raider has a shinobi in the same province or controls an adjacent non-peace province. Effect: discard every combat token in that province or on its borders, remove all control tokens there, place scorched earth (replaces any non-permanent special token). Untriggered raids are discarded.

### 8.2 Diplomacy
- **REQ-DIP-01** Discard every combat token in the province and on its borders (including your own), place peace.

### 8.3 Ronin
- **REQ-RON-01** A ronin player may only place armies, on any land border (no control needed), plus bluffs. No raid or diplomacy. Stops being ronin at an upkeep where they control ≥1 province.

---

## 9. Battles

- **REQ-BAT-01** A battle exists in a province with at least one attacking token (on its borders or shinobi inside, from a non-controller).
- **REQ-BAT-02** Each attacking clan totals its strengths (blessings included). Defender totals defending tokens + face-up control tokens (+1 each) + capital/Blight printed defense + defense bonus tokens.
- **REQ-BAT-03** Highest total wins. Ties for highest go to the defender, even when two tied attackers both beat the defender. Heron ability overrides ties it is part of. Empty province: attacker must beat printed/token defense.
- **REQ-BAT-04** Attacker wins: remove all control tokens there, place 1 face-down control token of the winner.
- **REQ-BAT-05** Successful defense → +1 face-up control token for the controller. Triggers when: the defender wins; every real attack on the province fails or was discarded by a raid or diplomacy; or a defending army/navy/shinobi (not a bluff, Feint or diplomacy) sat in a controlled province with no attack. Attacks made only of bluffs or tokens removed as illegal in step 2 are not attacks and never trigger it.
- **REQ-BAT-06** At the end of step 5, every combat token still on the board is discarded, including unattacked defenders.
- **REQ-BAT-08** Control can change during placement (Blight sacrifice, card effects). Tokens whose placement depended on that control become illegal and are removed in step 2. Example: you sacrifice the only control token in a province you are defending; your defending army there is removed.
- **REQ-BAT-07** Battles are simultaneous: control changes in one battle don't affect another battle's legality this round.

---

## 10. Special tokens

- **REQ-SPC-01** At most 1 special token per province. A new special token replaces the old one, except that peace and scorched earth are permanent: nothing replaces them, and they don't replace each other.
- **REQ-SPC-02** No card effect may target a province holding peace or scorched earth.
- Peace: can't be attacked; controller can't attack from it.
- Scorched earth: can't be controlled, attacked or entered. A region with scorched provinces is controlled by holding all its other provinces.
- Shrine: can't be attacked; controller can still attack from it.
- Harbor: a landlocked province becomes coastal (navy defense; enemy navy can attack it on its borders).
- Battlefield: no raids or diplomacy there.
- Honor bonus: +2 honor to its controller at game end.
- Defense bonus: +2 defense, +1 honor to its controller at game end.

---

## 11. Cards

### 11.1 Region cards (22)

Claimed at resolution step 6 by the player controlling every non-scorched province of a region. One use. Normal cards play in Upkeep; Blight cards play at the start of your placement turn and cost a **sacrifice**: remove 1 of your face-up control tokens (a face-down one if you have no face-up ones; can't play with none).

| ID | Region | Name | Effect (tuning) |
|---|---|---|---|
| T01 | Shellwall | Sea Wall | Place a defense bonus token in a province you control. |
| T02 | Shellwall | Harbor Works | Place the harbor in a landlocked province you control. |
| T03 | Reedmarch | Embassy | Place a peace token in any non-capital province. |
| T04 | Reedmarch | Exchange of Hostages | Swap one of your face-down control tokens with an adjacent opponent's face-down control token. |
| T05 | High Coils | Mountain Shrine | Place the shrine in a province you control. |
| T06 | High Coils | Hermit's Insight | Take 1 mystic card (from the unused supply; if none, gain 2 scouts). |
| T07 | Amber Plains | Field of Honor | Place the battlefield in any province. |
| T08 | Amber Plains | Veteran Garrison | Add 1 face-up control token to each of up to 2 provinces you control. |
| T09 | Lantern Hills | Archive of Ages | Look at one opponent's secret objective. |
| T10 | Lantern Hills | Beacon Fires | Take 2 scout cards. |
| T11 | Silkwood | Blackmail | Remove 1 face-up control token of an opponent (not in a capital). |
| T12 | Silkwood | Forged Edict | You become first player for this round. |
| T13 | Windsteppe | Remounts | This round, draw up to 7 tokens instead of 6 (play this before drawing next upkeep; it applies next round). |
| T14 | Windsteppe | Scorched Trail | Place scorched earth on a non-capital province with no control token, adjacent to one you control. |
| T15 | Jade Isle | Jade Tribute | Place an honor bonus token in a province you control. |
| T16 | Jade Isle | Pirate Coves | Remove all face-up control tokens from one coastal province with no special token. |
| T17 | Pilgrim Valley | Grand Temple | Place a defense bonus token in a province you control. |
| T18 | Pilgrim Valley | Recovered Arms | Shuffle up to 2 tokens from your discard pile back into your pool. |
| B01 | North Blight | Grave Call | (Sacrifice) Place a face-down control token in any province with no control token and no special token (not a capital). |
| B02 | North Blight | Wailing Mists | (Sacrifice) Discard 1 face-down, non-blessed enemy token in or on a border of a province you control. |
| B03 | South Blight | Black Tide | (Sacrifice) Remove 1 opponent control token from a coastal province. |
| B04 | South Blight | Plague Winds | (Sacrifice) Place scorched earth in a province with no control token and no special token. |

- **REQ-CRD-01** Unplayed region cards return to their region if the holder loses the region; if another player controls that region at the same claim step, the card goes straight to them. Played cards are gone for good; later controllers get nothing.
- **REQ-CRD-02** Which card a region holds is hidden until claimed; the holder's card stays hidden from others until played.

### 11.2 Secret objectives (12, deal 2 keep 1)

| ID | Name | Condition at game end | Honor |
|---|---|---|---|
| O01 | Master of Tides | Control 6+ coastal provinces | 7 |
| O02 | Unity of the Realm | Control ≥1 province in 7 different regions | 10 |
| O03 | Usurper | Control another clan's capital | 6 |
| O04 | Humble Path | Control the fewest provinces (ties count) | 8 |
| O05 | Broad Dominion | Control 12+ provinces | 8 |
| O06 | Keeper of Wonders | Control 3+ provinces holding a special token (not scorched earth) | 6 |
| O07 | Unbroken Wall | Have 6+ face-up control tokens on the board | 6 |
| O08 | Heartland | Control every non-scorched province of your home region | 7 |
| O09 | Blight Walker | Control at least 1 Blight province | 5 |
| O10 | Pilgrim's Road | Control 2+ Pilgrim Valley provinces | 5 |
| O11 | Court of Honor | Your controlled provinces show 10+ printed honor | 6 |
| O12 | Island Holdings | Control 2+ Jade Isle provinces | 6 |

### 11.3 Player cards
- **Scout** (10; 2 per player): look at 1 face-down, non-blessed enemy token. The info stays visible to you for the rest of the round.
- **Mystic** (5; 1 per player): reveal and discard 1 face-down, non-blessed enemy token.
- **First-player card** (not used in 2p): once per round, at the start of your placement turn, discard 1 face-down, non-blessed enemy combat token in or on a border of a province you control **(tuning)**. A bluff hit this way follows REQ-RES-04.
- **REQ-OBJ-01** Objective conditions are "at least" thresholds; meeting more than required still scores. Humble Path counts ties.

---

## 12. Scoring and end

- **REQ-SCR-01** After round 5, each player's honor =
  - flowers in controlled provinces
  - \+ 1 per face-up control token (not in Blight)
  - \+ 5 per controlled region (not Blight)
  - \+ honor bonus tokens (+2) and defense bonus tokens (+1) in controlled provinces
  - \+ secret objective if met.
- **REQ-SCR-02** Tie-break: most regions, then most provinces, then shared win (confirmed by official FAQ). Clan abilities don't apply.
- **REQ-SCR-03** End screen shows each player's breakdown line by line and reveals all objectives. Players are listed by final result: winner(s) on top, then by total honor (ties: regions, then provinces).

---

## 13. Single-player game

- **REQ-SP-01** New-game screen: number of players 2-5, your clan (or random), each AI seat's clan (random by default) and difficulty (Easy / Medium / Hard, default all Medium), optional seed. Until Hard exists (M7, after the M8 release) it is listed as "Hard (coming soon)" and can't be picked.
- **REQ-SP-02** The human is always one seat; the rest are AI.
- **REQ-SP-03** AI turns animate at a chosen speed (slow / normal / fast / instant). The player can't act during AI turns except opening info panels and the wiki.
- **REQ-SP-04** Save and resume a game in progress (browser storage via Godot `user://`). One autosave slot after every action plus 3 manual slots (Menu > Save game / Load game, title > Load game). A slot shows round, clans with levels, the dev / undo marks and when it was saved; Delete empties it.
- **REQ-SP-05** Undo ("Undo last placement", Ctrl+Z) is offered only when every AI seat is Easy (tuning). It takes back the human's latest own action in the current round's placement, together with the AI moves after it; repeating it walks back one own action at a time, never past the start of this round's placement (no undo across a resolution). It reuses the dev undo (REQ-DEV-05): cut the action list and replay it. The save counts the undos (`undos`), and the game is marked: "UNDO" in the top bar, "(undo used)" on Continue and in the slot list, a line on the end screen.
- **REQ-SP-06** Target game length ≤45 minutes for 4 players on Normal animation speed.

### 13.1 AI

- **REQ-AI-01** AIs read only `PlayerView` (public info + their own hidden info). They never read the full state. Enforced by the type system and a test.
- **REQ-AI-02** All AIs act only through the same `Action` API as the human; illegal actions from an AI are a bug and fail tests.
- **REQ-AI-03 Easy**: picks among legal actions with a light heuristic (prefer defending own capital, attacking weak adjacent provinces) plus 30% random choice. Plays cards at random legal moments. Picks objective at random.
- **REQ-AI-04 Medium**: one-step greedy. Scores each legal placement with an evaluation of expected honor change, using public info (opponents' remaining pool = clan mix − public discards − tokens on board) to estimate threats. Uses scouts on the highest-threat hidden token, mystic on the biggest enemy attack against its capital or best province. Picks the objective it rates most reachable.
- **REQ-AI-05 Hard**: Information-Set Monte Carlo Tree Search. Each iteration samples a determinization of hidden info consistent with its view (opponent hands, face-down tokens, objectives), then searches with Medium as rollout policy. Time budget per decision 1.5 s in browser (tuning), also capped by iteration count for deterministic tests. Tracks likely opponent objectives from behavior (optional, M7 stretch).
- **REQ-AI-06** Difficulty check: in 500 headless 4-player games (one AI per level + 1 Medium), Hard win rate > Medium > Easy.
- **REQ-AI-07** AI decisions are deterministic given game seed and AI seed (for reproducible bug reports).
- **REQ-AI-08** An AI decision never blocks the UI thread for more than 50 ms at a time (search runs in slices per frame, or in a worker if threads are available).

---

### 13.2 Diplomacy: alliances and war (M6.7)

Digital stand-in for table talk, so a trailing player can team up against a runaway leader. Not part of the original rules: nothing here changes what is legal.

- **REQ-DIPL-01** Diplomacy state is public and lives in the game state (saved, replayed, shown in PlayerView): for every pair of clans, Neutral / Allied (this round) / At war, plus a public history.
- **REQ-DIPL-02** A diplomacy step opens each upkeep (from round 1, after drawing, before region cards). In it, each player may propose an alliance to any clan, answer proposals made to them (Accept / Decline), declare war on any clan, or make peace with a clan they are at war with (the other side must accept). The human gets a popup for each AI proposal.
- **REQ-DIPL-03** Alliances last until the end of that round's resolution, then lapse unless renewed in the next diplomacy step. War lasts until peace is made.
- **REQ-DIPL-04** Non-binding: allies may still attack each other. A revealed token that attacks an ally's province (army/navy on its border, shinobi or raid inside it; bluffs don't count) is a public betrayal: the alliance ends at once, a log entry and a banner announce it, and every AI lowers its trust in the betrayer for the rest of the game.
- **REQ-DIPL-05** AI behavior: allies strongly avoid threatening each other's provinces and favor attacking provinces of clans their allies are at war with. AIs declare war on clans that attacked them last round and are more likely to ally against, and declare war on, the honor leader as the lead grows (the human included). AIs decline alliances with low-trust clans or with the clear leader. All AI diplomacy uses public info only (REQ-AI-01).
- **REQ-DIPL-06** UI: Diplomacy panel (from the leaderboard and clan details): status with each clan, Propose alliance / Declare war / Offer peace buttons with confirm. Leaderboard and turn strip show ally (handshake) and war (crossed swords) icons. Threat warnings mark threats coming from allies. AI replies come with a one-line reason ("Crow declines: you lead by 9 honor").
- **REQ-DIPL-07** Multiplayer-ready: diplomacy uses the same Action / Event flow as everything else, so human players can later propose and answer each other.
- **REQ-DIPL-08** Balance check: in headless games, a Medium AI that leads by 10+ honor after round 3 wins less often with diplomacy on than off; report in `docs/ai-report-diplomacy.md`.

## 14. UI and information

### 14.1 Board
- **REQ-UI-01** Board shows provinces, region borders, sea, capitals, flowers, special tokens, control tokens (face-up/down), and placed combat tokens (yours shown with your values on hover; others face-down; scouted ones shown with an eye icon).
- **REQ-UI-02** Placing: select a token from your hand, legal spots highlight, click to place. Right-click / long-press cancels.
- **REQ-UI-03** Reveal animation flips all tokens, then animates raids, diplomacy and each battle with a totals popup.
- **REQ-UI-04** Hover or tap a province: name, region, controller, flowers, defense total, special token, adjacent provinces.
- **REQ-UI-05** Event log panel listing every public action in plain words ("Tiger placed a token on Goldfield–Lotus Steps").
- **REQ-UI-06** Works with mouse and touch; minimum 1280×720 layout, scales down to 1024×600 and to landscape phones (the whole UI scales; canvas_items stretch). Touch: tap = click, tap-and-hold = hover panel, one-finger drag pans, two-finger pinch zooms and pans the map. A portrait screen shows "Turn your device sideways" (with "Play anyway").

### 14.2 "My cards" panel (always one click away)
- **REQ-INF-01** Shows: your hand tokens, your pool remaining (by type and strength), your discard pile, your scouts and mystic, your held region cards with text, your secret objective with live progress ("4 / 6 coastal provinces"), your clan ability and whether it's used this round.
- **REQ-INF-02** Opponent summary per seat: clan, hand size, pool size, public discard pile, scouts/mystic left, number of region cards held (not which), provinces, current visible honor estimate.

### 14.3 Codex (internal wiki)
- **REQ-WIKI-01** In-game Codex, openable any time (menu and hotkey `F1`), searchable.
- **REQ-WIKI-02** Pages: rules (step by step, with diagrams), each token type, each clan (ability, clan token, full token mix, home region, capital), each region and province, all 22 region cards, all 12 objectives, scout / mystic / first-player cards, initiative cards, scoring, glossary.
- **REQ-WIKI-03** The Codex shows card *definitions* only. It never shows hidden game state (which objective an opponent holds, which card a region holds).
- **REQ-WIKI-04** Codex content is generated from the same data files the engine uses, so rules text and behavior can't drift. Extra prose lives in `data/codex/*.md`.
- **REQ-WIKI-05** Cross-links: clicking a card, clan or province name anywhere in the UI opens its Codex page.
- **REQ-WIKI-06** Toggle "Show Codex hints" (off by default): small (i) icons on board elements.

### 14.4 Interaction and menus (M6)
- **REQ-UX-01** Esc (and a menu button) opens a game menu: Resume, New game, Settings, Codex, Exit to title. Settings hold animation speed, confirm mode, "don't show again" resets, Codex hints.
- **REQ-UX-02** Step prompts: when the human's next step starts (choose objective, place a token, play upkeep cards, pick a target, ...), a popover in the middle of the screen says what to do, with OK. After OK, the same instruction moves to a small banner at the top while the player acts.
- **REQ-UX-03** Every committing action has a confirm step that fits the action, so a click or hover alone never commits:
  - Placing a token: selecting a spot shows the token there as a preview with a confirm (checkmark) button; clicking another legal spot moves the preview; Cancel/right-click clears it.
  - A type-illegal bluff: a warning popup (OK / Cancel / "Don't show this again") appears first; after OK the placement still needs its confirm.
  - Cards, abilities and targets: preview the effect on the board, then Confirm / Cancel.
- **REQ-UX-04** The event log is a collapsible panel (like a strategy game's chat log): collapsed it shows the last 2-3 lines; expanded it scrolls the full log. State is remembered.
- **REQ-UX-05** Hovering a province shows its info panel next to the cursor (name, region, controller, flowers, defense total, special token, neighbors, region card status); touch: tap-and-hold. This replaces the fixed side box from M5.
- **REQ-UX-06** Hovering a token in your hand shows a tooltip: type, strength, where it can be placed and what it does.
- **REQ-UX-07** Round tracker (1-5) and a turn-order strip with the first-player marker and whose turn it is.

### 14.5 Cards shown as cards (M6)
- **REQ-CARD-01** Objectives, clan abilities, region cards, scout, mystic, first-player and initiative cards render as cards: frame, title, placeholder art slot, rules text, and for objectives the exact condition in mechanics ("Control 6+ coastal provinces: 4 / 6 now") with live progress.
- **REQ-CARD-02** Your objective card and your clan card can be opened at any time (one click or hotkey). The clan card says when the ability can be used and whether it is used up this round.
- **REQ-CARD-03** Each region shows a region-card marker: on the board (unclaimed), held by a player (card identity hidden from others), or played/gone. Blight regions included.
- **REQ-CARD-04** A bottom tray shows which region cards and player cards are still available for the rest of the game (public info only: unclaimed regions' markers, cards held per player as counts, cards played so far by name).

### 14.6 Art direction and visuals (M6.5 polish)
- **REQ-ART-01** Look: pixel-art sprites, icons, card frames and terrain textures in the spirit of 16-bit-era handheld tactics games (chunky outlines, limited palettes), on a crisp full-resolution board. Pixel font for headings, readable font for rules text. It must still read as a board game (board edge, tokens, cards). All art original; no assets from other games.
- **REQ-ART-02** Regions keep their region base color with a light landscape texture (forest, hills, plains, marsh, mountains). Sea has a subtle, cheap water animation.
- **REQ-ART-03** Clans are shown by a colored icon with a distinct shape per clan (readable without color). Control is shown by the clan's control token icon in the province center over the land's own color; provinces are not recolored by owner. Face-up control tokens are visibly different from face-down ones.
- **REQ-ART-04** Lasting effects overlay the province: scorched earth covers ~70% of the province with ash that is densest at the center (where the token/label sits) and fades outward, the base color still visible. Peace, shrine, harbor, battlefield and bonus tokens get their own lighter overlays or icons.
- **REQ-ART-05** Combat tokens have placeholder unit sprites per type (army = samurai, navy = ship/sailor, shinobi = ninja, raid = oni-masked raider with flames, diplomacy = envoy, blessing = shrine priest/aura, bluff = shadowed figure). Sprites live in one sheet so art can be swapped without code changes.
- **REQ-ART-06** (Nice to have) Battles play a short animation: units from each side clash, totals tick up, winner/loser animation. A captured province clearly shows the old owner's token leaving and the new one arriving.
- **REQ-ART-07** Placeholder card art and sprites are clearly marked placeholders and listed in `docs/art-todo.md` for later replacement.

### 14.7 Map, animation and UX polish (M6.5)
- **REQ-MAPUI-01** The board is a zoomable, pannable map (mouse wheel / pinch to zoom, drag / two-finger drag to pan, a "fit board" button). Zoom stays within sensible limits; hover panels and prompts stay screen-anchored.
- **REQ-MAPUI-02** Every clan name in the UI (log, panels, cards, Codex, leaderboard) is preceded by its clan icon (REQ-ART-03).
- **REQ-MAPUI-03** Every province or region name in the UI is a link: hovering it highlights the province (or all provinces of the region) on the map; clicking it pans/zooms the map to it.
- **REQ-ANIM-01** Tokens animate when placed (drop onto the spot) and when revealed (flip).
- **REQ-ANIM-02** Raid reveal: the token flips with flames, then the province burns into the scorched-earth overlay (REQ-ART-04). Diplomacy reveal: a tea-ceremony puff that settles into the peace token. Blessing: a water-drop / holy-light aura on the stack it blesses.
- **REQ-ANIM-03** Scout: an eye/lens effect reveals the token to the scouting player only. Mystic and first-player card: the target token is knocked off the board.
- **REQ-ANIM-04** Resolution plays one province at a time. Each battle shows the combined total above each side's units on the map.
- **REQ-ANIM-05** Battle scene: the clans involved appear as an animated ring (pie chart sized by strength), clash into the middle, a short generic fight (dark screen with slash effects), then the winning clan's units appear. Every scene is skippable; "skip all this round" too. Setting: show all battles / only battles I'm in (default) / skip all.
- **REQ-ANIM-06** After resolution, a summary window lists every battle (province, clans and tokens involved, totals, winner), raids, peace, and every change of province ownership. It stays until the player presses Continue.
- **REQ-THR-01** Threat warnings: during placement, each face-down enemy token that could attack one of your provinces (on its border, a navy on its coast, a shinobi or raid inside it) gets a red/yellow glow (red = province held by you with no defender placed yet, yellow = already defended). Face-down tokens may be bluffs; the UI says "possible attack".
- **REQ-THR-02** A warning indicator lists your threatened provinces; each entry has a button that pans/zooms to the threatening token(s). It only navigates; it never picks or places a token for you.
- **REQ-LB-01** Leaderboard (replaces the top-right info panel): one row per player with clan icon, provinces controlled and visible honor (public scoring: flowers, face-up tokens, regions, bonus tokens). Sorted by honor, then provinces. Your own row also shows "+N if objective met" in a muted style; opponents' objectives stay hidden.
- **REQ-TITLE-01** A title screen with the game name and New Game / Continue / Settings / Exit Game. Continue resumes the autosave (REQ-SP-04, pulled forward from M8) and is disabled when there is none. Exit Game closes the desktop build; on the web it returns to the title screen.
- **REQ-HAND-01** "My hand" shows, next to the combat tokens, every card and ability the player owns: scouts, mystic, first-player card, held region cards and the clan ability card. Each is viewable at any time. Ones not playable right now are dimmed and say when they become playable (e.g. "Upkeep, from round 2", "Start of your placement turn", "Used this round").
- **REQ-ICON-01** One icon set used everywhere text appears (tokens, cards, panels, log, Codex): honor icon next to honor values; sword icon next to combat strength/attack values; a region icon before every region name; a province icon before every province name; a capital is the province icon with a crown; clan icon before every clan name (REQ-MAPUI-02). Card texts that name a region or province use the same icons and links (REQ-MAPUI-03).
- **REQ-ICON-02** Popovers and cards that carry an honor or strength value show it prominently in the top-right corner with its icon.
- **REQ-ART-08** Each of the 11 regions has its own art (placeholder color/texture for now, listed in `docs/art-todo.md`). The province hover panel shows that region's art as a banner behind the province name.
- **REQ-ART-09** Card layout (all cards): title bar at the top with key values (honor, strength, cost/timing) in the top-right with icons; art in the top half; type line; rules text in the bottom half; region/province/clan icons inline. Classic trading-card layout as a reference only; frames and symbols are our own.

### 14.8 UX round 3 (M6.5b, from the M6.5a review)
- **REQ-TERM-01** "Honor" is the only player-facing word for victory points, including the printed values on provinces (no "flowers" anywhere in UI, Codex or card text; internal data names may follow). Province facts other than honor and defense are listed after "Attributes:" (coastal, capital, Blight, special token).
- **REQ-HOV-01** Province hover panel: the region banner shows province honor (honor icon) top-left and total defense (shield/defense icon) top-right; these are removed from the body. Body order: region, "Controlled by: <clan icon + name>" (no face-up/face-down counts), "Status: <Scorched / Peace / Shrine / ...>" when a special token is present, then Attributes.
- **REQ-HOV-02** Hovering a clan in the leaderboard or turn-order strip highlights every province it controls and every token it has on the map.
- **REQ-HOV-03** Tooltips on every icon-only element, e.g. the first-player icon says "First Player", the capital icon says "Capital".
- **REQ-CLAN-01** Each clan (leaderboard, turn strip, Codex) has "See details": public info only: scouts / mystic / first-player card still held, region cards held (count, face down), regions and provinces controlled, honor, its clan ability, its clan token, and its remaining pool by type.
- **REQ-LB-02** Leaderboard row order (left to right): clan icon + name, first-player icon (when that clan holds it), provinces controlled (province icon), regions controlled (region icon; each scores +5 honor, Blight excluded), visible honor (honor icon). Sorting stays honor, then provinces (REQ-LB-01).
- **REQ-TURN-01** "Your turn" appears as a banner across the middle of the screen when the human must act, then gets out of the way.
- **REQ-HAND-02** Hovering a playable token or card raises it slightly, as if drawing it from the hand. Clicking a card first shows its details with Use / Cancel; only after Use does target selection start (then the normal confirm, REQ-UX-03).
- **REQ-HAND-03** Each card in the hand is its own card sprite with its icon centered (two scouts show as two cards; no stacked "×2" slot).
- **REQ-HAND-04** The clan ability is shown as a distinct card to the left of the token hand. Always-on abilities are labeled "Passive": hover gives a one-line summary, click opens the full text. A usable ability glows like a playable card.
- **REQ-GLOW-01** Legal placement and target spots glow (not just a flat circle). Cards and abilities that are playable right now glow during the player's turn.
- **REQ-WIKI-07** Codex region and province pages have "Show on map" when a game is on screen (pans/zooms, highlights).
- **REQ-WIKI-08** Codex shows art wherever it applies: card art, unit sprites, region banners. Its contents/search list and Glossary show the matching icon before each entry: unit sprite for each token, clan icon for each clan, region icon for regions, province icon for provinces, and a general icon each for Objectives, Cards and Tokens. Same icon-with-word rule everywhere (REQ-ICON-01), including each token's unit sprite next to its name.
- **REQ-ANIM-07** Scout and mystic reveals build suspense: zoom to the token (or show a large token overlay), then flip it to its unit sprite and value. A bluff gets a special "It was a Bluff!" effect with the bluff figure laughing.
- **REQ-CARD-05** Region cards sit face down in slots along the board's edge, like the physical game, each slot marked with its region's icon (create icons for the neutral regions: Pilgrim Valley, Jade Isle, North and South Blight). Slot states follow REQ-CARD-03 (in slot / held / played).

### 14.10 Art, animation and Codex round 4 (M6.5d)
- **REQ-ANIM-08** A region card played by any player appears face down, flips to show the card, then the camera zooms to what it changed (provinces, tokens; or the clans' leaderboard rows for cards that only change a hand), as the scout and mystic reveals do. What a card touched comes from the engine's events, per card.
- **REQ-ART-10** Clan icons read at small size: Tiger is a paw with its two middle toes close together, Horse a horseshoe with its open side down, Spider has eight legs (four per side). The scout icon looks like a telescope.
- **REQ-ART-11** The blessing unit sprite has no stray water pixels around the face. The harbor icon has water under the anchor.
- **REQ-ART-12** Honor-bonus and defense-bonus icons carry an unmistakable plus, not an arrow.
- **REQ-ART-13** Peace uses the scorched-earth overlay rules (REQ-ART-04) with pale tea fog: thickest in the middle of the province, fading toward its edge.
- **REQ-GLOW-02** While the human places a token, every spot whose legality a special token changes shows that token's icon at the spot: struck through where it closes a spot (shrine, peace, scorched earth), beside the glow where it opens one (harbor). Hovering it says why.
- **REQ-WIKI-09** The Codex lists special tokens (peace, scorched earth, shrine, harbor, battlefield, bonuses) in their own section, apart from the combat tokens.
- **REQ-WIKI-10** Codex region and province pages show a small board map at the side with the entry lit.
- **REQ-WIKI-11** Codex card pages (region cards, objectives, other cards) show the card itself first, then only what the card doesn't show.
- **REQ-GALLERY-01** A local art gallery page collects every icon, token, unit, effect sprite, overlay, terrain, region art and card, plus each animation as a frame sheet. It is generated by one script (`scripts/gallery/build.sh`) from the shipped art and from captures of the game's own animation code, into a git-ignored folder. The capture step (`FrameCapture`) is reusable by integration tests.

### 14.9 Dev mode (M6.6)
- **REQ-DEV-01** Settings has a "Dev mode" toggle (off by default). When on, a "Dev" button in the top bar and the F9 hotkey open the Dev menu. The first dev tool needs "Use dev tools in this game" (`DevAction::Enable`); from then on the game is a dev game: flagged in its save (`dev_game`, Continue reads "Continue (dev game)"), in the top bar (DEV mark) and on the end screen. Bots wait while the Dev menu is open.
- **REQ-DEV-02** Dev actions run in the Rust engine as `Action::Dev(DevAction)`, recorded in the action list (save / replay) so a dev session replays exactly. They are never in `legal_actions`, so bots and the normal UI path never meet them; any seat may send one at any time while the game runs (not after game over); all but `Enable` are refused unless the game has the dev flag. The UI never edits state itself (REQ-ARC-05).
- **REQ-DEV-03** Toggles and tools:
  - Unlimited scouts; unlimited mystic: the player who turns it on always holds at least 1 (refilled after every action).
  - Swap another clan's placed face-down token for a non-blessing token from that clan's hand (e.g. force a bluff); the old token goes back to that hand, blessings stay.
  - Reveal all hidden info (every face-down token, hand, pool order, objective, held region card, initiative deck, unclaimed region cards): face-down tokens show on the board with a pink dev eye, the rest as a list in the Dev menu. Built from the full state for the UI only; never part of a `PlayerView`.
  - AI intent overlay: each bot's next move, its top 5 scored candidates with a reason, and notes (random rolls, thresholds). Easy and Medium score candidates; Random only explains its odds. Diplomacy reasoning follows with M6.7 (shows "none yet" until then).
  - Board editor: set province control (owner, face-down and face-up counts; a click on the map picks the province), add/remove special tokens (via the supply), give a region card to a clan or return it to its region, end the round now (placement only: resolution runs with what is placed), jump forward to a round (ends each round, passes region-card turns, returns the first offered Coiled Mind token, stops at that round's upkeep). Honor follows from control, specials, region cards and objectives, so no separate honor editor.
  - Replay export/import: the save JSON (seed, seats, every action incl. dev actions) is copied to the clipboard and saved as a file (download on the web, `user://replays/` on desktop); pasting replay text loads it as the current game. Export does not flag the game.
- **REQ-DEV-04** Dev mode can be compiled out or hidden in the public release later if wanted (one build flag); by default it stays available behind the settings toggle.
- **REQ-DEV-05** Undo (dev games): the Dev menu's History tab lists every action so far (newest first) with "Undo to here". An undo cuts the action list after that step and replays it (the engine is deterministic and bots decide from seed + view), so bot moves, dev edits and whole resolutions rewind, play continues exactly as it would have, and the autosave is the cut list. Steps before `DevAction::Enable` can't be undone, so the game stays flagged. The undo itself is not recorded. Whether undo is allowed outside dev games is decided in M8 (REQ-SP-05 reuses this mechanism).

---

## 15. Architecture

### 15.1 Stack
- Rust (stable for crates below; nightly only if the web build of the Godot extension requires it).
- Godot 4.x (pin exact version in M0) with **godot-rust (gdext)** for the extension.
- Web export: Godot HTML5 export + gdext compiled to `wasm32-unknown-emscripten`. Desktop export (macOS) used for development.
- Data: RON files in `data/`, loaded at build time via `include_str!` so web has no file I/O.

**Risk:** gdext web support needs Emscripten, a specific Rust toolchain setup, and possibly cross-origin isolation headers (COOP/COEP) for threaded builds. M0 is a spike that proves a "hello" gdext node runs in the browser before anything else is built. Fallback if it fails: engine compiled with `wasm-bindgen` and a non-Godot web UI (React), reusing all crates in §15.2.

### 15.2 Crates

```
crates/
  mockugan-core/    pure rules engine. No Godot, no I/O. serde state.
  mockugan-data/    RON content + loaders + validation.
  mockugan-ai/      Easy / Medium / Hard bots on PlayerView.
  mockugan-sim/     CLI: headless games, AI tournaments, replays.
  mockugan-godot/   gdext extension: GameSession node, signals to UI.
godot/              Godot project: scenes, UI, art, export presets.
data/               map.ron, clans.ron, tokens.ron, cards.ron, codex/*.md
```

- **REQ-ARC-01** `mockugan-core` API: `new_game(config, seed) -> GameState`, `legal_actions(state, player) -> Vec<Action>`, `apply(state, player, action) -> Result<Vec<Event>, RuleError>`, `view(state, player) -> PlayerView`.
- **REQ-ARC-02** State is a plain serializable value; every change goes through `apply`. Events are the only thing the UI animates from.
- **REQ-ARC-03** Replays: seed + action list reproduces a game exactly. Saves store this.
- **REQ-ARC-04** Multiplayer-ready: the same `apply`/`view` will run on a server in phase 2; clients will receive `PlayerView` + `Event`s filtered per player. No UI code reads `GameState` directly, only `PlayerView`.
- **REQ-ARC-05** Godot layer contains no rules logic.

### 15.3 Testing
- **REQ-TST-01** Every REQ in this spec has at least one test that names it (`test_req_bat_03_tie_goes_to_defender`).
- **REQ-TST-02** Property tests: token conservation (pool + hand + board + discard is constant per player); `apply` never panics on any legal action; legal_actions never offers an action that `apply` rejects.
- **REQ-TST-03** Golden replays: a set of seeded games whose final scores are locked.
- **REQ-TST-04** CI: `cargo test`, `cargo clippy -D warnings`, `cargo fmt --check`, data validation, a web export build.

### 15.4 Deployment
- **REQ-DEP-01** Host: GitHub Pages (proposed in M8, user confirms before the first deploy), deployed by `.github/workflows/pages.yml`. Whatever host is chosen, the README's first section says `View this game at <URL>` with the live link, and it is updated whenever the URL changes. A test or CI check fails if the README has no `View this game at https://` line once the deploy job exists.
- **REQ-DEP-02** The web build shows a loading screen while it downloads (our splash image, a progress bar and a line saying the size; Godot boot splash + `html/head_include`).
- **REQ-DEP-03** Release defaults: dev mode is off for a new player, the web export is single-threaded (no COOP/COEP needed), and the deploy builds the `release` export. A test reads the Godot project files to check this.

---

## 16. Out of scope for phase 1

Online multiplayer, hot-seat, accounts, chat, 6-player mode, custom maps, sound beyond basic effects, localization (English only, but all strings in data files).

## 17. Open questions

1. Original token mix, clan abilities and card texts were not available; all §3-§11 numbers are tuning defaults. Playtest after M4 with AI-vs-AI stats (win rate per clan should be within 10-20%).
2. Final title and setting name before public release.
3. Art direction: commission, generate, or simple vector shapes for v1 (default: simple vector shapes).
