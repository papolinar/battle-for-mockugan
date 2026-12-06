//! Requirement tests for the shipped content data (SPEC §3-§5, §11).
//! Each test names the REQ it covers.

use mockugan_data::cards::{InitiativeKind, ObjectiveCondition, PlayTiming};
use mockugan_data::geometry::shared_border_length;
use mockugan_data::ids::{Clan, ProvinceId, RegionId};
use mockugan_data::map::Landmass;
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};
use mockugan_data::{GameData, validate};
use std::collections::BTreeSet;

fn data() -> GameData {
    GameData::load().expect("built-in data parses")
}

fn province_ids(names: &[&str]) -> BTreeSet<ProvinceId> {
    names.iter().map(|name| ProvinceId::new(*name)).collect()
}

fn assert_no_errors_of(check: mockugan_data::Check) {
    let errors = validate(&data()).err().unwrap_or_default();
    let matching: Vec<_> = errors.iter().filter(|e| e.check == check).collect();
    assert!(matching.is_empty(), "{matching:#?}");
}

#[test]
fn test_req_tst_04_builtin_data_validates() {
    let errors = validate(&data()).err().unwrap_or_default();
    assert!(errors.is_empty(), "data errors:\n{errors:#?}");
}

// --- Components (§3) ---

#[test]
fn test_req_cmp_01_seven_clans_with_capital_home_region_and_ability() {
    let data = data();
    assert_eq!(data.clans.len(), 7);
    for clan in Clan::ALL {
        let clan_data = data.clan(clan).expect("every clan defined");
        let capital = data
            .map
            .province(&clan_data.capital)
            .expect("capital exists");
        assert_eq!(capital.region, clan_data.home_region, "{clan}");
        assert!(!clan_data.ability_text.is_empty(), "{clan}");
    }
}

#[test]
fn test_req_cmp_02_token_mix_totals_27() {
    let data = data();
    assert_eq!(data.tokens.base_token_count(), 26);
    // Each clan adds exactly one clan token to the shared base mix.
    let per_clan = data.tokens.base_token_count() + 1;
    assert_eq!(per_clan, 27);
}

#[test]
fn test_req_cmp_02_base_mix_matches_spec_table() {
    let tokens = data().tokens;
    let faces: Vec<(CombatTokenKind, u8, u8)> = tokens
        .base_mix
        .iter()
        .map(|stack| (stack.kind, stack.strength, stack.count))
        .collect();
    use CombatTokenKind::*;
    let expected = vec![
        (Army, 1, 4),
        (Army, 2, 3),
        (Army, 3, 2),
        (Army, 4, 1),
        (Army, 5, 1),
        (Navy, 1, 2),
        (Navy, 2, 2),
        (Navy, 3, 1),
        (Shinobi, 1, 2),
        (Shinobi, 2, 1),
        (Blessing, 1, 2),
        (Blessing, 2, 1),
        (Diplomacy, 0, 1),
        (Raid, 0, 2),
        (Bluff, 0, 1),
    ];
    assert_eq!(faces, expected);
    let per_kind = [
        (Army, 11),
        (Navy, 5),
        (Shinobi, 3),
        (Blessing, 3),
        (Diplomacy, 1),
        (Raid, 2),
        (Bluff, 1),
    ];
    for (kind, count) in per_kind {
        assert_eq!(tokens.count_of(kind), count, "{kind:?}");
    }
}

#[test]
fn test_req_cmp_03_shared_supplies() {
    let tokens = data().tokens;
    use SpecialTokenKind::*;
    let expected = [
        (Peace, 15, 0, 0),
        (ScorchedEarth, 15, 0, 0),
        (HonorBonus, 4, 2, 0),
        (DefenseBonus, 4, 1, 2),
        (Shrine, 1, 0, 0),
        (Harbor, 1, 0, 0),
        (Battlefield, 1, 0, 0),
    ];
    for (kind, count, honor, defense) in expected {
        let supply = tokens.supply(kind).expect("supply listed");
        assert_eq!(
            (supply.count, supply.honor, supply.defense),
            (count, honor, defense),
            "{kind:?}"
        );
    }
    assert_eq!(tokens.supplies.len(), expected.len());
}

#[test]
fn test_req_cmp_04_card_counts() {
    let cards = data().cards;
    assert_eq!(cards.region_cards.len(), 22);
    assert_eq!(cards.objectives.len(), 12);
    assert_eq!((cards.scout.count, cards.scout.per_player), (10, 2));
    assert_eq!((cards.mystic.count, cards.mystic.per_player), (5, 1));
    let clan_cards = cards
        .initiative
        .iter()
        .filter(|c| matches!(c.kind, InitiativeKind::Clan(_)))
        .count();
    let neutral_cards = cards.initiative.len() - clan_cards;
    assert_eq!((clan_cards, neutral_cards), (7, 3));
    assert!(!cards.first_player.text.is_empty());
}

#[test]
fn test_req_cmp_05_thirty_control_tokens_per_clan() {
    assert_eq!(data().tokens.control_tokens_per_clan, 30);
}

// --- Clans (§4) ---

#[test]
fn test_req_cmp_01_clan_table_matches_spec() {
    let data = data();
    use CombatTokenKind::*;
    let expected = [
        (Clan::Tortoise, "shellwall", "ironmouth", Army, 4),
        (Clan::Heron, "reedmarch", "silverpond", Diplomacy, 0),
        (Clan::Serpent, "high_coils", "coilspire", Blessing, 3),
        (Clan::Tiger, "amber_plains", "pridehold", Army, 6),
        (Clan::Crow, "lantern_hills", "emberkeep", Navy, 4),
        (Clan::Spider, "silkwood", "webheart", Shinobi, 3),
        (Clan::Horse, "windsteppe", "hoofrest", Raid, 0),
    ];
    for (clan, home, capital, kind, strength) in expected {
        let clan_data = data.clan(clan).expect("clan defined");
        assert_eq!(clan_data.home_region, RegionId::new(home), "{clan}");
        assert_eq!(clan_data.capital, ProvinceId::new(capital), "{clan}");
        assert_eq!(clan_data.clan_token, TokenFace { kind, strength }, "{clan}");
    }
}

#[test]
fn test_req_cln_01_each_clan_has_a_distinct_ability() {
    let data = data();
    let abilities: BTreeSet<_> = data.clans.iter().map(|c| c.ability).collect();
    assert_eq!(abilities.len(), 7);
    for clan in &data.clans {
        assert!(!clan.ability_name.is_empty() && !clan.ability_text.is_empty());
    }
}

// --- Map (§5) ---

#[test]
fn test_req_map_01_30_provinces_in_11_regions() {
    let map = data().map;
    assert_eq!(map.provinces.len(), 30);
    assert_eq!(map.regions.len(), 11);
    let on = |landmass| {
        map.provinces
            .iter()
            .filter(|p| map.landmass_of(p) == Some(landmass))
            .count()
    };
    assert_eq!(on(Landmass::Mainland), 27);
    assert_eq!(on(Landmass::JadeIsle), 3);
}

#[test]
fn test_req_map_01_province_table_matches_spec() {
    let map = data().map;
    // id, region, coastal, flowers, printed defense (SPEC §5 province table)
    let expected = [
        ("coilspire", "high_coils", false, 2, 2),
        ("cloudstep", "high_coils", false, 1, 0),
        ("thunder_gap", "high_coils", false, 3, 0),
        ("emberkeep", "lantern_hills", false, 2, 2),
        ("inkstone", "lantern_hills", false, 2, 0),
        ("kitewatch", "lantern_hills", true, 1, 0),
        ("pridehold", "amber_plains", false, 2, 2),
        ("goldfield", "amber_plains", false, 2, 0),
        ("riverbend", "amber_plains", true, 2, 0),
        ("hoofrest", "windsteppe", false, 2, 2),
        ("longgrass", "windsteppe", false, 3, 0),
        ("dustwall", "windsteppe", false, 1, 0),
        ("webheart", "silkwood", false, 2, 2),
        ("shadowfen", "silkwood", false, 3, 0),
        ("mothglade", "silkwood", false, 1, 0),
        ("silverpond", "reedmarch", true, 2, 2),
        ("stillwater", "reedmarch", true, 2, 0),
        ("moonbridge", "reedmarch", true, 3, 0),
        ("ironmouth", "shellwall", true, 2, 2),
        ("watchfire", "shellwall", false, 1, 0),
        ("ironwood", "shellwall", false, 3, 0),
        ("greyfield", "shellwall", false, 2, 0),
        ("cedar_road", "pilgrim_valley", false, 3, 0),
        ("lotus_steps", "pilgrim_valley", true, 2, 0),
        ("bell_hollow", "pilgrim_valley", true, 3, 0),
        ("gravefen", "north_blight", false, 0, 1),
        ("ashmaw", "south_blight", true, 0, 1),
        ("jade_gate", "jade_isle", true, 2, 0),
        ("tidepearl", "jade_isle", true, 1, 0),
        ("lighthouse", "jade_isle", true, 1, 0),
    ];
    assert_eq!(map.provinces.len(), expected.len());
    for (id, region, coastal, flowers, defense) in expected {
        let province = map.province(&ProvinceId::new(id)).expect(id);
        assert_eq!(
            (
                province.region.as_str(),
                province.coastal,
                province.flowers,
                province.defense
            ),
            (region, coastal, flowers, defense),
            "{id}"
        );
    }
}

/// The 64 land borders of SPEC §5 "Land borders", each once.
const SPEC_BORDERS: [(&str, &str); 64] = [
    ("cloudstep", "hoofrest"),
    ("cloudstep", "coilspire"),
    ("cloudstep", "goldfield"),
    ("coilspire", "emberkeep"),
    ("coilspire", "goldfield"),
    ("coilspire", "thunder_gap"),
    ("thunder_gap", "emberkeep"),
    ("thunder_gap", "riverbend"),
    ("thunder_gap", "pridehold"),
    ("thunder_gap", "goldfield"),
    ("emberkeep", "inkstone"),
    ("emberkeep", "riverbend"),
    ("inkstone", "kitewatch"),
    ("inkstone", "riverbend"),
    ("kitewatch", "riverbend"),
    ("goldfield", "pridehold"),
    ("goldfield", "hoofrest"),
    ("goldfield", "longgrass"),
    ("goldfield", "shadowfen"),
    ("pridehold", "riverbend"),
    ("pridehold", "silverpond"),
    ("pridehold", "stillwater"),
    ("pridehold", "shadowfen"),
    ("pridehold", "webheart"),
    ("riverbend", "silverpond"),
    ("hoofrest", "longgrass"),
    ("hoofrest", "dustwall"),
    ("longgrass", "dustwall"),
    ("longgrass", "mothglade"),
    ("longgrass", "shadowfen"),
    ("dustwall", "mothglade"),
    ("dustwall", "watchfire"),
    ("mothglade", "shadowfen"),
    ("mothglade", "webheart"),
    ("mothglade", "watchfire"),
    ("mothglade", "ironwood"),
    ("shadowfen", "webheart"),
    ("webheart", "stillwater"),
    ("webheart", "moonbridge"),
    ("webheart", "ironwood"),
    ("silverpond", "stillwater"),
    ("stillwater", "moonbridge"),
    ("moonbridge", "ironwood"),
    ("moonbridge", "cedar_road"),
    ("moonbridge", "lotus_steps"),
    ("watchfire", "ironwood"),
    ("watchfire", "greyfield"),
    ("watchfire", "gravefen"),
    ("ironwood", "greyfield"),
    ("ironwood", "cedar_road"),
    ("greyfield", "cedar_road"),
    ("greyfield", "ironmouth"),
    ("ironmouth", "bell_hollow"),
    ("ironmouth", "gravefen"),
    ("ironmouth", "ashmaw"),
    ("greyfield", "gravefen"),
    ("greyfield", "bell_hollow"),
    ("cedar_road", "lotus_steps"),
    ("cedar_road", "bell_hollow"),
    ("lotus_steps", "bell_hollow"),
    ("gravefen", "ashmaw"),
    ("jade_gate", "tidepearl"),
    ("jade_gate", "lighthouse"),
    ("tidepearl", "lighthouse"),
];

/// SPEC §5 "Coastal (12)".
const SPEC_COASTAL: [&str; 12] = [
    "kitewatch",
    "riverbend",
    "silverpond",
    "stillwater",
    "moonbridge",
    "ironmouth",
    "lotus_steps",
    "bell_hollow",
    "ashmaw",
    "jade_gate",
    "tidepearl",
    "lighthouse",
];

fn unordered(a: &str, b: &str) -> (String, String) {
    if a < b {
        (a.to_owned(), b.to_owned())
    } else {
        (b.to_owned(), a.to_owned())
    }
}

#[test]
fn test_req_map_02_border_list_equals_spec_table() {
    let map = data().map;
    let actual: BTreeSet<(String, String)> = map
        .land_borders
        .iter()
        .map(|(a, b)| unordered(a.as_str(), b.as_str()))
        .collect();
    let spec: BTreeSet<(String, String)> =
        SPEC_BORDERS.iter().map(|(a, b)| unordered(a, b)).collect();
    assert_eq!(spec.len(), 64, "SPEC table has a duplicate");
    let expected = spec;
    assert_eq!(map.land_borders.len(), expected.len());
    let missing: Vec<_> = expected.difference(&actual).collect();
    let extra: Vec<_> = actual.difference(&expected).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "missing {missing:?}, extra {extra:?}"
    );
}

#[test]
fn test_req_map_02_coastal_list_equals_spec() {
    let map = data().map;
    let actual: BTreeSet<&str> = map
        .provinces
        .iter()
        .filter(|p| p.coastal)
        .map(|p| p.id.as_str())
        .collect();
    assert_eq!(actual, BTreeSet::from(SPEC_COASTAL));
}

#[test]
fn test_req_map_02_horse_serpent_spider_have_no_coast() {
    let map = data().map;
    for region in ["windsteppe", "high_coils", "silkwood"] {
        let region = RegionId::new(region);
        assert!(map.provinces_in(&region).all(|p| !p.coastal), "{region}");
    }
}

#[test]
fn test_req_map_01_blight_regions_are_single_province() {
    let map = data().map;
    let blight: Vec<_> = map.regions.iter().filter(|r| r.blight).collect();
    let names: BTreeSet<&str> = blight.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(names, BTreeSet::from(["north_blight", "south_blight"]));
    for region in blight {
        assert_eq!(map.provinces_in(&region.id).count(), 1, "{}", region.id);
    }
}

#[test]
fn test_req_map_01_outlines_do_not_overlap() {
    assert_no_errors_of(mockugan_data::Check::OutlineOverlap);
    assert_no_errors_of(mockugan_data::Check::Outline);
}

#[test]
fn test_req_map_01_outlines_match_land_borders() {
    assert_no_errors_of(mockugan_data::Check::OutlinesMatchBorders);
}

#[test]
fn test_req_map_02_adjacency_symmetric() {
    let map = data().map;
    let adjacency = map.adjacency();
    for (province, neighbors) in &adjacency {
        for neighbor in neighbors {
            assert!(
                adjacency[neighbor].contains(province),
                "{province} -> {neighbor} has no way back"
            );
        }
    }
    assert_no_errors_of(mockugan_data::Check::AdjacencyList);
}

#[test]
fn test_req_map_02_mainland_connected_by_land() {
    let map = data().map;
    let mainland: BTreeSet<&ProvinceId> = map
        .provinces
        .iter()
        .filter(|p| map.landmass_of(p) == Some(Landmass::Mainland))
        .map(|p| &p.id)
        .collect();
    assert!(map.land_components().contains(&mainland));
}

#[test]
fn test_req_map_02_jade_isle_is_separate_component_of_three_mutual_neighbors() {
    let map = data().map;
    let isle: BTreeSet<&ProvinceId> = map
        .provinces
        .iter()
        .filter(|p| map.landmass_of(p) == Some(Landmass::JadeIsle))
        .map(|p| &p.id)
        .collect();
    assert_eq!(isle.len(), 3);
    let components = map.land_components();
    assert!(components.contains(&isle));
    assert_eq!(components.len(), 2);
    let adjacency = map.adjacency();
    for a in &isle {
        let others: BTreeSet<&ProvinceId> = isle.iter().copied().filter(|b| b != a).collect();
        assert_eq!(adjacency[*a].clone(), others, "{a}");
        assert!(map.province(a).expect("exists").coastal, "{a}");
    }
}

#[test]
fn test_req_map_02_coastal_provinces_border_the_sea_and_landlocked_do_not() {
    assert_no_errors_of(mockugan_data::Check::Coastal);
}

#[test]
fn test_req_map_02_blight_borders_each_other_and_only_tortoise() {
    let map = data().map;
    let allowed = ["shellwall", "north_blight", "south_blight"];
    let adjacency = map.adjacency();
    for blight in map.provinces.iter().filter(|p| map.is_blight(p)) {
        for neighbor in &adjacency[&blight.id] {
            let region = &map.province(neighbor).expect("neighbor exists").region;
            assert!(
                allowed.contains(&region.as_str()),
                "{} borders {neighbor} in {region}",
                blight.id
            );
        }
    }
}

// --- Cards (§11) ---

#[test]
fn test_req_cmp_04_22_region_cards_two_per_region() {
    let data = data();
    assert_eq!(data.cards.region_cards.len(), 22);
    for region in &data.map.regions {
        let held = data
            .cards
            .region_cards
            .iter()
            .filter(|card| card.region == region.id)
            .count();
        assert_eq!(held, 2, "{}", region.id);
    }
}

#[test]
fn test_req_cmp_04_four_blight_cards_cost_a_sacrifice() {
    let data = data();
    let blight_cards: Vec<_> = data
        .cards
        .region_cards
        .iter()
        .filter(|card| data.map.region(&card.region).is_some_and(|r| r.blight))
        .collect();
    assert_eq!(blight_cards.len(), 4);
    for card in &data.cards.region_cards {
        let is_blight = blight_cards.iter().any(|b| b.id == card.id);
        let expected = if is_blight {
            PlayTiming::PlacementWithSacrifice
        } else {
            PlayTiming::Upkeep
        };
        assert_eq!(card.play, expected, "{}", card.id);
    }
}

#[test]
fn test_req_cmp_04_objectives_match_spec_honor() {
    let cards = data().cards;
    let expected = [
        ("O01", 7),
        ("O02", 10),
        ("O03", 6),
        ("O04", 8),
        ("O05", 8),
        ("O06", 6),
        ("O07", 6),
        ("O08", 7),
        ("O09", 5),
        ("O10", 5),
        ("O11", 6),
        ("O12", 6),
    ];
    let actual: Vec<(&str, u8)> = cards
        .objectives
        .iter()
        .map(|o| (o.id.as_str(), o.honor))
        .collect();
    assert_eq!(actual, expected);
    let island = cards
        .objectives
        .iter()
        .find(|o| o.id.as_str() == "O12")
        .expect("O12 exists");
    assert_eq!(island.name, "Island Holdings");
    assert_eq!(
        island.condition,
        ObjectiveCondition::ProvincesInRegion {
            region: RegionId::new("jade_isle"),
            min: 2
        }
    );
}

#[test]
fn test_req_upk_01_initiative_deck_has_each_clan_and_neutral_once() {
    assert_no_errors_of(mockugan_data::Check::Initiative);
}

#[test]
fn test_req_ip_02_original_names_only() {
    let data = data();
    let forbidden = [
        "rokugan", "crab", "crane", "dragon", "lion", "phoenix", "scorpion", "unicorn",
    ];
    let mut names: Vec<String> = data.map.provinces.iter().map(|p| p.name.clone()).collect();
    names.extend(data.map.regions.iter().map(|r| r.name.clone()));
    names.extend(data.clans.iter().map(|c| c.name.clone()));
    names.extend(data.cards.region_cards.iter().map(|c| c.name.clone()));
    names.extend(data.cards.objectives.iter().map(|o| o.name.clone()));
    for name in names {
        let lower = name.to_lowercase();
        assert!(
            !forbidden.iter().any(|word| lower.contains(word)),
            "{name} uses a name from the original game"
        );
    }
}

#[test]
fn test_req_map_02_land_neighbors_known_examples() {
    let map = data().map;
    let adjacency = map.adjacency();
    let neighbors = |id: &str| -> BTreeSet<ProvinceId> {
        adjacency[&ProvinceId::new(id)]
            .iter()
            .map(|id| (*id).clone())
            .collect()
    };
    assert_eq!(
        neighbors("gravefen"),
        province_ids(&["ashmaw", "greyfield", "ironmouth", "watchfire"])
    );
    assert_eq!(
        neighbors("ashmaw"),
        province_ids(&["gravefen", "ironmouth"])
    );
    assert_eq!(
        neighbors("bell_hollow"),
        province_ids(&["cedar_road", "greyfield", "ironmouth", "lotus_steps"])
    );
    assert_eq!(neighbors("pridehold").len(), 7);
}

#[test]
fn test_req_map_04_blight_provinces_share_a_real_edge() {
    let map = data().map;
    let outline = |id: &str| &map.province(&ProvinceId::new(id)).expect(id).outline;
    let shared = shared_border_length(outline("gravefen"), outline("ashmaw"));
    assert!(
        shared > 0,
        "Gravefen and Ashmaw must share an edge, not a corner"
    );
}

#[test]
fn test_req_map_04_corner_only_touches_are_not_borders() {
    let map = data().map;
    let adjacency = map.adjacency();
    let mut corner_pairs = 0;
    for (i, a) in map.provinces.iter().enumerate() {
        for b in &map.provinces[i + 1..] {
            let shares_vertex = a.outline.iter().any(|v| b.outline.contains(v));
            if shares_vertex && shared_border_length(&a.outline, &b.outline) == 0 {
                corner_pairs += 1;
                assert!(!adjacency[&a.id].contains(&b.id), "{}-{}", a.id, b.id);
            }
        }
    }
    // Corner touches may or may not occur in the drawing; the rule itself is unit-tested
    // in geometry.rs. Report how many this map has so a regression is visible.
    eprintln!("corner-only touches checked: {corner_pairs}");
}
