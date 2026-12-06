//! Compact engine ids. Content ids (`ProvinceId`, `RegionId`, cards) come from
//! `mockugan-data`; provinces and regions are addressed here by their index in
//! `data/map.ron` so the hot paths (legal moves, AI search) never clone strings.
//! [`crate::Rules`] maps indices to content ids and back.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Seat index, `0..players`. Clockwise turn order is increasing seat index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlayerId(pub u8);

/// Index of a province in `data/map.ron`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProvinceIx(pub u8);

/// Index of a region in `data/map.ron`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RegionIx(pub u8);

/// One physical combat token. Only its owner (and, once revealed, everyone) learns its face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TokenId(pub u16);

/// A combat token placed on the board (plus any blessings on it), numbered in placement
/// order. Public: it never reveals which token lies face-down underneath.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StackId(pub u16);

impl PlayerId {
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

impl ProvinceIx {
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

impl RegionIx {
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

impl TokenId {
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "P{}", self.0)
    }
}
