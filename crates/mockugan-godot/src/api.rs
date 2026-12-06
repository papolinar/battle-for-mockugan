//! JSON boundary between the Godot node and the session, kept free of Godot types so
//! it is unit-tested with plain `cargo test`.

use crate::card_play;
use crate::codex::Codex;
use crate::geometry::board_geometry;
use crate::model::{Narrator, board_json, choices_json, clans_json, view_json};
use crate::resolution;
use crate::session::{Actor, SaveFile, SeatSetup, Session, SessionSetup, parse_level, parse_seed};
use mockugan_core::{DevAction, Event, Rules};
use mockugan_data::ids::Clan;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub struct Game {
    rules: &'static Rules,
    session: Session,
    narrator: Narrator,
    /// Leaderboard at the last snapshot: the "before" of the next resolution summary.
    standings: Value,
    /// Dev reveal-all overlay on the board (REQ-DEV-03). A view setting, not recorded.
    reveal_all: bool,
}

/// Marks a manual save slot file (a save wrapped with its list summary).
const SLOT_KIND: &str = "mockugan-slot";

fn error(message: impl Into<String>) -> Value {
    json!({ "error": message.into() })
}

pub fn rules() -> Result<&'static Rules, String> {
    mockugan_core::rules().map_err(|e| e.to_string())
}

pub fn static_board() -> Value {
    match rules() {
        Ok(rules) => board_json(rules, &board_geometry(rules)),
        Err(message) => error(message),
    }
}

pub fn static_clans() -> Value {
    match rules() {
        Ok(rules) => clans_json(rules),
        Err(message) => error(message),
    }
}

static CODEX: LazyLock<Option<Codex>> = LazyLock::new(|| rules().ok().map(Codex::build));

pub fn codex_json() -> Value {
    CODEX
        .as_ref()
        .map_or_else(|| error("rules failed to load"), Codex::to_json)
}

pub fn linkify(text: &str) -> String {
    CODEX
        .as_ref()
        .map_or_else(|| text.to_string(), |codex| codex.linkify(text))
}

fn parse_clan(text: &str) -> Result<Option<Clan>, String> {
    if text.is_empty() || text.eq_ignore_ascii_case("random") {
        return Ok(None);
    }
    Clan::ALL
        .into_iter()
        .find(|c| c.to_string().eq_ignore_ascii_case(text))
        .map(Some)
        .ok_or_else(|| format!("unknown clan {text}"))
}

/// Reads the new-game form: `{"seats": [{"clan", "level"}], "seed", "fallback_seed"}`.
pub fn parse_setup(text: &str) -> Result<SessionSetup, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let seats = value["seats"]
        .as_array()
        .ok_or("seats missing")?
        .iter()
        .map(|seat| {
            Ok(SeatSetup {
                clan: parse_clan(seat["clan"].as_str().unwrap_or_default())?,
                level: parse_level(seat["level"].as_str().unwrap_or_default())?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let seed = parse_seed(value["seed"].as_str().unwrap_or_default())
        .or_else(|| value["fallback_seed"].as_u64())
        .unwrap_or(1);
    Ok(SessionSetup { seats, seed })
}

impl Game {
    pub fn start(setup_json: &str) -> Result<Self, String> {
        let rules = rules()?;
        let session = Session::new(&parse_setup(setup_json)?)?;
        let view = session.view();
        let narrator = Narrator::new(rules, &view);
        Ok(Self {
            rules,
            session,
            narrator,
            standings: resolution::standings(&view),
            reveal_all: false,
        })
    }

    /// The autosave (REQ-SP-04) as JSON text.
    pub fn save_json(&self) -> Value {
        match serde_json::to_value(self.session.save()) {
            Ok(save) => save,
            Err(e) => error(e.to_string()),
        }
    }

    /// Resumes a saved game. The snapshot gets a `log` of every line so far, rebuilt
    /// from the replayed events, and `summaries`: every round's resolution summary, so
    /// the log can reopen them and a game saved mid-resolution can show its last one
    /// again (REQ-ANIM-06).
    pub fn load(save_json: &str) -> Result<(Self, Value), String> {
        let rules = rules()?;
        let mut value: Value =
            serde_json::from_str(save_json).map_err(|e| format!("save file unreadable: {e}"))?;
        if value["kind"] == SLOT_KIND {
            value = value["save"].take();
        }
        let save: SaveFile =
            serde_json::from_value(value).map_err(|e| format!("save file unreadable: {e}"))?;
        let mut narrator: Option<Narrator> = None;
        let mut log: Vec<Value> = Vec::new();
        let mut summaries: Vec<Value> = Vec::new();
        let mut before = Value::Array(Vec::new());
        let session = Session::restore_with(&save, |session, events| {
            let view = session.view();
            let narrator = narrator.get_or_insert_with(|| Narrator::new(rules, &view));
            let after = resolution::standings(&view);
            for record in Self::records_for(narrator, &events, &before, &after) {
                if record["kind"] == "resolution" {
                    summaries.push(record["summary"].clone());
                    for beat in record["beats"].as_array().into_iter().flatten() {
                        log.extend(beat["log"].as_array().cloned().unwrap_or_default());
                    }
                } else if record["text"].as_str().is_some_and(|t| !t.is_empty()) {
                    log.push(record["text"].clone());
                }
            }
            before = after;
        })?;
        let view = session.view();
        let mut game = Self {
            rules,
            narrator: narrator.unwrap_or_else(|| Narrator::new(rules, &view)),
            standings: resolution::standings(&view),
            session,
            reveal_all: false,
        };
        let mut snapshot = game.snapshot();
        if let Value::Object(map) = &mut snapshot {
            map.insert("log".into(), json!(log));
            map.insert("summaries".into(), json!(summaries));
        }
        Ok((game, snapshot))
    }

    /// The human's view, choices, and who acts next.
    pub fn snapshot(&mut self) -> Value {
        let view = self.session.view();
        self.narrator.remember(&view);
        self.standings = resolution::standings(&view);
        let (actor, bot) = match self.session.actor() {
            Actor::Human => ("human", -1),
            Actor::Bot(p) => ("bot", i32::from(p.0)),
            Actor::Nobody => ("none", -1),
        };
        let mut snapshot = json!({
            "actor": actor,
            "bot": bot,
            "view": view_json(&self.session, &self.narrator, self.rules),
            "choices": choices_json(&self.session, &self.narrator, self.rules),
            "undo": {
                "allowed": self.session.undo_step().is_some(),
                "used": self.session.undos(),
            },
        });
        if self.reveal_all {
            crate::dev::reveal_on_board(&mut snapshot, &self.session);
        }
        snapshot
    }

    /// Runs a dev action given as its JSON form, e.g. `"Enable"` or
    /// `{"JumpToRound": 3}` (REQ-DEV-02).
    pub fn dev(&mut self, action_json: &str) -> Value {
        let action: DevAction = match serde_json::from_str(action_json) {
            Ok(action) => action,
            Err(e) => return error(format!("bad dev action: {e}")),
        };
        let jump = matches!(action, DevAction::JumpToRound(_));
        match self.session.play_dev(action) {
            Ok(events) if jump => self.with_log_only(&events),
            Ok(events) => self.with_events(&events),
            Err(message) => error(message),
        }
    }

    /// Turns the reveal-all board overlay on or off; returns a fresh snapshot.
    pub fn set_reveal_all(&mut self, on: bool) -> Value {
        self.reveal_all = on && self.session.is_dev_game();
        self.snapshot()
    }

    /// The dev history list (REQ-DEV-05): one line per action, and the first step an
    /// undo may go back to.
    pub fn history(&self) -> Value {
        let Some(floor) = self.session.undo_floor() else {
            return json!({ "floor": -1, "steps": [] });
        };
        let steps: Vec<Value> = self
            .session
            .history()
            .iter()
            .enumerate()
            .map(|(i, (player, action))| {
                json!({
                    "step": i + 1,
                    "player": player.0,
                    "who": self.narrator.player(*player),
                    "text": self.narrator.action_text(action, &[]),
                })
            })
            .collect();
        json!({ "floor": floor, "steps": steps })
    }

    /// Rewinds to just after action `step` by replaying the cut action list
    /// (REQ-DEV-05). Returns a load snapshot (with the rebuilt log), or an error and
    /// the game unchanged.
    pub fn undo_to(&mut self, step: i64) -> Result<Value, String> {
        let step = usize::try_from(step).map_err(|_| "negative step".to_string())?;
        let save = self.session.save_until(step)?;
        let text = serde_json::to_string(&save).map_err(|e| e.to_string())?;
        let (game, snapshot) = Self::load(&text)?;
        *self = game;
        Ok(snapshot)
    }

    /// Takes back the human's latest placement-phase action (REQ-SP-05), bot moves
    /// after it included, by replaying the cut action list like a dev undo
    /// (REQ-DEV-05). Returns a load snapshot, or an error and the game unchanged.
    pub fn undo_last(&mut self) -> Result<Value, String> {
        let save = self.session.save_undone()?;
        let text = serde_json::to_string(&save).map_err(|e| e.to_string())?;
        let (game, snapshot) = Self::load(&text)?;
        *self = game;
        Ok(snapshot)
    }

    /// A manual save slot (REQ-SP-04): the save plus what the slot list shows, so the
    /// list needs no replay. `saved_at` is the time text from the UI. [`Self::load`]
    /// takes a slot as well as a bare save.
    pub fn slot_json(&self, saved_at: &str) -> Value {
        let view = self.session.view();
        let players: Vec<String> = view
            .players
            .iter()
            .map(|p| match self.session.level(p.id) {
                None => format!("{} (you)", p.clan),
                Some(level) => format!("{} ({level})", p.clan),
            })
            .collect();
        let save = self.save_json();
        json!({
            "kind": SLOT_KIND,
            "saved_at": saved_at,
            "round": view.round,
            "players": players,
            "over": matches!(view.phase, mockugan_core::Phase::GameOver),
            "dev_game": save["dev_game"],
            "undos": save["undos"],
            "save": save,
        })
    }

    /// Dev panel data: hidden info, bot intents, editor lists (REQ-DEV-03).
    pub fn dev_overlay(&self) -> Value {
        crate::dev::overlay_json(&self.session, &self.narrator, self.rules)
    }

    /// Event records for the UI. A round's resolution (reveal to round end) becomes a
    /// single `resolution` record of per-province beats (REQ-ANIM-04) whose summary
    /// compares the standings `before` and `after` (REQ-ANIM-06).
    fn records_for(
        narrator: &mut Narrator,
        events: &[Event],
        before: &Value,
        after: &Value,
    ) -> Vec<Value> {
        let Some((start, end)) = resolution::window(events) else {
            return Self::plain_records(narrator, events);
        };
        let mut records = Self::plain_records(narrator, &events[..start]);
        let mut record = resolution::record(narrator, &events[start..=end]);
        resolution::add_standings(&mut record, before, after);
        records.push(record);
        records.extend(Self::plain_records(narrator, &events[end + 1..]));
        records
    }

    /// One record per event; card plays also say what they touched (REQ-ANIM-08).
    fn plain_records(narrator: &mut Narrator, events: &[Event]) -> Vec<Value> {
        let mut records: Vec<Value> = events.iter().map(|e| narrator.event_json(e)).collect();
        card_play::add_focus(&mut records, events);
        records
    }

    fn with_events(&mut self, events: &[Event]) -> Value {
        let after = resolution::standings(&self.session.view());
        let records = Self::records_for(&mut self.narrator, events, &self.standings, &after);
        let mut snapshot = self.snapshot();
        if let Value::Object(map) = &mut snapshot {
            map.insert("events".into(), json!(records));
        }
        snapshot
    }

    /// Events as plain log lines, nothing to animate: a dev jump runs several rounds
    /// at once.
    fn with_log_only(&mut self, events: &[Event]) -> Value {
        let records: Vec<Value> = events
            .iter()
            .map(|e| json!({ "kind": "log", "text": self.narrator.describe(e) }))
            .collect();
        let mut snapshot = self.snapshot();
        if let Value::Object(map) = &mut snapshot {
            map.insert("events".into(), json!(records));
        }
        snapshot
    }

    /// Applies the human's choice by index.
    pub fn act(&mut self, index: i64) -> Value {
        let Ok(index) = usize::try_from(index) else {
            return error("negative action index");
        };
        match self.session.play_human(index) {
            Ok(events) => self.with_events(&events),
            Err(message) => error(message),
        }
    }

    /// One bot action, or `{"idle": true}` when no bot is due.
    pub fn step(&mut self) -> Value {
        match self.session.step_bot() {
            Ok(Some((_, events))) => self.with_events(&events),
            Ok(None) => json!({ "idle": true }),
            Err(message) => error(message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETUP: &str = r#"{"seats":[{"clan":"Tiger","level":""},{"clan":"","level":"Easy"},{"clan":"random","level":"Medium"}],"seed":"","fallback_seed":99}"#;

    #[test]
    fn test_req_sp_04_save_json_resumes_with_log() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        for _ in 0..40 {
            let snapshot = game.snapshot();
            match snapshot["actor"].as_str() {
                Some("human") => {
                    let first = snapshot["choices"]["objectives"][0]["action"]
                        .as_i64()
                        .or_else(|| snapshot["choices"]["provinces"][0]["action"].as_i64())
                        .unwrap_or(0);
                    game.act(first);
                }
                Some("bot") => {
                    game.step();
                }
                _ => break,
            }
        }
        let text = game.save_json().to_string();
        assert!(text.contains("\"version\":1"));
        let (mut loaded, snapshot) = Game::load(&text).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(
            snapshot["log"]
                .as_array()
                .is_some_and(|log| !log.is_empty())
        );
        assert_eq!(loaded.snapshot()["view"], game.snapshot()["view"]);
        assert!(Game::load("{}").is_err());
    }

    #[test]
    fn test_req_sp_01_setup_json_round_trip() {
        let setup = parse_setup(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(setup.seed, 99);
        assert_eq!(setup.seats[0].clan, Some(Clan::Tiger));
        assert_eq!(setup.seats[1].level, Some(mockugan_ai::Level::Easy));
        assert!(parse_setup(r#"{"seats":[{"clan":"Dragon"}]}"#).is_err());
    }

    /// The JSON loop the UI runs: snapshot, then act or step until game over.
    #[test]
    fn test_req_arc_05_json_loop_plays_a_full_game() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        for _ in 0..5_000 {
            let snapshot = game.snapshot();
            let next = match snapshot["actor"].as_str() {
                Some("human") => {
                    let first = snapshot["choices"]["objectives"][0]["action"]
                        .as_i64()
                        .or_else(|| snapshot["choices"]["provinces"][0]["action"].as_i64())
                        .or_else(|| snapshot["choices"]["pass"].as_i64().filter(|i| *i >= 0))
                        .unwrap_or(0);
                    game.act(first)
                }
                Some("bot") => game.step(),
                _ => break,
            };
            assert!(next.get("error").is_none(), "{next}");
        }
        let snapshot = game.snapshot();
        assert_eq!(snapshot["actor"], "none");
        assert!(snapshot["view"]["result"]["winners"].is_array());
    }

    /// Every card played in a game arrives as one record with the card and a focus.
    #[test]
    fn test_req_anim_08_played_cards_carry_the_card_and_a_focus() {
        let mut played = Vec::new();
        for seed in 1..=3 {
            let setup = SETUP.replace("\"fallback_seed\":99", &format!("\"fallback_seed\":{seed}"));
            let mut game = Game::start(&setup).unwrap_or_else(|e| unreachable!("{e}"));
            for _ in 0..5_000 {
                let snapshot = game.snapshot();
                let next = match snapshot["actor"].as_str() {
                    Some("human") => game.act(0),
                    Some("bot") => game.step(),
                    _ => break,
                };
                let records = next["events"].as_array().cloned().unwrap_or_default();
                played.extend(records.into_iter().filter(|r| r["kind"] == "card_played"));
            }
        }
        assert!(
            !played.is_empty(),
            "no region card was played in three games"
        );
        for record in &played {
            assert!(record["card"]["name"].is_string(), "{record}");
            let focus = &record["focus"];
            let touched = ["provinces", "stacks", "seats"]
                .iter()
                .any(|k| focus[k].as_array().is_some_and(|a| !a.is_empty()));
            assert!(touched, "{record}");
        }
    }

    /// Plays the JSON loop until `stop` says so or the game ends.
    fn run_until(game: &mut Game, stop: impl Fn(&Value) -> bool) {
        for _ in 0..5_000 {
            let snapshot = game.snapshot();
            if stop(&snapshot) {
                return;
            }
            match snapshot["actor"].as_str() {
                Some("human") => game.act(0),
                Some("bot") => game.step(),
                _ => return,
            };
        }
    }

    fn placing(snapshot: &Value) -> bool {
        snapshot["view"]["phase"] == "Placement"
            && snapshot["view"]["stacks"]
                .as_array()
                .is_some_and(|s| s.iter().any(|x| x["mine"] == false))
    }

    #[test]
    fn test_req_dev_01_save_and_view_flag_dev_games() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(game.save_json()["dev_game"], false);
        assert_eq!(game.snapshot()["view"]["dev_game"], false);
        let refused = game.dev(r#"{"SetUnlimited":{"scouts":true,"mystics":true}}"#);
        assert!(refused["error"].is_string(), "{refused}");
        let after = game.dev(r#""Enable""#);
        assert!(after.get("error").is_none(), "{after}");
        assert_eq!(after["view"]["dev_game"], true);
        assert_eq!(game.save_json()["dev_game"], true);
        assert!(game.dev("not json")["error"].is_string());
    }

    #[test]
    fn test_req_dev_03_overlay_reveal_and_intents() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(game.dev_overlay(), json!({ "dev_game": false }));
        assert!(
            game.set_reveal_all(true)["view"]["stacks"]
                .as_array()
                .is_some_and(|s| s.iter().all(|x| x.get("dev_revealed").is_none()))
        );
        game.dev(r#""Enable""#);
        run_until(&mut game, placing);
        let overlay = game.dev_overlay();
        assert_eq!(
            overlay["reveal"]["players"].as_array().map(Vec::len),
            Some(3)
        );
        assert_eq!(overlay["intents"].as_array().map(Vec::len), Some(2));
        assert!(overlay["regions"].as_array().is_some_and(|r| !r.is_empty()));
        assert_eq!(overlay["specials"].as_array().map(Vec::len), Some(7));
        let hidden = |s: &Value| {
            s["view"]["stacks"].as_array().map_or(0, |a| {
                a.iter()
                    .filter(|x| x["mine"] == false && x["peeked"] == "")
                    .count()
            })
        };
        assert!(hidden(&game.set_reveal_all(false)) > 0);
        let revealed = game.set_reveal_all(true);
        assert_eq!(hidden(&revealed), 0, "{}", revealed["view"]["stacks"]);
        assert!(
            revealed["view"]["stacks"]
                .as_array()
                .is_some_and(|s| s.iter().any(|x| x["dev_revealed"] == true))
        );
    }

    #[test]
    fn test_req_dev_03_replay_text_round_trip() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        game.dev(r#""Enable""#);
        run_until(&mut game, placing);
        let edits = [
            r#"{"SetSpecial":{"province":0,"special":"Shrine"}}"#,
            r#"{"SetControl":{"province":1,"control":{"player":2,"face_down":1,"face_up":2}}}"#,
            r#"{"SetUnlimited":{"scouts":true,"mystics":false}}"#,
            r#""EndRound""#,
        ];
        for edit in edits {
            let result = game.dev(edit);
            assert!(result.get("error").is_none(), "{edit}: {result}");
        }
        let text = game.save_json().to_string();
        assert!(text.contains("\"Dev\""));
        let (mut loaded, snapshot) = Game::load(&text).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(snapshot["log"].as_array().is_some_and(|log| {
            log.iter()
                .any(|l| l.as_str().is_some_and(|t| t.starts_with("[Dev]")))
        }));
        assert_eq!(loaded.snapshot()["view"], game.snapshot()["view"]);
        assert_eq!(loaded.dev_overlay(), game.dev_overlay());
    }

    /// Undo goes back to any step after dev mode was turned on: bot moves, dev edits
    /// and a whole resolution rewind, and the save matches the rewound game.
    #[test]
    fn test_req_dev_05_undo_to_any_earlier_step() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(game.undo_to(0).is_err(), "no undo outside a dev game");
        game.dev(r#""Enable""#);
        let floor = game.history()["floor"].as_u64().unwrap_or_default() as usize;
        let mut marks: Vec<(usize, Value, Value)> = Vec::new();
        let mut mark = |game: &mut Game| {
            let steps = game.history()["steps"].as_array().map_or(0, Vec::len);
            marks.push((steps, game.snapshot()["view"].clone(), game.save_json()));
        };
        mark(&mut game);
        run_until(&mut game, placing);
        mark(&mut game);
        game.dev(r#"{"SetSpecial":{"province":2,"special":"Peace"}}"#);
        mark(&mut game);
        game.dev(r#""EndRound""#);
        mark(&mut game);
        run_until(&mut game, |s| s["view"]["round"] == 3);
        let last = game.history()["steps"].as_array().map_or(0, Vec::len);
        for (step, view, save) in marks.iter().rev() {
            let snapshot = game
                .undo_to(*step as i64)
                .unwrap_or_else(|e| unreachable!("{e}"));
            assert_eq!(&snapshot["view"], view, "step {step}");
            assert_eq!(&game.save_json(), save, "save after undo to {step}");
            assert!(snapshot["log"].is_array());
        }
        assert!(last > marks[marks.len() - 1].0);
        assert!(
            game.undo_to(floor as i64 - 1).is_err(),
            "can't undo past Enable"
        );
        assert_eq!(game.save_json()["dev_game"], true);
        // Play continues the same way after an undo: bots decide from seed + view.
        run_until(&mut game, |s| s["view"]["round"] == 2);
        let again = game.snapshot()["view"].clone();
        let back = marks[1].0 as i64;
        game.undo_to(back).unwrap_or_else(|e| unreachable!("{e}"));
        run_until(&mut game, |s| s["view"]["round"] == 2);
        assert_eq!(game.snapshot()["view"], again);
    }

    #[test]
    fn test_req_sp_04_slot_wraps_save_and_loads() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        run_until(&mut game, placing);
        let slot = game.slot_json("2026-12-06 10:00");
        assert_eq!(slot["kind"], SLOT_KIND);
        assert_eq!(slot["saved_at"], "2026-12-06 10:00");
        assert_eq!(slot["round"], 1);
        assert_eq!(slot["players"][0], "Tiger (you)");
        assert_eq!(
            slot["players"][1].as_str().map(|p| p.ends_with("(Easy)")),
            Some(true)
        );
        assert_eq!(slot["dev_game"], false);
        assert_eq!(slot["undos"], 0);
        assert_eq!(slot["save"], game.save_json());
        let (mut loaded, _) = Game::load(&slot.to_string()).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(loaded.snapshot()["view"], game.snapshot()["view"]);
    }

    #[test]
    fn test_req_sp_05_undo_last_reloads_and_marks_the_game() {
        const EASY: &str = r#"{"seats":[{"clan":"Tiger","level":""},{"clan":"","level":"Easy"},{"clan":"","level":"Easy"}],"seed":"","fallback_seed":5}"#;
        let mut game = Game::start(EASY).unwrap_or_else(|e| unreachable!("{e}"));
        run_until(&mut game, |s| {
            s["view"]["phase"] == "Placement" && s["actor"] == "human"
        });
        let before = game.snapshot();
        assert_eq!(before["undo"]["allowed"], false);
        game.act(0);
        assert_eq!(game.snapshot()["undo"]["allowed"], true);
        let undone = game.undo_last().unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(undone["view"], before["view"]);
        assert_eq!(undone["undo"]["used"], 1);
        assert!(undone["log"].is_array());
        assert_eq!(game.save_json()["undos"], 1);
        assert_eq!(game.slot_json("")["undos"], 1);
    }
}
