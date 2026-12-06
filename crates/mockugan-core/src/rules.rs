//! Static game content compiled into lookup tables: provinces and regions by index,
//! adjacency bitmasks, clan mixes and capitals. Built once from `mockugan-data`.

use crate::error::RuleError;
use crate::ids::{ProvinceIx, RegionIx};
use mockugan_data::GameData;
use mockugan_data::cards::{Objective, RegionCard};
use mockugan_data::clans::ClanData;
use mockugan_data::ids::{Clan, ObjectiveId, ProvinceId, RegionCardId, RegionId};
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};
use std::sync::LazyLock;

/// Rounds per game (SPEC §7).
pub const ROUNDS: u8 = 5;
/// Tokens drawn up to in upkeep (REQ-UPK-03).
pub const HAND_SIZE: usize = 6;
/// Honor per controlled non-Blight region (REQ-SCR-01).
pub const REGION_HONOR: u32 = 5;

#[derive(Debug, Clone)]
pub struct ProvinceRules {
    pub id: ProvinceId,
    pub name: String,
    pub region: RegionIx,
    pub coastal: bool,
    pub flowers: u8,
    pub defense: u8,
    pub blight: bool,
    /// The clan whose capital this is, in play or not.
    pub capital_of: Option<Clan>,
    neighbors: Vec<ProvinceIx>,
    neighbor_mask: u64,
}

impl ProvinceRules {
    pub fn neighbors(&self) -> &[ProvinceIx] {
        &self.neighbors
    }
}

#[derive(Debug, Clone)]
pub struct RegionRules {
    pub id: RegionId,
    pub name: String,
    pub blight: bool,
    pub provinces: Vec<ProvinceIx>,
    pub cards: Vec<RegionCardId>,
}

/// Lookup tables over the validated content data.
#[derive(Debug, Clone)]
pub struct Rules {
    pub data: GameData,
    provinces: Vec<ProvinceRules>,
    regions: Vec<RegionRules>,
}

static RULES: LazyLock<Result<Rules, String>> = LazyLock::new(|| {
    let data = GameData::load().map_err(|error| error.to_string())?;
    Rules::from_data(data)
});

/// The built-in rules, loaded and validated once.
pub fn rules() -> Result<&'static Rules, RuleError> {
    RULES
        .as_ref()
        .map_err(|message| RuleError::BadData(message.clone()))
}

impl Rules {
    pub fn from_data(data: GameData) -> Result<Self, String> {
        if let Err(problems) = mockugan_data::validate(&data) {
            let first = problems
                .first()
                .map(ToString::to_string)
                .unwrap_or_default();
            return Err(format!(
                "{} data problem(s), first: {first}",
                problems.len()
            ));
        }
        if data.map.provinces.len() > 64 || data.map.regions.len() > usize::from(u8::MAX) {
            return Err("map too large for 64-bit adjacency masks".into());
        }
        let mut regions = build_regions(&data);
        let provinces = build_provinces(&data, &regions)?;
        for (index, province) in provinces.iter().enumerate() {
            if let (Some(region), Ok(ix)) = (
                regions.get_mut(province.region.index()),
                u8::try_from(index),
            ) {
                region.provinces.push(ProvinceIx(ix));
            }
        }
        Ok(Self {
            data,
            provinces,
            regions,
        })
    }

    pub fn provinces(&self) -> &[ProvinceRules] {
        &self.provinces
    }

    pub fn regions(&self) -> &[RegionRules] {
        &self.regions
    }

    pub fn province(&self, province: ProvinceIx) -> Option<&ProvinceRules> {
        self.provinces.get(province.index())
    }

    pub fn region(&self, region: RegionIx) -> Option<&RegionRules> {
        self.regions.get(region.index())
    }

    pub fn province_count(&self) -> usize {
        self.provinces.len()
    }

    pub fn province_ixs(&self) -> impl Iterator<Item = ProvinceIx> + '_ {
        (0..self.provinces.len()).filter_map(|i| u8::try_from(i).ok().map(ProvinceIx))
    }

    pub fn region_ixs(&self) -> impl Iterator<Item = RegionIx> + '_ {
        (0..self.regions.len()).filter_map(|i| u8::try_from(i).ok().map(RegionIx))
    }

    pub fn province_ix(&self, id: &ProvinceId) -> Option<ProvinceIx> {
        let index = self.provinces.iter().position(|p| &p.id == id)?;
        u8::try_from(index).ok().map(ProvinceIx)
    }

    pub fn region_ix(&self, id: &RegionId) -> Option<RegionIx> {
        let index = self.regions.iter().position(|r| &r.id == id)?;
        u8::try_from(index).ok().map(RegionIx)
    }

    pub fn adjacent(&self, a: ProvinceIx, b: ProvinceIx) -> bool {
        self.province(a)
            .is_some_and(|p| b.0 < 64 && p.neighbor_mask & (1u64 << b.0) != 0)
    }

    pub fn clan(&self, clan: Clan) -> Option<&ClanData> {
        self.data.clan(clan)
    }

    pub fn capital(&self, clan: Clan) -> Option<ProvinceIx> {
        self.province_ix(&self.clan(clan)?.capital)
    }

    pub fn home_region(&self, clan: Clan) -> Option<RegionIx> {
        self.region_ix(&self.clan(clan)?.home_region)
    }

    /// A clan's 27 combat tokens: base mix (bluff included) plus the clan token.
    pub fn clan_mix(&self, clan: Clan) -> Vec<TokenFace> {
        let mut mix: Vec<TokenFace> = self
            .data
            .tokens
            .base_mix
            .iter()
            .flat_map(|stack| std::iter::repeat_n(stack.face(), usize::from(stack.count)))
            .collect();
        if let Some(clan) = self.clan(clan) {
            mix.push(clan.clan_token);
        }
        mix
    }

    pub fn region_card(&self, id: &RegionCardId) -> Option<&RegionCard> {
        self.data
            .cards
            .region_cards
            .iter()
            .find(|card| &card.id == id)
    }

    pub fn objective(&self, id: &ObjectiveId) -> Option<&Objective> {
        self.data.cards.objectives.iter().find(|o| &o.id == id)
    }

    pub fn supply_count(&self, kind: SpecialTokenKind) -> u8 {
        self.data.tokens.supply(kind).map_or(0, |s| s.count)
    }

    pub fn special_honor(&self, kind: SpecialTokenKind) -> u32 {
        self.data
            .tokens
            .supply(kind)
            .map_or(0, |s| u32::from(s.honor))
    }

    pub fn special_defense(&self, kind: SpecialTokenKind) -> u32 {
        self.data
            .tokens
            .supply(kind)
            .map_or(0, |s| u32::from(s.defense))
    }

    pub fn control_token_cap(&self) -> u32 {
        u32::from(self.data.tokens.control_tokens_per_clan)
    }
}

/// Whether a token kind fights (has strength and can carry blessings).
pub fn is_fighter(kind: CombatTokenKind) -> bool {
    matches!(
        kind,
        CombatTokenKind::Army | CombatTokenKind::Navy | CombatTokenKind::Shinobi
    )
}

fn build_regions(data: &GameData) -> Vec<RegionRules> {
    data.map
        .regions
        .iter()
        .map(|region| RegionRules {
            id: region.id.clone(),
            name: region.name.clone(),
            blight: region.blight,
            provinces: Vec::new(),
            cards: data
                .cards
                .region_cards
                .iter()
                .filter(|card| card.region == region.id)
                .map(|card| card.id.clone())
                .collect(),
        })
        .collect()
}

fn build_provinces(data: &GameData, regions: &[RegionRules]) -> Result<Vec<ProvinceRules>, String> {
    let index_of = |id: &ProvinceId| -> Result<ProvinceIx, String> {
        let index = data
            .map
            .provinces
            .iter()
            .position(|p| &p.id == id)
            .ok_or_else(|| format!("unknown province {id}"))?;
        u8::try_from(index)
            .map(ProvinceIx)
            .map_err(|_| "province index overflow".to_string())
    };
    let mut provinces = Vec::with_capacity(data.map.provinces.len());
    for province in &data.map.provinces {
        let region_index = regions
            .iter()
            .position(|r| r.id == province.region)
            .ok_or_else(|| format!("unknown region {}", province.region))?;
        let region = RegionIx(u8::try_from(region_index).map_err(|_| "region overflow")?);
        let capital_of = data
            .clans
            .iter()
            .find(|clan| clan.capital == province.id)
            .map(|clan| clan.clan);
        provinces.push(ProvinceRules {
            id: province.id.clone(),
            name: province.name.clone(),
            region,
            coastal: province.coastal,
            flowers: province.flowers,
            defense: province.defense,
            blight: regions.get(region_index).is_some_and(|r| r.blight),
            capital_of,
            neighbors: Vec::new(),
            neighbor_mask: 0,
        });
    }
    for (a, b) in &data.map.land_borders {
        let (a, b) = (index_of(a)?, index_of(b)?);
        for (from, to) in [(a, b), (b, a)] {
            if let Some(p) = provinces.get_mut(from.index()) {
                p.neighbors.push(to);
                p.neighbor_mask |= 1u64 << to.0;
            }
        }
    }
    for province in &mut provinces {
        province.neighbors.sort_unstable();
    }
    Ok(provinces)
}
