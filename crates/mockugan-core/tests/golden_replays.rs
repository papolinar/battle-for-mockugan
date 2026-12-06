//! Golden replays (REQ-TST-03, REQ-ARC-03): seeded random games whose final scores are
//! locked. A change here means the rules changed; update the numbers deliberately.
//! M3 (2026-12-05): re-locked after cards and clan abilities joined the random games.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mockugan_core::random_play::play_random_game;
use mockugan_core::{GameConfig, PlayerId, Replay};
use mockugan_data::ids::Clan;

struct Golden {
    clans: &'static [Clan],
    seed: u64,
    totals: &'static [u32],
    winners: &'static [u8],
}

const GOLDEN: &[Golden] = &[
    Golden {
        clans: &[Clan::Tortoise, Clan::Heron],
        seed: 1,
        totals: &[31, 36],
        winners: &[1],
    },
    Golden {
        clans: &[Clan::Serpent, Clan::Tiger, Clan::Crow],
        seed: 2,
        totals: &[37, 19, 21],
        winners: &[0],
    },
    Golden {
        clans: &[Clan::Spider, Clan::Horse, Clan::Tortoise, Clan::Heron],
        seed: 3,
        totals: &[21, 29, 1, 23],
        winners: &[1],
    },
    Golden {
        clans: &[
            Clan::Tiger,
            Clan::Crow,
            Clan::Spider,
            Clan::Horse,
            Clan::Serpent,
        ],
        seed: 4,
        totals: &[9, 30, 9, 21, 10],
        winners: &[1],
    },
];

fn config(clans: &[Clan]) -> GameConfig {
    GameConfig {
        clans: clans.to_vec(),
    }
}

#[test]
fn test_req_tst_03_golden_final_scores() {
    for golden in GOLDEN {
        let game =
            play_random_game(config(golden.clans), golden.seed, golden.seed + 100, 10).unwrap();
        let result = game.state.result().unwrap();
        let totals: Vec<u32> = result.scores.iter().map(|s| s.total).collect();
        let winners: Vec<PlayerId> = golden.winners.iter().map(|w| PlayerId(*w)).collect();
        assert_eq!(
            (totals.as_slice(), &result.winners),
            (golden.totals, &winners),
            "seed {}",
            golden.seed
        );
    }
}

#[test]
fn test_req_arc_03_replay_reproduces_the_game_exactly() {
    for golden in GOLDEN {
        let game =
            play_random_game(config(golden.clans), golden.seed, golden.seed + 100, 10).unwrap();
        let saved = ron::to_string(&game.replay).unwrap();
        let loaded: Replay = ron::from_str(&saved).unwrap();
        let (state, events) = loaded.play().unwrap();
        assert_eq!(state, game.state);
        assert_eq!(events, game.events);
    }
}
