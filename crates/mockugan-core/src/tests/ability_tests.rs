//! Clan abilities (SPEC §4, REQ-CLN-01..03).

use super::*;
use crate::action::AbilityUse;
use crate::error::RuleError;
use crate::scoring::{ScoreLine, winners};
use crate::upkeep;
use mockugan_data::clans::AbilityId;

fn winner_in(events: &[Event], province: &str) -> Option<PlayerId> {
    events.iter().find_map(|e| match e {
        Event::BattleResolved {
            province: p,
            winner,
            ..
        } if *p == px(province) => *winner,
        _ => None,
    })
}

fn defended(events: &[Event], player: PlayerId, province: &str) -> bool {
    has_event(events, |e| {
        *e == Event::SuccessfulDefense {
            player,
            province: px(province),
        }
    })
}

/// Gives a player two tokens so a turn-start play doesn't end their turn.
fn ready_to_place(state: &mut GameState, player: PlayerId) {
    give(state, player, CombatTokenKind::Army, 1);
}

// --- Stone Patience (Tortoise) -----------------------------------------------------

#[test]
fn test_req_cln_01_stone_patience_two_face_up_once_per_round_in_home_region() {
    let mut state = two_players(); // P0 Tortoise
    for province in ["watchfire", "ironwood", "cedar_road"] {
        control(&mut state, P0, province, 0);
        put(&mut state, P0, CombatTokenKind::Army, 1, inside(province));
    }
    let events = resolve(&mut state);
    assert!(defended(&events, P0, "watchfire") && defended(&events, P0, "ironwood"));
    assert_eq!(
        face_up(&state, "watchfire"),
        2,
        "first Shellwall defense doubles"
    );
    assert_eq!(face_up(&state, "ironwood"), 1, "once per round");
    assert_eq!(face_up(&state, "cedar_road"), 1, "outside Shellwall");
    let triggered = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::AbilityTriggered {
                    ability: AbilityId::StonePatience,
                    ..
                }
            )
        })
        .count();
    assert_eq!(triggered, 1);
}

#[test]
fn test_req_cln_01_stone_patience_only_for_tortoise() {
    let mut state = scenario(&[Clan::Heron, Clan::Tortoise]);
    control(&mut state, P0, "watchfire", 0);
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        1,
        inside("watchfire"),
    );
    resolve(&mut state);
    assert_eq!(face_up(&state, "watchfire"), 1);
}

// --- Courtly Grace (Heron) ---------------------------------------------------------

#[test]
fn test_req_cln_01_courtly_grace_wins_tie_as_attacker() {
    let mut state = two_players(); // P1 Heron
    control(&mut state, P0, "moonbridge", 1); // defense 1
    control(&mut state, P1, "stillwater", 0);
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        border("stillwater", "moonbridge"),
    );
    let events = resolve(&mut state);
    assert_eq!(winner_in(&events, "moonbridge"), Some(P1));
    assert_eq!(controller(&state, "moonbridge"), Some(P1));
}

#[test]
fn test_req_cln_01_courtly_grace_wins_tie_between_attackers() {
    let mut state = three_players(); // P1 Heron, P2 Serpent
    control(&mut state, P1, "moonbridge", 0);
    control(&mut state, P2, "lotus_steps", 0);
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        border("moonbridge", "cedar_road"),
    );
    put(
        &mut state,
        P2,
        CombatTokenKind::Army,
        2,
        border("lotus_steps", "cedar_road"),
    );
    let events = resolve(&mut state);
    assert_eq!(winner_in(&events, "cedar_road"), Some(P1));
}

#[test]
fn test_req_cln_01_courtly_grace_needs_heron_among_the_highest() {
    let mut state = three_players();
    control(&mut state, P1, "moonbridge", 0);
    control(&mut state, P2, "lotus_steps", 0);
    control(&mut state, P0, "bell_hollow", 0);
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        border("moonbridge", "cedar_road"),
    );
    put(
        &mut state,
        P2,
        CombatTokenKind::Army,
        2,
        border("lotus_steps", "cedar_road"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        border("bell_hollow", "cedar_road"),
    );
    let events = resolve(&mut state);
    assert_eq!(winner_in(&events, "cedar_road"), None, "tie of non-Herons");
}

#[test]
fn test_req_cln_01_courtly_grace_not_in_final_tie_break() {
    let state = two_players(); // P1 is Heron
    let tied = |p| ScoreLine {
        player: PlayerId(p),
        flowers: 0,
        face_up_control: 0,
        regions: 1,
        region_honor: 5,
        bonus_tokens: 0,
        objective: None,
        objective_met: false,
        objective_honor: 0,
        provinces: 3,
        total: 20,
    };
    assert_eq!(state.clan(P1), Some(Clan::Heron));
    assert_eq!(winners(&[tied(0), tied(1)]), vec![P0, P1], "shared win");
}

// --- Coiled Mind (Serpent) ---------------------------------------------------------

#[test]
fn test_req_cln_01_coiled_mind_draws_one_extra_then_returns_one() {
    let mut state = three_players(); // P2 Serpent
    for (player, capital) in [(P0, "ironmouth"), (P1, "silverpond"), (P2, "coilspire")] {
        control(&mut state, player, capital, 0);
    }
    let mut events = Vec::new();
    upkeep::start_round(&mut state, rules(), &mut events);
    assert_eq!(state.phase, Phase::ReturnToken { turn: P2 });
    assert_eq!(state.players[2].hand.len(), 7);
    assert!(state.players[0].hand.len() == 6 && state.players[1].hand.len() == 6);
    let drawn = events.iter().find_map(|e| match e.redacted_for(P0) {
        Event::ExtraTokenDrawn { player, token } => Some((player, token)),
        _ => None,
    });
    assert_eq!(drawn, Some((P2, None)), "hidden from others");

    let choices = crate::legal_actions(&state, P2);
    assert_eq!(choices.len(), 6, "any hand token but the bluff");
    let bluff = state.players[2].hand[0];
    assert_eq!(
        crate::apply(
            &mut state,
            P2,
            &Action::UseClanAbility(AbilityUse::CoiledMind { returned: bluff })
        ),
        Err(RuleError::TokenNotInHand)
    );
    let returned = state.players[2].hand[3];
    act(
        &mut state,
        P2,
        Action::UseClanAbility(AbilityUse::CoiledMind { returned }),
    );
    assert_eq!(state.players[2].hand.len(), 6);
    assert!(state.players[2].pool.contains(&returned));
    assert_eq!(state.token_count(P2), 27);
    assert!(state.players[2].ability_used);
    assert!(matches!(
        state.phase,
        Phase::RegionCards { .. } | Phase::Placement { .. }
    ));
}

#[test]
fn test_req_cln_01_coiled_mind_skipped_with_empty_pool() {
    let mut state = three_players();
    control(&mut state, P2, "coilspire", 0);
    let pool = std::mem::take(&mut state.players[2].pool);
    state.players[2].discard = pool;
    let mut events = Vec::new();
    upkeep::start_round(&mut state, rules(), &mut events);
    assert!(!matches!(state.phase, Phase::ReturnToken { .. }));
}

#[test]
fn test_req_cln_03_abilities_follow_turn_order_windows() {
    // Coiled Mind waits until every player has drawn (first player first), and the
    // region-card round only starts after it.
    let mut state = three_players();
    state.first_player = P1;
    for (player, capital) in [(P0, "ironmouth"), (P1, "silverpond"), (P2, "coilspire")] {
        control(&mut state, player, capital, 0);
    }
    let mut events = Vec::new();
    upkeep::start_round(&mut state, rules(), &mut events);
    let order: Vec<PlayerId> = events
        .iter()
        .filter_map(|e| match e {
            Event::TokensDrawn { player, .. } | Event::ExtraTokenDrawn { player, .. } => {
                Some(*player)
            }
            _ => None,
        })
        .collect();
    let first = state.first_player;
    assert_eq!(order.len(), 4);
    assert_eq!(order[0], first);
    assert_eq!(order[3], P2, "the ability comes after all draws");
}

// --- Feint (Tiger) -----------------------------------------------------------------

fn tiger_game() -> GameState {
    let mut state = scenario(&[Clan::Tiger, Clan::Tortoise]);
    control(&mut state, P0, "goldfield", 0);
    control(&mut state, P1, "cloudstep", 0);
    state
}

#[test]
fn test_req_cln_01_feint_defends_with_strength_one_and_returns_to_hand() {
    let mut state = tiger_game();
    let feint = put(
        &mut state,
        P0,
        CombatTokenKind::Bluff,
        0,
        inside("goldfield"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        border("cloudstep", "goldfield"),
    );
    let events = resolve(&mut state);
    assert!(!has_event(
        &events,
        |e| matches!(e, Event::BluffReturned { stack, .. } if *stack == feint)
    ));
    let defense = events.iter().find_map(|e| match e {
        Event::BattleResolved {
            province, defense, ..
        } if *province == px("goldfield") => Some(*defense),
        _ => None,
    });
    assert_eq!(defense, Some(1));
    assert!(defended(&events, P0, "goldfield"), "1 vs 1: defender wins");
    let bluff_in_hand = state.players[0]
        .hand
        .iter()
        .any(|t| state.tokens[t.index()].face.kind == CombatTokenKind::Bluff);
    assert!(bluff_in_hand);
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Bluff), 0);
}

#[test]
fn test_req_cln_01_feint_unattacked_is_not_a_successful_defense() {
    let mut state = tiger_game();
    put(
        &mut state,
        P0,
        CombatTokenKind::Bluff,
        0,
        inside("goldfield"),
    );
    let events = resolve(&mut state);
    assert!(!defended(&events, P0, "goldfield"));
    assert_eq!(face_up(&state, "goldfield"), 0);
}

#[test]
fn test_req_cln_01_feint_only_in_own_province() {
    let mut state = tiger_game();
    let bluff = put(
        &mut state,
        P0,
        CombatTokenKind::Bluff,
        0,
        inside("cloudstep"),
    );
    let events = resolve(&mut state);
    assert!(has_event(
        &events,
        |e| matches!(e, Event::BluffReturned { stack, .. } if *stack == bluff)
    ));
}

#[test]
fn test_req_cln_01_feint_only_for_tiger() {
    let mut state = two_players();
    control(&mut state, P0, "goldfield", 0);
    let bluff = put(
        &mut state,
        P0,
        CombatTokenKind::Bluff,
        0,
        inside("goldfield"),
    );
    let events = resolve(&mut state);
    assert!(has_event(
        &events,
        |e| matches!(e, Event::BluffReturned { stack, .. } if *stack == bluff)
    ));
}

// --- Ash Sight (Crow) --------------------------------------------------------------

fn crow_vs_capital(attacker: Clan, strength: u8, face_up: u8) -> Option<PlayerId> {
    let mut state = scenario(&[attacker, Clan::Tortoise]);
    control(&mut state, P1, "ironmouth", face_up); // capital, printed 2
    control(&mut state, P0, "greyfield", 0);
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        strength,
        border("greyfield", "ironmouth"),
    );
    winner_in(&resolve(&mut state), "ironmouth")
}

#[test]
fn test_req_cln_01_ash_sight_ignores_printed_capital_defense() {
    assert_eq!(crow_vs_capital(Clan::Crow, 1, 0), Some(P0), "1 beats 0");
    assert_eq!(crow_vs_capital(Clan::Tiger, 2, 0), None, "2 ties 2");
}

#[test]
fn test_req_cln_01_ash_sight_still_counts_face_up_tokens() {
    assert_eq!(crow_vs_capital(Clan::Crow, 1, 1), None, "1 ties face-up 1");
    assert_eq!(crow_vs_capital(Clan::Crow, 2, 1), Some(P0));
}

#[test]
fn test_req_cln_01_ash_sight_not_for_blight_defense() {
    let mut state = scenario(&[Clan::Crow, Clan::Tortoise]);
    control(&mut state, P1, "gravefen", 0); // Blight, printed 1
    control(&mut state, P0, "greyfield", 0);
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        1,
        border("greyfield", "gravefen"),
    );
    assert_eq!(winner_in(&resolve(&mut state), "gravefen"), None);
}

// --- Many Eyes (Spider) ------------------------------------------------------------

#[test]
fn test_req_cln_01_many_eyes_peeks_once_per_round_for_spider_only() {
    let mut state = scenario(&[Clan::Spider, Clan::Tortoise, Clan::Heron]);
    let target = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        3,
        inside("cedar_road"),
    );
    ready_to_place(&mut state, P0);
    let use_it = Action::UseClanAbility(AbilityUse::ManyEyes(target));
    assert!(crate::legal_actions(&state, P0).contains(&use_it));
    let events = act(&mut state, P0, use_it.clone());
    assert_eq!(state.phase, Phase::Placement { turn: P0 }, "still my turn");

    let face = state.tokens[state.stack(target).unwrap().base.index()].face;
    let peeked = |viewer| {
        crate::view(&state, viewer)
            .stacks
            .iter()
            .find(|s| s.id == target)
            .unwrap()
            .peeked
    };
    assert_eq!(peeked(P0), Some(face));
    assert_eq!(peeked(P2), None);
    let seen_by = |viewer| {
        events.iter().find_map(|e| match e.redacted_for(viewer) {
            Event::StackPeeked { face, .. } => Some(face),
            _ => None,
        })
    };
    assert_eq!(seen_by(P0), Some(Some(face)));
    assert_eq!(seen_by(P2), Some(None));

    assert!(
        !crate::legal_actions(&state, P0)
            .iter()
            .any(|a| matches!(a, Action::UseClanAbility(_)))
    );
    assert_eq!(
        crate::apply(&mut state, P0, &use_it),
        Err(RuleError::AbilityUnavailable)
    );
    assert!(crate::view(&state, P1).players[0].ability_used);
}

#[test]
fn test_req_cln_01_many_eyes_view_cleared_next_round() {
    let mut state = scenario(&[Clan::Spider, Clan::Tortoise]);
    control(&mut state, P0, "webheart", 0);
    control(&mut state, P1, "ironmouth", 0);
    let target = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        inside("cedar_road"),
    );
    ready_to_place(&mut state, P0);
    act(
        &mut state,
        P0,
        Action::UseClanAbility(AbilityUse::ManyEyes(target)),
    );
    resolve(&mut state);
    assert!(state.peeks.is_empty());
    assert!(!state.players[0].ability_used);
}

// --- Swift Rotation (Horse) --------------------------------------------------------

fn horse_game() -> GameState {
    let mut state = scenario(&[Clan::Horse, Clan::Tortoise]);
    control(&mut state, P0, "longgrass", 0);
    ready_to_place(&mut state, P0);
    state
}

#[test]
fn test_req_cln_01_swift_rotation_swaps_two_own_stacks_once_per_round() {
    let mut state = horse_game();
    let army = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        inside("longgrass"),
    );
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("mothglade"),
    );
    let swap = Action::UseClanAbility(AbilityUse::SwiftRotation(army, raid));
    assert!(crate::legal_actions(&state, P0).contains(&swap));
    act(&mut state, P0, swap.clone());
    assert_eq!(state.stack(army).unwrap().spot, inside("mothglade"));
    assert_eq!(state.stack(raid).unwrap().spot, inside("longgrass"));
    assert_eq!(
        crate::apply(&mut state, P0, &swap),
        Err(RuleError::AbilityUnavailable)
    );

    // Legality is checked at reveal in the new spots: both are now illegal.
    let events = resolve(&mut state);
    for stack in [army, raid] {
        assert!(has_event(
            &events,
            |e| matches!(e, Event::StackIllegal { stack: s, .. } if *s == stack)
        ));
    }
}

#[test]
fn test_req_cln_02_swift_rotation_ignores_blessed_stacks() {
    let mut state = horse_game();
    let army = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        inside("longgrass"),
    );
    let blessed = put(&mut state, P0, CombatTokenKind::Army, 1, inside("dustwall"));
    bless(&mut state, P0, blessed, 1);
    let swap = Action::UseClanAbility(AbilityUse::SwiftRotation(army, blessed));
    assert!(!crate::legal_actions(&state, P0).contains(&swap));
    assert_eq!(
        crate::apply(&mut state, P0, &swap),
        Err(RuleError::InvalidTarget)
    );
}

#[test]
fn test_req_cln_01_turn_start_abilities_belong_to_their_clan() {
    let mut state = two_players();
    let theirs = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        1,
        inside("cedar_road"),
    );
    let a = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        1,
        inside("watchfire"),
    );
    let b = put(&mut state, P0, CombatTokenKind::Army, 2, inside("ironwood"));
    ready_to_place(&mut state, P0);
    for action in [
        AbilityUse::ManyEyes(theirs),
        AbilityUse::SwiftRotation(a, b),
    ] {
        assert_eq!(
            crate::apply(&mut state, P0, &Action::UseClanAbility(action)),
            Err(RuleError::AbilityUnavailable)
        );
    }
}
