//! Game setup (REQ-SET-01, REQ-SET-02).

use crate::error::RuleError;
use crate::event::Event;
use crate::ids::{PlayerId, ProvinceIx, TokenId};
use crate::rng::GameRng;
use crate::rules::{HAND_SIZE, Rules};
use crate::state::{
    Control, GameConfig, GameState, Phase, PlayerState, ProvinceState, RegionCardSlot, TokenInfo,
};
use crate::upkeep;
use mockugan_data::cards::InitiativeKind;
use mockugan_data::ids::{InitiativeCardId, ObjectiveId};
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind};

pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 5;
/// Objectives dealt per player; each keeps one.
const OBJECTIVES_DEALT: usize = 2;
/// Initiative cards for rounds 2-5.
const INITIATIVE_DECK_SIZE: usize = 4;

/// Set-aside control tokens per player by player count (REQ-SET-01 step 6).
pub fn set_aside_control(players: usize) -> u8 {
    match players {
        2 => 11,
        3 => 7,
        4 => 5,
        _ => 4,
    }
}

pub(crate) fn validate_config(config: &GameConfig) -> Result<(), RuleError> {
    let count = config.clans.len();
    if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&count) {
        return Err(RuleError::InvalidConfig(format!(
            "{count} players; need {MIN_PLAYERS}-{MAX_PLAYERS}"
        )));
    }
    for (i, clan) in config.clans.iter().enumerate() {
        if config.clans.iter().skip(i + 1).any(|other| other == clan) {
            return Err(RuleError::InvalidConfig(format!("{clan} chosen twice")));
        }
    }
    Ok(())
}

/// Steps 1-6 of REQ-SET-01. Step 7 runs once every objective is chosen, step 8 after.
pub(crate) fn new_game(
    rules: &Rules,
    config: GameConfig,
    seed: u64,
) -> Result<GameState, RuleError> {
    validate_config(&config)?;
    let mut rng = GameRng::seeded(seed);

    let region_cards = rules
        .regions()
        .iter()
        .map(|region| match rng.pick(&region.cards) {
            Some(card) => RegionCardSlot::AtRegion(card.clone()),
            None => RegionCardSlot::Empty,
        })
        .collect();

    let mut tokens = Vec::new();
    let mut players = Vec::new();
    for (seat, clan) in config.clans.iter().enumerate() {
        let owner = PlayerId(u8::try_from(seat).map_err(|_| RuleError::UnknownPlayer)?);
        let mut pool = Vec::new();
        let mut hand = Vec::new();
        for face in rules.clan_mix(*clan) {
            let id = TokenId(u16::try_from(tokens.len()).map_err(|_| RuleError::UnknownPlayer)?);
            tokens.push(TokenInfo { owner, face });
            if face.kind == CombatTokenKind::Bluff {
                hand.push(id);
            } else {
                pool.push(id);
            }
        }
        rng.shuffle(&mut pool);
        players.push(PlayerState {
            clan: *clan,
            pool,
            hand,
            discard: Vec::new(),
            set_aside: Vec::new(),
            objective_options: Vec::new(),
            objective: None,
            scouts: rules.data.cards.scout.per_player,
            mystics: rules.data.cards.mystic.per_player,
            region_cards_played: 0,
            setup_control_left: set_aside_control(config.clans.len()),
            ronin: false,
            out_of_placements: false,
            hand_limit: u8::try_from(HAND_SIZE).unwrap_or(6),
            ability_used: false,
        });
    }

    let mut objectives: Vec<ObjectiveId> = rules
        .data
        .cards
        .objectives
        .iter()
        .map(|o| o.id.clone())
        .collect();
    rng.shuffle(&mut objectives);
    for player in &mut players {
        for _ in 0..OBJECTIVES_DEALT {
            if let Some(objective) = objectives.pop() {
                player.objective_options.push(objective);
            }
        }
    }

    let mut provinces = vec![ProvinceState::default(); rules.province_count()];
    for (seat, player) in players.iter().enumerate() {
        if let (Some(capital), Ok(seat)) = (rules.capital(player.clan), u8::try_from(seat))
            && let Some(province) = provinces.get_mut(capital.index())
        {
            province.control = Some(Control {
                player: PlayerId(seat),
                face_down: 1,
                face_up: 0,
            });
        }
    }

    let count = u8::try_from(players.len()).unwrap_or(0);
    let dealt = |per: u8| per.saturating_mul(count);
    Ok(GameState {
        scout_supply: rules
            .data
            .cards
            .scout
            .count
            .saturating_sub(dealt(rules.data.cards.scout.per_player)),
        mystic_supply: rules
            .data
            .cards
            .mystic
            .count
            .saturating_sub(dealt(rules.data.cards.mystic.per_player)),
        config,
        rng,
        round: 0,
        phase: Phase::ChooseObjectives,
        first_player: PlayerId(0),
        players,
        tokens,
        provinces,
        stacks: Vec::new(),
        next_stack: 0,
        region_cards,
        initiative_deck: Vec::new(),
        initiative_revealed: Vec::new(),
        special_supply: SpecialTokenKind::ALL
            .iter()
            .map(|kind| (*kind, rules.supply_count(*kind)))
            .collect(),
        result: None,
        peeks: Vec::new(),
        known_objectives: Vec::new(),
        first_player_card_used: false,
        card_plays: Vec::new(),
        dev: None,
    })
}

pub(crate) fn choose_objective(
    state: &mut GameState,
    player: PlayerId,
    objective: &ObjectiveId,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    let me = state.player_mut(player).ok_or(RuleError::UnknownPlayer)?;
    if me.objective.is_some() {
        return Err(RuleError::ObjectiveAlreadyChosen);
    }
    if !me.objective_options.contains(objective) {
        return Err(RuleError::ObjectiveNotOffered);
    }
    me.objective = Some(objective.clone());
    me.objective_options.clear();
    events.push(Event::ObjectiveChosen {
        player,
        objective: Some(objective.clone()),
    });
    Ok(())
}

/// Step 7: reveal the first player and build the round 2-5 initiative deck.
pub(crate) fn reveal_first_player(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    let clans_in_play: Vec<_> = state.players.iter().map(|p| p.clan).collect();
    let mut clan_cards: Vec<InitiativeCardId> = rules
        .data
        .cards
        .initiative
        .iter()
        .filter(|card| matches!(card.kind, InitiativeKind::Clan(c) if clans_in_play.contains(&c)))
        .map(|card| card.id.clone())
        .collect();
    let mut neutral_cards: Vec<InitiativeCardId> = rules
        .data
        .cards
        .initiative
        .iter()
        .filter(|card| matches!(card.kind, InitiativeKind::Neutral(_)))
        .map(|card| card.id.clone())
        .collect();
    state.rng.shuffle(&mut clan_cards);
    let first_card = clan_cards.pop();
    let first = first_card
        .as_ref()
        .and_then(|id| upkeep::clan_card_player(state, rules, id))
        .unwrap_or(PlayerId(0));
    state.first_player = first;
    events.push(Event::FirstPlayerChosen {
        player: first,
        card: first_card,
    });

    state.rng.shuffle(&mut neutral_cards);
    let needed = INITIATIVE_DECK_SIZE.saturating_sub(clan_cards.len());
    clan_cards.extend(neutral_cards.into_iter().take(needed));
    state.rng.shuffle(&mut clan_cards);
    state.initiative_deck = clan_cards;
    state.phase = Phase::SetupControl { turn: first };
}

pub(crate) fn place_setup_control(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    province: ProvinceIx,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if rules.province(province).is_none() {
        return Err(RuleError::UnknownProvince);
    }
    let left = state.player(player).map_or(0, |p| p.setup_control_left);
    if left == 0 {
        return Err(RuleError::NoSetupControlLeft);
    }
    let Some(board) = state.provinces.get_mut(province.index()) else {
        return Err(RuleError::UnknownProvince);
    };
    if board.control.is_some() || board.is_closed() {
        return Err(RuleError::ProvinceTaken);
    }
    board.control = Some(Control {
        player,
        face_down: 1,
        face_up: 0,
    });
    if let Some(me) = state.player_mut(player) {
        me.setup_control_left = left - 1;
    }
    events.push(Event::ControlPlaced {
        player,
        province,
        face_up: false,
    });
    Ok(())
}

/// Empty provinces open to setup control.
pub(crate) fn setup_control_spots(state: &GameState, rules: &Rules) -> Vec<ProvinceIx> {
    rules
        .province_ixs()
        .filter(|p| {
            state
                .province(*p)
                .is_some_and(|b| b.control.is_none() && !b.is_closed())
        })
        .collect()
}
