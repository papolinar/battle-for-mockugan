//! Clan abilities with a choice (SPEC §4): Coiled Mind (Serpent), Many Eyes (Spider)
//! and Swift Rotation (Horse). The others act inside resolution: Stone Patience,
//! Courtly Grace, Feint and Ash Sight (see `resolution.rs`).
//!
//! Each clan has one ability, so the first-player-first order of REQ-CLN-03 only matters
//! between windows, and every window already runs in turn order.

use crate::action::{AbilityUse, Action};
use crate::cards;
use crate::error::RuleError;
use crate::event::{Event, PeekSource};
use crate::ids::{PlayerId, StackId, TokenId};
use crate::rules::Rules;
use crate::state::GameState;
use mockugan_data::clans::AbilityId;
use mockugan_data::tokens::CombatTokenKind;

/// Whether `player`'s clan has `ability`.
pub(crate) fn has_ability(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    ability: AbilityId,
) -> bool {
    state
        .clan(player)
        .and_then(|clan| rules.clan(clan))
        .is_some_and(|c| c.ability == ability)
}

/// A once-per-round ability `player` may still use.
fn available(state: &GameState, rules: &Rules, player: PlayerId, ability: AbilityId) -> bool {
    has_ability(state, rules, player, ability)
        && state.player(player).is_some_and(|p| !p.ability_used)
}

fn mark_used(state: &mut GameState, player: PlayerId) {
    if let Some(me) = state.player_mut(player) {
        me.ability_used = true;
    }
}

// --- Coiled Mind -------------------------------------------------------------------

/// Upkeep draw: the Serpent player draws one extra token and must then return one
/// (returning the new token is the same as not using it). Returns the player who now
/// decides, if any.
pub(crate) fn coiled_mind_draw(
    state: &mut GameState,
    rules: &Rules,
    events: &mut Vec<Event>,
) -> Option<PlayerId> {
    let serpent = state
        .seats_from(state.first_player)
        .into_iter()
        .find(|p| available(state, rules, *p, AbilityId::CoiledMind))?;
    let token = state.player_mut(serpent)?.pool.pop()?;
    let face = state.face(token);
    if let Some(me) = state.player_mut(serpent) {
        me.hand.push(token);
        me.ability_used = true;
    }
    events.push(Event::ExtraTokenDrawn {
        player: serpent,
        token: face.map(|f| (token, f)),
    });
    Some(serpent)
}

/// Hand tokens the Serpent may return. The bluff never enters the pool (REQ-CMP-02).
fn returnable(state: &GameState, player: PlayerId) -> Vec<TokenId> {
    state
        .player(player)
        .map(|p| {
            p.hand
                .iter()
                .copied()
                .filter(|t| {
                    state
                        .face(*t)
                        .is_some_and(|f| f.kind != CombatTokenKind::Bluff)
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn return_token_choices(state: &GameState, player: PlayerId) -> Vec<Action> {
    returnable(state, player)
        .into_iter()
        .map(|returned| Action::UseClanAbility(AbilityUse::CoiledMind { returned }))
        .collect()
}

/// Puts the chosen token face-down back into the pool and reshuffles it.
pub(crate) fn return_token(
    state: &mut GameState,
    player: PlayerId,
    token: TokenId,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if !returnable(state, player).contains(&token) {
        return Err(RuleError::TokenNotInHand);
    }
    let GameState { rng, players, .. } = state;
    if let Some(me) = players.get_mut(player.index()) {
        me.hand.retain(|t| *t != token);
        me.pool.push(token);
        rng.shuffle(&mut me.pool);
    }
    events.push(Event::TokenReturnedToPool {
        player,
        token: state.face(token).map(|f| (token, f)),
    });
    Ok(())
}

// --- Many Eyes and Swift Rotation (start of a placement turn) ----------------------

/// Swappable own stacks for Swift Rotation: unblessed (REQ-CLN-02).
fn own_unblessed(state: &GameState, player: PlayerId) -> Vec<StackId> {
    state
        .stacks
        .iter()
        .filter(|s| s.owner == player && s.blessings.is_empty())
        .map(|s| s.id)
        .collect()
}

fn swap_valid(state: &GameState, player: PlayerId, first: StackId, second: StackId) -> bool {
    let own = own_unblessed(state, player);
    let spots = (state.stack(first), state.stack(second));
    own.contains(&first)
        && own.contains(&second)
        && matches!(spots, (Some(a), Some(b)) if a.spot != b.spot)
}

pub(crate) fn turn_start_uses(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<Action> {
    let mut actions = Vec::new();
    if available(state, rules, player, AbilityId::ManyEyes) {
        actions.extend(
            cards::peek_targets(state, player)
                .into_iter()
                .map(|s| Action::UseClanAbility(AbilityUse::ManyEyes(s))),
        );
    }
    if available(state, rules, player, AbilityId::SwiftRotation) {
        let own = own_unblessed(state, player);
        for (i, first) in own.iter().enumerate() {
            for second in own.iter().skip(i + 1) {
                if swap_valid(state, player, *first, *second) {
                    actions.push(Action::UseClanAbility(AbilityUse::SwiftRotation(
                        *first, *second,
                    )));
                }
            }
        }
    }
    actions
}

/// Uses an ability at the start of a placement turn.
pub(crate) fn use_at_turn_start(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    ability: &AbilityUse,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    match ability {
        AbilityUse::ManyEyes(stack) => {
            if !available(state, rules, player, AbilityId::ManyEyes) {
                return Err(RuleError::AbilityUnavailable);
            }
            cards::peek(state, player, *stack, PeekSource::ManyEyes, events)?;
        }
        AbilityUse::SwiftRotation(first, second) => {
            if !available(state, rules, player, AbilityId::SwiftRotation) {
                return Err(RuleError::AbilityUnavailable);
            }
            if !swap_valid(state, player, *first, *second) {
                return Err(RuleError::InvalidTarget);
            }
            swap_spots(state, *first, *second);
            events.push(Event::StacksSwapped {
                player,
                first: *first,
                second: *second,
            });
        }
        AbilityUse::CoiledMind { .. } => return Err(RuleError::WrongPhase),
    }
    mark_used(state, player);
    Ok(())
}

/// Legality in the new spots is checked at reveal like any placement (SPEC §4).
fn swap_spots(state: &mut GameState, first: StackId, second: StackId) {
    let spot_of = |state: &GameState, id| state.stack(id).map(|s| s.spot);
    let (Some(a), Some(b)) = (spot_of(state, first), spot_of(state, second)) else {
        return;
    };
    for stack in &mut state.stacks {
        if stack.id == first {
            stack.spot = b;
        } else if stack.id == second {
            stack.spot = a;
        }
    }
}
