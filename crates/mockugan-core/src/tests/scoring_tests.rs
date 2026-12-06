use super::*;
use crate::scoring::{ScoreLine, objective_met, score_player, winners};
use mockugan_data::ids::ObjectiveId;

fn met(state: &GameState, player: PlayerId, objective: &str) -> bool {
    let objective = rules().objective(&ObjectiveId::new(objective)).unwrap();
    objective_met(state, rules(), player, objective)
}

#[test]
fn test_req_scr_01_score_breakdown() {
    let mut state = two_players();
    control(&mut state, P0, "cedar_road", 2);
    control(&mut state, P0, "lotus_steps", 0);
    control(&mut state, P0, "bell_hollow", 0);
    control(&mut state, P0, "gravefen", 1);
    special(&mut state, "lotus_steps", SpecialTokenKind::HonorBonus);
    special(&mut state, "bell_hollow", SpecialTokenKind::DefenseBonus);
    special(&mut state, "ironmouth", SpecialTokenKind::HonorBonus); // not controlled
    state.players[0].objective = Some(ObjectiveId::new("O10"));
    let line = score_player(&state, rules(), P0);
    assert_eq!(line.flowers, 3 + 2 + 3);
    assert_eq!(
        line.face_up_control, 2,
        "Blight face-up tokens score nothing"
    );
    assert_eq!(
        (line.regions, line.region_honor),
        (1, 5),
        "Blight regions score nothing"
    );
    assert_eq!(line.bonus_tokens, 2 + 1);
    assert!(line.objective_met);
    assert_eq!(line.objective_honor, 5);
    assert_eq!(line.provinces, 4);
    assert_eq!(line.total, 8 + 2 + 5 + 3 + 5);
}

#[test]
fn test_req_scr_01_unmet_objective_scores_nothing() {
    let mut state = two_players();
    control(&mut state, P0, "cedar_road", 0);
    state.players[0].objective = Some(ObjectiveId::new("O05"));
    let line = score_player(&state, rules(), P0);
    assert!(!line.objective_met);
    assert_eq!(line.total, 3);
}

fn line(player: u8, total: u32, regions: u32, provinces: u32) -> ScoreLine {
    ScoreLine {
        player: PlayerId(player),
        flowers: 0,
        face_up_control: 0,
        regions,
        region_honor: 0,
        bonus_tokens: 0,
        objective: None,
        objective_met: false,
        objective_honor: 0,
        provinces,
        total,
    }
}

#[test]
fn test_req_scr_02_tie_break_regions_then_provinces_then_shared() {
    assert_eq!(winners(&[line(0, 30, 1, 9), line(1, 31, 0, 1)]), vec![P1]);
    assert_eq!(winners(&[line(0, 30, 2, 5), line(1, 30, 1, 9)]), vec![P0]);
    assert_eq!(winners(&[line(0, 30, 2, 5), line(1, 30, 2, 6)]), vec![P1]);
    assert_eq!(
        winners(&[line(0, 30, 2, 6), line(1, 30, 2, 6), line(2, 10, 0, 0)]),
        vec![P0, P1]
    );
}

#[test]
fn test_req_scr_03_game_end_reveals_every_objective() {
    let game =
        crate::random_play::play_random_game(config(&[Clan::Crow, Clan::Spider]), 5, 6, 0).unwrap();
    let result = game.state.result().unwrap();
    for (seat, line) in result.scores.iter().enumerate() {
        assert_eq!(line.objective, game.state.players[seat].objective);
        assert!(line.objective.is_some());
    }
    assert_eq!(crate::view(&game.state, P0).result.as_ref(), Some(result));
}

#[test]
fn test_req_obj_01_thresholds_are_at_least() {
    let mut state = two_players();
    let provinces: Vec<ProvinceIx> = rules().province_ixs().take(13).collect();
    for p in &provinces {
        state.provinces[p.index()].control = Some(Control {
            player: P0,
            face_down: 1,
            face_up: 0,
        });
    }
    assert!(met(&state, P0, "O05"), "13 provinces meets 12+");
    assert!(!met(&state, P1, "O05"));
}

#[test]
fn test_req_obj_01_humble_path_counts_ties() {
    let mut state = three_players();
    control(&mut state, P0, "cedar_road", 0);
    control(&mut state, P1, "lotus_steps", 0);
    control(&mut state, P2, "bell_hollow", 0);
    control(&mut state, P2, "greyfield", 0);
    assert!(met(&state, P0, "O04"));
    assert!(met(&state, P1, "O04"));
    assert!(!met(&state, P2, "O04"));
}

#[test]
fn test_req_obj_01_conditions() {
    let mut state = two_players(); // P0 Tortoise, P1 Heron
    for p in [
        "ironmouth",
        "silverpond",
        "kitewatch",
        "riverbend",
        "stillwater",
        "moonbridge",
    ] {
        control(&mut state, P0, p, 0);
    }
    assert!(met(&state, P0, "O01"), "6 coastal");
    control(&mut state, P1, "moonbridge", 0);
    control(&mut state, P0, "greyfield", 0);
    special(&mut state, "greyfield", SpecialTokenKind::Harbor);
    assert!(met(&state, P0, "O01"), "harbor counts as coastal");

    assert!(met(&state, P0, "O03"), "Heron capital Silverpond");
    let mut own_only = two_players();
    control(&mut own_only, P0, "ironmouth", 0);
    assert!(!met(&own_only, P0, "O03"), "own capital doesn't count");
    control(&mut own_only, P0, "hoofrest", 0);
    assert!(
        met(&own_only, P0, "O03"),
        "capital of a clan not in play counts"
    );

    for p in ["watchfire", "ironwood", "greyfield"] {
        control(&mut own_only, P0, p, 0);
    }
    assert!(met(&own_only, P0, "O08"), "whole Shellwall");
    own_only.provinces[px("watchfire").index()].control = None;
    assert!(!met(&own_only, P0, "O08"));
    special(&mut own_only, "watchfire", SpecialTokenKind::ScorchedEarth);
    assert!(met(&own_only, P0, "O08"), "scorched provinces are skipped");

    let mut wonders = two_players();
    for (p, kind) in [
        ("cedar_road", SpecialTokenKind::Peace),
        ("lotus_steps", SpecialTokenKind::Shrine),
        ("bell_hollow", SpecialTokenKind::ScorchedEarth),
    ] {
        control(&mut wonders, P0, p, 0);
        special(&mut wonders, p, kind);
    }
    assert!(!met(&wonders, P0, "O06"), "scorched earth doesn't count");
    control(&mut wonders, P0, "greyfield", 0);
    special(&mut wonders, "greyfield", SpecialTokenKind::Battlefield);
    assert!(met(&wonders, P0, "O06"));
    assert!(met(&wonders, P0, "O10"), "Pilgrim's Road");

    let mut misc = two_players();
    control(&mut misc, P0, "gravefen", 3);
    control(&mut misc, P0, "jade_gate", 3);
    assert!(met(&misc, P0, "O09"));
    assert!(
        met(&misc, P0, "O07"),
        "face-up tokens anywhere, Blight included"
    );
    assert!(!met(&misc, P0, "O12"));
    control(&mut misc, P0, "tidepearl", 0);
    assert!(met(&misc, P0, "O12"));
    assert!(!met(&misc, P0, "O11"));
    for p in ["thunder_gap", "longgrass", "shadowfen"] {
        control(&mut misc, P0, p, 0);
    }
    assert!(met(&misc, P0, "O11"), "0+2+1+3+3+3 = 12 flowers");
    control(&mut misc, P0, "cedar_road", 0);
    assert!(!met(&misc, P0, "O02"), "6 regions");
    control(&mut misc, P0, "riverbend", 0);
    assert!(met(&misc, P0, "O02"), "7 regions");
}

#[test]
fn test_req_obj_01_progress_for_all_twelve_objectives() {
    use crate::scoring::{ObjectiveProgress, objective_progress};
    let mut state = two_players(); // P0 Tortoise
    for p in [
        "stillwater",
        "moonbridge",
        "lotus_steps",
        "cedar_road",
        "gravefen",
        "jade_gate",
        "ironmouth",
    ] {
        control(&mut state, P0, p, 0);
    }
    control(&mut state, P0, "silverpond", 2); // Heron's capital
    special(&mut state, "cedar_road", SpecialTokenKind::HonorBonus);
    control(&mut state, P1, "watchfire", 0);
    let progress = |player: PlayerId, id: &str| {
        let objective = rules().objective(&ObjectiveId::new(id)).unwrap();
        let p = objective_progress(&state, rules(), player, objective);
        assert_eq!(p.met, objective_met(&state, rules(), player, objective));
        (p.current, p.target, p.met)
    };
    assert_eq!(
        progress(P0, "O01"),
        (6, 6, true),
        "coastal incl. silverpond"
    );
    assert_eq!(progress(P0, "O02"), (5, 7, false), "regions");
    assert_eq!(progress(P0, "O03"), (1, 1, true), "other capital");
    assert_eq!(progress(P0, "O04"), (8, 1, false), "fewest");
    assert_eq!(progress(P1, "O04"), (1, 8, true));
    assert_eq!(progress(P0, "O05"), (8, 12, false));
    assert_eq!(progress(P0, "O06"), (1, 3, false));
    assert_eq!(progress(P0, "O07"), (2, 6, false));
    assert_eq!(progress(P0, "O08"), (1, 4, false), "Shellwall");
    assert_eq!(progress(P0, "O09"), (1, 1, true));
    assert_eq!(progress(P0, "O10"), (2, 2, true));
    assert_eq!(progress(P0, "O11"), (16, 10, true));
    assert_eq!(progress(P0, "O12"), (1, 2, false));

    state.players[0].objective = Some(ObjectiveId::new("O12"));
    assert_eq!(
        crate::view(&state, P0).objective_progress,
        Some(ObjectiveProgress {
            current: 1,
            target: 2,
            met: false
        })
    );
}
