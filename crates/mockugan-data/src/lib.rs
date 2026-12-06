//! Content data for Battle for Mockugan: typed structs, loaders for the RON files in
//! `data/` (embedded at build time so the web build needs no file I/O), and validation.

pub mod cards;
pub mod clans;
pub mod geometry;
pub mod ids;
pub mod map;
pub mod tokens;
pub mod validate;

use cards::CardData;
use clans::ClanData;
use ids::Clan;
use map::MapData;
use std::fmt;
use tokens::TokenData;

pub use validate::{Check, DataError, validate};

/// RON sources of every data file.
#[derive(Debug, Clone, Copy)]
pub struct Sources<'a> {
    pub tokens: &'a str,
    pub clans: &'a str,
    pub map: &'a str,
    pub cards: &'a str,
}

/// The data files shipped with the game.
pub const BUILTIN: Sources<'static> = Sources {
    tokens: include_str!("../../../data/tokens.ron"),
    clans: include_str!("../../../data/clans.ron"),
    map: include_str!("../../../data/map.ron"),
    cards: include_str!("../../../data/cards.ron"),
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameData {
    pub tokens: TokenData,
    pub clans: Vec<ClanData>,
    pub map: MapData,
    pub cards: CardData,
}

impl GameData {
    /// Parses the built-in data files. Call [`validate`] on the result before use.
    pub fn load() -> Result<Self, LoadError> {
        Self::parse(BUILTIN)
    }

    pub fn parse(sources: Sources<'_>) -> Result<Self, LoadError> {
        Ok(Self {
            tokens: parse_file("tokens.ron", sources.tokens)?,
            clans: parse_file("clans.ron", sources.clans)?,
            map: parse_file("map.ron", sources.map)?,
            cards: parse_file("cards.ron", sources.cards)?,
        })
    }

    pub fn clan(&self, clan: Clan) -> Option<&ClanData> {
        self.clans.iter().find(|data| data.clan == clan)
    }
}

fn parse_file<T: serde::de::DeserializeOwned>(
    file: &'static str,
    source: &str,
) -> Result<T, LoadError> {
    ron::from_str(source).map_err(|error| LoadError { file, error })
}

/// A data file that failed to parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    pub file: &'static str,
    pub error: ron::error::SpannedError,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "data/{}: {}", self.file, self.error)
    }
}

impl std::error::Error for LoadError {}
