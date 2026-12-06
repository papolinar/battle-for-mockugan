//! Random legal play for tests and the headless sim. Not an AI: it reads the full state
//! through the public API only to pick among [`crate::legal_actions`].

use crate::action::Action;
use crate::error::RuleError;
use crate::event::Event;
use crate::ids::PlayerId;
use crate::is_type_legal_now;
use crate::replay::Replay;
use crate::rng::GameRng;
use crate::state::{GameConfig, GameState};

/// Upper bound on actions in one game; a real game takes a few hundred.
pub const MAX_ACTIONS: usize = 5_000;

/// Chance (percent) of playing a card or ability when one is on offer, so random games
/// exercise them; they are a handful among hundreds of placements.
const CARD_PERCENT: usize = 30;

/// Card plays and clan abilities, as opposed to placements and passes.
pub fn is_card_or_ability(action: &Action) -> bool {
    matches!(
        action,
        Action::PlayRegionCard { .. }
            | Action::PlayScout(_)
            | Action::PlayMystic(_)
            | Action::UseFirstPlayerCard(_)
            | Action::UseClanAbility(_)
    )
}

/// Picks a random legal action. Plays an offered card or ability `CARD_PERCENT` of the
/// time. With probability `bluff_percent`/100 it may pick a deliberate type-illegal
/// placement; otherwise it prefers type-legal ones.
pub fn random_action(
    state: &GameState,
    player: PlayerId,
    rng: &mut GameRng,
    bluff_percent: usize,
) -> Option<Action> {
    let actions = crate::legal_actions(state, player);
    let cards: Vec<&Action> = actions.iter().filter(|a| is_card_or_ability(a)).collect();
    if rng.below(100) < CARD_PERCENT
        && let Some(action) = rng.pick(&cards)
    {
        return Some((*action).clone());
    }
    if rng.below(100) >= bluff_percent {
        let honest: Vec<&Action> = actions
            .iter()
            .filter(|a| is_type_legal_now(state, player, a))
            .collect();
        if let Some(action) = rng.pick(&honest) {
            return Some((*action).clone());
        }
    }
    rng.pick(&actions).cloned()
}

/// Why a random game stopped early.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RandomGameError {
    Setup(RuleError),
    /// Nobody could act before the game ended.
    Stuck {
        step: usize,
    },
    Rejected {
        step: usize,
        error: RuleError,
    },
    TooLong,
}

/// A finished random game: final state, its replay and every event.
#[derive(Debug, Clone)]
pub struct RandomGame {
    pub state: GameState,
    pub replay: Replay,
    pub events: Vec<Event>,
}

/// Plays a whole game with random legal actions. `policy_seed` drives the choices,
/// `seed` the game.
pub fn play_random_game(
    config: GameConfig,
    seed: u64,
    policy_seed: u64,
    bluff_percent: usize,
) -> Result<RandomGame, RandomGameError> {
    let mut state = crate::new_game(config.clone(), seed).map_err(RandomGameError::Setup)?;
    let mut replay = Replay::new(config, seed);
    let mut rng = GameRng::seeded(policy_seed);
    let mut events = Vec::new();
    for step in 0..MAX_ACTIONS {
        if state.is_over() {
            return Ok(RandomGame {
                state,
                replay,
                events,
            });
        }
        let Some(player) = state.players_to_act().first().copied() else {
            return Err(RandomGameError::Stuck { step });
        };
        let Some(action) = random_action(&state, player, &mut rng, bluff_percent) else {
            return Err(RandomGameError::Stuck { step });
        };
        let mut new = crate::apply(&mut state, player, &action)
            .map_err(|error| RandomGameError::Rejected { step, error })?;
        events.append(&mut new);
        replay.actions.push((player, action));
    }
    Err(RandomGameError::TooLong)
}
