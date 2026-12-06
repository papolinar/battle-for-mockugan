//! Everything a player can do. The UI, AIs and replays all go through these.

use crate::ids::{PlayerId, ProvinceIx, StackId, TokenId};
use mockugan_data::ids::{ObjectiveId, RegionCardId};
use serde::{Deserialize, Serialize};

/// Where a combat token goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Spot {
    /// Inside a province.
    Province(ProvinceIx),
    /// On the land border `from`–`to`, facing (attacking) `to`. One token per border,
    /// whichever way it faces.
    Border { from: ProvinceIx, to: ProvinceIx },
    /// On the coastal border of a coastal province, attacking it from the sea.
    Sea(ProvinceIx),
}

impl Spot {
    /// Whether this spot is in `province` or on one of its borders.
    pub fn touches(self, province: ProvinceIx) -> bool {
        match self {
            Spot::Province(p) | Spot::Sea(p) => p == province,
            Spot::Border { from, to } => from == province || to == province,
        }
    }

    /// Same physical border (direction ignored), for the one-token-per-border rule.
    pub fn same_border(self, other: Spot) -> bool {
        match (self, other) {
            (Spot::Border { from: a, to: b }, Spot::Border { from: c, to: d }) => {
                (a == c && b == d) || (a == d && b == c)
            }
            (Spot::Sea(a), Spot::Sea(b)) => a == b,
            _ => false,
        }
    }
}

/// What a region card acts on (SPEC §11.1). Each card takes exactly one target shape.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardTarget {
    /// Cards without a choice (T06, T10, T12, T13).
    None,
    Province(ProvinceIx),
    /// T08: one or two different provinces.
    Provinces(Vec<ProvinceIx>),
    /// T04: your province and an adjacent opponent province.
    Exchange {
        mine: ProvinceIx,
        theirs: ProvinceIx,
    },
    /// T09: whose objective to look at.
    Player(PlayerId),
    /// T18: one or two tokens from your discard pile.
    Discards(Vec<TokenId>),
    /// B02: an enemy stack on the board.
    Stack(StackId),
}

/// A clan ability with its choices (SPEC §4). Stone Patience, Courtly Grace, Feint and
/// Ash Sight apply on their own in resolution and have no action.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AbilityUse {
    /// Serpent, upkeep: the token returned to the pool after the extra draw.
    CoiledMind { returned: TokenId },
    /// Spider, start of a placement turn: look at an enemy stack.
    ManyEyes(StackId),
    /// Horse, start of a placement turn: swap the spots of two own stacks.
    SwiftRotation(StackId, StackId),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    /// Setup: keep one of the two dealt objectives (REQ-SET-01 step 4).
    ChooseObjective(ObjectiveId),
    /// Setup: place a set-aside control token in an empty province (step 8).
    PlaceSetupControl(ProvinceIx),
    /// Upkeep: pass on playing a region card (REQ-UPK-04).
    PassRegionCard,
    /// Upkeep, or the start of a placement turn for Blight cards. Blight cards name the
    /// province whose control token is sacrificed; other cards leave it `None`.
    PlayRegionCard {
        card: RegionCardId,
        target: CardTarget,
        sacrifice: Option<ProvinceIx>,
    },
    /// Placement: put a non-blessing token face-down on a spot.
    PlaceToken {
        token: TokenId,
        spot: Spot,
    },
    /// Placement: put a blessing face-up on one of your own stacks.
    PlaceBlessing {
        token: TokenId,
        stack: StackId,
    },
    /// Start of a placement turn: look at an enemy stack.
    PlayScout(StackId),
    /// Start of a placement turn: reveal and discard an enemy stack.
    PlayMystic(StackId),
    /// Start of a placement turn: discard an enemy stack in or next to your province.
    UseFirstPlayerCard(StackId),
    UseClanAbility(AbilityUse),
    /// Dev mode only (REQ-DEV-02): never offered by `legal_actions`, allowed at any
    /// time by any seat while the game runs.
    Dev(crate::dev::DevAction),
}
