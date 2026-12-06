//! Dev mode (SPEC §14.9, REQ-DEV-01..03).

use super::*;
use crate::dev::{DevAction, reveal_all};
use crate::error::RuleError;
use crate::ids::RegionIx;
use crate::random_play::{play_random_game, random_action};
use crate::replay::Replay;
use crate::rng::GameRng;
use crate::state::RegionCardSlot;

fn dev(state: &mut GameState, player: PlayerId, action: DevAction) -> Vec<Event> {
    act(state, player, Action::Dev(action))
}

/// A real game (setup done by random play) at its first placement turn.
fn real_game_at_placement(seed: u64) -> (GameState, Replay) {
    let config = config(&[Clan::Tortoise, Clan::Heron, Clan::Serpent]);
    let mut state = crate::new_game(config.clone(), seed).unwrap();
    let mut replay = Replay::new(config, seed);
    let mut rng = GameRng::seeded(seed);
    while !matches!(state.phase, Phase::Placement { .. }) {
        let player = state.players_to_act()[0];
        let action = random_action(&state, player, &mut rng, 0).unwrap();
        act(&mut state, player, action.clone());
        replay.actions.push((player, action));
    }
    (state, replay)
}

#[test]
fn test_req_dev_01_dev_actions_need_the_dev_flag() {
    let mut state = two_players();
    let unlimited = Action::Dev(DevAction::SetUnlimited {
        scouts: true,
        mystics: false,
    });
    assert_eq!(
        crate::apply(&mut state, P0, &unlimited),
        Err(RuleError::NotDevGame)
    );
    assert!(!crate::view(&state, P0).dev_game);
    dev(&mut state, P0, DevAction::Enable);
    assert!(crate::view(&state, P0).dev_game);
    assert!(crate::view(&state, P1).dev_game, "the flag is public");
    assert!(crate::apply(&mut state, P0, &unlimited).is_ok());
}

#[test]
fn test_req_dev_01_dev_actions_are_never_offered() {
    let config = config(&[Clan::Tortoise, Clan::Heron, Clan::Serpent]);
    let mut state = crate::new_game(config, 3).unwrap();
    dev(&mut state, P0, DevAction::Enable);
    let mut rng = GameRng::seeded(3);
    while !state.is_over() {
        for player in state.player_ids() {
            assert!(
                !crate::legal_actions(&state, player)
                    .iter()
                    .any(|a| matches!(a, Action::Dev(_)))
            );
        }
        let player = state.players_to_act()[0];
        let action = random_action(&state, player, &mut rng, 10).unwrap();
        act(&mut state, player, action);
    }
    let over = Action::Dev(DevAction::EndRound);
    assert_eq!(
        crate::apply(&mut state, P0, &over),
        Err(RuleError::GameOver)
    );
}

#[test]
fn test_req_dev_02_dev_actions_replay() {
    let (mut state, mut replay) = real_game_at_placement(5);
    let turn = state.players_to_act()[0];
    let other = state.next_seat(turn);
    let dev_steps = [
        (other, DevAction::Enable),
        (
            other,
            DevAction::SetUnlimited {
                scouts: true,
                mystics: true,
            },
        ),
        (
            turn,
            DevAction::SetSpecial {
                province: ProvinceIx(0),
                special: Some(SpecialTokenKind::Shrine),
            },
        ),
        (other, DevAction::EndRound),
    ];
    for (player, action) in dev_steps {
        dev(&mut state, player, action.clone());
        replay.actions.push((player, Action::Dev(action)));
    }
    let mut rng = GameRng::seeded(9);
    for _ in 0..40 {
        if state.is_over() {
            break;
        }
        let player = state.players_to_act()[0];
        let action = random_action(&state, player, &mut rng, 10).unwrap();
        act(&mut state, player, action.clone());
        replay.actions.push((player, action));
    }
    let text = ron::to_string(&replay).unwrap();
    let loaded: Replay = ron::from_str(&text).unwrap();
    let (replayed, _) = loaded.play().unwrap();
    assert_eq!(replayed, state);
    assert!(state.dev.is_some());
}

#[test]
fn test_req_dev_02_dev_actions_ignore_turn_order() {
    let mut state = two_players();
    assert_eq!(state.players_to_act(), vec![P0]);
    dev(&mut state, P1, DevAction::Enable);
    let events = dev(
        &mut state,
        P1,
        DevAction::SetControl {
            province: px("greyfield"),
            control: Some(Control {
                player: P1,
                face_down: 2,
                face_up: 1,
            }),
        },
    );
    assert!(matches!(
        events[0],
        Event::DevActionApplied { player: P1, .. }
    ));
    assert_eq!(controller(&state, "greyfield"), Some(P1));
    assert_eq!(state.players_to_act(), vec![P0], "the turn didn't move");
}

#[test]
fn test_req_dev_03_unlimited_scouts_and_mystics() {
    let mut state = two_players();
    give(&mut state, P0, CombatTokenKind::Army, 2);
    give(&mut state, P0, CombatTokenKind::Army, 2);
    let target = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        inside("greyfield"),
    );
    let other = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("coilspire"),
    );
    state.players[0].scouts = 0;
    state.players[0].mystics = 0;
    dev(&mut state, P0, DevAction::Enable);
    dev(
        &mut state,
        P0,
        DevAction::SetUnlimited {
            scouts: true,
            mystics: true,
        },
    );
    assert_eq!((state.players[0].scouts, state.players[0].mystics), (1, 1));
    assert_eq!(state.players[1].scouts, state.players[1].scouts.min(2));
    act(&mut state, P0, Action::PlayScout(target));
    assert_eq!(state.players[0].scouts, 1, "scout refilled");
    act(&mut state, P0, Action::PlayMystic(other));
    assert_eq!(state.players[0].mystics, 1, "mystic refilled");
    dev(
        &mut state,
        P0,
        DevAction::SetUnlimited {
            scouts: false,
            mystics: false,
        },
    );
    if matches!(state.phase, Phase::Placement { turn: P0 }) {
        act(&mut state, P0, Action::PlayScout(target));
        assert_eq!(state.players[0].scouts, 0, "back to normal");
    }
}

#[test]
fn test_req_dev_03_swap_forces_a_bluff() {
    let mut state = two_players();
    let stack = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        3,
        inside("greyfield"),
    );
    let army = state.stacks[0].base;
    let bluff = state.players[1].hand[0];
    let blessing = give(&mut state, P1, CombatTokenKind::Blessing, 1);
    let before = state.token_count(P1);
    dev(&mut state, P0, DevAction::Enable);
    let bad = Action::Dev(DevAction::SwapPlacedToken {
        stack,
        token: blessing,
    });
    assert!(crate::apply(&mut state, P0, &bad).is_err());
    let foreign = Action::Dev(DevAction::SwapPlacedToken {
        stack,
        token: state.players[0].hand[0],
    });
    assert_eq!(
        crate::apply(&mut state, P0, &foreign),
        Err(RuleError::TokenNotInHand)
    );
    dev(
        &mut state,
        P0,
        DevAction::SwapPlacedToken {
            stack,
            token: bluff,
        },
    );
    assert_eq!(state.stacks[0].base, bluff);
    assert!(state.players[1].hand.contains(&army));
    assert_eq!(state.token_count(P1), before);
}

#[test]
fn test_req_dev_03_board_editor_control_specials_cards() {
    let mut state = crate::new_game(config(&[Clan::Tortoise, Clan::Heron]), 4).unwrap();
    dev(&mut state, P0, DevAction::Enable);
    let goldfield = px("greyfield");
    dev(
        &mut state,
        P0,
        DevAction::SetControl {
            province: goldfield,
            control: Some(Control {
                player: P1,
                face_down: 0,
                face_up: 2,
            }),
        },
    );
    assert_eq!(
        state.provinces[goldfield.index()].control.unwrap().face_up,
        2
    );
    dev(
        &mut state,
        P0,
        DevAction::SetControl {
            province: goldfield,
            control: None,
        },
    );
    assert_eq!(state.controller(goldfield), None);

    let supply = |state: &GameState| {
        state
            .special_supply
            .iter()
            .find(|(k, _)| *k == SpecialTokenKind::Peace)
            .map_or(0, |(_, n)| *n)
    };
    let peace = supply(&state);
    dev(
        &mut state,
        P0,
        DevAction::SetSpecial {
            province: goldfield,
            special: Some(SpecialTokenKind::Peace),
        },
    );
    assert_eq!(state.special(goldfield), Some(SpecialTokenKind::Peace));
    assert_eq!(supply(&state), peace.saturating_sub(1));
    dev(
        &mut state,
        P0,
        DevAction::SetSpecial {
            province: goldfield,
            special: None,
        },
    );
    assert_eq!(state.special(goldfield), None);
    assert_eq!(supply(&state), peace.max(1));

    let region = state
        .region_cards
        .iter()
        .position(|s| matches!(s, RegionCardSlot::AtRegion(_)))
        .map(|i| RegionIx(i as u8))
        .unwrap();
    dev(
        &mut state,
        P0,
        DevAction::SetRegionCard {
            region,
            holder: Some(P1),
        },
    );
    assert_eq!(state.region_cards_held(P1), 1);
    dev(
        &mut state,
        P0,
        DevAction::SetRegionCard {
            region,
            holder: None,
        },
    );
    assert_eq!(state.region_cards_held(P1), 0);
    let empty = state
        .region_cards
        .iter()
        .position(|s| matches!(s, RegionCardSlot::Empty));
    if let Some(i) = empty {
        let action = Action::Dev(DevAction::SetRegionCard {
            region: RegionIx(i as u8),
            holder: Some(P0),
        });
        assert!(crate::apply(&mut state, P0, &action).is_err());
    }
}

#[test]
fn test_req_dev_03_end_round_and_jump_to_round() {
    let (mut state, _) = real_game_at_placement(8);
    assert_eq!(state.round, 1);
    dev(&mut state, P0, DevAction::Enable);
    let events = dev(&mut state, P0, DevAction::EndRound);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::RoundEnded { round: 1 }))
    );
    assert_eq!(state.round, 2);
    let end = Action::Dev(DevAction::EndRound);
    if !matches!(state.phase, Phase::Placement { .. }) {
        assert_eq!(
            crate::apply(&mut state, P0, &end),
            Err(RuleError::WrongPhase)
        );
    }
    let back = Action::Dev(DevAction::JumpToRound(2));
    assert_eq!(
        crate::apply(&mut state, P0, &back),
        Err(RuleError::InvalidTarget)
    );
    let too_far = Action::Dev(DevAction::JumpToRound(6));
    assert!(crate::apply(&mut state, P0, &too_far).is_err());
    let counts: Vec<usize> = state.player_ids().map(|p| state.token_count(p)).collect();
    dev(&mut state, P0, DevAction::JumpToRound(5));
    assert_eq!(state.round, 5);
    assert!(!state.is_over());
    let after: Vec<usize> = state.player_ids().map(|p| state.token_count(p)).collect();
    assert_eq!(after, counts);
}

#[test]
fn test_req_dev_03_reveal_all_only_in_dev_games() {
    let (mut state, _) = real_game_at_placement(2);
    assert!(reveal_all(&state).is_none());
    dev(&mut state, P0, DevAction::Enable);
    let reveal = reveal_all(&state).unwrap();
    for (i, player) in reveal.players.iter().enumerate() {
        let real = &state.players[i];
        assert_eq!(player.hand.len(), real.hand.len());
        assert_eq!(player.pool.len(), real.pool.len());
        assert_eq!(player.objective, real.objective);
    }
    assert_eq!(reveal.initiative_deck.len(), state.initiative_deck.len());
}

/// AIs see only views: a dev game's view differs from a normal one only by the flag
/// (REQ-DEV-03: dev-only information never reaches a `PlayerView`).
#[test]
fn test_req_dev_03_views_carry_no_dev_information() {
    let normal = play_random_game(config(&[Clan::Tortoise, Clan::Heron]), 6, 6, 10).unwrap();
    let mut flagged = normal.state.clone();
    flagged.dev = Some(crate::dev::DevState {
        unlimited_scouts: vec![P0],
        unlimited_mystics: vec![P1],
    });
    for player in flagged.player_ids() {
        let mut seen = crate::view(&flagged, player);
        assert!(seen.dev_game);
        seen.dev_game = false;
        assert_eq!(seen, crate::view(&normal.state, player));
    }
}
