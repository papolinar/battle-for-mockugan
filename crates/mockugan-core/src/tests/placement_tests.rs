use super::*;
use crate::action::AbilityUse;
use crate::error::RuleError;
use crate::random_play::random_action;
use crate::rng::GameRng;

/// Plays setup and round 1 placement with random type-legal actions; returns round 1 events.
fn play_round_1(players: usize, seed: u64) -> (GameState, Vec<Event>) {
    let mut state = crate::new_game(config(&Clan::ALL[..players]), seed).unwrap();
    let mut rng = GameRng::seeded(seed);
    let mut events = Vec::new();
    while state.round < 2 {
        let player = state.players_to_act()[0];
        let action = random_action(&state, player, &mut rng, 0).unwrap();
        events.extend(act(&mut state, player, action));
    }
    (state, events)
}

#[test]
fn test_req_plc_01_one_token_per_turn_clockwise_until_one_left() {
    let (_, events) = play_round_1(4, 21);
    let start = events
        .iter()
        .position(|e| matches!(e, Event::PlacementStarted { .. }))
        .unwrap();
    let Event::PlacementStarted { first } = events[start] else {
        unreachable!()
    };
    let placers: Vec<PlayerId> = events[start..]
        .iter()
        .filter_map(|e| match e {
            Event::TokenPlaced { player, .. } | Event::BlessingPlaced { player, .. } => {
                Some(*player)
            }
            _ => None,
        })
        .collect();
    assert_eq!(placers.len(), 4 * 5, "hand of 6 means 5 placements each");
    for (i, player) in placers.iter().enumerate() {
        assert_eq!(player.index(), (first.index() + i) % 4);
    }
}

#[test]
fn test_req_plc_01_last_token_is_kept() {
    let mut state = two_players();
    let bluff = state.players[0].hand[0];
    assert_eq!(
        crate::apply(
            &mut state,
            P0,
            &Action::PlaceToken {
                token: bluff,
                spot: inside("cedar_road")
            }
        ),
        Err(RuleError::MustKeepLastToken)
    );
    assert!(crate::legal_actions(&state, P0).is_empty());
}

#[test]
fn test_req_plc_03_short_hand_skips_turns() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "silverpond", 0);
    let a = give(&mut state, P0, CombatTokenKind::Shinobi, 1);
    for strength in [1, 1, 2] {
        give(&mut state, P1, CombatTokenKind::Army, strength);
    }
    act(
        &mut state,
        P0,
        Action::PlaceToken {
            token: a,
            spot: inside("cedar_road"),
        },
    );
    for _ in 0..3 {
        assert_eq!(
            state.phase,
            Phase::Placement { turn: P1 },
            "P0 is down to 1 and skips"
        );
        let action = crate::legal_actions(&state, P1)
            .into_iter()
            .find(|a| matches!(a, Action::PlaceToken { .. }))
            .unwrap();
        act(&mut state, P1, action);
    }
    assert_eq!(state.round, 2, "resolution ran once nobody could place");
}

#[test]
fn test_req_res_03_kept_token_stays_for_next_round() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "silverpond", 0);
    let kept = give(&mut state, P0, CombatTokenKind::Army, 5);
    let placed = give(&mut state, P0, CombatTokenKind::Shinobi, 1);
    let bluff = state.players[0].hand[0];
    act(
        &mut state,
        P0,
        Action::PlaceToken {
            token: placed,
            spot: inside("cedar_road"),
        },
    );
    act(
        &mut state,
        P0,
        Action::PlaceToken {
            token: bluff,
            spot: inside("greyfield"),
        },
    );
    assert_eq!(state.round, 2);
    assert!(state.players[0].hand.contains(&kept));
    assert!(
        state.players[0].hand.contains(&bluff),
        "bluff returns to hand"
    );
}

#[test]
fn test_req_plc_02_turn_start_plays_only_on_your_turn() {
    let mut state = two_players();
    give(&mut state, P0, CombatTokenKind::Army, 1);
    for action in [
        Action::PlayScout(StackId(0)),
        Action::PlayMystic(StackId(0)),
        Action::UseFirstPlayerCard(StackId(0)),
        Action::UseClanAbility(AbilityUse::ManyEyes(StackId(0))),
    ] {
        assert_eq!(
            crate::apply(&mut state, P1, &action),
            Err(RuleError::NotYourTurn)
        );
        assert!(crate::apply(&mut state, P0, &action).is_err(), "no stack 0");
    }
}

#[test]
fn rejected_actions_leave_state_unchanged() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    let army = give(&mut state, P0, CombatTokenKind::Army, 1);
    let before = state.clone();
    let bad = [
        Action::PlaceToken {
            token: army,
            spot: border("watchfire", "mothglade"),
        },
        Action::PlaceToken {
            token: TokenId(9999),
            spot: inside("greyfield"),
        },
        Action::PlaceBlessing {
            token: army,
            stack: StackId(3),
        },
        Action::PassRegionCard,
        Action::PlaceSetupControl(px("greyfield")),
    ];
    for action in bad {
        assert!(crate::apply(&mut state, P0, &action).is_err(), "{action:?}");
        assert_eq!(state, before);
    }
}
