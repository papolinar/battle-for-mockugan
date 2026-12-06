//! Pure rules engine for Battle for Mockugan. No Godot, no I/O.
//!
//! API (REQ-ARC-01): [`new_game`], [`legal_actions`], [`apply`], [`view`]. The state is
//! a plain serializable value changed only by [`apply`] (REQ-ARC-02); a game replays
//! exactly from its seed and action list (REQ-ARC-03, [`Replay`]). The UI and AIs read
//! only [`PlayerView`]s and redacted [`Event`]s (REQ-ARC-04).
//!
//! The engine never panics on any action: the web build aborts on panic.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod abilities;
pub mod action;
mod board;
mod cards;
pub mod determinize;
pub mod dev;
pub mod error;
pub mod event;
pub mod ids;
mod legality;
mod placement;
pub mod random_play;
pub mod replay;
mod resolution;
pub mod rng;
pub mod rules;
pub mod scoring;
mod setup;
pub mod state;
mod upkeep;
pub mod view;

#[cfg(test)]
mod tests;

pub use action::{AbilityUse, Action, CardTarget, Spot};
pub use determinize::{determinize, hidden_tokens, legal_actions_from_view};
pub use dev::{DevAction, DevReveal, DevState, is_dev_game, reveal_all};
pub use error::{PositionProblem, RuleError};
pub use event::{BattleForce, CardDiscardSource, Event, IllegalReason, PeekSource};
pub use ids::{PlayerId, ProvinceIx, RegionIx, StackId, TokenId};
pub use placement::is_type_legal_now;
pub use replay::Replay;
pub use rules::{Rules, rules};
pub use scoring::{GameResult, ObjectiveProgress, ScoreLine, objective_progress};
pub use setup::{MAX_PLAYERS, MIN_PLAYERS};
pub use state::{CardPlay, GameConfig, GameState, Phase, PlayedCard};
pub use view::{PlayerView, RaidSupport, SpecialSpot};

use mockugan_data::cards::PlayTiming;

/// Text shown by the M0 toolchain spike to prove the engine runs inside Godot.
pub fn engine_banner() -> String {
    format!("Mockugan engine {} (Rust)", env!("CARGO_PKG_VERSION"))
}

/// Sets up a new game (REQ-SET-01 steps 1-6); players then choose objectives.
pub fn new_game(config: GameConfig, seed: u64) -> Result<GameState, RuleError> {
    setup::new_game(rules()?, config, seed)
}

/// Every action `player` may take now. Each one is accepted by [`apply`].
pub fn legal_actions(state: &GameState, player: PlayerId) -> Vec<Action> {
    let Ok(rules) = rules() else {
        return Vec::new();
    };
    match state.phase {
        Phase::ChooseObjectives => state
            .player(player)
            .filter(|p| p.objective.is_none())
            .map(|p| {
                p.objective_options
                    .iter()
                    .cloned()
                    .map(Action::ChooseObjective)
                    .collect()
            })
            .unwrap_or_default(),
        Phase::SetupControl { turn } if turn == player => setup::setup_control_spots(state, rules)
            .into_iter()
            .map(Action::PlaceSetupControl)
            .collect(),
        Phase::ReturnToken { turn } if turn == player => {
            abilities::return_token_choices(state, player)
        }
        Phase::RegionCards { turn, .. } if turn == player => {
            upkeep::region_card_choices(state, rules, player)
        }
        Phase::Placement { turn } if turn == player => {
            placement::turn_choices(state, rules, player)
        }
        _ => Vec::new(),
    }
}

/// Applies one action. On error the state is unchanged.
pub fn apply(
    state: &mut GameState,
    player: PlayerId,
    action: &Action,
) -> Result<Vec<Event>, RuleError> {
    let rules = rules()?;
    if state.phase == Phase::GameOver {
        return Err(RuleError::GameOver);
    }
    if state.player(player).is_none() {
        return Err(RuleError::UnknownPlayer);
    }
    let mut events = Vec::new();
    if let Action::Dev(dev_action) = action {
        dev::apply(state, rules, player, dev_action, &mut events)?;
        return Ok(events);
    }
    if !state.players_to_act().contains(&player) {
        return Err(RuleError::NotYourTurn);
    }
    match (state.phase, action) {
        (Phase::Placement { .. }, action) if is_turn_start_play(action) => {
            turn_start_play(state, rules, player, action, &mut events)?;
            placement::after_turn_start_play(state, rules, player, &mut events);
        }
        (
            Phase::ReturnToken { .. },
            Action::UseClanAbility(AbilityUse::CoiledMind { returned }),
        ) => {
            upkeep::return_token(state, rules, player, *returned, &mut events)?;
        }
        (
            Phase::RegionCards { .. },
            Action::PlayRegionCard {
                card,
                target,
                sacrifice,
            },
        ) => {
            upkeep::play_region_card(
                state,
                rules,
                player,
                (card, target, *sacrifice),
                &mut events,
            )?;
        }
        (Phase::ChooseObjectives, Action::ChooseObjective(objective)) => {
            setup::choose_objective(state, player, objective, &mut events)?;
            if state.players.iter().all(|p| p.objective.is_some()) {
                setup::reveal_first_player(state, rules, &mut events);
                continue_setup(state, rules, state.first_player, &mut events);
            }
        }
        (Phase::SetupControl { .. }, Action::PlaceSetupControl(province)) => {
            setup::place_setup_control(state, rules, player, *province, &mut events)?;
            continue_setup(state, rules, state.next_seat(player), &mut events);
        }
        (Phase::RegionCards { .. }, Action::PassRegionCard) => {
            upkeep::pass_region_card(state, rules, &mut events);
        }
        (Phase::Placement { .. }, Action::PlaceToken { token, spot }) => {
            placement::place_token(state, rules, player, *token, *spot, &mut events)?;
        }
        (Phase::Placement { .. }, Action::PlaceBlessing { token, stack }) => {
            placement::place_blessing(state, rules, player, *token, *stack, &mut events)?;
        }
        _ => return Err(RuleError::WrongPhase),
    }
    record_card_play(state, player, action);
    dev::top_up(state);
    Ok(events)
}

/// Appends a successful card play to the public history (REQ-CARD-04).
fn record_card_play(state: &mut GameState, player: PlayerId, action: &Action) {
    let card = match action {
        Action::PlayRegionCard { card, .. } => PlayedCard::Region(card.clone()),
        Action::PlayScout(_) => PlayedCard::Scout,
        Action::PlayMystic(_) => PlayedCard::Mystic,
        Action::UseFirstPlayerCard(_) => PlayedCard::FirstPlayer,
        _ => return,
    };
    state.card_plays.push(CardPlay {
        round: state.round,
        player,
        card,
    });
}

/// Cards and abilities used at the start of a placement turn (REQ-PLC-02).
fn is_turn_start_play(action: &Action) -> bool {
    matches!(
        action,
        Action::PlayScout(_)
            | Action::PlayMystic(_)
            | Action::UseFirstPlayerCard(_)
            | Action::PlayRegionCard { .. }
            | Action::UseClanAbility(AbilityUse::ManyEyes(_) | AbilityUse::SwiftRotation(..))
    )
}

fn turn_start_play(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    action: &Action,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    match action {
        Action::PlayScout(stack) => cards::play_scout(state, player, *stack, events),
        Action::PlayMystic(stack) => cards::play_mystic(state, player, *stack, events),
        Action::UseFirstPlayerCard(stack) => {
            cards::use_first_player_card(state, rules, player, *stack, events)
        }
        Action::PlayRegionCard {
            card,
            target,
            sacrifice,
        } => cards::play_region_card(
            state,
            rules,
            player,
            PlayTiming::PlacementWithSacrifice,
            (card, target, *sacrifice),
            events,
        ),
        Action::UseClanAbility(ability) => {
            abilities::use_at_turn_start(state, rules, player, ability, events)
        }
        _ => Err(RuleError::WrongPhase),
    }
}

/// Hands the setup-control turn to the next seat (from `start`) with tokens left, or
/// starts round 1 once all are placed.
fn continue_setup(state: &mut GameState, rules: &Rules, start: PlayerId, events: &mut Vec<Event>) {
    let open = !setup::setup_control_spots(state, rules).is_empty();
    let next = state
        .seats_from(start)
        .into_iter()
        .find(|p| state.player(*p).is_some_and(|s| s.setup_control_left > 0));
    match next {
        Some(turn) if open => state.phase = Phase::SetupControl { turn },
        _ => {
            for player in &mut state.players {
                player.setup_control_left = 0;
            }
            upkeep::start_round(state, rules, events);
        }
    }
}

/// What `player` may see of the game.
pub fn view(state: &GameState, player: PlayerId) -> PlayerView {
    view::view(state, player)
}
