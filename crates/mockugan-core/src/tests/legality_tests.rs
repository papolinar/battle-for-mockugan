use super::*;
use crate::error::{PositionProblem, RuleError};
use crate::event::IllegalReason;

fn place(
    state: &mut GameState,
    player: PlayerId,
    token: TokenId,
    spot: Spot,
) -> Result<Vec<Event>, RuleError> {
    state.phase = Phase::Placement { turn: player };
    crate::apply(state, player, &Action::PlaceToken { token, spot })
}

fn position_error(problem: PositionProblem) -> Result<Vec<Event>, RuleError> {
    Err(RuleError::PositionIllegal(problem))
}

/// P0 holds Greyfield, P1 holds Cedar Road; both with spare tokens.
fn neighbors() -> GameState {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "cedar_road", 0);
    state
}

#[test]
fn test_req_leg_01_one_token_per_border_either_direction() {
    let mut state = neighbors();
    let a = give(&mut state, P0, CombatTokenKind::Army, 1);
    give(&mut state, P0, CombatTokenKind::Army, 1);
    let b = give(&mut state, P1, CombatTokenKind::Army, 1);
    give(&mut state, P1, CombatTokenKind::Army, 1);
    place(&mut state, P0, a, border("greyfield", "cedar_road")).unwrap();
    assert_eq!(
        place(&mut state, P1, b, border("cedar_road", "greyfield")),
        position_error(PositionProblem::BorderOccupied)
    );
}

#[test]
fn test_req_leg_01_unlimited_tokens_inside_a_province() {
    let mut state = neighbors();
    let shinobi: Vec<_> = (0..2)
        .map(|_| give(&mut state, P0, CombatTokenKind::Shinobi, 1))
        .collect();
    give(&mut state, P0, CombatTokenKind::Army, 1);
    for token in shinobi {
        place(&mut state, P0, token, inside("cedar_road")).unwrap();
    }
    assert_eq!(state.stacks.len(), 2);
}

#[test]
fn test_req_leg_01_blessings_stack_on_own_tokens_only() {
    let mut state = neighbors();
    let army = give(&mut state, P0, CombatTokenKind::Army, 3);
    let b1 = give(&mut state, P0, CombatTokenKind::Blessing, 1);
    let b2 = give(&mut state, P0, CombatTokenKind::Blessing, 2);
    give(&mut state, P0, CombatTokenKind::Army, 1);
    let enemy = give(&mut state, P1, CombatTokenKind::Army, 1);
    give(&mut state, P1, CombatTokenKind::Army, 1);
    place(&mut state, P0, army, border("greyfield", "cedar_road")).unwrap();
    place(&mut state, P1, enemy, inside("cedar_road")).unwrap();
    let mine = state.stacks[0].id;
    let theirs = state.stacks[1].id;
    state.phase = Phase::Placement { turn: P0 };
    assert_eq!(
        crate::apply(
            &mut state,
            P0,
            &Action::PlaceBlessing {
                token: b1,
                stack: theirs
            }
        ),
        Err(RuleError::NotYourStack)
    );
    assert_eq!(
        place(&mut state, P0, b1, inside("greyfield")),
        Err(RuleError::WrongPlacementKind)
    );
    for token in [b1, b2] {
        state.phase = Phase::Placement { turn: P0 };
        act(&mut state, P0, Action::PlaceBlessing { token, stack: mine });
    }
    assert_eq!(
        state.stacks[0].blessings.len(),
        2,
        "several blessings per stack"
    );
}

#[test]
fn test_req_leg_02_no_tokens_in_or_next_to_peace_or_scorched() {
    for kind in [SpecialTokenKind::Peace, SpecialTokenKind::ScorchedEarth] {
        let mut state = neighbors();
        special(&mut state, "cedar_road", kind);
        let token = give(&mut state, P0, CombatTokenKind::Army, 1);
        give(&mut state, P0, CombatTokenKind::Army, 1);
        assert_eq!(
            place(&mut state, P0, token, border("greyfield", "cedar_road")),
            position_error(PositionProblem::Closed)
        );
        assert_eq!(
            place(&mut state, P0, token, inside("cedar_road")),
            position_error(PositionProblem::Closed)
        );
    }
}

#[test]
fn test_req_leg_02_shrine_blocks_enemies_not_its_controller() {
    let mut state = neighbors();
    special(&mut state, "cedar_road", SpecialTokenKind::Shrine);
    let mine = give(&mut state, P0, CombatTokenKind::Shinobi, 1);
    give(&mut state, P0, CombatTokenKind::Army, 1);
    let theirs = give(&mut state, P1, CombatTokenKind::Army, 1);
    give(&mut state, P1, CombatTokenKind::Army, 1);
    assert_eq!(
        place(&mut state, P0, mine, inside("cedar_road")),
        position_error(PositionProblem::Shrine)
    );
    assert_eq!(
        place(&mut state, P0, mine, border("greyfield", "cedar_road")),
        position_error(PositionProblem::Shrine)
    );
    place(&mut state, P1, theirs, border("cedar_road", "greyfield")).unwrap();
}

#[test]
fn test_req_leg_02_no_raid_or_diplomacy_in_battlefield() {
    let mut state = neighbors();
    special(&mut state, "cedar_road", SpecialTokenKind::Battlefield);
    special(&mut state, "greyfield", SpecialTokenKind::Battlefield);
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("cedar_road"),
    );
    let diplomacy = put(
        &mut state,
        P0,
        CombatTokenKind::Diplomacy,
        0,
        inside("greyfield"),
    );
    let events = resolve(&mut state);
    for stack in [raid, diplomacy] {
        assert!(has_event(&events, |e| *e
            == Event::StackIllegal {
                stack,
                reason: IllegalReason::TypeMismatch
            }));
    }
    assert_eq!(controller(&state, "cedar_road"), Some(P1));
}

#[test]
fn test_req_leg_04_peace_province_cannot_attack_out() {
    let mut state = neighbors();
    special(&mut state, "greyfield", SpecialTokenKind::Peace);
    let army = give(&mut state, P0, CombatTokenKind::Army, 1);
    give(&mut state, P0, CombatTokenKind::Army, 1);
    assert_eq!(
        place(&mut state, P0, army, border("greyfield", "cedar_road")),
        position_error(PositionProblem::Closed)
    );
}

#[test]
fn test_req_leg_05_position_rules_enforced_at_placement() {
    let mut state = neighbors();
    control(&mut state, P0, "ironmouth", 0);
    let army = give(&mut state, P0, CombatTokenKind::Army, 1);
    give(&mut state, P0, CombatTokenKind::Army, 1);
    let cases = [
        (
            border("watchfire", "mothglade"),
            PositionProblem::NoControlOfSource,
        ),
        (border("greyfield", "ironmouth"), PositionProblem::OwnTarget),
        (
            border("greyfield", "moonbridge"),
            PositionProblem::NotAdjacent,
        ),
        (sea("greyfield"), PositionProblem::NotCoastal),
        (sea("ironmouth"), PositionProblem::OwnTarget),
    ];
    for (spot, problem) in cases {
        assert_eq!(
            place(&mut state, P0, army, spot),
            position_error(problem),
            "{spot:?}"
        );
    }
    assert_eq!(
        place(&mut state, P0, army, Spot::Province(ProvinceIx(99))),
        position_error(PositionProblem::NotAdjacent)
    );
}

#[test]
fn test_req_leg_05_deliberate_type_illegal_bluff_allowed_then_discarded() {
    let mut state = neighbors();
    let raid = give(&mut state, P0, CombatTokenKind::Raid, 0);
    let navy = give(&mut state, P0, CombatTokenKind::Navy, 2);
    let shinobi = give(&mut state, P0, CombatTokenKind::Shinobi, 1);
    give(&mut state, P0, CombatTokenKind::Army, 1);
    let offered = crate::legal_actions(&state, P0);
    let raid_home = Action::PlaceToken {
        token: raid,
        spot: inside("greyfield"),
    };
    assert!(
        offered.contains(&raid_home),
        "type-illegal spots are offered"
    );
    assert!(!crate::is_type_legal_now(&state, P0, &raid_home));

    place(&mut state, P0, raid, inside("greyfield")).unwrap();
    place(&mut state, P0, navy, border("greyfield", "cedar_road")).unwrap();
    place(&mut state, P0, shinobi, border("greyfield", "watchfire")).unwrap();
    let events = resolve(&mut state);
    let illegal = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::StackIllegal {
                    reason: IllegalReason::TypeMismatch,
                    ..
                }
            )
        })
        .count();
    assert_eq!(illegal, 3);
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Raid), 1);
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Navy), 1);
    assert_eq!(
        in_discard(&state, P0, CombatTokenKind::Shinobi),
        1,
        "shinobi only inside provinces"
    );
    assert_eq!(controller(&state, "greyfield"), Some(P0));
}

#[test]
fn test_req_leg_01_blessing_on_raid_makes_whole_stack_illegal() {
    let mut state = neighbors();
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("cedar_road"),
    );
    bless(&mut state, P0, raid, 1);
    let bluff = put(
        &mut state,
        P1,
        CombatTokenKind::Bluff,
        0,
        inside("cedar_road"),
    );
    bless(&mut state, P1, bluff, 1);
    let events = resolve(&mut state);
    assert!(has_event(&events, |e| *e
        == Event::StackIllegal {
            stack: raid,
            reason: IllegalReason::BadBlessingBase
        }));
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Raid), 1);
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Blessing), 1);
    assert_eq!(in_discard(&state, P1, CombatTokenKind::Blessing), 1);
    assert_eq!(
        in_discard(&state, P1, CombatTokenKind::Bluff),
        0,
        "bluff goes back to hand"
    );
    assert_eq!(
        controller(&state, "cedar_road"),
        Some(P1),
        "raid never triggered"
    );
}

#[test]
fn test_req_leg_03_and_bat_08_control_lost_during_placement() {
    let mut state = neighbors();
    let defender = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        3,
        inside("greyfield"),
    );
    let attacker = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        border("greyfield", "cedar_road"),
    );
    // A card effect (M3) removes P0's only control token in Greyfield mid-placement.
    state.provinces[px("greyfield").index()].control = None;
    let events = resolve(&mut state);
    for stack in [defender, attacker] {
        assert!(has_event(
            &events,
            |e| matches!(e, Event::StackIllegal { stack: s, .. } if *s == stack)
        ));
    }
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Army), 2);
    assert_eq!(controller(&state, "cedar_road"), Some(P1));
}

#[test]
fn test_req_leg_06_peace_gives_no_adjacency_for_placement() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    special(&mut state, "greyfield", SpecialTokenKind::Peace);
    let army = give(&mut state, P0, CombatTokenKind::Army, 1);
    give(&mut state, P0, CombatTokenKind::Army, 1);
    let offered = crate::legal_actions(&state, P0);
    assert!(!offered.iter().any(|a| matches!(a,
        Action::PlaceToken { spot: Spot::Border { from, .. }, .. } if *from == px("greyfield"))));
    assert_eq!(
        place(&mut state, P0, army, border("greyfield", "ironwood")),
        position_error(PositionProblem::Closed)
    );
}

#[test]
fn test_req_ron_01_ronin_places_armies_on_any_land_border() {
    let mut state = neighbors();
    state.provinces[px("cedar_road").index()].control = None;
    state.players[1].ronin = true;
    let army = give(&mut state, P1, CombatTokenKind::Army, 2);
    let raid = give(&mut state, P1, CombatTokenKind::Raid, 0);
    give(&mut state, P1, CombatTokenKind::Army, 1);
    assert_eq!(
        place(&mut state, P1, raid, inside("cedar_road")),
        position_error(PositionProblem::Ronin)
    );
    assert_eq!(
        place(&mut state, P1, army, sea("lotus_steps")),
        position_error(PositionProblem::Ronin)
    );
    let offered = crate::legal_actions(&state, P1);
    assert!(offered.iter().all(|a| matches!(
        a,
        Action::PlaceToken {
            spot: Spot::Border { .. },
            ..
        }
    )));
    place(&mut state, P1, army, border("cedar_road", "greyfield")).unwrap();
}

#[test]
fn test_req_ron_01_ronin_non_army_tokens_and_blessings_are_illegal() {
    let mut state = neighbors();
    state.provinces[px("cedar_road").index()].control = None;
    state.players[1].ronin = true;
    let army = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        3,
        border("bell_hollow", "greyfield"),
    );
    bless(&mut state, P1, army, 2);
    let navy = put(
        &mut state,
        P1,
        CombatTokenKind::Navy,
        1,
        border("cedar_road", "greyfield"),
    );
    let events = resolve(&mut state);
    assert!(has_event(&events, |e| *e == Event::BlessingsIllegal { stack: army }));
    assert!(has_event(&events, |e| *e
        == Event::StackIllegal {
            stack: navy,
            reason: IllegalReason::Ronin
        }));
    let battle = events.iter().find_map(|e| match e {
        Event::BattleResolved {
            province,
            attackers,
            winner,
            ..
        } if *province == px("greyfield") => Some((attackers.clone(), *winner)),
        _ => None,
    });
    assert_eq!(
        battle,
        Some((vec![(P1, 3)], Some(P1))),
        "army alone attacks at 3 vs 0"
    );
    assert_eq!(controller(&state, "greyfield"), Some(P1));
}

#[test]
fn test_req_glow_02_special_tokens_open_and_close_spots() {
    let rules = crate::rules().unwrap();
    let mut state = neighbors();
    special(&mut state, "cedar_road", SpecialTokenKind::Shrine);
    let closed = crate::legality::special_spots(&state, rules, P0);
    for spot in [inside("cedar_road"), border("greyfield", "cedar_road")] {
        assert!(
            closed.contains(&crate::SpecialSpot {
                spot,
                province: px("cedar_road"),
                special: SpecialTokenKind::Shrine,
                opens: false
            }),
            "{spot:?} in {closed:?}"
        );
    }
    assert!(
        crate::legality::special_spots(&state, rules, P1).is_empty(),
        "a shrine closes nothing for its controller"
    );

    let mut state = neighbors();
    special(&mut state, "cedar_road", SpecialTokenKind::Harbor);
    assert_eq!(
        crate::legality::special_spots(&state, rules, P0),
        vec![crate::SpecialSpot {
            spot: sea("cedar_road"),
            province: px("cedar_road"),
            special: SpecialTokenKind::Harbor,
            opens: true
        }]
    );
    assert_eq!(
        crate::view(&state, P0).special_spots.len(),
        1,
        "the player view carries them"
    );
}
