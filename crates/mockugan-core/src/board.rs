//! Small board mutations shared by resolution (and by card effects in M3).

use crate::event::Event;
use crate::ids::{PlayerId, ProvinceIx, StackId};
use crate::rules::Rules;
use crate::state::{Control, GameState, Stack};
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};

/// Adds one control token for `player`. Respects the per-player cap (REQ-CMP-05) and
/// never stacks onto another player's control. Returns whether it was placed.
pub(crate) fn place_control(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    province: ProvinceIx,
    face_up: bool,
    events: &mut Vec<Event>,
) -> bool {
    if state.control_tokens_on_board(player) >= rules.control_token_cap() {
        events.push(Event::ControlSupplyExhausted { player });
        return false;
    }
    let Some(board) = state.provinces.get_mut(province.index()) else {
        return false;
    };
    let control = board.control.get_or_insert(Control {
        player,
        face_down: 0,
        face_up: 0,
    });
    if control.player != player {
        return false;
    }
    if face_up {
        control.face_up = control.face_up.saturating_add(1);
    } else {
        control.face_down = control.face_down.saturating_add(1);
    }
    events.push(Event::ControlPlaced {
        player,
        province,
        face_up,
    });
    true
}

/// Removes every control token from a province.
pub(crate) fn clear_control(state: &mut GameState, province: ProvinceIx, events: &mut Vec<Event>) {
    if let Some(board) = state.provinces.get_mut(province.index())
        && let Some(control) = board.control.take()
    {
        events.push(Event::ControlRemoved {
            player: control.player,
            province,
        });
    }
}

/// Removes one control token, face-up if there is one. The province is left without a
/// controller once its last token goes.
pub(crate) fn remove_control_token(
    state: &mut GameState,
    province: ProvinceIx,
    events: &mut Vec<Event>,
) {
    let Some(board) = state.provinces.get_mut(province.index()) else {
        return;
    };
    let Some(control) = board.control.as_mut() else {
        return;
    };
    let face_up = control.face_up > 0;
    if face_up {
        control.face_up -= 1;
    } else {
        control.face_down = control.face_down.saturating_sub(1);
    }
    let player = control.player;
    if control.tokens() == 0 {
        board.control = None;
    }
    events.push(Event::ControlTokenRemoved {
        player,
        province,
        face_up,
    });
}

/// Removes every face-up control token from a province (T16).
pub(crate) fn clear_face_up(state: &mut GameState, province: ProvinceIx, events: &mut Vec<Event>) {
    while state
        .province(province)
        .and_then(|p| p.control)
        .is_some_and(|c| c.face_up > 0)
    {
        remove_control_token(state, province, events);
    }
}

/// Places a special token from the supply. Peace and scorched earth are permanent and
/// never replaced; any other special token there goes back to the supply (REQ-SPC-01).
pub(crate) fn place_special(
    state: &mut GameState,
    province: ProvinceIx,
    kind: SpecialTokenKind,
    events: &mut Vec<Event>,
) {
    let Some(old) = state.province(province).map(|p| p.special) else {
        return;
    };
    if matches!(
        old,
        Some(SpecialTokenKind::Peace | SpecialTokenKind::ScorchedEarth)
    ) {
        return;
    }
    let Some(supply) = state.special_supply.iter_mut().find(|(k, _)| *k == kind) else {
        events.push(Event::SpecialSupplyExhausted { kind });
        return;
    };
    if supply.1 == 0 {
        events.push(Event::SpecialSupplyExhausted { kind });
        return;
    }
    supply.1 -= 1;
    if let Some(old) = old
        && let Some(back) = state.special_supply.iter_mut().find(|(k, _)| *k == old)
    {
        back.1 = back.1.saturating_add(1);
    }
    if let Some(board) = state.provinces.get_mut(province.index()) {
        board.special = Some(kind);
    }
    events.push(Event::SpecialPlaced { province, kind });
}

/// Moves a stack's tokens off the board: bluffs to hand, everything else to the
/// owner's public discard pile (REQ-RES-02).
pub(crate) fn discard_stack(state: &mut GameState, stack: Stack) {
    let base_is_bluff = state
        .face(stack.base)
        .is_some_and(|f| f.kind == CombatTokenKind::Bluff);
    if let Some(owner) = state.player_mut(stack.owner) {
        if base_is_bluff {
            owner.hand.push(stack.base);
        } else {
            owner.discard.push(stack.base);
        }
        owner.discard.extend(stack.blessings);
    }
}

/// Discards every stack matching `predicate`, returning their ids in board order.
pub(crate) fn discard_stacks_where(
    state: &mut GameState,
    predicate: impl Fn(&GameState, &Stack) -> bool,
) -> Vec<StackId> {
    let (removed, kept): (Vec<Stack>, Vec<Stack>) = std::mem::take(&mut state.stacks)
        .into_iter()
        .partition(|stack| predicate(state, stack));
    state.stacks = kept;
    let ids = removed.iter().map(|s| s.id).collect();
    for stack in removed {
        discard_stack(state, stack);
    }
    ids
}

/// Takes a stack off the board during placement (mystic, first-player card, B02). A bluff
/// base is set aside until next round (REQ-RES-04); everything else is discarded.
/// Returns the owner, the revealed base face and whether it was set aside.
pub(crate) fn discard_during_placement(
    state: &mut GameState,
    stack: StackId,
) -> Option<(PlayerId, TokenFace, bool)> {
    let index = state.stacks.iter().position(|s| s.id == stack)?;
    let face = state.stacks.get(index).and_then(|s| state.face(s.base))?;
    let stack = state.stacks.remove(index);
    let bluff = face.kind == CombatTokenKind::Bluff;
    let owner = state.player_mut(stack.owner)?;
    if bluff {
        owner.set_aside.push(stack.base);
    } else {
        owner.discard.push(stack.base);
    }
    owner.discard.extend(stack.blessings);
    Some((stack.owner, face, bluff))
}
