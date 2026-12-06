//! Bots for Battle for Mockugan (SPEC §13.1).
//!
//! An [`Ai`] sees only a [`PlayerView`] (REQ-AI-01): the trait has no way to reach a
//! `GameState`, and every level computes its options with
//! [`mockugan_core::legal_actions_from_view`], so it only ever returns legal actions
//! (REQ-AI-02). Randomness comes from a seed mixed with the view, so a decision depends
//! only on (game, AI seed) and is the same after a save and reload (REQ-AI-07).
//!
//! Levels: [`RandomAi`] (baseline), [`EasyAi`] (REQ-AI-03), [`MediumAi`] (REQ-AI-04).
//! [`analysis`] holds Medium's board evaluation, meant to be reused by Hard (M7).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod analysis;
pub mod driver;
mod easy;
mod medium;
mod objectives;
mod random;

pub use driver::{GameError, play_game};
pub use easy::EasyAi;
pub use medium::MediumAi;
pub use random::RandomAi;

use mockugan_core::rng::GameRng;
use mockugan_core::{Action, PlayerView};
use std::fmt;

/// Difficulty levels. Hard (ISMCTS) arrives in M7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    Random,
    Easy,
    Medium,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Random, Level::Easy, Level::Medium];
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Level::Random => "Random",
            Level::Easy => "Easy",
            Level::Medium => "Medium",
        };
        f.write_str(name)
    }
}

/// A bot. It decides from the player's view alone.
pub trait Ai {
    fn level(&self) -> Level;

    /// One of the viewer's legal actions, or `None` when they have nothing to do.
    fn decide(&mut self, view: &PlayerView) -> Option<Action>;

    /// What the bot would do now and why, for the dev intent overlay (REQ-DEV-03).
    /// Pure: it never changes what [`Ai::decide`] picks next.
    fn intent(&self, view: &PlayerView) -> Intent;
}

/// How many candidates an [`Intent`] lists.
pub const INTENT_CANDIDATES: usize = 5;

/// A bot's plan for its next decision (REQ-DEV-03).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Intent {
    /// The action [`Ai::decide`] returns for the same view.
    pub chosen: Option<Action>,
    /// Best-scored options first, at most [`INTENT_CANDIDATES`].
    pub candidates: Vec<Candidate>,
    /// Plain-words notes: random rolls, thresholds, what the level ignores.
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub action: Action,
    pub score: f64,
    pub why: String,
}

/// Sorts scored options best first and keeps the top few; unscorable (`f64::MIN`)
/// options are dropped.
pub(crate) fn top_candidates(mut scored: Vec<Candidate>) -> Vec<Candidate> {
    scored.retain(|c| c.score > f64::MIN);
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    scored.truncate(INTENT_CANDIDATES);
    scored
}

/// A bot of `level` with its own seed.
pub fn new_ai(level: Level, seed: u64) -> Box<dyn Ai> {
    match level {
        Level::Random => Box::new(RandomAi::new(seed)),
        Level::Easy => Box::new(EasyAi::new(seed)),
        Level::Medium => Box::new(MediumAi::new(seed)),
    }
}

/// An RNG for one decision: the AI seed mixed with where the game stands, so the same
/// view always gets the same choice.
pub(crate) fn decision_rng(seed: u64, view: &PlayerView) -> GameRng {
    let mut hash = splitmix(seed ^ u64::from(view.me.0));
    let mut mix = |value: u64| hash = splitmix(hash ^ value);
    mix(u64::from(view.round));
    mix(u64::from(view.next_stack));
    mix(view.stacks.len() as u64);
    mix(u64::from(view.first_player.0));
    for (token, _) in &view.hand {
        mix(u64::from(token.0));
    }
    for player in &view.players {
        mix(u64::from(player.hand_size) << 8 | u64::from(player.scouts) << 4);
        mix(u64::from(player.control_tokens));
    }
    for stack in &view.stacks {
        mix(u64::from(stack.peeked.is_some()) | u64::from(stack.id.0) << 1);
    }
    GameRng::seeded(hash)
}

fn splitmix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Uniform pick from a slice of actions, cloned.
pub(crate) fn pick(rng: &mut GameRng, actions: &[Action]) -> Option<Action> {
    rng.pick(actions).cloned()
}
