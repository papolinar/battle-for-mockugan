use super::*;
use crate::state::RegionCardSlot;
use mockugan_data::ids::RegionCardId;

fn neighbors() -> GameState {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "cedar_road", 0);
    state
}

/// Attack totals, defense and winner of one battle.
type BattleSummary = (Vec<(PlayerId, u32)>, u32, Option<PlayerId>);

fn battle_in(events: &[Event], province: &str) -> Option<BattleSummary> {
    events.iter().find_map(|e| match e {
        Event::BattleResolved {
            province: p,
            attackers,
            defense,
            winner,
            ..
        } if *p == px(province) => Some((attackers.clone(), *defense, *winner)),
        _ => None,
    })
}

fn successful_defense(events: &[Event], player: PlayerId, province: &str) -> bool {
    has_event(events, |e| {
        *e == Event::SuccessfulDefense {
            player,
            province: px(province),
        }
    })
}

#[test]
fn test_req_res_01_steps_run_in_order() {
    let mut state = neighbors();
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("cedar_road"),
    );
    let diplomacy = put(
        &mut state,
        P1,
        CombatTokenKind::Diplomacy,
        0,
        inside("cedar_road"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        1,
        border("greyfield", "bell_hollow"),
    );
    let events = resolve(&mut state);
    let index = |pred: &dyn Fn(&Event) -> bool| events.iter().position(pred).unwrap();
    let revealed = index(&|e| matches!(e, Event::Revealed { .. }));
    let raided = index(&|e| matches!(e, Event::RaidTriggered { stack, .. } if *stack == raid));
    let battle = index(&|e| matches!(e, Event::BattleResolved { .. }));
    let round_end = index(&|e| matches!(e, Event::RoundEnded { round: 1 }));
    assert!(revealed < raided && raided < battle && battle < round_end);
    assert!(
        !has_event(
            &events,
            |e| matches!(e, Event::DiplomacyResolved { stack, .. } if *stack == diplomacy)
        ),
        "raids resolve before diplomacy and discarded it"
    );
    assert_eq!(
        state.provinces[px("cedar_road").index()].special,
        Some(SpecialTokenKind::ScorchedEarth)
    );
}

#[test]
fn test_req_res_02_discards_go_to_public_discard_not_pool() {
    let mut state = neighbors();
    let pool_before = state.players[0].pool.len();
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Shinobi,
        1,
        inside("greyfield"),
    );
    resolve(&mut state);
    assert_eq!(state.players[0].discard.len(), 2);
    assert_eq!(
        state.players[0].pool.len(),
        pool_before - 2 - 5,
        "drew up to 6 next upkeep (bluff in hand)"
    );
    assert_eq!(state.token_count(P0), 27);
}

#[test]
fn test_req_rad_01_raid_triggered_by_adjacent_control() {
    let mut state = neighbors();
    special(&mut state, "cedar_road", SpecialTokenKind::HonorBonus);
    control(&mut state, P1, "cedar_road", 2);
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        3,
        inside("cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        border("cedar_road", "greyfield"),
    );
    let events = resolve(&mut state);
    assert!(has_event(
        &events,
        |e| matches!(e, Event::RaidTriggered { stack, .. } if *stack == raid)
    ));
    let board = state.provinces[px("cedar_road").index()];
    assert_eq!(board.control, None, "all control tokens removed");
    assert_eq!(
        board.special,
        Some(SpecialTokenKind::ScorchedEarth),
        "replaces the honor bonus"
    );
    assert_eq!(
        in_discard(&state, P1, CombatTokenKind::Army),
        2,
        "tokens in and on borders discarded"
    );
    assert!(battle_in(&events, "greyfield").is_none());
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Raid), 1);
}

#[test]
fn test_req_rad_01_raid_triggered_by_own_shinobi() {
    let mut state = two_players();
    control(&mut state, P1, "lighthouse", 0);
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("lighthouse"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Shinobi,
        1,
        inside("lighthouse"),
    );
    let events = resolve(&mut state);
    assert!(has_event(
        &events,
        |e| matches!(e, Event::RaidTriggered { stack, .. } if *stack == raid)
    ));
    assert!(state.provinces[px("lighthouse").index()].is_scorched());
}

#[test]
fn test_req_rad_01_untriggered_raid_is_discarded() {
    let mut state = neighbors();
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("lighthouse"),
    );
    let events = resolve(&mut state);
    assert!(has_event(&events, |e| *e == Event::RaidFizzled { stack: raid }));
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Raid), 1);
    assert_eq!(state.provinces[px("lighthouse").index()].special, None);
}

#[test]
fn test_req_leg_06_peace_gives_no_adjacency_for_raids() {
    let mut state = neighbors();
    special(&mut state, "greyfield", SpecialTokenKind::Peace);
    let raid = put(
        &mut state,
        P0,
        CombatTokenKind::Raid,
        0,
        inside("cedar_road"),
    );
    let events = resolve(&mut state);
    assert!(has_event(&events, |e| *e == Event::RaidFizzled { stack: raid }));
    assert_eq!(controller(&state, "cedar_road"), Some(P1));
}

#[test]
fn test_req_dip_01_diplomacy_discards_everything_and_places_peace() {
    let mut state = neighbors();
    put(
        &mut state,
        P1,
        CombatTokenKind::Diplomacy,
        0,
        inside("cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("cedar_road"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        5,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Shinobi,
        2,
        inside("cedar_road"),
    );
    let events = resolve(&mut state);
    let board = state.provinces[px("cedar_road").index()];
    assert_eq!(board.special, Some(SpecialTokenKind::Peace));
    assert_eq!(board.controller(), Some(P1));
    assert_eq!(
        in_discard(&state, P1, CombatTokenKind::Army),
        1,
        "own tokens too"
    );
    assert_eq!(in_discard(&state, P0, CombatTokenKind::Army), 1);
    assert!(battle_in(&events, "cedar_road").is_none());
    assert!(
        !successful_defense(&events, P1, "cedar_road"),
        "diplomacy is not a defense"
    );
}

#[test]
fn test_req_bat_01_battle_needs_an_attacker() {
    let mut state = neighbors();
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("cedar_road"),
    );
    let events = resolve(&mut state);
    assert!(!has_event(&events, |e| matches!(
        e,
        Event::BattleResolved { .. }
    )));
}

#[test]
fn test_req_bat_02_totals_include_blessings_face_up_printed_and_bonus() {
    let mut state = two_players();
    control(&mut state, P0, "bell_hollow", 0);
    control(&mut state, P1, "ironmouth", 2); // capital: printed 2
    special(&mut state, "ironmouth", SpecialTokenKind::DefenseBonus);
    let attack = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        4,
        border("bell_hollow", "ironmouth"),
    );
    bless(&mut state, P0, attack, 2);
    put(&mut state, P0, CombatTokenKind::Navy, 3, sea("ironmouth"));
    put(
        &mut state,
        P1,
        CombatTokenKind::Navy,
        1,
        inside("ironmouth"),
    );
    let events = resolve(&mut state);
    // attack 4+2+3 = 9; defense 2 printed + 2 bonus + 2 face-up + 1 navy = 7
    assert_eq!(
        battle_in(&events, "ironmouth"),
        Some((vec![(P0, 9)], 7, Some(P0)))
    );
}

#[test]
fn test_req_bat_03_tie_goes_to_defender() {
    let mut state = neighbors();
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("cedar_road"),
    );
    let events = resolve(&mut state);
    assert_eq!(battle_in(&events, "cedar_road").unwrap().2, None);
    assert_eq!(controller(&state, "cedar_road"), Some(P1));
}

#[test]
fn test_req_bat_03_tied_attackers_lose_to_weaker_defender() {
    let mut state = three_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "cedar_road", 0);
    control(&mut state, P2, "lotus_steps", 0);
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        3,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P2,
        CombatTokenKind::Army,
        3,
        border("lotus_steps", "cedar_road"),
    );
    let events = resolve(&mut state);
    assert_eq!(
        battle_in(&events, "cedar_road"),
        Some((vec![(P0, 3), (P2, 3)], 0, None))
    );
    assert_eq!(controller(&state, "cedar_road"), Some(P1));
    assert!(successful_defense(&events, P1, "cedar_road"));
}

#[test]
fn test_req_bat_03_empty_province_needs_more_than_printed_defense() {
    let mut state = neighbors();
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        1,
        border("greyfield", "gravefen"),
    ); // Blight, defense 1
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        2,
        border("greyfield", "watchfire"),
    );
    let events = resolve(&mut state);
    assert_eq!(
        battle_in(&events, "gravefen"),
        Some((vec![(P0, 1)], 1, None))
    );
    assert_eq!(controller(&state, "gravefen"), None);
    assert_eq!(controller(&state, "watchfire"), Some(P0));
}

#[test]
fn test_req_bat_04_attacker_win_replaces_all_control() {
    let mut state = neighbors();
    control(&mut state, P1, "cedar_road", 1);
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        5,
        border("greyfield", "cedar_road"),
    );
    resolve(&mut state);
    let control = state.provinces[px("cedar_road").index()].control.unwrap();
    assert_eq!(
        (control.player, control.face_down, control.face_up),
        (P0, 1, 0)
    );
}

#[test]
fn test_req_bat_05_successful_defense_when_defender_wins() {
    let mut state = neighbors();
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        1,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("cedar_road"),
    );
    let events = resolve(&mut state);
    assert!(successful_defense(&events, P1, "cedar_road"));
    assert_eq!(face_up(&state, "cedar_road"), 1);
}

#[test]
fn test_req_bat_05_successful_defense_when_attack_discarded_by_diplomacy() {
    let mut state = neighbors();
    // P0's own peace in Greyfield discards its attack on Cedar Road.
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        4,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Diplomacy,
        0,
        inside("greyfield"),
    );
    let events = resolve(&mut state);
    assert!(battle_in(&events, "cedar_road").is_none());
    assert!(successful_defense(&events, P1, "cedar_road"));
    assert!(!successful_defense(&events, P0, "greyfield"));
}

#[test]
fn test_req_bat_05_successful_defense_when_attack_discarded_by_raid() {
    let mut state = neighbors();
    control(&mut state, P1, "ironwood", 0);
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        4,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Raid,
        0,
        inside("greyfield"),
    );
    let events = resolve(&mut state);
    assert!(state.provinces[px("greyfield").index()].is_scorched());
    assert!(successful_defense(&events, P1, "cedar_road"));
}

#[test]
fn test_req_bat_05_unattacked_defender_is_a_successful_defense() {
    let mut state = neighbors();
    put(
        &mut state,
        P1,
        CombatTokenKind::Shinobi,
        1,
        inside("cedar_road"),
    );
    let events = resolve(&mut state);
    assert!(successful_defense(&events, P1, "cedar_road"));
}

#[test]
fn test_req_bat_05_bluffs_never_count() {
    let mut state = neighbors();
    put(
        &mut state,
        P0,
        CombatTokenKind::Bluff,
        0,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Bluff,
        0,
        inside("greyfield"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Navy,
        2,
        border("cedar_road", "greyfield"),
    ); // illegal
    let events = resolve(&mut state);
    assert!(!has_event(&events, |e| matches!(
        e,
        Event::SuccessfulDefense { .. }
    )));
    assert!(!has_event(&events, |e| matches!(
        e,
        Event::BattleResolved { .. }
    )));
}

#[test]
fn test_req_bat_06_every_token_leaves_the_board() {
    let mut state = neighbors();
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("cedar_road"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        3,
        border("greyfield", "watchfire"),
    );
    resolve(&mut state);
    assert!(state.stacks.is_empty());
    assert_eq!(
        in_discard(&state, P0, CombatTokenKind::Army)
            + in_discard(&state, P1, CombatTokenKind::Army),
        2
    );
}

#[test]
fn test_req_bat_07_battles_are_simultaneous() {
    let mut state = neighbors();
    // P1 takes Greyfield while P0's army from Greyfield takes Cedar Road.
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        3,
        border("greyfield", "cedar_road"),
    );
    put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        border("cedar_road", "greyfield"),
    );
    resolve(&mut state);
    assert_eq!(controller(&state, "cedar_road"), Some(P0));
    assert_eq!(controller(&state, "greyfield"), Some(P1));
}

#[test]
fn test_req_crd_01_claim_return_and_pass_on() {
    let mut state = three_players();
    for province in ["cedar_road", "lotus_steps", "bell_hollow"] {
        control(&mut state, P0, province, 0);
    }
    let valley = rules()
        .region_ix(&mockugan_data::ids::RegionId::new("pilgrim_valley"))
        .unwrap();
    state.region_cards[valley.index()] = RegionCardSlot::AtRegion(RegionCardId::new("T17"));
    resolve(&mut state);
    assert_eq!(
        state.region_cards[valley.index()],
        RegionCardSlot::Held {
            card: RegionCardId::new("T17"),
            by: P0
        }
    );

    // P2 takes the whole valley: the card passes straight to P2.
    for province in ["cedar_road", "lotus_steps", "bell_hollow"] {
        control(&mut state, P2, province, 0);
    }
    resolve(&mut state);
    assert_eq!(
        state.region_cards[valley.index()],
        RegionCardSlot::Held {
            card: RegionCardId::new("T17"),
            by: P2
        }
    );

    // Split control: the card returns to the region.
    control(&mut state, P1, "bell_hollow", 0);
    resolve(&mut state);
    assert_eq!(
        state.region_cards[valley.index()],
        RegionCardSlot::AtRegion(RegionCardId::new("T17"))
    );

    // Played cards are gone for good.
    state.region_cards[valley.index()] = RegionCardSlot::Played(RegionCardId::new("T17"));
    control(&mut state, P2, "bell_hollow", 0);
    resolve(&mut state);
    assert_eq!(
        state.region_cards[valley.index()],
        RegionCardSlot::Played(RegionCardId::new("T17"))
    );
}

#[test]
fn test_req_crd_01_scorched_provinces_do_not_block_region_control() {
    let mut state = two_players();
    control(&mut state, P0, "cedar_road", 0);
    control(&mut state, P0, "lotus_steps", 0);
    special(&mut state, "bell_hollow", SpecialTokenKind::ScorchedEarth);
    let valley = rules()
        .region_ix(&mockugan_data::ids::RegionId::new("pilgrim_valley"))
        .unwrap();
    resolve(&mut state);
    assert!(matches!(
        state.region_cards[valley.index()],
        RegionCardSlot::Held { by: P0, .. }
    ));
}

#[test]
fn test_req_spc_01_one_special_and_permanent_peace_and_scorched() {
    let mut state = two_players();
    let p = px("cedar_road");
    let mut events = Vec::new();
    crate::board::place_special(&mut state, p, SpecialTokenKind::Shrine, &mut events);
    crate::board::place_special(&mut state, p, SpecialTokenKind::Battlefield, &mut events);
    assert_eq!(state.special(p), Some(SpecialTokenKind::Battlefield));
    let shrines = state
        .special_supply
        .iter()
        .find(|(k, _)| *k == SpecialTokenKind::Shrine)
        .unwrap()
        .1;
    assert_eq!(shrines, 1, "replaced token goes back to the supply");
    crate::board::place_special(&mut state, p, SpecialTokenKind::Peace, &mut events);
    crate::board::place_special(&mut state, p, SpecialTokenKind::ScorchedEarth, &mut events);
    crate::board::place_special(&mut state, p, SpecialTokenKind::Shrine, &mut events);
    assert_eq!(state.special(p), Some(SpecialTokenKind::Peace));
}

#[test]
fn test_req_spc_01_shrine_cannot_be_attacked() {
    let mut state = neighbors();
    special(&mut state, "cedar_road", SpecialTokenKind::Shrine);
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        5,
        border("greyfield", "cedar_road"),
    );
    let events = resolve(&mut state);
    assert!(has_event(&events, |e| matches!(
        e,
        Event::StackIllegal { .. }
    )));
    assert_eq!(controller(&state, "cedar_road"), Some(P1));
}

#[test]
fn test_req_spc_01_harbor_makes_province_coastal() {
    let mut state = neighbors();
    special(&mut state, "cedar_road", SpecialTokenKind::Harbor);
    put(&mut state, P0, CombatTokenKind::Navy, 2, sea("cedar_road"));
    resolve(&mut state);
    assert_eq!(controller(&state, "cedar_road"), Some(P0));
}

#[test]
fn test_req_cmp_05_control_token_cap() {
    let mut state = neighbors();
    state.provinces[px("greyfield").index()].control = Some(Control {
        player: P0,
        face_down: 1,
        face_up: 29,
    });
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        5,
        border("greyfield", "watchfire"),
    );
    let events = resolve(&mut state);
    assert!(has_event(&events, |e| *e
        == Event::ControlSupplyExhausted { player: P0 }));
    assert_eq!(controller(&state, "watchfire"), None);
}

#[test]
fn test_req_anim_04_battle_event_lists_every_stack_and_its_strength() {
    let mut state = neighbors();
    let attack = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        3,
        border("greyfield", "cedar_road"),
    );
    bless(&mut state, P0, attack, 1);
    let guard = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        inside("cedar_road"),
    );
    let events = resolve(&mut state);
    let (attackers, defense, forces) = events
        .iter()
        .find_map(|e| match e {
            Event::BattleResolved {
                province,
                attackers,
                defense,
                forces,
                ..
            } if *province == px("cedar_road") => {
                Some((attackers.clone(), *defense, forces.clone()))
            }
            _ => None,
        })
        .unwrap();
    let attacking: Vec<_> = forces.iter().filter(|f| f.attacking).collect();
    assert_eq!(attacking.len(), 1);
    assert_eq!(attacking[0].stack, attack);
    assert_eq!(attacking[0].strength, 4, "blessing counts");
    assert_eq!(attackers, vec![(P0, 4)]);
    let defending: Vec<_> = forces.iter().filter(|f| !f.attacking).collect();
    assert_eq!(defending.len(), 1);
    assert_eq!(defending[0].stack, guard);
    assert_eq!(defending[0].owner, P1);
    assert!(defense >= 2, "the guard's strength is part of the defense");
}
