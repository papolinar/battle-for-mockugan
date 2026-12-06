//! Why an action or a new game was rejected. A rejected action never changes the state.

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleError {
    InvalidConfig(String),
    /// Built-in content data failed to load or validate.
    BadData(String),
    GameOver,
    UnknownPlayer,
    /// It is not this player's turn, or the action doesn't fit the current phase.
    NotYourTurn,
    WrongPhase,
    ObjectiveNotOffered,
    ObjectiveAlreadyChosen,
    UnknownProvince,
    /// Setup control must go to a province with no control token.
    ProvinceTaken,
    NoSetupControlLeft,
    TokenNotInHand,
    /// The last token in hand is kept for next round (REQ-PLC-01).
    MustKeepLastToken,
    /// Blessings go on a stack with `PlaceBlessing`; other tokens go on spots.
    WrongPlacementKind,
    /// No token type could legally go there for this player right now (REQ-LEG-05).
    PositionIllegal(PositionProblem),
    UnknownStack,
    NotYourStack,
    /// You don't hold this region card.
    CardNotHeld,
    /// The card isn't played at this point of the round (upkeep vs placement).
    WrongTiming,
    /// The card or ability target doesn't fit its text (REQ-SPC-02 included).
    InvalidTarget,
    /// Blight cards need one of your control tokens to sacrifice, named correctly.
    InvalidSacrifice,
    NoScoutLeft,
    NoMysticLeft,
    /// Only the first player holds the card; once per round; not with 2 players.
    FirstPlayerCardUnavailable,
    /// Not your clan's ability, or already used this round.
    AbilityUnavailable,
    /// Blessed stacks are immune to cards and abilities (REQ-CLN-02).
    StackBlessed,
    /// A view could not be turned back into a game state: its counts don't add up.
    InconsistentView(String),
    /// Dev actions need a game flagged with `DevAction::Enable` (REQ-DEV-01).
    NotDevGame,
}

/// Why a spot fails the position rules (REQ-LEG-01..06, REQ-RON-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PositionProblem {
    NotAdjacent,
    NotCoastal,
    BorderOccupied,
    /// Peace or scorched earth on the province or a border end.
    Closed,
    /// Someone else's shrine on the province or a border end.
    Shrine,
    /// Border tokens need control of the province they leave from.
    NoControlOfSource,
    /// Your own province can't be attacked.
    OwnTarget,
    /// Ronin may only use land borders.
    Ronin,
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid game config: {message}"),
            Self::BadData(message) => write!(f, "content data: {message}"),
            Self::PositionIllegal(problem) => write!(f, "illegal position: {problem:?}"),
            Self::InconsistentView(message) => write!(f, "inconsistent view: {message}"),
            other => write!(f, "{other:?}"),
        }
    }
}

impl std::error::Error for RuleError {}
