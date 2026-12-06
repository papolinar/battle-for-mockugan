//! Combat token mix and shared special-token supplies (`data/tokens.ron`).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CombatTokenKind {
    Army,
    Navy,
    Shinobi,
    Blessing,
    Diplomacy,
    Raid,
    Bluff,
}

impl CombatTokenKind {
    /// Armies, navies, shinobi and blessings carry a strength of at least 1; the rest have none.
    pub fn has_strength(self) -> bool {
        matches!(
            self,
            Self::Army | Self::Navy | Self::Shinobi | Self::Blessing
        )
    }
}

/// One combat token face: kind plus strength (blessing strength is its bonus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TokenFace {
    pub kind: CombatTokenKind,
    pub strength: u8,
}

/// `count` copies of one token face in each clan's base mix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenStack {
    pub kind: CombatTokenKind,
    pub strength: u8,
    pub count: u8,
}

impl TokenStack {
    pub fn face(&self) -> TokenFace {
        TokenFace {
            kind: self.kind,
            strength: self.strength,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SpecialTokenKind {
    Peace,
    ScorchedEarth,
    HonorBonus,
    DefenseBonus,
    Shrine,
    Harbor,
    Battlefield,
}

impl SpecialTokenKind {
    pub const ALL: [SpecialTokenKind; 7] = [
        Self::Peace,
        Self::ScorchedEarth,
        Self::HonorBonus,
        Self::DefenseBonus,
        Self::Shrine,
        Self::Harbor,
        Self::Battlefield,
    ];
}

/// Shared supply of one special token, with the honor and defense it grants its controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecialTokenSupply {
    pub kind: SpecialTokenKind,
    pub count: u8,
    pub honor: u8,
    pub defense: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenData {
    pub base_mix: Vec<TokenStack>,
    pub control_tokens_per_clan: u8,
    pub supplies: Vec<SpecialTokenSupply>,
}

impl TokenData {
    /// Number of combat tokens in the base mix (without the clan token).
    pub fn base_token_count(&self) -> u32 {
        self.base_mix
            .iter()
            .map(|stack| u32::from(stack.count))
            .sum()
    }

    /// Base-mix count of one token kind, summed over strengths.
    pub fn count_of(&self, kind: CombatTokenKind) -> u32 {
        self.base_mix
            .iter()
            .filter(|stack| stack.kind == kind)
            .map(|stack| u32::from(stack.count))
            .sum()
    }

    pub fn supply(&self, kind: SpecialTokenKind) -> Option<&SpecialTokenSupply> {
        self.supplies.iter().find(|supply| supply.kind == kind)
    }
}
