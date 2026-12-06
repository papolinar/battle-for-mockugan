//! REQ-named rule tests with access to engine internals. Scenario helpers build a board
//! directly so each test shows exactly the position it checks.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod ability_tests;
mod card_tests;
mod dev_tests;
mod legality_tests;
mod placement_tests;
mod resolution_tests;
mod scoring_tests;
mod setup_tests;
mod upkeep_tests;
mod view_tests;

use crate::action::{Action, Spot};
use crate::event::Event;
use crate::ids::{PlayerId, ProvinceIx, StackId, TokenId};
use crate::rules::Rules;
use crate::state::{Control, GameConfig, GameState, Phase, Stack};
use mockugan_data::ids::{Clan, ProvinceId};
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind};

pub(crate) const P0: PlayerId = PlayerId(0);
pub(crate) const P1: PlayerId = PlayerId(1);
pub(crate) const P2: PlayerId = PlayerId(2);

pub(crate) fn rules() -> &'static Rules {
    crate::rules().expect("built-in data loads")
}

/// Province index by content id, e.g. `px("goldfield")`.
pub(crate) fn px(id: &str) -> ProvinceIx {
    rules()
        .province_ix(&ProvinceId::new(id))
        .unwrap_or_else(|| panic!("no province {id}"))
}

pub(crate) fn config(clans: &[Clan]) -> GameConfig {
    GameConfig {
        clans: clans.to_vec(),
    }
}

pub(crate) fn act(state: &mut GameState, player: PlayerId, action: Action) -> Vec<Event> {
    crate::apply(state, player, &action).unwrap_or_else(|e| panic!("{action:?} rejected: {e}"))
}

/// Every player keeps their first dealt objective.
pub(crate) fn choose_objectives(state: &mut GameState) {
    for player in state.player_ids() {
        let first = state.player(player).unwrap().objective_options[0].clone();
        act(state, player, Action::ChooseObjective(first));
    }
}

/// A game at round 1 placement with an empty board: no control, no specials, every hand
/// holding only its bluff, P0 first and to act.
pub(crate) fn scenario(clans: &[Clan]) -> GameState {
    let mut state = crate::new_game(config(clans), 7).unwrap();
    choose_objectives(&mut state);
    for province in &mut state.provinces {
        province.control = None;
        province.special = None;
    }
    for player in &mut state.players {
        player.setup_control_left = 0;
        player.pool.append(&mut player.hand);
        let bluff = player
            .pool
            .iter()
            .position(|t| state.tokens[t.index()].face.kind == CombatTokenKind::Bluff)
            .unwrap();
        let bluff = player.pool.remove(bluff);
        player.hand.push(bluff);
    }
    state.round = 1;
    state.first_player = P0;
    state.phase = Phase::Placement { turn: P0 };
    state
}

pub(crate) fn two_players() -> GameState {
    scenario(&[Clan::Tortoise, Clan::Heron])
}

pub(crate) fn three_players() -> GameState {
    scenario(&[Clan::Tortoise, Clan::Heron, Clan::Serpent])
}

pub(crate) fn control(state: &mut GameState, player: PlayerId, province: &str, face_up: u8) {
    state.provinces[px(province).index()].control = Some(Control {
        player,
        face_down: 1,
        face_up,
    });
}

pub(crate) fn special(state: &mut GameState, province: &str, kind: SpecialTokenKind) {
    state.provinces[px(province).index()].special = Some(kind);
}

pub(crate) fn controller(state: &GameState, province: &str) -> Option<PlayerId> {
    state.controller(px(province))
}

pub(crate) fn face_up(state: &GameState, province: &str) -> u8 {
    state.provinces[px(province).index()]
        .control
        .map_or(0, |c| c.face_up)
}

/// Moves a token with this face from the player's pool into their hand.
pub(crate) fn give(
    state: &mut GameState,
    player: PlayerId,
    kind: CombatTokenKind,
    strength: u8,
) -> TokenId {
    let tokens = &state.tokens;
    let me = &mut state.players[player.index()];
    let index = me
        .pool
        .iter()
        .position(|t| {
            let face = tokens[t.index()].face;
            face.kind == kind && face.strength == strength
        })
        .unwrap_or_else(|| panic!("{player} has no {kind:?} {strength} in pool"));
    let token = me.pool.remove(index);
    me.hand.push(token);
    token
}

/// Puts a token straight onto the board, skipping placement rules (for resolution tests).
pub(crate) fn put(
    state: &mut GameState,
    player: PlayerId,
    kind: CombatTokenKind,
    strength: u8,
    spot: Spot,
) -> StackId {
    let token = if kind == CombatTokenKind::Bluff {
        let me = &mut state.players[player.index()];
        let index = me
            .hand
            .iter()
            .position(|t| state.tokens[t.index()].face.kind == CombatTokenKind::Bluff)
            .unwrap();
        me.hand.remove(index)
    } else {
        let token = give(state, player, kind, strength);
        state.players[player.index()].hand.retain(|t| *t != token);
        token
    };
    let id = StackId(state.next_stack);
    state.next_stack += 1;
    state.stacks.push(Stack {
        id,
        owner: player,
        spot,
        base: token,
        blessings: Vec::new(),
    });
    id
}

pub(crate) fn bless(state: &mut GameState, player: PlayerId, stack: StackId, strength: u8) {
    let token = give(state, player, CombatTokenKind::Blessing, strength);
    state.players[player.index()].hand.retain(|t| *t != token);
    state
        .stacks
        .iter_mut()
        .find(|s| s.id == stack)
        .unwrap()
        .blessings
        .push(token);
}

pub(crate) fn border(from: &str, to: &str) -> Spot {
    Spot::Border {
        from: px(from),
        to: px(to),
    }
}

pub(crate) fn inside(province: &str) -> Spot {
    Spot::Province(px(province))
}

pub(crate) fn sea(province: &str) -> Spot {
    Spot::Sea(px(province))
}

/// Runs resolution now (it then starts the next round's upkeep).
pub(crate) fn resolve(state: &mut GameState) -> Vec<Event> {
    let mut events = Vec::new();
    crate::resolution::resolve(state, rules(), &mut events);
    events
}

pub(crate) fn in_discard(
    state: &GameState,
    player: PlayerId,
    token_kind: CombatTokenKind,
) -> usize {
    state.players[player.index()]
        .discard
        .iter()
        .filter(|t| state.tokens[t.index()].face.kind == token_kind)
        .count()
}

pub(crate) fn has_event(events: &[Event], predicate: impl Fn(&Event) -> bool) -> bool {
    events.iter().any(predicate)
}
