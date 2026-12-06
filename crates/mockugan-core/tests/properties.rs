//! Property tests (REQ-TST-02) over random games, using only the public API.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mockugan_core::random_play::random_action;
use mockugan_core::rng::GameRng;
use mockugan_core::{
    AbilityUse, Action, CardTarget, GameConfig, GameState, PlayerId, ProvinceIx, Spot, StackId,
    TokenId, apply, legal_actions, new_game,
};
use mockugan_data::ids::{Clan, ObjectiveId, RegionCardId};
use proptest::prelude::*;

const TOKENS_PER_PLAYER: usize = 27;

fn clans(players: usize, seed: u64) -> GameConfig {
    let mut clans = Clan::ALL.to_vec();
    GameRng::seeded(seed).shuffle(&mut clans);
    clans.truncate(players);
    GameConfig { clans }
}

/// Plays a random game, calling `check` before every action.
fn walk(players: usize, seed: u64, mut check: impl FnMut(&GameState, PlayerId)) -> GameState {
    let mut state = new_game(clans(players, seed), seed).unwrap();
    let mut rng = GameRng::seeded(seed ^ 0xabcd);
    while !state.is_over() {
        let player = state.players_to_act()[0];
        check(&state, player);
        let action = random_action(&state, player, &mut rng, 20).expect("someone can act");
        apply(&mut state, player, &action).unwrap();
    }
    state
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn test_req_tst_02_token_conservation(players in 2usize..=5, seed in any::<u64>()) {
        let state = walk(players, seed, |state, _| {
            for p in state.player_ids() {
                assert_eq!(state.token_count(p), TOKENS_PER_PLAYER);
            }
        });
        for p in state.player_ids() {
            prop_assert_eq!(state.token_count(p), TOKENS_PER_PLAYER);
        }
    }

    #[test]
    fn test_req_tst_02_legal_actions_are_all_accepted(players in 2usize..=5, seed in any::<u64>()) {
        let mut sampler = GameRng::seeded(seed);
        walk(players, seed, |state, player| {
            let actions = legal_actions(state, player);
            assert!(!actions.is_empty(), "the player to act always has a move");
            for _ in 0..6 {
                let action = sampler.pick(&actions).unwrap();
                let mut copy = state.clone();
                if let Err(error) = apply(&mut copy, player, action) {
                    panic!("legal {action:?} rejected: {error}");
                }
            }
            for other in state.player_ids().filter(|p| !state.players_to_act().contains(p)) {
                assert!(legal_actions(state, other).is_empty());
            }
        });
    }

    #[test]
    fn test_req_tst_02_apply_never_panics_and_rejects_atomically(
        players in 2usize..=5,
        seed in any::<u64>(),
        probes in proptest::collection::vec(arbitrary_action(), 1..40),
        actor in 0u8..7,
    ) {
        let mut probe = probes.into_iter().cycle();
        walk(players, seed, |state, _| {
            let action = probe.next().unwrap();
            let mut copy = state.clone();
            if apply(&mut copy, PlayerId(actor), &action).is_err() {
                assert_eq!(&copy, state, "rejected action changed the state");
            }
        });
    }
}

fn arbitrary_spot() -> impl Strategy<Value = Spot> {
    prop_oneof![
        any::<u8>().prop_map(|p| Spot::Province(ProvinceIx(p % 40))),
        any::<u8>().prop_map(|p| Spot::Sea(ProvinceIx(p % 40))),
        (any::<u8>(), any::<u8>()).prop_map(|(a, b)| Spot::Border {
            from: ProvinceIx(a % 40),
            to: ProvinceIx(b % 40)
        }),
    ]
}

fn arbitrary_action() -> impl Strategy<Value = Action> {
    let token = (0u16..160).prop_map(TokenId);
    let stack = (0u16..40).prop_map(StackId);
    prop_oneof![
        (0u8..14).prop_map(|n| Action::ChooseObjective(ObjectiveId::new(format!("O{n:02}")))),
        any::<u8>().prop_map(|p| Action::PlaceSetupControl(ProvinceIx(p))),
        Just(Action::PassRegionCard),
        (
            0u8..22,
            arbitrary_target(),
            proptest::option::of(any::<u8>())
        )
            .prop_map(|(n, target, sacrifice)| Action::PlayRegionCard {
                card: RegionCardId::new(if n < 18 {
                    format!("T{:02}", n + 1)
                } else {
                    format!("B{:02}", n - 17)
                }),
                target,
                sacrifice: sacrifice.map(|p| ProvinceIx(p % 40)),
            }),
        (token.clone(), arbitrary_spot())
            .prop_map(|(token, spot)| Action::PlaceToken { token, spot }),
        (token, stack.clone()).prop_map(|(token, stack)| Action::PlaceBlessing { token, stack }),
        stack.clone().prop_map(Action::PlayScout),
        stack.clone().prop_map(Action::PlayMystic),
        stack.clone().prop_map(Action::UseFirstPlayerCard),
        (0u16..160).prop_map(|t| Action::UseClanAbility(AbilityUse::CoiledMind {
            returned: TokenId(t)
        })),
        stack
            .clone()
            .prop_map(|s| Action::UseClanAbility(AbilityUse::ManyEyes(s))),
        (stack.clone(), stack)
            .prop_map(|(a, b)| Action::UseClanAbility(AbilityUse::SwiftRotation(a, b))),
    ]
}

fn arbitrary_target() -> impl Strategy<Value = CardTarget> {
    let province = any::<u8>().prop_map(|p| ProvinceIx(p % 40));
    prop_oneof![
        Just(CardTarget::None),
        province.clone().prop_map(CardTarget::Province),
        proptest::collection::vec(province.clone(), 0..3).prop_map(CardTarget::Provinces),
        (province.clone(), province)
            .prop_map(|(mine, theirs)| CardTarget::Exchange { mine, theirs }),
        (0u8..6).prop_map(|p| CardTarget::Player(PlayerId(p))),
        proptest::collection::vec((0u16..160).prop_map(TokenId), 0..3)
            .prop_map(CardTarget::Discards),
        (0u16..40).prop_map(|s| CardTarget::Stack(StackId(s))),
    ]
}

#[test]
fn test_req_arc_02_state_round_trips_through_serde() {
    walk(3, 99, |state, _| {
        let text = ron::to_string(state).unwrap();
        let back: GameState = ron::from_str(&text).unwrap();
        assert_eq!(&back, state);
    });
}
