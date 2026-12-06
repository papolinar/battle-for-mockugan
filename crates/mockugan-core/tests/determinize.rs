//! A view rebuilt into a full state shows the same view and the same legal actions
//! (REQ-AI-01: AIs decide from their view alone).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mockugan_core::random_play::random_action;
use mockugan_core::rng::GameRng;
use mockugan_core::{
    GameConfig, GameState, PlayerId, apply, determinize, hidden_tokens, legal_actions,
    legal_actions_from_view, new_game, view,
};
use mockugan_data::ids::Clan;
use proptest::prelude::*;

const TOKENS_PER_PLAYER: usize = 27;

fn random_game(players: usize, seed: u64, mut check: impl FnMut(&GameState, PlayerId)) {
    let mut clans = Clan::ALL.to_vec();
    GameRng::seeded(seed).shuffle(&mut clans);
    clans.truncate(players);
    let mut state = new_game(GameConfig { clans }, seed).unwrap();
    let mut rng = GameRng::seeded(seed ^ 0x77);
    while !state.is_over() {
        let player = state.players_to_act()[0];
        check(&state, player);
        let action = random_action(&state, player, &mut rng, 20).unwrap();
        apply(&mut state, player, &action).unwrap();
    }
    check(&state, PlayerId(0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn test_req_ai_01_determinized_state_shows_the_same_view(
        players in 2usize..=5,
        seed in any::<u64>(),
        sample in any::<u64>(),
    ) {
        random_game(players, seed, |state, _| {
            for viewer in state.player_ids() {
                let seen = view(state, viewer);
                let world = determinize(&seen, sample).unwrap();
                assert_eq!(view(&world, viewer), seen);
                for p in world.player_ids() {
                    assert_eq!(world.token_count(p), TOKENS_PER_PLAYER);
                }
            }
        });
    }

    #[test]
    fn test_req_ai_01_legal_actions_from_view_match_the_state(
        players in 2usize..=5,
        seed in any::<u64>(),
    ) {
        random_game(players, seed, |state, player| {
            let seen = view(state, player);
            assert_eq!(legal_actions_from_view(&seen), legal_actions(state, player));
        });
    }
}

#[test]
fn test_req_ai_04_hidden_tokens_are_the_unseen_part_of_the_clan_mix() {
    random_game(4, 11, |state, _| {
        let seen = view(state, PlayerId(0));
        for other in state.player_ids().skip(1) {
            let public = &seen.players[other.index()];
            let face_down = seen
                .stacks
                .iter()
                .filter(|s| s.owner == other && s.peeked.is_none())
                .count();
            let hidden = hidden_tokens(&seen, other);
            assert_eq!(
                hidden.len(),
                usize::from(public.hand_size) + usize::from(public.pool_size) + face_down
            );
        }
    });
}
