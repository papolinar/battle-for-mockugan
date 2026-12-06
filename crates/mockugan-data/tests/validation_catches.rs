//! Each validation rule fires on broken data, and `validate` reports every error at once.

use mockugan_data::cards::PlayTiming;
use mockugan_data::ids::{ProvinceId, RegionId};
use mockugan_data::{Check, GameData, validate};

fn data() -> GameData {
    GameData::load().expect("built-in data parses")
}

fn checks_failed(data: &GameData) -> Vec<Check> {
    validate(data)
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|e| e.check)
        .collect()
}

fn remove_border(data: &mut GameData, a: &str, b: &str) {
    let (a, b) = (ProvinceId::new(a), ProvinceId::new(b));
    data.map
        .land_borders
        .retain(|(x, y)| !((*x == a && *y == b) || (*x == b && *y == a)));
}

#[test]
fn test_req_tst_04_validate_reports_all_errors() {
    let mut data = data();
    data.tokens.base_mix[0].count += 1;
    data.cards.objectives.pop();
    let failed = checks_failed(&data);
    assert!(failed.contains(&Check::TokenMix), "{failed:?}");
    assert!(failed.contains(&Check::Counts), "{failed:?}");
}

#[test]
fn test_req_cmp_02_wrong_token_total_rejected() {
    let mut data = data();
    data.tokens.base_mix.pop();
    assert!(checks_failed(&data).contains(&Check::TokenMix));
}

#[test]
fn test_req_cmp_03_missing_supply_rejected() {
    let mut data = data();
    data.tokens.supplies.pop();
    assert!(checks_failed(&data).contains(&Check::Supplies));
}

#[test]
fn test_req_map_02_duplicate_border_rejected() {
    let mut data = data();
    let (a, b) = data.map.land_borders[0].clone();
    data.map.land_borders.push((b, a));
    assert!(checks_failed(&data).contains(&Check::AdjacencyList));
}

#[test]
fn test_req_map_02_disconnected_mainland_rejected() {
    let mut data = data();
    // Ashmaw's only two borders.
    remove_border(&mut data, "ashmaw", "gravefen");
    remove_border(&mut data, "ashmaw", "ironmouth");
    let failed = checks_failed(&data);
    assert!(failed.contains(&Check::LandConnectivity), "{failed:?}");
}

#[test]
fn test_req_map_02_border_between_landmasses_rejected() {
    let mut data = data();
    data.map
        .land_borders
        .push((ProvinceId::new("kitewatch"), ProvinceId::new("jade_gate")));
    assert!(checks_failed(&data).contains(&Check::LandConnectivity));
}

#[test]
fn test_req_map_02_jade_isle_must_be_mutually_adjacent() {
    let mut data = data();
    remove_border(&mut data, "tidepearl", "lighthouse");
    assert!(checks_failed(&data).contains(&Check::LandConnectivity));
}

#[test]
fn test_req_map_02_blight_provinces_must_border_each_other() {
    let mut data = data();
    remove_border(&mut data, "gravefen", "ashmaw");
    assert!(checks_failed(&data).contains(&Check::BlightBorders));
}

#[test]
fn test_req_map_02_blight_bordering_other_clan_rejected() {
    let mut data = data();
    data.map
        .land_borders
        .push((ProvinceId::new("gravefen"), ProvinceId::new("cedar_road")));
    assert!(checks_failed(&data).contains(&Check::BlightBorders));
}

#[test]
fn test_req_map_02_coastal_flag_must_match_outline() {
    let mut data = data();
    let province = data
        .map
        .provinces
        .iter_mut()
        .find(|p| p.id.as_str() == "watchfire")
        .expect("watchfire exists");
    province.coastal = true;
    assert!(checks_failed(&data).contains(&Check::Coastal));
}

#[test]
fn test_req_map_01_border_without_shared_outline_rejected() {
    let mut data = data();
    remove_border(&mut data, "webheart", "shadowfen");
    assert!(checks_failed(&data).contains(&Check::OutlinesMatchBorders));
}

#[test]
fn test_req_map_01_overlapping_outlines_rejected() {
    let mut data = data();
    let copy = data.map.provinces[0].outline.clone();
    data.map.provinces[1].outline = copy;
    assert!(checks_failed(&data).contains(&Check::OutlineOverlap));
}

#[test]
fn test_req_map_01_diagonal_outline_rejected() {
    let mut data = data();
    data.map.provinces[0].outline = vec![(0, 0), (10, 0), (0, 10), (5, 5)];
    assert!(checks_failed(&data).contains(&Check::Outline));
}

#[test]
fn test_req_cmp_04_three_cards_in_one_region_rejected() {
    let mut data = data();
    data.cards.region_cards[0].region = RegionId::new("jade_isle");
    assert!(checks_failed(&data).contains(&Check::RegionCards));
}

#[test]
fn test_req_cmp_04_blight_card_without_sacrifice_rejected() {
    let mut data = data();
    let card = data
        .cards
        .region_cards
        .iter_mut()
        .find(|c| c.id.as_str() == "B01")
        .expect("B01 exists");
    card.play = PlayTiming::Upkeep;
    assert!(checks_failed(&data).contains(&Check::RegionCards));
}

#[test]
fn test_req_upk_01_missing_initiative_card_rejected() {
    let mut data = data();
    data.cards.initiative.pop();
    assert!(checks_failed(&data).contains(&Check::Initiative));
}

#[test]
fn test_req_map_01_unknown_reference_rejected() {
    let mut data = data();
    data.clans[0].capital = ProvinceId::new("atlantis");
    assert!(checks_failed(&data).contains(&Check::References));
}

#[test]
fn test_req_tst_04_malformed_ron_names_the_file() {
    let mut sources = mockugan_data::BUILTIN;
    sources.cards = "(";
    let error = GameData::parse(sources).expect_err("bad RON must fail");
    assert_eq!(error.file, "cards.ron");
}
