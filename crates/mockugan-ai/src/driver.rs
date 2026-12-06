//! Runs a whole game between bots. This is the engine side: it holds the `GameState`
//! and hands each bot only its own [`mockugan_core::view`].

use crate::Ai;
use mockugan_core::{Action, GameConfig, GameState, PlayerId, RuleError, apply, new_game, view};

/// Upper bound on actions in one game; real games take a few hundred.
pub const MAX_ACTIONS: usize = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameError {
    Setup(RuleError),
    /// A bot had no action although the engine waited on it.
    NoAction {
        player: PlayerId,
        step: usize,
    },
    /// A bot returned an action the engine rejected (a bug, REQ-AI-02).
    Rejected {
        player: PlayerId,
        action: Action,
        error: RuleError,
    },
    TooLong,
    /// One bot per seat is needed.
    WrongSeatCount,
}

/// Plays a game; `bots[i]` plays seat `i`. Calls `observe` after every applied action.
pub fn play_game(
    config: GameConfig,
    seed: u64,
    bots: &mut [Box<dyn Ai>],
    mut observe: impl FnMut(&GameState, PlayerId, &Action),
) -> Result<GameState, GameError> {
    if bots.len() != config.clans.len() {
        return Err(GameError::WrongSeatCount);
    }
    let mut state = new_game(config, seed).map_err(GameError::Setup)?;
    for step in 0..MAX_ACTIONS {
        if state.is_over() {
            return Ok(state);
        }
        let Some(player) = state.players_to_act().first().copied() else {
            return Err(GameError::NoAction {
                player: PlayerId(0),
                step,
            });
        };
        let bot = bots
            .get_mut(player.index())
            .ok_or(GameError::WrongSeatCount)?;
        let action = bot
            .decide(&view(&state, player))
            .ok_or(GameError::NoAction { player, step })?;
        apply(&mut state, player, &action).map_err(|error| GameError::Rejected {
            player,
            action: action.clone(),
            error,
        })?;
        observe(&state, player, &action);
    }
    Err(GameError::TooLong)
}
