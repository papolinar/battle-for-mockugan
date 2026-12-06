//! Typed ids. Content ids (provinces, regions, cards) are strings in RON wrapped in
//! newtypes so they can't be mixed up; clans are a closed enum because abilities are code.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! string_id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

string_id!(
    /// Province id, e.g. `ironmouth`.
    ProvinceId
);
string_id!(
    /// Region id, e.g. `shellwall`.
    RegionId
);
string_id!(
    /// Region card id, e.g. `T01` or `B03`.
    RegionCardId
);
string_id!(
    /// Secret objective id, e.g. `O07`.
    ObjectiveId
);
string_id!(
    /// Initiative card id, e.g. `I01` (clan) or `N02` (neutral).
    InitiativeCardId
);

/// The seven playable clans (SPEC §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Clan {
    Tortoise,
    Heron,
    Serpent,
    Tiger,
    Crow,
    Spider,
    Horse,
}

impl Clan {
    pub const ALL: [Clan; 7] = [
        Clan::Tortoise,
        Clan::Heron,
        Clan::Serpent,
        Clan::Tiger,
        Clan::Crow,
        Clan::Spider,
        Clan::Horse,
    ];
}

impl fmt::Display for Clan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
