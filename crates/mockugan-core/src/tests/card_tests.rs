//! Region cards (§11.1), player cards (§11.3) and card targeting (REQ-SPC-02,
//! REQ-CLN-02, REQ-CRD-*, REQ-RES-04, REQ-BAT-08).

use super::*;
use crate::action::{AbilityUse, CardTarget};
use crate::error::RuleError;
use crate::event::CardDiscardSource;
use crate::state::RegionCardSlot;
use crate::upkeep;
use crate::view::RegionCardView;
use mockugan_data::ids::RegionCardId;

fn card_slot(card: &str) -> usize {
    let card = RegionCardId::new(card);
    let region = &rules().region_card(&card).unwrap().region;
    rules().region_ix(region).unwrap().index()
}

fn hold(state: &mut GameState, card: &str, player: PlayerId) {
    state.region_cards[card_slot(card)] = RegionCardSlot::Held {
        card: RegionCardId::new(card),
        by: player,
    };
}

/// Upkeep region-card turn for `player`. Everyone gets a second token so placement
/// (which starts once the card round ends) doesn't resolve straight away.
fn upkeep_turn(state: &mut GameState, player: PlayerId) {
    for p in state.player_ids() {
        give(state, p, CombatTokenKind::Navy, 1);
    }
    state.round = 2;
    state.phase = Phase::RegionCards {
        turn: player,
        passes_in_row: 0,
    };
}

/// Placement turn for `player` with a token to place afterwards.
fn placement_turn(state: &mut GameState, player: PlayerId) {
    give(state, player, CombatTokenKind::Navy, 1);
    state.phase = Phase::Placement { turn: player };
}

fn targets(state: &GameState, player: PlayerId, card: &str) -> Vec<CardTarget> {
    crate::legal_actions(state, player)
        .into_iter()
        .filter_map(|a| match a {
            Action::PlayRegionCard {
                card: c, target, ..
            } if c.as_str() == card => Some(target),
            _ => None,
        })
        .collect()
}

fn play(state: &mut GameState, player: PlayerId, card: &str, target: CardTarget) -> Vec<Event> {
    act(
        state,
        player,
        Action::PlayRegionCard {
            card: RegionCardId::new(card),
            target,
            sacrifice: None,
        },
    )
}

fn play_blight(
    state: &mut GameState,
    player: PlayerId,
    card: &str,
    target: CardTarget,
    sacrifice: &str,
) -> Result<Vec<Event>, RuleError> {
    crate::apply(
        state,
        player,
        &Action::PlayRegionCard {
            card: RegionCardId::new(card),
            target,
            sacrifice: Some(px(sacrifice)),
        },
    )
}

fn province(name: &str) -> CardTarget {
    CardTarget::Province(px(name))
}

fn special_at(state: &GameState, name: &str) -> Option<SpecialTokenKind> {
    state.special(px(name))
}

// --- Upkeep region cards -----------------------------------------------------------

#[test]
fn test_req_crd_t01_sea_wall_defense_bonus_in_own_open_province() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    control(&mut state, P0, "ironwood", 0);
    special(&mut state, "ironwood", SpecialTokenKind::Peace);
    hold(&mut state, "T01", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(
        targets(&state, P0, "T01"),
        vec![province("watchfire")],
        "REQ-SPC-02"
    );
    let events = play(&mut state, P0, "T01", province("watchfire"));
    assert_eq!(
        special_at(&state, "watchfire"),
        Some(SpecialTokenKind::DefenseBonus)
    );
    assert_eq!(
        state.region_cards[card_slot("T01")],
        RegionCardSlot::Played(RegionCardId::new("T01"))
    );
    assert_eq!(state.players[0].region_cards_played, 1);
    assert!(has_event(
        &events,
        |e| matches!(e, Event::RegionCardPlayed { player, .. } if *player == P0)
    ));
    assert_eq!(
        state.phase,
        Phase::Placement { turn: P0 },
        "card round over"
    );
}

#[test]
fn test_req_crd_t17_grand_temple_defense_bonus() {
    let mut state = two_players();
    control(&mut state, P0, "cedar_road", 0);
    hold(&mut state, "T17", P0);
    upkeep_turn(&mut state, P0);
    play(&mut state, P0, "T17", province("cedar_road"));
    assert_eq!(
        special_at(&state, "cedar_road"),
        Some(SpecialTokenKind::DefenseBonus)
    );
}

#[test]
fn test_req_crd_t02_harbor_only_in_own_landlocked_province() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    control(&mut state, P0, "ironmouth", 0);
    hold(&mut state, "T02", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "T02"), vec![province("watchfire")]);
    play(&mut state, P0, "T02", province("watchfire"));
    assert!(crate::legality::is_coastal(
        &state,
        rules(),
        px("watchfire")
    ));
}

#[test]
fn test_req_crd_t03_embassy_peace_on_any_open_non_capital() {
    let mut state = two_players();
    special(&mut state, "gravefen", SpecialTokenKind::ScorchedEarth);
    hold(&mut state, "T03", P0);
    upkeep_turn(&mut state, P0);
    let options = targets(&state, P0, "T03");
    assert!(options.contains(&province("cedar_road")));
    assert!(!options.contains(&province("ironmouth")), "capital");
    assert!(!options.contains(&province("silverpond")), "capital");
    assert!(!options.contains(&province("gravefen")), "REQ-SPC-02");
    play(&mut state, P0, "T03", province("cedar_road"));
    assert_eq!(
        special_at(&state, "cedar_road"),
        Some(SpecialTokenKind::Peace)
    );
}

#[test]
fn test_req_crd_t04_exchange_of_hostages_swaps_lone_face_down_tokens() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "cedar_road", 0);
    control(&mut state, P1, "bell_hollow", 1); // has a face-up token: not a lone face-down
    hold(&mut state, "T04", P0);
    upkeep_turn(&mut state, P0);
    let exchange = CardTarget::Exchange {
        mine: px("greyfield"),
        theirs: px("cedar_road"),
    };
    assert_eq!(targets(&state, P0, "T04"), vec![exchange.clone()]);
    play(&mut state, P0, "T04", exchange);
    assert_eq!(controller(&state, "greyfield"), Some(P1));
    assert_eq!(controller(&state, "cedar_road"), Some(P0));
}

#[test]
fn test_req_crd_t05_shrine_in_own_province() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    hold(&mut state, "T05", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "T05"), vec![province("watchfire")]);
    play(&mut state, P0, "T05", province("watchfire"));
    assert_eq!(
        special_at(&state, "watchfire"),
        Some(SpecialTokenKind::Shrine)
    );
}

#[test]
fn test_req_crd_t06_hermits_insight_mystic_or_two_scouts() {
    let mut state = two_players();
    hold(&mut state, "T06", P0);
    upkeep_turn(&mut state, P0);
    let supply = state.mystic_supply;
    play(&mut state, P0, "T06", CardTarget::None);
    assert_eq!(state.players[0].mystics, 2);
    assert_eq!(state.mystic_supply, supply - 1);

    let mut state = two_players();
    state.mystic_supply = 0;
    hold(&mut state, "T06", P0);
    upkeep_turn(&mut state, P0);
    play(&mut state, P0, "T06", CardTarget::None);
    assert_eq!((state.players[0].mystics, state.players[0].scouts), (1, 4));
}

#[test]
fn test_req_crd_t07_field_of_honor_battlefield_anywhere_open() {
    let mut state = two_players();
    control(&mut state, P1, "cedar_road", 0);
    special(&mut state, "lotus_steps", SpecialTokenKind::Peace);
    hold(&mut state, "T07", P0);
    upkeep_turn(&mut state, P0);
    let options = targets(&state, P0, "T07");
    assert!(options.contains(&province("cedar_road")));
    assert!(!options.contains(&province("lotus_steps")), "REQ-SPC-01/02");
    play(&mut state, P0, "T07", province("cedar_road"));
    assert_eq!(
        special_at(&state, "cedar_road"),
        Some(SpecialTokenKind::Battlefield)
    );
}

#[test]
fn test_req_crd_t08_veteran_garrison_up_to_two_provinces() {
    let mut state = two_players();
    for p in ["watchfire", "ironwood", "greyfield"] {
        control(&mut state, P0, p, 0);
    }
    hold(&mut state, "T08", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "T08").len(), 3 + 3, "singles and pairs");
    play(
        &mut state,
        P0,
        "T08",
        CardTarget::Provinces(vec![px("watchfire"), px("greyfield")]),
    );
    assert_eq!(face_up(&state, "watchfire"), 1);
    assert_eq!(face_up(&state, "greyfield"), 1);
    assert_eq!(face_up(&state, "ironwood"), 0);
}

#[test]
fn test_req_crd_t09_archive_of_ages_shows_objective_to_player_only() {
    let mut state = three_players();
    hold(&mut state, "T09", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(
        targets(&state, P0, "T09"),
        vec![CardTarget::Player(P1), CardTarget::Player(P2)]
    );
    let events = play(&mut state, P0, "T09", CardTarget::Player(P1));
    let secret = state.players[1].objective.clone().unwrap();
    assert_eq!(
        crate::view(&state, P0).known_objectives,
        vec![(P1, secret.clone())]
    );
    let outsider = crate::view(&state, P2);
    assert!(outsider.known_objectives.is_empty());
    assert!(!ron::to_string(&outsider).unwrap().contains(secret.as_str()));
    let shown = |viewer| {
        events.iter().find_map(|e| match e.redacted_for(viewer) {
            Event::ObjectiveShown { objective, .. } => Some(objective),
            _ => None,
        })
    };
    assert_eq!(shown(P0), Some(Some(secret)));
    assert_eq!(shown(P2), Some(None));
}

#[test]
fn test_req_crd_t10_beacon_fires_two_scouts_from_supply() {
    let mut state = two_players();
    state.scout_supply = 1;
    hold(&mut state, "T10", P0);
    upkeep_turn(&mut state, P0);
    play(&mut state, P0, "T10", CardTarget::None);
    assert_eq!(
        (state.players[0].scouts, state.scout_supply),
        (3, 0),
        "supply runs out"
    );
}

#[test]
fn test_req_crd_t11_blackmail_removes_enemy_face_up_outside_capitals() {
    let mut state = two_players();
    control(&mut state, P1, "stillwater", 1);
    control(&mut state, P1, "silverpond", 1); // capital
    control(&mut state, P0, "watchfire", 1); // own
    hold(&mut state, "T11", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "T11"), vec![province("stillwater")]);
    play(&mut state, P0, "T11", province("stillwater"));
    assert_eq!(face_up(&state, "stillwater"), 0);
    assert_eq!(controller(&state, "stillwater"), Some(P1));
}

#[test]
fn test_req_crd_t12_forged_edict_first_player_this_round() {
    let mut state = two_players();
    hold(&mut state, "T12", P1);
    upkeep_turn(&mut state, P1);
    play(&mut state, P1, "T12", CardTarget::None);
    assert_eq!(state.first_player, P1);
    assert_eq!(state.phase, Phase::Placement { turn: P1 });
}

#[test]
fn test_req_crd_t13_remounts_draw_seven_next_upkeep_only() {
    let mut state = two_players();
    control(&mut state, P0, "ironmouth", 0);
    control(&mut state, P1, "silverpond", 0);
    hold(&mut state, "T13", P0);
    upkeep_turn(&mut state, P0);
    play(&mut state, P0, "T13", CardTarget::None);
    assert_eq!(state.players[0].hand_limit, 7);
    let mut events = Vec::new();
    upkeep::start_round(&mut state, rules(), &mut events);
    assert_eq!(state.players[0].hand.len(), 7);
    assert_eq!(state.players[0].hand_limit, 6, "back to 6 after one draw");
}

#[test]
fn test_req_crd_t14_scorched_trail_next_to_own_province() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "cedar_road", 0);
    hold(&mut state, "T14", P0);
    upkeep_turn(&mut state, P0);
    let mut options = targets(&state, P0, "T14");
    options.sort_by_key(|t| match t {
        CardTarget::Province(p) => *p,
        _ => ProvinceIx(255),
    });
    let mut expected: Vec<CardTarget> = ["watchfire", "ironwood", "bell_hollow", "gravefen"]
        .iter()
        .map(|p| province(p))
        .collect();
    expected.sort_by_key(|t| match t {
        CardTarget::Province(p) => *p,
        _ => ProvinceIx(255),
    });
    assert_eq!(options, expected, "no capital, no controlled province");
    play(&mut state, P0, "T14", province("watchfire"));
    assert_eq!(
        special_at(&state, "watchfire"),
        Some(SpecialTokenKind::ScorchedEarth)
    );
}

#[test]
fn test_req_crd_t15_jade_tribute_honor_bonus() {
    let mut state = two_players();
    control(&mut state, P0, "jade_gate", 0);
    hold(&mut state, "T15", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "T15"), vec![province("jade_gate")]);
    play(&mut state, P0, "T15", province("jade_gate"));
    assert_eq!(
        special_at(&state, "jade_gate"),
        Some(SpecialTokenKind::HonorBonus)
    );
}

#[test]
fn test_req_crd_t16_pirate_coves_clears_face_up_on_bare_coast() {
    let mut state = two_players();
    control(&mut state, P1, "stillwater", 2);
    control(&mut state, P0, "lotus_steps", 1);
    special(&mut state, "lotus_steps", SpecialTokenKind::HonorBonus);
    control(&mut state, P1, "moonbridge", 0);
    control(&mut state, P1, "goldfield", 1); // landlocked
    hold(&mut state, "T16", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "T16"), vec![province("stillwater")]);
    play(&mut state, P0, "T16", province("stillwater"));
    assert_eq!(face_up(&state, "stillwater"), 0);
    assert_eq!(controller(&state, "stillwater"), Some(P1));
}

#[test]
fn test_req_crd_t18_recovered_arms_back_into_pool() {
    let mut state = two_players();
    let a = give(&mut state, P0, CombatTokenKind::Army, 1);
    let b = give(&mut state, P0, CombatTokenKind::Army, 1);
    let c = give(&mut state, P0, CombatTokenKind::Raid, 0);
    state.players[0].hand.retain(|t| ![a, b, c].contains(t));
    state.players[0].discard = vec![a, b, c];
    hold(&mut state, "T18", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(
        targets(&state, P0, "T18").len(),
        2 + 1 + 1,
        "two faces, one mixed pair, one same-face pair"
    );
    play(&mut state, P0, "T18", CardTarget::Discards(vec![a, c]));
    assert_eq!(state.players[0].discard, vec![b]);
    assert!(state.players[0].pool.contains(&a) && state.players[0].pool.contains(&c));
    assert_eq!(state.token_count(P0), 27);
}

#[test]
fn test_req_upk_04_card_without_target_is_not_playable() {
    let mut state = two_players();
    hold(&mut state, "T15", P0); // controls nothing
    upkeep_turn(&mut state, P0);
    assert!(targets(&state, P0, "T15").is_empty());
    assert_eq!(
        crate::apply(
            &mut state,
            P0,
            &Action::PlayRegionCard {
                card: RegionCardId::new("T15"),
                target: province("cedar_road"),
                sacrifice: None
            }
        ),
        Err(RuleError::InvalidTarget)
    );
}

#[test]
fn test_req_upk_04_play_resets_pass_count_and_moves_on() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    control(&mut state, P1, "stillwater", 0);
    hold(&mut state, "T01", P0);
    hold(&mut state, "T10", P1);
    upkeep_turn(&mut state, P0);
    play(&mut state, P0, "T01", province("watchfire"));
    assert_eq!(
        state.phase,
        Phase::RegionCards {
            turn: P1,
            passes_in_row: 0
        }
    );
}

#[test]
fn test_req_crd_01_played_card_is_gone_for_good() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    hold(&mut state, "T01", P0);
    upkeep_turn(&mut state, P0);
    play(&mut state, P0, "T01", province("watchfire"));
    for p in ["ironmouth", "watchfire", "ironwood", "greyfield"] {
        control(&mut state, P1, p, 0);
    }
    resolve(&mut state);
    assert_eq!(
        crate::view(&state, P1).region_cards[card_slot("T01")],
        RegionCardView::Played(RegionCardId::new("T01"))
    );
}

#[test]
fn test_req_crd_02_held_card_stays_hidden_until_played() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    hold(&mut state, "T01", P0);
    upkeep_turn(&mut state, P0);
    assert_eq!(
        crate::view(&state, P1).region_cards[card_slot("T01")],
        RegionCardView::HeldBy(P0)
    );
    let events = play(&mut state, P0, "T01", province("watchfire"));
    let public = events.iter().any(|e| {
        matches!(e.redacted_for(P1), Event::RegionCardPlayed { card, .. } if card.as_str() == "T01")
    });
    assert!(public, "a played card is public");
}

#[test]
fn test_req_crd_upkeep_card_not_played_in_placement() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    hold(&mut state, "T01", P0);
    placement_turn(&mut state, P0);
    assert!(targets(&state, P0, "T01").is_empty());
    assert_eq!(
        crate::apply(
            &mut state,
            P0,
            &Action::PlayRegionCard {
                card: RegionCardId::new("T01"),
                target: province("watchfire"),
                sacrifice: None
            }
        ),
        Err(RuleError::WrongTiming)
    );
}

// --- Blight cards (placement, sacrifice) -------------------------------------------

#[test]
fn test_req_crd_b01_grave_call_with_face_up_sacrifice() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 1);
    control(&mut state, P0, "watchfire", 0);
    hold(&mut state, "B01", P0);
    placement_turn(&mut state, P0);
    let sacrifices: Vec<Option<ProvinceIx>> = crate::legal_actions(&state, P0)
        .into_iter()
        .filter_map(|a| match a {
            Action::PlayRegionCard { sacrifice, .. } => Some(sacrifice),
            _ => None,
        })
        .collect();
    assert!(!sacrifices.is_empty());
    assert!(
        sacrifices.iter().all(|s| *s == Some(px("greyfield"))),
        "face-up first"
    );
    let options = targets(&state, P0, "B01");
    assert!(!options.contains(&province("ironmouth")), "capital");
    assert!(!options.contains(&province("watchfire")), "has control");
    assert_eq!(
        play_blight(&mut state, P0, "B01", province("cedar_road"), "watchfire"),
        Err(RuleError::InvalidSacrifice)
    );
    play_blight(&mut state, P0, "B01", province("cedar_road"), "greyfield").unwrap();
    assert_eq!(face_up(&state, "greyfield"), 0);
    assert_eq!(controller(&state, "cedar_road"), Some(P0));
    assert_eq!(
        state.phase,
        Phase::Placement { turn: P0 },
        "then place as usual"
    );
}

#[test]
fn test_req_crd_b01_face_down_sacrifice_and_none_without_control() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    hold(&mut state, "B01", P0);
    placement_turn(&mut state, P0);
    play_blight(&mut state, P0, "B01", province("cedar_road"), "watchfire").unwrap();
    assert_eq!(controller(&state, "watchfire"), None);

    let mut state = two_players();
    hold(&mut state, "B01", P0);
    placement_turn(&mut state, P0);
    assert!(targets(&state, P0, "B01").is_empty());
    assert_eq!(
        play_blight(&mut state, P0, "B01", province("cedar_road"), "watchfire"),
        Err(RuleError::InvalidSacrifice)
    );
}

#[test]
fn test_req_crd_b02_wailing_mists_discards_enemy_near_own_province() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 1);
    control(&mut state, P1, "cedar_road", 0);
    let near = put(
        &mut state,
        P1,
        CombatTokenKind::Bluff,
        0,
        border("cedar_road", "greyfield"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        inside("lotus_steps"),
    );
    hold(&mut state, "B02", P0);
    placement_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "B02"), vec![CardTarget::Stack(near)]);
    let events = play_blight(&mut state, P0, "B02", CardTarget::Stack(near), "greyfield").unwrap();
    assert!(has_event(&events, |e| matches!(
        e,
        Event::StackDiscardedByCard {
            source: CardDiscardSource::WailingMists,
            set_aside: true,
            ..
        }
    )));
    assert_eq!(state.players[1].set_aside.len(), 1, "REQ-RES-04");
}

#[test]
fn test_req_crd_b03_black_tide_removes_one_enemy_coastal_token() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 1);
    control(&mut state, P1, "stillwater", 1);
    control(&mut state, P1, "goldfield", 0);
    hold(&mut state, "B03", P0);
    placement_turn(&mut state, P0);
    assert_eq!(targets(&state, P0, "B03"), vec![province("stillwater")]);
    play_blight(&mut state, P0, "B03", province("stillwater"), "watchfire").unwrap();
    assert_eq!(face_up(&state, "stillwater"), 0);
    assert_eq!(controller(&state, "stillwater"), Some(P1));
}

#[test]
fn test_req_crd_b04_plague_winds_scorches_empty_province() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 1);
    special(&mut state, "bell_hollow", SpecialTokenKind::Shrine);
    hold(&mut state, "B04", P0);
    placement_turn(&mut state, P0);
    let options = targets(&state, P0, "B04");
    assert!(options.contains(&province("cedar_road")));
    assert!(
        !options.contains(&province("bell_hollow")),
        "has a special token"
    );
    assert!(!options.contains(&province("watchfire")), "has control");
    play_blight(&mut state, P0, "B04", province("cedar_road"), "watchfire").unwrap();
    assert_eq!(
        special_at(&state, "cedar_road"),
        Some(SpecialTokenKind::ScorchedEarth)
    );
}

#[test]
fn test_req_bat_08_sacrifice_makes_own_defender_illegal() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 0);
    let army = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        inside("watchfire"),
    );
    hold(&mut state, "B04", P0);
    placement_turn(&mut state, P0);
    play_blight(&mut state, P0, "B04", province("cedar_road"), "watchfire").unwrap();
    let events = resolve(&mut state);
    assert!(has_event(
        &events,
        |e| matches!(e, Event::StackIllegal { stack, .. } if *stack == army)
    ));
}

#[test]
fn test_req_spc_02_cards_never_target_peace_or_scorched() {
    let mut state = two_players();
    control(&mut state, P0, "watchfire", 1);
    special(&mut state, "watchfire", SpecialTokenKind::Peace);
    control(&mut state, P1, "stillwater", 1);
    special(&mut state, "stillwater", SpecialTokenKind::Peace);
    special(&mut state, "cedar_road", SpecialTokenKind::ScorchedEarth);
    for card in ["T15", "T08", "T11", "T07"] {
        hold(&mut state, card, P0);
    }
    upkeep_turn(&mut state, P0);
    let closed = [
        province("watchfire"),
        province("stillwater"),
        province("cedar_road"),
    ];
    for action in crate::legal_actions(&state, P0) {
        if let Action::PlayRegionCard { target, .. } = action {
            assert!(!closed.contains(&target), "{target:?}");
            if let CardTarget::Provinces(list) = target {
                assert!(!list.contains(&px("watchfire")));
            }
        }
    }
    assert_eq!(
        crate::apply(
            &mut state,
            P0,
            &Action::PlayRegionCard {
                card: RegionCardId::new("T07"),
                target: province("cedar_road"),
                sacrifice: None
            }
        ),
        Err(RuleError::InvalidTarget)
    );
}

// --- Scout, mystic, first-player card ----------------------------------------------

#[test]
fn test_req_cmp_04_scout_shows_token_to_scout_for_the_round() {
    let mut state = two_players();
    let target = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        4,
        inside("cedar_road"),
    );
    placement_turn(&mut state, P0);
    let events = act(&mut state, P0, Action::PlayScout(target));
    assert_eq!(state.players[0].scouts, 1);
    let face = state.tokens[state.stack(target).unwrap().base.index()].face;
    let mine = crate::view(&state, P0);
    assert_eq!(
        mine.stacks.iter().find(|s| s.id == target).unwrap().peeked,
        Some(face)
    );
    assert!(
        !crate::legal_actions(&state, P0).contains(&Action::PlayScout(target)),
        "already known"
    );
    let theirs = events.iter().find_map(|e| match e.redacted_for(P1) {
        Event::StackPeeked { face, .. } => Some(face),
        _ => None,
    });
    assert_eq!(theirs, Some(None));
    state.players[0].scouts = 0;
    assert_eq!(
        crate::apply(&mut state, P0, &Action::PlayScout(target)),
        Err(RuleError::NoScoutLeft)
    );
}

#[test]
fn test_req_cmp_04_mystic_reveals_and_discards() {
    let mut state = two_players();
    let target = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        4,
        inside("cedar_road"),
    );
    placement_turn(&mut state, P0);
    let events = act(&mut state, P0, Action::PlayMystic(target));
    assert!(state.stack(target).is_none());
    assert_eq!(in_discard(&state, P1, CombatTokenKind::Army), 1);
    assert_eq!(state.players[0].mystics, 0);
    let public = events.iter().any(|e| {
        matches!(
            e.redacted_for(P1),
            Event::StackDiscardedByCard {
                source: CardDiscardSource::Mystic,
                set_aside: false,
                ..
            }
        )
    });
    assert!(public);
    assert_eq!(state.token_count(P1), 27);
}

#[test]
fn test_req_res_04_bluff_hit_in_placement_set_aside_until_next_round() {
    let mut state = two_players();
    control(&mut state, P0, "ironmouth", 0);
    control(&mut state, P1, "silverpond", 0);
    let bluff = put(
        &mut state,
        P1,
        CombatTokenKind::Bluff,
        0,
        inside("cedar_road"),
    );
    give(&mut state, P1, CombatTokenKind::Army, 1);
    placement_turn(&mut state, P0);
    act(&mut state, P0, Action::PlayMystic(bluff));
    let token = state.players[1].set_aside[0];
    assert!(!state.players[1].hand.contains(&token));
    assert_eq!(
        crate::view(&state, P0).players[1].set_aside.len(),
        1,
        "shown face-up"
    );
    let mut events = Vec::new();
    upkeep::start_round(&mut state, rules(), &mut events);
    assert!(state.players[1].hand.contains(&token));
    assert!(state.players[1].set_aside.is_empty());
}

fn first_player_game() -> (GameState, StackId, StackId) {
    let mut state = three_players();
    control(&mut state, P0, "greyfield", 0);
    let near = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        border("cedar_road", "greyfield"),
    );
    let far = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("lotus_steps"),
    );
    placement_turn(&mut state, P0);
    (state, near, far)
}

#[test]
fn test_req_cmp_04_first_player_card_once_per_round_near_own_province() {
    let (mut state, near, far) = first_player_game();
    let offered: Vec<Action> = crate::legal_actions(&state, P0)
        .into_iter()
        .filter(|a| matches!(a, Action::UseFirstPlayerCard(_)))
        .collect();
    assert_eq!(offered, vec![Action::UseFirstPlayerCard(near)]);
    assert_eq!(
        crate::apply(&mut state, P0, &Action::UseFirstPlayerCard(far)),
        Err(RuleError::InvalidTarget)
    );
    act(&mut state, P0, Action::UseFirstPlayerCard(near));
    assert_eq!(in_discard(&state, P1, CombatTokenKind::Army), 1);
    assert!(crate::view(&state, P2).first_player_card_used);
    let again = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        3,
        border("cedar_road", "greyfield"),
    );
    assert_eq!(
        crate::apply(&mut state, P0, &Action::UseFirstPlayerCard(again)),
        Err(RuleError::FirstPlayerCardUnavailable)
    );
}

#[test]
fn test_req_cmp_04_first_player_card_only_first_player_and_not_in_2p() {
    let (mut state, near, _) = first_player_game();
    state.first_player = P2;
    assert_eq!(
        crate::apply(&mut state, P0, &Action::UseFirstPlayerCard(near)),
        Err(RuleError::FirstPlayerCardUnavailable)
    );

    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    let near = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        border("cedar_road", "greyfield"),
    );
    placement_turn(&mut state, P0);
    assert!(!crate::legal_actions(&state, P0).contains(&Action::UseFirstPlayerCard(near)));
}

#[test]
fn test_req_cln_02_blessed_stacks_immune_to_cards_and_abilities() {
    let mut state = scenario(&[Clan::Spider, Clan::Tortoise, Clan::Heron]);
    control(&mut state, P0, "greyfield", 1);
    let blessed = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        border("cedar_road", "greyfield"),
    );
    bless(&mut state, P1, blessed, 1);
    hold(&mut state, "B02", P0);
    placement_turn(&mut state, P0);
    let touches_blessed = |a: &Action| match a {
        Action::PlayScout(s)
        | Action::PlayMystic(s)
        | Action::UseFirstPlayerCard(s)
        | Action::UseClanAbility(AbilityUse::ManyEyes(s)) => *s == blessed,
        Action::PlayRegionCard { target, .. } => *target == CardTarget::Stack(blessed),
        _ => false,
    };
    assert!(!crate::legal_actions(&state, P0).iter().any(touches_blessed));
    for action in [
        Action::PlayScout(blessed),
        Action::PlayMystic(blessed),
        Action::UseFirstPlayerCard(blessed),
        Action::UseClanAbility(AbilityUse::ManyEyes(blessed)),
    ] {
        assert_eq!(
            crate::apply(&mut state, P0, &action),
            Err(RuleError::StackBlessed)
        );
    }
    assert_eq!(
        play_blight(
            &mut state,
            P0,
            "B02",
            CardTarget::Stack(blessed),
            "greyfield"
        ),
        Err(RuleError::InvalidTarget)
    );
}
