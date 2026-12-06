//! Placement (SPEC §7.2): one token per turn, clockwise, until everyone holds one.

use crate::action::{Action, Spot};
use crate::error::RuleError;
use crate::event::Event;
use crate::ids::{PlayerId, StackId, TokenId};
use crate::legality;
use crate::resolution;
use crate::rules::{Rules, is_fighter};
use crate::state::{GameState, Phase, Stack};
use mockugan_data::tokens::CombatTokenKind;

/// Begins placement with the first player, or resolves if nobody can place.
pub(crate) fn start(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    events.push(Event::PlacementStarted {
        first: state.first_player,
    });
    let seats = state.seats_from(state.first_player);
    hand_turn_to_first_able(state, rules, &seats, events);
}

fn hand_turn_to_first_able(
    state: &mut GameState,
    rules: &Rules,
    seats: &[PlayerId],
    events: &mut Vec<Event>,
) {
    for seat in seats {
        if can_place(state, rules, *seat, events) {
            state.phase = Phase::Placement { turn: *seat };
            return;
        }
    }
    resolution::resolve(state, rules, events);
}

/// Hand above one token and some legal placement (REQ-PLC-01, REQ-PLC-03).
fn can_place(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    events: &mut Vec<Event>,
) -> bool {
    let Some(me) = state.player(player) else {
        return false;
    };
    if me.hand.len() <= 1 || me.out_of_placements {
        return false;
    }
    if !placements(state, rules, player).is_empty() {
        return true;
    }
    if let Some(me) = state.player_mut(player) {
        me.out_of_placements = true;
    }
    events.push(Event::PlacementBlocked { player });
    false
}

/// Every placement the player may make now, deliberate type-illegal bluffs included
/// (REQ-LEG-05). Empty unless the player holds more than one token.
pub(crate) fn placements(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<Action> {
    let Some(me) = state.player(player) else {
        return Vec::new();
    };
    if me.hand.len() <= 1 {
        return Vec::new();
    }
    let spots = legality::open_spots(state, rules, player);
    let own_stacks: Vec<StackId> = state
        .stacks
        .iter()
        .filter(|s| s.owner == player)
        .map(|s| s.id)
        .collect();
    let mut actions = Vec::new();
    for token in &me.hand {
        let Some(face) = state.face(*token) else {
            continue;
        };
        if face.kind == CombatTokenKind::Blessing {
            actions.extend(own_stacks.iter().map(|stack| Action::PlaceBlessing {
                token: *token,
                stack: *stack,
            }));
        } else {
            actions.extend(spots.iter().map(|spot| Action::PlaceToken {
                token: *token,
                spot: *spot,
            }));
        }
    }
    actions
}

/// Whether a placement would be legal for its token type on the board as it is now
/// (it may still turn illegal by reveal). Lets bots skip deliberate bluffs.
pub fn is_type_legal_now(state: &GameState, player: PlayerId, action: &Action) -> bool {
    let Ok(rules) = crate::rules::rules() else {
        return false;
    };
    match action {
        Action::PlaceToken { token, spot } => state.face(*token).is_some_and(|face| {
            face.kind == CombatTokenKind::Bluff
                || legality::check_type(state, rules, player, face.kind, *spot).is_ok()
        }),
        Action::PlaceBlessing { stack, .. } => state.stack(*stack).is_some_and(|stack| {
            let fighter_base = state.face(stack.base).is_some_and(|f| is_fighter(f.kind));
            let ronin = state.player(player).is_some_and(|p| p.ronin);
            fighter_base && !ronin && legality::check_stack(state, rules, stack).is_ok()
        }),
        _ => true,
    }
}

fn take_from_hand(state: &GameState, player: PlayerId, token: TokenId) -> Result<usize, RuleError> {
    let me = state.player(player).ok_or(RuleError::UnknownPlayer)?;
    let index = me
        .hand
        .iter()
        .position(|t| *t == token)
        .ok_or(RuleError::TokenNotInHand)?;
    if me.hand.len() <= 1 {
        return Err(RuleError::MustKeepLastToken);
    }
    Ok(index)
}

pub(crate) fn place_token(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    token: TokenId,
    spot: Spot,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    let index = take_from_hand(state, player, token)?;
    let face = state.face(token).ok_or(RuleError::TokenNotInHand)?;
    if face.kind == CombatTokenKind::Blessing {
        return Err(RuleError::WrongPlacementKind);
    }
    legality::check_position(state, rules, player, spot).map_err(RuleError::PositionIllegal)?;

    if let Some(me) = state.player_mut(player) {
        me.hand.remove(index);
    }
    let stack = StackId(state.next_stack);
    state.next_stack = state.next_stack.wrapping_add(1);
    state.stacks.push(Stack {
        id: stack,
        owner: player,
        spot,
        base: token,
        blessings: Vec::new(),
    });
    events.push(Event::TokenPlaced {
        player,
        stack,
        spot,
        token: Some((token, face)),
    });
    end_turn(state, rules, player, events);
    Ok(())
}

pub(crate) fn place_blessing(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    token: TokenId,
    stack: StackId,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    let index = take_from_hand(state, player, token)?;
    let face = state.face(token).ok_or(RuleError::TokenNotInHand)?;
    if face.kind != CombatTokenKind::Blessing {
        return Err(RuleError::WrongPlacementKind);
    }
    let target = state
        .stacks
        .iter()
        .position(|s| s.id == stack)
        .ok_or(RuleError::UnknownStack)?;
    if state.stacks.get(target).is_none_or(|s| s.owner != player) {
        return Err(RuleError::NotYourStack);
    }

    if let Some(me) = state.player_mut(player) {
        me.hand.remove(index);
    }
    if let Some(target) = state.stacks.get_mut(target) {
        target.blessings.push(token);
    }
    events.push(Event::BlessingPlaced {
        player,
        stack,
        token,
        face,
    });
    end_turn(state, rules, player, events);
    Ok(())
}

/// After a start-of-turn card or ability: the player keeps the turn if they can still
/// place, otherwise it passes on (a Blight sacrifice can remove their last spot).
pub(crate) fn after_turn_start_play(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    events: &mut Vec<Event>,
) {
    if !can_place(state, rules, player, events) {
        end_turn(state, rules, player, events);
    }
}

/// Everything the player whose turn it is may do: start-of-turn cards and abilities
/// (REQ-PLC-02), then placements.
pub(crate) fn turn_choices(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<Action> {
    let mut actions = crate::cards::turn_start_plays(state, rules, player);
    actions.extend(crate::abilities::turn_start_uses(state, rules, player));
    actions.extend(placements(state, rules, player));
    actions
}

/// Passes the turn clockwise to the next player who can place; resolves when none can.
fn end_turn(state: &mut GameState, rules: &Rules, player: PlayerId, events: &mut Vec<Event>) {
    let seats = state.seats_from(state.next_seat(player));
    hand_turn_to_first_able(state, rules, &seats, events);
}
