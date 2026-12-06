//! Replays and saves: config + seed + action list reproduce a game exactly (REQ-ARC-03).

use crate::action::Action;
use crate::error::RuleError;
use crate::event::Event;
use crate::ids::PlayerId;
use crate::state::{GameConfig, GameState};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Replay {
    pub config: GameConfig,
    pub seed: u64,
    pub actions: Vec<(PlayerId, Action)>,
}

/// A replay action the engine rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayError {
    /// Index into `actions`, or `None` when the game itself could not be set up.
    pub step: Option<usize>,
    pub error: RuleError,
}

impl Replay {
    pub fn new(config: GameConfig, seed: u64) -> Self {
        Self {
            config,
            seed,
            actions: Vec::new(),
        }
    }

    /// Replays every action from a fresh game; returns the final state and all events.
    pub fn play(&self) -> Result<(GameState, Vec<Event>), ReplayError> {
        let mut state = crate::new_game(self.config.clone(), self.seed)
            .map_err(|error| ReplayError { step: None, error })?;
        let mut events = Vec::new();
        for (step, (player, action)) in self.actions.iter().enumerate() {
            let mut new =
                crate::apply(&mut state, *player, action).map_err(|error| ReplayError {
                    step: Some(step),
                    error,
                })?;
            events.append(&mut new);
        }
        Ok((state, events))
    }
}
