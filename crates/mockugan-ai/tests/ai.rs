//! REQ-AI tests: legality, determinism, view-only decisions, and Medium scenarios.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use mockugan_ai::{Ai, EasyAi, Level, MediumAi, new_ai, play_game};
use mockugan_core::rng::GameRng;
use mockugan_core::state::Control;
use mockugan_core::view::StackView;
use mockugan_core::{
    AbilityUse, Action, GameConfig, GameState, Phase, PlayerId, PlayerView, ProvinceIx, Spot,
    StackId, TokenId, apply, determinize, legal_actions, new_game, rules, view,
};
use mockugan_data::ids::{Clan, ObjectiveId};
use mockugan_data::tokens::{CombatTokenKind, TokenFace};
use proptest::prelude::*;

fn config(players: usize, seed: u64) -> GameConfig {
    let mut clans = Clan::ALL.to_vec();
    GameRng::seeded(seed).shuffle(&mut clans);
    clans.truncate(players);
    GameConfig { clans }
}

fn bots(levels: &[Level], seed: u64) -> Vec<Box<dyn Ai>> {
    levels
        .iter()
        .enumerate()
        .map(|(seat, level)| new_ai(*level, seed.wrapping_add(seat as u64)))
        .collect()
}

/// Plays a game, checking before each action that the bot's choice is legal.
fn checked_game(levels: &[Level], seed: u64) -> (GameState, Vec<(PlayerId, Action)>) {
    let mut state = new_game(config(levels.len(), seed), seed).unwrap();
    let mut players = bots(levels, seed ^ 0xa1);
    let mut log = Vec::new();
    while !state.is_over() {
        let player = state.players_to_act()[0];
        let action = players[player.index()]
            .decide(&view(&state, player))
            .expect("a bot always has a move when asked");
        assert!(
            legal_actions(&state, player).contains(&action),
            "{:?} chose illegal {action:?}",
            levels[player.index()]
        );
        apply(&mut state, player, &action).unwrap();
        log.push((player, action));
        assert!(log.len() < 5_000, "game too long");
    }
    (state, log)
}

fn level_mix(players: usize, rotate: usize) -> Vec<Level> {
    (0..players)
        .map(|seat| Level::ALL[(seat + rotate) % Level::ALL.len()])
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn test_req_ai_02_ai_never_returns_an_illegal_action(
        players in 2usize..=5,
        seed in any::<u64>(),
        rotate in 0usize..3,
    ) {
        let (state, _) = checked_game(&level_mix(players, rotate), seed);
        prop_assert!(state.is_over());
    }
}

#[test]
fn test_req_ai_02_all_medium_games_finish_legally() {
    for players in 2..=5 {
        for seed in 0..3 {
            checked_game(&vec![Level::Medium; players], seed);
        }
    }
}

#[test]
fn test_req_ai_07_same_seeds_same_game() {
    let levels = [Level::Medium, Level::Easy, Level::Random, Level::Medium];
    let (first, first_log) = checked_game(&levels, 42);
    let (second, second_log) = checked_game(&levels, 42);
    assert_eq!(first_log, second_log);
    assert_eq!(first.result(), second.result());

    let mut other_seed = bots(&levels, 999);
    let replayed = play_game(config(4, 42), 42, &mut other_seed, |_, _, _| {}).unwrap();
    assert_ne!(
        replayed.result(),
        first.result(),
        "another AI seed plays differently"
    );
}

#[test]
fn test_req_ai_07_decision_repeats_for_the_same_view() {
    let (state, _) = state_at_my_first_placement(4, 3);
    let me = state.players_to_act()[0];
    let seen = view(&state, me);
    let mut first = MediumAi::new(5);
    let mut second = MediumAi::new(5);
    assert_eq!(first.decide(&seen), second.decide(&seen));
    assert_eq!(first.decide(&seen), first.decide(&seen));
}

/// REQ-AI-01: `Ai::decide` takes a `PlayerView` and nothing else. Two different
/// games that look the same to a player get the same decision from every level.
#[test]
fn test_req_ai_01_decisions_ignore_hidden_information() {
    for seed in 0..6 {
        let (state, _) = state_at_my_first_placement(4, seed);
        let me = state.players_to_act()[0];
        let seen = view(&state, me);
        let other_world = determinize(&seen, seed + 1000).unwrap();
        assert_ne!(other_world, state, "hidden parts differ");
        let seen_there = view(&other_world, me);
        assert_eq!(seen_there, seen);
        for level in Level::ALL {
            let here = new_ai(level, 7).decide(&seen);
            let there = new_ai(level, 7).decide(&seen_there);
            assert_eq!(here, there, "{level} looked past the view");
        }
    }
}

// --- Scenarios ---------------------------------------------------------------------

/// A game at the first placement turn of some seat in round 1 (all-Medium setup).
fn state_at_my_first_placement(players: usize, seed: u64) -> (GameState, PlayerId) {
    let mut state = new_game(config(players, seed), seed).unwrap();
    let mut bots = bots(&vec![Level::Medium; players], seed);
    loop {
        let player = state.players_to_act()[0];
        if matches!(state.phase(), Phase::Placement { .. }) {
            return (state, player);
        }
        let action = bots[player.index()].decide(&view(&state, player)).unwrap();
        apply(&mut state, player, &action).unwrap();
    }
}

fn face(kind: CombatTokenKind, strength: u8) -> TokenFace {
    TokenFace { kind, strength }
}

/// Token id of a face in a seat's clan mix (setup gives each seat a contiguous block).
fn own_token(view: &PlayerView, wanted: TokenFace, skip: usize) -> TokenId {
    let rules = rules().unwrap();
    let start: usize = view.players[..view.me.index()]
        .iter()
        .map(|p| rules.clan_mix(p.clan).len())
        .sum();
    let mix = rules.clan_mix(view.players[view.me.index()].clan);
    let offset = mix
        .iter()
        .enumerate()
        .filter(|(_, f)| **f == wanted)
        .nth(skip)
        .map(|(i, _)| i)
        .unwrap();
    TokenId(u16::try_from(start + offset).unwrap())
}

/// Replaces my hand with `faces`, moving the old hand back into the pool.
fn set_hand(view: &mut PlayerView, faces: &[TokenFace]) {
    let old: Vec<TokenFace> = view.hand.iter().map(|(_, f)| *f).collect();
    view.pool.extend(old);
    let mut hand = Vec::new();
    for wanted in faces {
        let skip = hand.iter().filter(|(_, f)| f == wanted).count();
        let index = view.pool.iter().position(|f| f == wanted).unwrap();
        view.pool.remove(index);
        hand.push((own_token(view, *wanted, skip), *wanted));
    }
    view.pool.sort_unstable();
    view.hand = hand;
    view.players[view.me.index()].hand_size = u8::try_from(faces.len()).unwrap();
}

/// An enemy token from `owner`'s hand on `spot`; `peeked` if I scouted it.
fn enemy_stack(
    view: &mut PlayerView,
    owner: PlayerId,
    spot: Spot,
    peeked: Option<TokenFace>,
) -> StackId {
    let id = StackId(view.next_stack);
    view.next_stack += 1;
    view.players[owner.index()].hand_size -= 1;
    view.stacks.push(StackView {
        id,
        owner,
        spot,
        base: None,
        blessings: Vec::new(),
        peeked,
    });
    id
}

fn give_control(view: &mut PlayerView, province: ProvinceIx, player: PlayerId, face_up: u8) {
    view.provinces[province.index()].control = Some(Control {
        player,
        face_down: 1,
        face_up,
    });
    view.provinces[province.index()].special = None;
}

struct Siege {
    view: PlayerView,
    capital: ProvinceIx,
    attacker: PlayerId,
    sources: Vec<ProvinceIx>,
}

/// My capital (worth more with face-up tokens) with enemy provinces next to it.
fn siege(seed: u64) -> Siege {
    let rules = rules().unwrap();
    let (state, me) = state_at_my_first_placement(3, seed);
    let mut view = view(&state, me);
    let capital = rules.capital(view.players[me.index()].clan).unwrap();
    let attacker = PlayerId(u8::try_from((me.index() + 1) % 3).unwrap());
    give_control(&mut view, capital, me, 2);
    let sources: Vec<ProvinceIx> = rules.province(capital).unwrap().neighbors().to_vec();
    for source in &sources {
        give_control(&mut view, *source, attacker, 0);
    }
    view.stacks.retain(|s| !s.spot.touches(capital));
    Siege {
        view,
        capital,
        attacker,
        sources,
    }
}

fn defends(action: &Action, view: &PlayerView, capital: ProvinceIx) -> bool {
    match action {
        Action::PlaceToken { token, spot } => {
            let kind = view.hand.iter().find(|(t, _)| t == token).unwrap().1.kind;
            *spot == Spot::Province(capital)
                && matches!(
                    kind,
                    CombatTokenKind::Army
                        | CombatTokenKind::Shinobi
                        | CombatTokenKind::Navy
                        | CombatTokenKind::Diplomacy
                )
        }
        Action::PlayMystic(_) | Action::UseFirstPlayerCard(_) => true,
        _ => false,
    }
}

#[test]
fn test_req_ai_04_medium_defends_a_threatened_capital() {
    for seed in 0..5 {
        let mut s = siege(seed);
        set_hand(
            &mut s.view,
            &[
                face(CombatTokenKind::Army, 3),
                face(CombatTokenKind::Army, 1),
                face(CombatTokenKind::Navy, 1),
                face(CombatTokenKind::Bluff, 0),
            ],
        );
        let me = s.view.me;
        s.view.players[me.index()].mystics = 0;
        s.view.players[me.index()].scouts = 0;
        enemy_stack(
            &mut s.view,
            s.attacker,
            Spot::Border {
                from: s.sources[0],
                to: s.capital,
            },
            Some(face(CombatTokenKind::Army, 5)),
        );
        let action = MediumAi::new(seed).decide(&s.view).unwrap();
        assert!(
            defends(&action, &s.view, s.capital),
            "seed {seed}: {action:?} leaves the capital open"
        );
    }
}

#[test]
fn test_req_ai_04_medium_uses_mystic_on_the_biggest_threat() {
    for seed in 0..5 {
        let mut s = siege(seed);
        let me = s.view.me;
        s.view.players[me.index()].mystics = 1;
        s.view.first_player_card_used = true;
        let small = enemy_stack(
            &mut s.view,
            s.attacker,
            Spot::Border {
                from: s.sources[0],
                to: s.capital,
            },
            Some(face(CombatTokenKind::Army, 1)),
        );
        let big = enemy_stack(
            &mut s.view,
            s.attacker,
            Spot::Border {
                from: s.sources[1],
                to: s.capital,
            },
            Some(face(CombatTokenKind::Army, 5)),
        );
        let action = MediumAi::new(seed).decide(&s.view).unwrap();
        assert_ne!(action, Action::PlayMystic(small), "seed {seed}");
        assert_eq!(action, Action::PlayMystic(big), "seed {seed}");
    }
}

#[test]
fn test_req_ai_04_medium_scouts_a_hidden_attack_on_its_capital() {
    let mut s = siege(1);
    let me = s.view.me;
    s.view.players[me.index()].mystics = 0;
    s.view.round = 3;
    let hidden = enemy_stack(
        &mut s.view,
        s.attacker,
        Spot::Border {
            from: s.sources[0],
            to: s.capital,
        },
        None,
    );
    let action = MediumAi::new(1).decide(&s.view).unwrap();
    let spider_peek = Action::UseClanAbility(AbilityUse::ManyEyes(hidden));
    assert!(
        action == Action::PlayScout(hidden) || action == spider_peek,
        "{action:?}"
    );
}

#[test]
fn test_req_ai_04_medium_picks_the_more_reachable_objective() {
    let (state, _) = {
        let state = new_game(config(3, 8), 8).unwrap();
        (state, PlayerId(0))
    };
    let mut seen = view(&state, PlayerId(0));
    seen.objective_options = vec![ObjectiveId::new("O06"), ObjectiveId::new("O03")];
    let action = MediumAi::new(1).decide(&seen);
    assert_eq!(
        action,
        Some(Action::ChooseObjective(ObjectiveId::new("O03")))
    );
}

#[test]
fn test_req_ai_03_easy_defends_a_threatened_capital_more_than_random() {
    let mut easy_defends = 0;
    let mut random_defends = 0;
    for seed in 0..40 {
        let mut s = siege(seed % 4);
        set_hand(
            &mut s.view,
            &[
                face(CombatTokenKind::Army, 3),
                face(CombatTokenKind::Army, 1),
                face(CombatTokenKind::Bluff, 0),
            ],
        );
        let me = s.view.me;
        s.view.players[me.index()].mystics = 0;
        s.view.players[me.index()].scouts = 0;
        enemy_stack(
            &mut s.view,
            s.attacker,
            Spot::Border {
                from: s.sources[0],
                to: s.capital,
            },
            None,
        );
        let easy = EasyAi::new(seed).decide(&s.view).unwrap();
        let random = new_ai(Level::Random, seed).decide(&s.view).unwrap();
        easy_defends += usize::from(defends(&easy, &s.view, s.capital));
        random_defends += usize::from(defends(&random, &s.view, s.capital));
    }
    assert!(
        easy_defends * 10 >= random_defends * 14,
        "easy {easy_defends} vs random {random_defends}"
    );
}

/// Share of wins per level over `games` head-to-head games (seats alternate).
fn win_share(first: Level, second: Level, players: usize, games: u64) -> (f64, f64) {
    let mut wins = [0.0, 0.0];
    for game in 0..games {
        let levels: Vec<Level> = (0..players)
            .map(|seat| {
                if (seat as u64 + game).is_multiple_of(2) {
                    first
                } else {
                    second
                }
            })
            .collect();
        let seed = 10_000 + game;
        let mut players_bots = bots(&levels, seed);
        let state =
            play_game(config(players, seed), seed, &mut players_bots, |_, _, _| {}).unwrap();
        let result = state.result().unwrap();
        for winner in &result.winners {
            let slot = usize::from(levels[winner.index()] != first);
            wins[slot] += 1.0 / result.winners.len() as f64;
        }
    }
    (wins[0], wins[1])
}

#[test]
fn test_req_ai_04_medium_beats_easy() {
    let (medium, easy) = win_share(Level::Medium, Level::Easy, 3, 30);
    assert!(medium > easy * 3.0, "medium {medium} vs easy {easy}");
}

#[test]
fn test_req_ai_03_easy_beats_random() {
    let (easy, random) = win_share(Level::Easy, Level::Random, 2, 40);
    assert!(easy > random * 1.5, "easy {easy} vs random {random}");
}

/// REQ-AI-08 groundwork: no Medium decision near the 50 ms frame budget at 5 players.
/// Debug builds are far slower, so they get a looser bound.
#[test]
fn test_req_ai_08_medium_decisions_are_fast() {
    let budget_ms = if cfg!(debug_assertions) { 500.0 } else { 50.0 };
    let mut state = new_game(config(5, 77), 77).unwrap();
    let mut players = bots(&[Level::Medium; 5], 77);
    let mut slowest: f64 = 0.0;
    while !state.is_over() {
        let player = state.players_to_act()[0];
        let seen = view(&state, player);
        let start = std::time::Instant::now();
        let action = players[player.index()].decide(&seen).unwrap();
        slowest = slowest.max(start.elapsed().as_secs_f64() * 1000.0);
        apply(&mut state, player, &action).unwrap();
    }
    assert!(slowest < budget_ms, "slowest decision {slowest:.1} ms");
}

/// The dev intent overlay (REQ-DEV-03) shows what the bot will really do, scored
/// candidates in order, and asking never changes the bot's next choice.
#[test]
fn test_req_dev_03_ai_intent_matches_the_decision() {
    for level in [Level::Random, Level::Easy, Level::Medium] {
        let seed = 31;
        let mut state = new_game(config(3, seed), seed).unwrap();
        let mut players = bots(&[level, level, level], seed);
        let mut scored = 0;
        for _ in 0..400 {
            if state.is_over() {
                break;
            }
            let player = state.players_to_act()[0];
            let seen = view(&state, player);
            let intent = players[player.index()].intent(&seen);
            let again = players[player.index()].intent(&seen);
            assert_eq!(intent, again, "intent is pure");
            let action = players[player.index()].decide(&seen).unwrap();
            assert_eq!(intent.chosen.as_ref(), Some(&action), "{level}");
            assert!(intent.candidates.len() <= mockugan_ai::INTENT_CANDIDATES);
            assert!(
                intent
                    .candidates
                    .windows(2)
                    .all(|w| w[0].score >= w[1].score)
            );
            if !intent.candidates.is_empty() {
                scored += 1;
            }
            assert!(!intent.notes.is_empty());
            apply(&mut state, player, &action).unwrap();
        }
        if level != Level::Random {
            assert!(scored > 10, "{level} explained few decisions");
        }
    }
}
