//! Data validation against the SPEC's structural rules. [`validate`] reports every
//! problem it finds, not just the first.

use crate::GameData;
use crate::cards::{CardData, InitiativeKind, NeutralInitiative, ObjectiveCondition, PlayTiming};
use crate::geometry;
use crate::ids::{Clan, ProvinceId, RegionId};
use crate::map::{Landmass, MapData};
use crate::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Base combat tokens per clan; the clan token makes 27 (REQ-CMP-01).
pub const BASE_TOKENS_PER_CLAN: u32 = 26;
pub const CONTROL_TOKENS_PER_CLAN: u8 = 30;
pub const MAX_PLAYERS: u8 = 5;
pub const REGIONS: usize = 11;
pub const PROVINCES: usize = 30;
pub const REGION_CARDS_PER_REGION: usize = 2;
pub const OBJECTIVES: usize = 12;
pub const JADE_ISLE_PROVINCES: usize = 3;
/// Clans whose home-region provinces may border the Blight, besides the other Blight
/// province (REQ-MAP-02).
pub const BLIGHT_BORDER_CLANS: [Clan; 1] = [Clan::Tortoise];

/// Which rule a [`DataError`] breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Check {
    UniqueIds,
    References,
    TokenMix,
    Supplies,
    Clans,
    Counts,
    AdjacencyList,
    LandConnectivity,
    Coastal,
    BlightBorders,
    RegionContiguity,
    PrintedDefense,
    Outline,
    OutlineOverlap,
    OutlinesMatchBorders,
    RegionCards,
    Objectives,
    PlayerCards,
    Initiative,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataError {
    pub check: Check,
    pub message: String,
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.check, self.message)
    }
}

impl std::error::Error for DataError {}

#[derive(Default)]
struct Errors(Vec<DataError>);

impl Errors {
    fn push(&mut self, check: Check, message: impl Into<String>) {
        self.0.push(DataError {
            check,
            message: message.into(),
        });
    }

    fn expect_count(&mut self, what: &str, expected: usize, actual: usize) {
        if expected != actual {
            self.push(
                Check::Counts,
                format!("expected {expected} {what}, found {actual}"),
            );
        }
    }

    fn expect_unique<'a>(&mut self, what: &str, ids: impl Iterator<Item = &'a str>) {
        let mut seen = BTreeSet::new();
        for id in ids {
            if !seen.insert(id) {
                self.push(Check::UniqueIds, format!("duplicate {what} id `{id}`"));
            }
        }
    }
}

/// Checks all data against the SPEC's rules and returns every error found.
pub fn validate(data: &GameData) -> Result<(), Vec<DataError>> {
    let mut errors = Errors::default();
    check_tokens(data, &mut errors);
    check_clans(data, &mut errors);
    check_map(data, &mut errors);
    check_cards(data, &mut errors);
    if errors.0.is_empty() {
        Ok(())
    } else {
        Err(errors.0)
    }
}

fn check_token_face(face: TokenFace, context: &str, errors: &mut Errors) {
    let ok = if face.kind.has_strength() {
        face.strength >= 1
    } else {
        face.strength == 0
    };
    if !ok {
        errors.push(
            Check::TokenMix,
            format!(
                "{context}: {:?} cannot have strength {}",
                face.kind, face.strength
            ),
        );
    }
}

fn check_tokens(data: &GameData, errors: &mut Errors) {
    let tokens = &data.tokens;
    let mut faces = BTreeSet::new();
    for stack in &tokens.base_mix {
        check_token_face(stack.face(), "base mix", errors);
        if stack.count == 0 {
            errors.push(
                Check::TokenMix,
                format!("base mix: {:?} stack has count 0", stack.face()),
            );
        }
        if !faces.insert(stack.face()) {
            errors.push(
                Check::TokenMix,
                format!("base mix: {:?} listed twice", stack.face()),
            );
        }
    }
    if tokens.base_token_count() != BASE_TOKENS_PER_CLAN {
        errors.push(
            Check::TokenMix,
            format!(
                "base mix has {} tokens, expected {BASE_TOKENS_PER_CLAN}",
                tokens.base_token_count()
            ),
        );
    }
    if tokens.count_of(CombatTokenKind::Bluff) != 1 {
        errors.push(Check::TokenMix, "base mix must hold exactly 1 bluff");
    }
    if tokens.control_tokens_per_clan != CONTROL_TOKENS_PER_CLAN {
        errors.push(
            Check::TokenMix,
            format!("expected {CONTROL_TOKENS_PER_CLAN} control tokens per clan"),
        );
    }
    for kind in SpecialTokenKind::ALL {
        let listed = tokens.supplies.iter().filter(|s| s.kind == kind).count();
        if listed != 1 {
            errors.push(
                Check::Supplies,
                format!("{kind:?} listed {listed} times, expected once"),
            );
        }
    }
    for supply in tokens.supplies.iter().filter(|s| s.count == 0) {
        errors.push(
            Check::Supplies,
            format!("{:?} supply is empty", supply.kind),
        );
    }
}

fn check_clans(data: &GameData, errors: &mut Errors) {
    errors.expect_count("clans", Clan::ALL.len(), data.clans.len());
    for clan in Clan::ALL {
        let listed = data.clans.iter().filter(|c| c.clan == clan).count();
        if listed != 1 {
            errors.push(
                Check::Clans,
                format!("{clan} listed {listed} times, expected once"),
            );
        }
    }
    let mut abilities = BTreeSet::new();
    let mut home_regions = BTreeSet::new();
    for clan in &data.clans {
        let context = format!("clan {}", clan.clan);
        check_token_face(clan.clan_token, &context, errors);
        if clan.clan_token.kind == CombatTokenKind::Bluff {
            errors.push(
                Check::Clans,
                format!("{context}: clan token cannot be a bluff"),
            );
        }
        if !abilities.insert(clan.ability) {
            errors.push(
                Check::Clans,
                format!("{context}: ability {:?} reused", clan.ability),
            );
        }
        if !home_regions.insert(&clan.home_region) {
            errors.push(
                Check::Clans,
                format!("{context}: home region shared with another clan"),
            );
        }
        check_clan_places(data, clan, &context, errors);
    }
}

fn check_clan_places(
    data: &GameData,
    clan: &crate::clans::ClanData,
    context: &str,
    errors: &mut Errors,
) {
    let Some(region) = data.map.region(&clan.home_region) else {
        errors.push(
            Check::References,
            format!("{context}: unknown home region `{}`", clan.home_region),
        );
        return;
    };
    if region.blight {
        errors.push(Check::Clans, format!("{context}: home region is Blight"));
    }
    match data.map.province(&clan.capital) {
        None => errors.push(
            Check::References,
            format!("{context}: unknown capital `{}`", clan.capital),
        ),
        Some(capital) if capital.region != clan.home_region => errors.push(
            Check::Clans,
            format!(
                "{context}: capital `{}` is outside its home region",
                clan.capital
            ),
        ),
        Some(capital) if capital.defense == 0 => errors.push(
            Check::PrintedDefense,
            format!(
                "{context}: capital `{}` has no printed defense",
                clan.capital
            ),
        ),
        Some(_) => {}
    }
}

fn check_map(data: &GameData, errors: &mut Errors) {
    let map = &data.map;
    errors.expect_count("regions", REGIONS, map.regions.len());
    errors.expect_count("provinces", PROVINCES, map.provinces.len());
    errors.expect_unique("region", map.regions.iter().map(|r| r.id.as_str()));
    errors.expect_unique("province", map.provinces.iter().map(|p| p.id.as_str()));
    for province in &map.provinces {
        if map.region(&province.region).is_none() {
            errors.push(
                Check::References,
                format!(
                    "province `{}`: unknown region `{}`",
                    province.id, province.region
                ),
            );
        }
    }
    for region in &map.regions {
        if map.provinces_in(&region.id).next().is_none() {
            errors.push(
                Check::Counts,
                format!("region `{}` has no provinces", region.id),
            );
        }
    }
    check_border_list(map, errors);
    check_land_connectivity(map, errors);
    check_blight_borders(data, errors);
    check_region_contiguity(map, errors);
    check_printed_defense(data, errors);
    check_outlines(map, errors);
}

fn check_border_list(map: &MapData, errors: &mut Errors) {
    let mut seen = BTreeSet::new();
    for (a, b) in &map.land_borders {
        for end in [a, b] {
            if map.province(end).is_none() {
                errors.push(
                    Check::References,
                    format!("land border `{a}`-`{b}`: unknown province `{end}`"),
                );
            }
        }
        if a == b {
            errors.push(
                Check::AdjacencyList,
                format!("land border `{a}`-`{b}` is a self-loop"),
            );
        }
        if !seen.insert((a.min(b), a.max(b))) {
            errors.push(
                Check::AdjacencyList,
                format!("land border `{a}`-`{b}` listed twice"),
            );
        }
    }
}

fn check_land_connectivity(map: &MapData, errors: &mut Errors) {
    for component in map.land_components() {
        let landmasses: BTreeSet<Landmass> = component
            .iter()
            .filter_map(|id| map.province(id))
            .filter_map(|province| map.landmass_of(province))
            .collect();
        if landmasses.len() > 1 {
            errors.push(
                Check::LandConnectivity,
                format!("land borders join landmasses {landmasses:?}"),
            );
        }
    }
    for landmass in [Landmass::Mainland, Landmass::JadeIsle] {
        let components = map
            .land_components()
            .into_iter()
            .filter(|component| {
                component.iter().any(|id| {
                    map.province(id)
                        .and_then(|province| map.landmass_of(province))
                        == Some(landmass)
                })
            })
            .count();
        if components != 1 {
            errors.push(
                Check::LandConnectivity,
                format!("{landmass:?} splits into {components} land components, expected 1"),
            );
        }
    }
    check_jade_isle(map, errors);
}

/// Jade Isle is exactly 3 provinces, each bordering the other two.
fn check_jade_isle(map: &MapData, errors: &mut Errors) {
    let isle: Vec<&ProvinceId> = map
        .provinces
        .iter()
        .filter(|p| map.landmass_of(p) == Some(Landmass::JadeIsle))
        .map(|p| &p.id)
        .collect();
    if isle.len() != JADE_ISLE_PROVINCES {
        errors.push(
            Check::LandConnectivity,
            format!(
                "Jade Isle has {} provinces, expected {JADE_ISLE_PROVINCES}",
                isle.len()
            ),
        );
    }
    let adjacency = map.adjacency();
    for (i, a) in isle.iter().enumerate() {
        for b in &isle[i + 1..] {
            if !adjacency[a].contains(b) {
                errors.push(
                    Check::LandConnectivity,
                    format!("Jade Isle provinces `{a}` and `{b}` must border each other"),
                );
            }
        }
    }
}

fn check_blight_borders(data: &GameData, errors: &mut Errors) {
    let map = &data.map;
    let allowed: BTreeSet<&RegionId> = BLIGHT_BORDER_CLANS
        .iter()
        .filter_map(|clan| data.clan(*clan))
        .map(|clan| &clan.home_region)
        .collect();
    let adjacency = map.adjacency();
    let blight: Vec<_> = map.provinces.iter().filter(|p| map.is_blight(p)).collect();
    for (i, a) in blight.iter().enumerate() {
        for b in &blight[i + 1..] {
            if !adjacency[&a.id].contains(&b.id) {
                errors.push(
                    Check::BlightBorders,
                    format!(
                        "Blight provinces `{}` and `{}` must border each other",
                        a.id, b.id
                    ),
                );
            }
        }
    }
    for province in &blight {
        for neighbor in adjacency[&province.id]
            .iter()
            .filter_map(|id| map.province(id))
        {
            if !allowed.contains(&neighbor.region) && !map.is_blight(neighbor) {
                errors.push(
                    Check::BlightBorders,
                    format!(
                        "Blight province `{}` borders `{}` in `{}`",
                        province.id, neighbor.id, neighbor.region
                    ),
                );
            }
        }
    }
}

fn check_region_contiguity(map: &MapData, errors: &mut Errors) {
    let adjacency = map.adjacency();
    for region in &map.regions {
        let members: BTreeSet<&ProvinceId> = map.provinces_in(&region.id).map(|p| &p.id).collect();
        let Some(start) = members.first().copied() else {
            continue;
        };
        let mut reached = BTreeSet::from([start]);
        let mut stack = vec![start];
        while let Some(current) = stack.pop() {
            for next in &adjacency[current] {
                if members.contains(next) && reached.insert(*next) {
                    stack.push(*next);
                }
            }
        }
        if reached.len() != members.len() {
            errors.push(
                Check::RegionContiguity,
                format!("region `{}` is not connected by land", region.id),
            );
        }
    }
}

fn check_printed_defense(data: &GameData, errors: &mut Errors) {
    let map = &data.map;
    let capitals: BTreeSet<&ProvinceId> = data.clans.iter().map(|c| &c.capital).collect();
    for province in &map.provinces {
        let should_defend = capitals.contains(&province.id) || map.is_blight(province);
        if should_defend != (province.defense > 0) {
            errors.push(
                Check::PrintedDefense,
                format!(
                    "`{}` has defense {}; only capitals and Blight provinces have printed defense",
                    province.id, province.defense
                ),
            );
        }
    }
}

fn check_outlines(map: &MapData, errors: &mut Errors) {
    let mut all_valid = true;
    for province in &map.provinces {
        let in_board = province.outline.iter().all(|&(x, y)| {
            (0..=map.board.width).contains(&x) && (0..=map.board.height).contains(&y)
        });
        if !geometry::is_rectilinear(&province.outline) || !in_board {
            all_valid = false;
            errors.push(
                Check::Outline,
                format!(
                    "`{}` outline must be rectilinear, inside the board, with 4+ vertices",
                    province.id
                ),
            );
        }
    }
    if all_valid {
        check_outline_overlap(map, errors);
        check_outlines_match_borders(map, errors);
    }
}

/// Splits the board along every vertex coordinate; each resulting cell is fully inside or
/// fully outside every rectilinear outline, so testing its center finds overlaps exactly.
fn check_outline_overlap(map: &MapData, errors: &mut Errors) {
    let all_points = || map.provinces.iter().flat_map(|p| p.outline.iter());
    let xs: BTreeSet<i32> = all_points().map(|p| p.0).collect();
    let ys: BTreeSet<i32> = all_points().map(|p| p.1).collect();
    let xs: Vec<i32> = xs.into_iter().collect();
    let ys: Vec<i32> = ys.into_iter().collect();
    let mut covered_area: BTreeMap<&ProvinceId, i64> = BTreeMap::new();
    let mut overlaps = BTreeSet::new();
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let center = (i64::from(x[0] + x[1]), i64::from(y[0] + y[1]));
            let cell_area = i64::from(x[1] - x[0]) * i64::from(y[1] - y[0]);
            let owners: Vec<&ProvinceId> = map
                .provinces
                .iter()
                .filter(|p| geometry::contains_doubled(&p.outline, center))
                .map(|p| &p.id)
                .collect();
            for owner in &owners {
                *covered_area.entry(owner).or_default() += cell_area;
            }
            if let [first, second, ..] = owners[..] {
                overlaps.insert((first, second));
            }
        }
    }
    for (a, b) in overlaps {
        errors.push(
            Check::OutlineOverlap,
            format!("outlines of `{a}` and `{b}` overlap"),
        );
    }
    for province in &map.provinces {
        let covered = covered_area.get(&province.id).copied().unwrap_or(0);
        if covered != geometry::area(&province.outline) {
            errors.push(
                Check::Outline,
                format!("`{}` outline crosses itself", province.id),
            );
        }
    }
}

fn check_outlines_match_borders(map: &MapData, errors: &mut Errors) {
    let adjacency = map.adjacency();
    for (i, a) in map.provinces.iter().enumerate() {
        for b in &map.provinces[i + 1..] {
            let touching = geometry::shared_border_length(&a.outline, &b.outline) > 0;
            let listed = adjacency[&a.id].contains(&b.id);
            if touching != listed {
                errors.push(
                    Check::OutlinesMatchBorders,
                    format!(
                        "`{}`-`{}`: outlines {} but land border {}",
                        a.id,
                        b.id,
                        if touching { "touch" } else { "don't touch" },
                        if listed { "listed" } else { "not listed" }
                    ),
                );
            }
        }
        let others = map
            .provinces
            .iter()
            .filter(|other| other.id != a.id)
            .map(|other| other.outline.as_slice());
        let on_sea = geometry::sea_coast_length(&a.outline, others, map.board) > 0;
        if on_sea != a.coastal {
            errors.push(
                Check::Coastal,
                format!(
                    "`{}` is marked coastal={} but its outline {} the sea",
                    a.id,
                    a.coastal,
                    if on_sea { "touches" } else { "doesn't touch" }
                ),
            );
        }
    }
}

fn check_cards(data: &GameData, errors: &mut Errors) {
    check_region_cards(data, errors);
    check_objectives(data, errors);
    check_player_cards(&data.cards, errors);
    check_initiative(&data.cards, errors);
}

fn check_region_cards(data: &GameData, errors: &mut Errors) {
    let cards = &data.cards.region_cards;
    let map = &data.map;
    errors.expect_count(
        "region cards",
        REGIONS * REGION_CARDS_PER_REGION,
        cards.len(),
    );
    errors.expect_unique("region card", cards.iter().map(|c| c.id.as_str()));
    for region in &map.regions {
        let held = cards.iter().filter(|c| c.region == region.id).count();
        if held != REGION_CARDS_PER_REGION {
            errors.push(
                Check::RegionCards,
                format!(
                    "region `{}` has {held} cards, expected {REGION_CARDS_PER_REGION}",
                    region.id
                ),
            );
        }
    }
    for card in cards {
        let Some(region) = map.region(&card.region) else {
            errors.push(
                Check::References,
                format!("card {}: unknown region `{}`", card.id, card.region),
            );
            continue;
        };
        let expected = if region.blight {
            PlayTiming::PlacementWithSacrifice
        } else {
            PlayTiming::Upkeep
        };
        if card.play != expected {
            errors.push(
                Check::RegionCards,
                format!(
                    "card {}: {:?} region cards play at {expected:?}",
                    card.id, region.name
                ),
            );
        }
    }
}

fn check_objectives(data: &GameData, errors: &mut Errors) {
    let objectives = &data.cards.objectives;
    errors.expect_count("objectives", OBJECTIVES, objectives.len());
    errors.expect_unique("objective", objectives.iter().map(|o| o.id.as_str()));
    for objective in objectives {
        if objective.honor == 0 {
            errors.push(
                Check::Objectives,
                format!("objective {} gives no honor", objective.id),
            );
        }
        if let ObjectiveCondition::ProvincesInRegion { region, .. } = &objective.condition
            && data.map.region(region).is_none()
        {
            errors.push(
                Check::References,
                format!("objective {}: unknown region `{region}`", objective.id),
            );
        }
    }
}

fn check_player_cards(cards: &CardData, errors: &mut Errors) {
    for card in [&cards.scout, &cards.mystic] {
        if card.per_player == 0 || card.count != card.per_player * MAX_PLAYERS {
            errors.push(
                Check::PlayerCards,
                format!(
                    "{}: {} cards cannot deal {} to each of {MAX_PLAYERS} players exactly",
                    card.name, card.count, card.per_player
                ),
            );
        }
    }
}

fn check_initiative(cards: &CardData, errors: &mut Errors) {
    let deck = &cards.initiative;
    errors.expect_unique("initiative card", deck.iter().map(|c| c.id.as_str()));
    let kinds: Vec<InitiativeKind> = deck.iter().map(|c| c.kind).collect();
    let expected = Clan::ALL
        .map(InitiativeKind::Clan)
        .into_iter()
        .chain(NeutralInitiative::ALL.map(InitiativeKind::Neutral));
    for kind in expected {
        let listed = kinds.iter().filter(|k| **k == kind).count();
        if listed != 1 {
            errors.push(
                Check::Initiative,
                format!("initiative {kind:?} listed {listed} times, expected once"),
            );
        }
    }
    errors.expect_count(
        "initiative cards",
        Clan::ALL.len() + NeutralInitiative::ALL.len(),
        deck.len(),
    );
}
