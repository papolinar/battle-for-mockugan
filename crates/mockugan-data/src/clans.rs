//! Clan definitions (`data/clans.ron`).

use crate::ids::{Clan, ProvinceId, RegionId};
use crate::tokens::TokenFace;
use serde::{Deserialize, Serialize};

/// Clan abilities the engine implements (M3). Text lives in data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AbilityId {
    StonePatience,
    CourtlyGrace,
    CoiledMind,
    Feint,
    AshSight,
    ManyEyes,
    SwiftRotation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClanData {
    pub clan: Clan,
    pub name: String,
    pub theme: String,
    pub home_region: RegionId,
    pub capital: ProvinceId,
    /// The 27th combat token, added to the base mix.
    pub clan_token: TokenFace,
    pub ability: AbilityId,
    pub ability_name: String,
    pub ability_text: String,
}
