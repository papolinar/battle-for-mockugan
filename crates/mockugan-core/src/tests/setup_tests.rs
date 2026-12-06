use super::*;
use crate::error::RuleError;
use crate::state::RegionCardSlot;
use mockugan_data::cards::InitiativeKind;

fn clans(n: usize) -> Vec<Clan> {
    Clan::ALL[..n].to_vec()
}

#[test]
fn test_req_set_01_one_random_region_card_per_region() {
    let state = crate::new_game(config(&clans(3)), 11).unwrap();
    for region in rules().region_ixs() {
        let info = rules().region(region).unwrap();
        match &state.region_cards[region.index()] {
            RegionCardSlot::AtRegion(card) => assert!(info.cards.contains(card)),
            other => panic!("{} has {other:?}", info.id),
        }
    }
    let picks: Vec<_> = (0..20)
        .map(|seed| {
            crate::new_game(config(&clans(2)), seed)
                .unwrap()
                .region_cards
        })
        .collect();
    assert!(picks.iter().any(|p| p != &picks[0]), "card pick is random");
}

#[test]
fn test_req_set_01_bluff_in_hand_rest_in_pool() {
    let state = crate::new_game(config(&clans(4)), 3).unwrap();
    for player in state.player_ids() {
        let me = state.player(player).unwrap();
        assert_eq!(me.hand.len(), 1);
        assert_eq!(state.face(me.hand[0]).unwrap().kind, CombatTokenKind::Bluff);
        assert_eq!(me.pool.len(), 26);
        assert_eq!(state.token_count(player), 27);
    }
}

#[test]
fn test_req_set_01_scouts_and_mystic_dealt() {
    let state = crate::new_game(config(&clans(5)), 3).unwrap();
    for me in &state.players {
        assert_eq!((me.scouts, me.mystics), (2, 1));
    }
    assert_eq!(state.scout_supply, 0);
    assert_eq!(state.mystic_supply, 0);
}

#[test]
fn test_req_set_01_two_objectives_dealt_one_kept() {
    let mut state = crate::new_game(config(&clans(5)), 3).unwrap();
    let mut dealt: Vec<_> = state
        .players
        .iter()
        .flat_map(|p| p.objective_options.clone())
        .collect();
    assert_eq!(dealt.len(), 10);
    dealt.sort();
    dealt.dedup();
    assert_eq!(dealt.len(), 10, "no objective dealt twice");

    let offered = state.players[1].objective_options[1].clone();
    let other = state.players[0].objective_options[0].clone();
    assert_eq!(
        crate::apply(&mut state, P1, &Action::ChooseObjective(other)),
        Err(RuleError::ObjectiveNotOffered)
    );
    act(&mut state, P1, Action::ChooseObjective(offered.clone()));
    let me = state.player(P1).unwrap();
    assert_eq!(me.objective, Some(offered));
    assert!(me.objective_options.is_empty(), "the other leaves the game");
}

#[test]
fn test_req_set_01_control_in_each_capital() {
    let state = crate::new_game(config(&clans(3)), 3).unwrap();
    for player in state.player_ids() {
        let capital = rules().capital(state.clan(player).unwrap()).unwrap();
        let control = state.province(capital).unwrap().control.unwrap();
        assert_eq!(
            (control.player, control.face_down, control.face_up),
            (player, 1, 0)
        );
    }
    let controlled = state
        .provinces
        .iter()
        .filter(|p| p.control.is_some())
        .count();
    assert_eq!(controlled, 3, "unused clans' capitals stay empty");
}

#[test]
fn test_req_set_01_set_aside_control_by_player_count() {
    for (players, expected) in [(2, 11), (3, 7), (4, 5), (5, 4)] {
        let state = crate::new_game(config(&clans(players)), 3).unwrap();
        assert!(
            state
                .players
                .iter()
                .all(|p| p.setup_control_left == expected)
        );
    }
}

#[test]
fn test_req_set_01_initiative_deck_and_first_player() {
    for players in 2..=5 {
        let mut state = crate::new_game(config(&clans(players)), 5).unwrap();
        choose_objectives(&mut state);
        assert_eq!(state.initiative_deck.len(), 4);
        let neutrals = state
            .initiative_deck
            .iter()
            .filter(|id| id.as_str().starts_with('N'))
            .count();
        assert_eq!(neutrals, 5 - players);
        let first_clan = state.clan(state.first_player).unwrap();
        for id in &state.initiative_deck {
            let card = rules()
                .data
                .cards
                .initiative
                .iter()
                .find(|c| &c.id == id)
                .unwrap();
            if let InitiativeKind::Clan(clan) = card.kind {
                assert_ne!(clan, first_clan, "first player's card is removed");
                assert!(
                    state.players.iter().any(|p| p.clan == clan),
                    "only clans in play"
                );
            }
        }
        assert_eq!(
            state.phase,
            Phase::SetupControl {
                turn: state.first_player
            }
        );
    }
}

#[test]
fn test_req_set_01_setup_control_clockwise_from_first_player() {
    let mut state = crate::new_game(config(&clans(3)), 9).unwrap();
    choose_objectives(&mut state);
    let first = state.first_player;
    let mut order = Vec::new();
    while let Phase::SetupControl { turn } = state.phase {
        order.push(turn);
        let spots = crate::legal_actions(&state, turn);
        let capital = rules().capital(state.clan(P0).unwrap()).unwrap();
        assert!(
            !spots.contains(&Action::PlaceSetupControl(capital)),
            "taken provinces excluded"
        );
        let other = state.next_seat(turn);
        assert!(crate::legal_actions(&state, other).is_empty());
        assert_eq!(
            crate::apply(&mut state, other, &spots[0]),
            Err(RuleError::NotYourTurn)
        );
        act(&mut state, turn, spots[0].clone());
    }
    assert_eq!(order.len(), 21);
    assert_eq!(order[0], first);
    for pair in order.windows(2) {
        assert_eq!(pair[1], state.next_seat(pair[0]));
    }
    assert_eq!(state.round, 1);
    if let Phase::ReturnToken { turn } = state.phase {
        let action = crate::legal_actions(&state, turn)[0].clone();
        act(&mut state, turn, action);
    }
    assert_eq!(state.phase, Phase::Placement { turn: first });
    assert!(state.players.iter().all(|p| p.hand.len() == 6));
    for player in state.player_ids() {
        assert_eq!(state.control_tokens_on_board(player), 1 + 7);
    }
}

#[test]
fn test_req_set_01_setup_control_needs_empty_province() {
    let mut state = crate::new_game(config(&clans(2)), 9).unwrap();
    choose_objectives(&mut state);
    let turn = state.first_player;
    let capital = rules().capital(state.clan(turn).unwrap()).unwrap();
    assert_eq!(
        crate::apply(&mut state, turn, &Action::PlaceSetupControl(capital)),
        Err(RuleError::ProvinceTaken)
    );
    assert_eq!(
        crate::apply(
            &mut state,
            turn,
            &Action::PlaceSetupControl(ProvinceIx(200))
        ),
        Err(RuleError::UnknownProvince)
    );
}

#[test]
fn test_req_set_02_same_seed_same_game() {
    let a = crate::new_game(config(&clans(4)), 42).unwrap();
    let b = crate::new_game(config(&clans(4)), 42).unwrap();
    let c = crate::new_game(config(&clans(4)), 43).unwrap();
    assert_eq!(a, b);
    assert_ne!(a, c);
}

#[test]
fn rejects_bad_player_counts_and_duplicate_clans() {
    for clans in [
        vec![Clan::Tiger],
        Clan::ALL[..6].to_vec(),
        vec![Clan::Tiger, Clan::Tiger],
    ] {
        assert!(matches!(
            crate::new_game(config(&clans), 1),
            Err(RuleError::InvalidConfig(_))
        ));
    }
}
