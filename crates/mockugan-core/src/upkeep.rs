//! Upkeep (SPEC §7.1): initiative, ronin check, draw, region-card round.

use crate::abilities;
use crate::action::{Action, CardTarget};
use crate::cards;
use crate::error::RuleError;
use crate::event::Event;
use crate::ids::{PlayerId, ProvinceIx, TokenId};
use crate::placement;
use crate::rules::{HAND_SIZE, Rules};
use crate::state::{GameState, Phase};
use mockugan_data::cards::{InitiativeKind, NeutralInitiative, PlayTiming};
use mockugan_data::ids::{InitiativeCardId, RegionCardId};

/// Starts the next round and runs upkeep up to the first decision.
pub(crate) fn start_round(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    state.round = state.round.saturating_add(1);
    events.push(Event::RoundStarted { round: state.round });
    state.peeks.clear();
    state.first_player_card_used = false;
    for player in &mut state.players {
        player.out_of_placements = false;
        player.ability_used = false;
    }
    if state.round > 1 {
        reveal_initiative(state, rules, events);
    }
    check_ronin(state, events);
    draw_hands(state, events);
    if let Some(serpent) = abilities::coiled_mind_draw(state, rules, events) {
        state.phase = Phase::ReturnToken { turn: serpent };
        return;
    }
    after_draw(state, rules, events);
}

/// Coiled Mind: the Serpent returns one token, then upkeep goes on.
pub(crate) fn return_token(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    token: TokenId,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    abilities::return_token(state, player, token, events)?;
    after_draw(state, rules, events);
    Ok(())
}

/// Region-card round from round 2 on (REQ-UPK-04), then placement.
fn after_draw(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    if state.round > 1 {
        let first = state.first_player;
        state.phase = Phase::RegionCards {
            turn: first,
            passes_in_row: 0,
        };
        skip_players_without_cards(state, rules, events);
    } else {
        placement::start(state, rules, events);
    }
}

/// The seat playing the clan named on a clan initiative card.
pub(crate) fn clan_card_player(
    state: &GameState,
    rules: &Rules,
    card: &InitiativeCardId,
) -> Option<PlayerId> {
    let card = rules.data.cards.initiative.iter().find(|c| &c.id == card)?;
    let InitiativeKind::Clan(clan) = card.kind else {
        return None;
    };
    state.player_ids().find(|p| state.clan(*p) == Some(clan))
}

/// REQ-UPK-01.
fn reveal_initiative(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    let Some(card_id) = state.initiative_deck.pop() else {
        return;
    };
    let kind = rules
        .data
        .cards
        .initiative
        .iter()
        .find(|c| c.id == card_id)
        .map(|c| c.kind);
    let new_first = match kind {
        Some(InitiativeKind::Clan(_)) => clan_card_player(state, rules, &card_id),
        Some(InitiativeKind::Neutral(stat)) => Some(neutral_leader(state, stat)),
        None => None,
    };
    if let Some(first) = new_first {
        state.first_player = first;
    }
    events.push(Event::InitiativeRevealed {
        card: card_id.clone(),
        first_player: state.first_player,
    });
    state.initiative_revealed.push(card_id);
}

fn neutral_stat(state: &GameState, stat: NeutralInitiative, player: PlayerId) -> u32 {
    match stat {
        NeutralInitiative::MostRegionCards => state.region_cards_held(player).saturating_add(
            state
                .player(player)
                .map_or(0, |p| u32::from(p.region_cards_played)),
        ),
        NeutralInitiative::MostProvinces => state.provinces_controlled(player),
        NeutralInitiative::MostControlTokens => state.control_tokens_on_board(player),
    }
}

/// Leader of a neutral card's stat. Ties: the current first player drops out if anyone
/// else is tied with them; among the rest, the seat closest counter-clockwise from the
/// current first player wins (REQ-UPK-01).
pub(crate) fn neutral_leader(state: &GameState, stat: NeutralInitiative) -> PlayerId {
    let current = state.first_player;
    let values: Vec<(PlayerId, u32)> = state
        .player_ids()
        .map(|p| (p, neutral_stat(state, stat, p)))
        .collect();
    let best = values.iter().map(|(_, v)| *v).max().unwrap_or(0);
    let mut tied: Vec<PlayerId> = values
        .iter()
        .filter(|(_, v)| *v == best)
        .map(|(p, _)| *p)
        .collect();
    if tied.len() > 1 {
        tied.retain(|p| *p != current);
    }
    if let [only] = tied.as_slice() {
        return *only;
    }
    let count = state.player_count();
    (1..=count)
        .map(|back| (current.index() + count - back % count) % count)
        .filter_map(|seat| u8::try_from(seat).ok().map(PlayerId))
        .find(|p| tied.contains(p))
        .unwrap_or(current)
}

/// REQ-UPK-02 and REQ-RON-01: ronin for the round if no control token is on the board.
fn check_ronin(state: &mut GameState, events: &mut Vec<Event>) {
    for player in state.player_ids() {
        let ronin = state.control_tokens_on_board(player) == 0;
        if let Some(me) = state.player_mut(player) {
            me.ronin = ronin;
        }
        if ronin {
            events.push(Event::BecameRonin { player });
        }
    }
}

/// REQ-UPK-03: draw to the hand limit (6, or 7 once after T13), in turn order.
fn draw_hands(state: &mut GameState, events: &mut Vec<Event>) {
    for player in state.seats_from(state.first_player) {
        let mut drawn = Vec::new();
        if let Some(me) = state.player_mut(player) {
            me.hand.append(&mut me.set_aside);
            while me.hand.len() < usize::from(me.hand_limit) {
                let Some(token) = me.pool.pop() else { break };
                me.hand.push(token);
                drawn.push(token);
            }
            me.hand_limit = u8::try_from(HAND_SIZE).unwrap_or(u8::MAX);
        }
        let tokens = drawn
            .iter()
            .filter_map(|t| state.face(*t).map(|f| (*t, f)))
            .collect();
        events.push(Event::TokensDrawn {
            player,
            count: u8::try_from(drawn.len()).unwrap_or(u8::MAX),
            tokens,
        });
    }
}

/// Whether a player can play a region card now: holds an upkeep card (Blight cards
/// are not) with at least one valid target.
pub(crate) fn holds_upkeep_card(state: &GameState, rules: &Rules, player: PlayerId) -> bool {
    !cards::upkeep_plays(state, rules, player).is_empty()
}

/// Pass or any playable upkeep card (REQ-UPK-04).
pub(crate) fn region_card_choices(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
) -> Vec<Action> {
    let mut actions = vec![Action::PassRegionCard];
    actions.extend(cards::upkeep_plays(state, rules, player));
    actions
}

/// Plays an upkeep region card; the turn passes on and the pass count restarts.
pub(crate) fn play_region_card(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    play: (&RegionCardId, &CardTarget, Option<ProvinceIx>),
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    cards::play_region_card(state, rules, player, PlayTiming::Upkeep, play, events)?;
    state.phase = Phase::RegionCards {
        turn: state.next_seat(player),
        passes_in_row: 0,
    };
    skip_players_without_cards(state, rules, events);
    Ok(())
}

/// REQ-UPK-04: a pass. Players without a playable card pass automatically.
pub(crate) fn pass_region_card(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    if let Phase::RegionCards {
        turn,
        passes_in_row,
    } = state.phase
    {
        events.push(Event::RegionCardPassed { player: turn });
        state.phase = Phase::RegionCards {
            turn: state.next_seat(turn),
            passes_in_row: passes_in_row.saturating_add(1),
        };
        skip_players_without_cards(state, rules, events);
    }
}

fn skip_players_without_cards(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    let count = u8::try_from(state.player_count()).unwrap_or(u8::MAX);
    while let Phase::RegionCards {
        turn,
        passes_in_row,
    } = state.phase
    {
        if passes_in_row >= count {
            placement::start(state, rules, events);
            return;
        }
        if holds_upkeep_card(state, rules, turn) {
            return;
        }
        state.phase = Phase::RegionCards {
            turn: state.next_seat(turn),
            passes_in_row: passes_in_row.saturating_add(1),
        };
    }
}
