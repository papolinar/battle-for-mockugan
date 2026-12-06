//! gdext extension: the thin Godot view over the Rust crates. GDScript talks to one
//! [`GameSession`] node through JSON strings; all rules stay in Rust (REQ-ARC-05).

mod api;
mod card_play;
mod codex;
mod dev;
mod geometry;
mod model;
mod resolution;
mod session;
mod texts;

use godot::prelude::*;
use serde_json::{Value, json};

struct MockuganExtension;

#[gdextension]
unsafe impl ExtensionLibrary for MockuganExtension {}

/// A single-player game for the UI. Every method returns a JSON string; failures come
/// back as `{"error": "..."}` instead of panicking (the web build aborts on panic).
#[derive(GodotClass)]
#[class(base = Node)]
struct GameSession {
    base: Base<Node>,
    game: Option<api::Game>,
}

#[godot_api]
impl INode for GameSession {
    // Hand-written init: the derived one trips clippy::redundant_field_names in gdext 0.5.5.
    fn init(base: Base<Node>) -> Self {
        Self { base, game: None }
    }
}

fn to_gstring(value: &Value) -> GString {
    GString::from(value.to_string().as_str())
}

#[godot_api]
impl GameSession {
    #[func]
    fn engine_banner(&self) -> GString {
        GString::from(mockugan_core::engine_banner().as_str())
    }

    /// Static map geometry and province data.
    #[func]
    fn board_json(&self) -> GString {
        to_gstring(&api::static_board())
    }

    /// Clans for the new-game screen.
    #[func]
    fn clans_json(&self) -> GString {
        to_gstring(&api::static_clans())
    }

    /// Every Codex page (static: built from the content data only, REQ-WIKI-03).
    #[func]
    fn codex_json(&self) -> GString {
        to_gstring(&api::codex_json())
    }

    /// `text` with card, clan, province and token names turned into Codex links.
    #[func]
    fn linkify(&self, text: GString) -> GString {
        GString::from(api::linkify(&text.to_string()).as_str())
    }

    /// Starts a game from the new-game form (see `api::parse_setup`).
    #[func]
    fn start(&mut self, setup_json: GString) -> GString {
        match api::Game::start(&setup_json.to_string()) {
            Ok(game) => {
                self.game = Some(game);
                self.snapshot()
            }
            Err(message) => to_gstring(&json!({ "error": message })),
        }
    }

    /// The game so far as save JSON (REQ-SP-04); GDScript writes it to user://.
    #[func]
    fn save_json(&mut self) -> GString {
        self.with_game(|game| game.save_json())
    }

    /// Resumes a saved game; returns a snapshot with the rebuilt `log`, or an error.
    #[func]
    fn load(&mut self, save_json: GString) -> GString {
        match api::Game::load(&save_json.to_string()) {
            Ok((game, snapshot)) => {
                self.game = Some(game);
                to_gstring(&snapshot)
            }
            Err(message) => to_gstring(&json!({ "error": message })),
        }
    }

    /// The human's view, choices and who acts next.
    #[func]
    fn snapshot(&mut self) -> GString {
        self.with_game(api::Game::snapshot)
    }

    /// Applies the human's action by index from the last choices.
    #[func]
    fn act(&mut self, index: i64) -> GString {
        self.with_game(|game| game.act(index))
    }

    /// Runs a dev action (JSON form of `DevAction`) for the human seat (REQ-DEV-02).
    #[func]
    fn dev(&mut self, action_json: GString) -> GString {
        self.with_game(|game| game.dev(&action_json.to_string()))
    }

    /// Reveal-all board overlay on/off (dev games only); returns a snapshot.
    #[func]
    fn set_reveal_all(&mut self, on: bool) -> GString {
        self.with_game(|game| game.set_reveal_all(on))
    }

    /// Dev panel data: hidden info, bot intents, editor lists (REQ-DEV-03).
    #[func]
    fn dev_overlay(&mut self) -> GString {
        self.with_game(|game| game.dev_overlay())
    }

    /// Dev history list with the undo floor (REQ-DEV-05).
    #[func]
    fn history_json(&mut self) -> GString {
        self.with_game(|game| game.history())
    }

    /// Dev undo to just after action `step` (REQ-DEV-05); a load snapshot or an error.
    #[func]
    fn undo_to(&mut self, step: i64) -> GString {
        self.with_game(|game| game.undo_to(step).unwrap_or_else(|e| json!({ "error": e })))
    }

    /// Player undo (REQ-SP-05): takes back the human's latest placement; a load
    /// snapshot or an error.
    #[func]
    fn undo_last(&mut self) -> GString {
        self.with_game(|game| game.undo_last().unwrap_or_else(|e| json!({ "error": e })))
    }

    /// The game as a manual save slot (REQ-SP-04); GDScript writes it to user://.
    #[func]
    fn slot_json(&mut self, saved_at: GString) -> GString {
        self.with_game(|game| game.slot_json(&saved_at.to_string()))
    }

    /// Runs one bot action (call once per frame or slower so the UI never freezes).
    #[func]
    fn step(&mut self) -> GString {
        self.with_game(api::Game::step)
    }
}

impl GameSession {
    fn with_game(&mut self, f: impl FnOnce(&mut api::Game) -> Value) -> GString {
        match self.game.as_mut() {
            Some(game) => to_gstring(&f(game)),
            None => to_gstring(&json!({ "error": "no game started" })),
        }
    }
}
