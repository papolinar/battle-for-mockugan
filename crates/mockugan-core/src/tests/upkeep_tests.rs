use super::*;
use crate::action::CardTarget;
use crate::error::RuleError;
use crate::state::RegionCardSlot;
use crate::upkeep;
use mockugan_data::cards::NeutralInitiative;
use mockugan_data::ids::{InitiativeCardId, RegionCardId};

fn start_round_2(state: &mut GameState, top_card: &str) -> Vec<Event> {
    state.round = 1;
    state.initiative_deck = vec![InitiativeCardId::new(top_card)];
    let mut events = Vec::new();
    upkeep::start_round(state, rules(), &mut events);
    events
}

#[test]
fn test_req_upk_01_clan_card_sets_first_player() {
    let mut state = three_players();
    control(&mut state, P0, "ironmouth", 0);
    control(&mut state, P1, "silverpond", 0);
    control(&mut state, P2, "coilspire", 0);
    let events = start_round_2(&mut state, "I03"); // Serpent Banner
    assert_eq!(state.first_player, P2);
    assert!(has_event(&events, |e| matches!(
        e,
        Event::InitiativeRevealed {
            first_player: P2,
            ..
        }
    )));
}

#[test]
fn test_req_upk_01_clan_not_in_play_keeps_first_player() {
    let mut state = three_players();
    control(&mut state, P0, "ironmouth", 0);
    state.first_player = P1;
    start_round_2(&mut state, "I07"); // Horse Banner, Horse not in play
    assert_eq!(state.first_player, P1);
}

#[test]
fn test_req_upk_01_skipped_in_round_1() {
    let mut state = three_players();
    state.round = 0;
    state.initiative_deck = vec![InitiativeCardId::new("I03")];
    let mut events = Vec::new();
    upkeep::start_round(&mut state, rules(), &mut events);
    assert_eq!(state.round, 1);
    assert_eq!(state.initiative_deck.len(), 1);
    assert!(!has_event(&events, |e| matches!(
        e,
        Event::InitiativeRevealed { .. }
    )));
}

#[test]
fn test_req_upk_01_neutral_card_sole_leader() {
    let mut state = three_players();
    control(&mut state, P1, "silverpond", 0);
    control(&mut state, P1, "stillwater", 0);
    control(&mut state, P2, "coilspire", 3);
    assert_eq!(
        upkeep::neutral_leader(&state, NeutralInitiative::MostProvinces),
        P1
    );
    assert_eq!(
        upkeep::neutral_leader(&state, NeutralInitiative::MostControlTokens),
        P2
    );
    start_round_2(&mut state, "N02");
    assert_eq!(state.first_player, P1);
}

#[test]
fn test_req_upk_01_sole_leader_already_first_stays() {
    let mut state = three_players();
    state.first_player = P1;
    control(&mut state, P1, "silverpond", 0);
    assert_eq!(
        upkeep::neutral_leader(&state, NeutralInitiative::MostProvinces),
        P1
    );
}

#[test]
fn test_req_upk_01_neutral_tie_drops_current_first_player() {
    let mut state = three_players();
    state.first_player = P1;
    control(&mut state, P1, "silverpond", 0);
    control(&mut state, P2, "coilspire", 0);
    assert_eq!(
        upkeep::neutral_leader(&state, NeutralInitiative::MostProvinces),
        P2
    );
}

#[test]
fn test_req_upk_01_neutral_tie_goes_counter_clockwise() {
    let mut state = scenario(&[Clan::Tortoise, Clan::Heron, Clan::Serpent, Clan::Tiger]);
    // Everyone ties at 0 region cards; current first is P1 and drops out.
    // Counter-clockwise from P1: P0 first.
    state.first_player = P1;
    assert_eq!(
        upkeep::neutral_leader(&state, NeutralInitiative::MostRegionCards),
        P0
    );
    // P2 and P3 tie; from P0 counter-clockwise: P3 comes before P2.
    state.first_player = P0;
    control(&mut state, PlayerId(2), "coilspire", 0);
    control(&mut state, PlayerId(3), "pridehold", 0);
    assert_eq!(
        upkeep::neutral_leader(&state, NeutralInitiative::MostProvinces),
        PlayerId(3)
    );
}

#[test]
fn test_req_upk_01_rising_dynasty_counts_held_and_played_cards() {
    let mut state = three_players();
    state.players[2].region_cards_played = 1;
    state.region_cards[0] = RegionCardSlot::Held {
        card: RegionCardId::new("T01"),
        by: P1,
    };
    state.region_cards[1] = RegionCardSlot::Held {
        card: RegionCardId::new("T05"),
        by: P1,
    };
    assert_eq!(
        upkeep::neutral_leader(&state, NeutralInitiative::MostRegionCards),
        P1
    );
}

#[test]
fn test_req_upk_02_ronin_without_control_tokens() {
    let mut state = two_players();
    control(&mut state, P0, "ironmouth", 0);
    let events = start_round_2(&mut state, "I01");
    assert!(!state.players[0].ronin);
    assert!(state.players[1].ronin);
    assert!(has_event(&events, |e| matches!(
        e,
        Event::BecameRonin { player: P1 }
    )));

    control(&mut state, P1, "silverpond", 0);
    state.round = 2;
    state.initiative_deck = vec![InitiativeCardId::new("I01")];
    upkeep::start_round(&mut state, rules(), &mut Vec::new());
    assert!(
        !state.players[1].ronin,
        "ronin ends at an upkeep with control"
    );
}

#[test]
fn test_req_upk_03_draw_up_to_six_counting_kept_tokens() {
    let mut state = two_players();
    control(&mut state, P0, "ironmouth", 0);
    control(&mut state, P1, "silverpond", 0);
    give(&mut state, P0, CombatTokenKind::Army, 5); // kept from last round
    start_round_2(&mut state, "I01");
    assert_eq!(state.players[0].hand.len(), 6);
    assert_eq!(state.players[0].pool.len(), 26 - 5);
    assert_eq!(state.players[1].hand.len(), 6);
}

#[test]
fn test_req_upk_03_empty_pool_holds_fewer() {
    let mut state = two_players();
    control(&mut state, P0, "ironmouth", 0);
    let pool = std::mem::take(&mut state.players[0].pool);
    state.players[0].discard = pool[2..].to_vec();
    state.players[0].pool = pool[..2].to_vec();
    start_round_2(&mut state, "I01");
    assert_eq!(state.players[0].hand.len(), 3);
    assert_eq!(state.token_count(P0), 27);
}

#[test]
fn test_req_upk_04_card_holders_pass_in_turn_order() {
    let mut state = three_players();
    control(&mut state, P0, "ironmouth", 0);
    control(&mut state, P1, "silverpond", 0);
    control(&mut state, P2, "coilspire", 0);
    state.region_cards[0] = RegionCardSlot::Held {
        card: RegionCardId::new("T01"),
        by: P2,
    };
    start_round_2(&mut state, "I01"); // P0 first; P0 and P1 hold nothing
    let returned = state.players[2].hand[1];
    act(
        &mut state,
        P2,
        Action::UseClanAbility(crate::action::AbilityUse::CoiledMind { returned }),
    );
    assert_eq!(
        state.phase,
        Phase::RegionCards {
            turn: P2,
            passes_in_row: 2
        }
    );
    assert_eq!(
        crate::legal_actions(&state, P2),
        vec![
            Action::PassRegionCard,
            Action::PlayRegionCard {
                card: RegionCardId::new("T01"),
                target: CardTarget::Province(px("coilspire")),
                sacrifice: None,
            }
        ]
    );
    assert_eq!(
        crate::apply(
            &mut state,
            P1,
            &Action::PlayRegionCard {
                card: RegionCardId::new("T01"),
                target: CardTarget::Province(px("coilspire")),
                sacrifice: None,
            }
        ),
        Err(RuleError::NotYourTurn)
    );
    act(&mut state, P2, Action::PassRegionCard);
    assert_eq!(state.phase, Phase::Placement { turn: P0 });
}

#[test]
fn test_req_upk_04_blight_cards_not_played_in_upkeep() {
    let mut state = two_players();
    control(&mut state, P0, "ironmouth", 0);
    control(&mut state, P1, "silverpond", 0);
    let north_blight = rules()
        .region_ix(&mockugan_data::ids::RegionId::new("north_blight"))
        .unwrap();
    state.region_cards[north_blight.index()] = RegionCardSlot::Held {
        card: RegionCardId::new("B01"),
        by: P1,
    };
    start_round_2(&mut state, "I01");
    assert!(
        matches!(state.phase, Phase::Placement { .. }),
        "no upkeep card, no pause"
    );
}
