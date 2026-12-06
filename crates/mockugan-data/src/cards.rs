//! Card definitions (`data/cards.ron`). Effects and conditions are ids with tuning
//! parameters; the engine implements them in M3.

use crate::ids::{Clan, InitiativeCardId, ObjectiveId, RegionCardId, RegionId};
use serde::{Deserialize, Serialize};

/// When a region card can be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayTiming {
    /// Normal region cards: during upkeep.
    Upkeep,
    /// Blight cards: at the start of your placement turn, removing one of your control tokens.
    PlacementWithSacrifice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RegionCardEffect {
    PlaceDefenseBonus,
    PlaceHarbor,
    PlacePeace,
    SwapControlTokens,
    PlaceShrine,
    TakeMystic { scouts_if_none: u8 },
    PlaceBattlefield,
    AddFaceUpControl { provinces: u8 },
    PeekObjective,
    TakeScouts { count: u8 },
    RemoveFaceUpControl,
    BecomeFirstPlayer,
    LargerDraw { hand_size: u8 },
    ScorchAdjacentEmpty,
    PlaceHonorBonus,
    ClearCoastalFaceUp,
    RecoverDiscards { count: u8 },
    PlaceControlInEmpty,
    DiscardEnemyToken,
    RemoveCoastalControl,
    ScorchEmpty,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionCard {
    pub id: RegionCardId,
    pub region: RegionId,
    pub name: String,
    pub play: PlayTiming,
    pub effect: RegionCardEffect,
    pub text: String,
}

/// Game-end condition of a secret objective.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectiveCondition {
    CoastalProvinces { min: u8 },
    RegionsWithProvince { min: u8 },
    OtherClanCapital,
    FewestProvinces,
    Provinces { min: u8 },
    ProvincesWithSpecialToken { min: u8 },
    FaceUpControlTokens { min: u8 },
    WholeHomeRegion,
    BlightProvinces { min: u8 },
    ProvincesInRegion { region: RegionId, min: u8 },
    Flowers { min: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Objective {
    pub id: ObjectiveId,
    pub name: String,
    pub honor: u8,
    pub condition: ObjectiveCondition,
    pub text: String,
}

/// Scout or mystic card: a deck of `count`, dealt `per_player` each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerCard {
    pub count: u8,
    pub per_player: u8,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstPlayerCard {
    pub name: String,
    pub text: String,
}

/// Stat a neutral initiative card rewards (REQ-UPK-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NeutralInitiative {
    MostRegionCards,
    MostProvinces,
    MostControlTokens,
}

impl NeutralInitiative {
    pub const ALL: [NeutralInitiative; 3] = [
        Self::MostRegionCards,
        Self::MostProvinces,
        Self::MostControlTokens,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InitiativeKind {
    Clan(Clan),
    Neutral(NeutralInitiative),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitiativeCard {
    pub id: InitiativeCardId,
    pub name: String,
    pub kind: InitiativeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardData {
    pub region_cards: Vec<RegionCard>,
    pub objectives: Vec<Objective>,
    pub scout: PlayerCard,
    pub mystic: PlayerCard,
    pub first_player: FirstPlayerCard,
    pub initiative: Vec<InitiativeCard>,
}
