//! What happened, in order. The UI animates only from events (REQ-ARC-02). Some events
//! carry hidden details; [`Event::redacted_for`] strips what a viewer may not see.

use crate::action::{CardTarget, Spot};
use crate::error::PositionProblem;
use crate::ids::{PlayerId, ProvinceIx, RegionIx, StackId, TokenId};
use crate::scoring::GameResult;
use mockugan_data::clans::AbilityId;
use mockugan_data::ids::{InitiativeCardId, ObjectiveId, RegionCardId};
use mockugan_data::tokens::{SpecialTokenKind, TokenFace};
use serde::{Deserialize, Serialize};

/// A stack as shown at reveal (resolution step 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealedStack {
    pub stack: StackId,
    pub owner: PlayerId,
    pub spot: Spot,
    pub base: TokenFace,
    pub blessings: Vec<TokenFace>,
}

/// One stack taking part in a battle, with the strength it added (REQ-ANIM-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BattleForce {
    pub stack: StackId,
    pub owner: PlayerId,
    pub strength: u32,
    pub attacking: bool,
}

/// Why a revealed token was removed in resolution step 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IllegalReason {
    /// Wrong token type for the spot (REQ-LEG-05 deliberate or accidental).
    TypeMismatch,
    /// Blessing on a raid, diplomacy or bluff, or not on a token (REQ-LEG-01).
    BadBlessingBase,
    /// The spot itself became illegal, e.g. control lost (REQ-BAT-08).
    Position(PositionProblem),
    /// Ronin may only place armies and bluffs (REQ-RON-01).
    Ronin,
}

/// What let a player look at a face-down stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeekSource {
    Scout,
    /// Spider's Many Eyes.
    ManyEyes,
}

/// What discarded a stack during placement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardDiscardSource {
    Mystic,
    FirstPlayerCard,
    /// B02 Wailing Mists.
    WailingMists,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    ObjectiveChosen {
        player: PlayerId,
        objective: Option<ObjectiveId>,
    },
    FirstPlayerChosen {
        player: PlayerId,
        card: Option<InitiativeCardId>,
    },
    ControlPlaced {
        player: PlayerId,
        province: ProvinceIx,
        face_up: bool,
    },
    ControlRemoved {
        player: PlayerId,
        province: ProvinceIx,
    },
    /// A player hit the control-token cap; the token was not placed (REQ-CMP-05).
    ControlSupplyExhausted {
        player: PlayerId,
    },
    RoundStarted {
        round: u8,
    },
    InitiativeRevealed {
        card: InitiativeCardId,
        first_player: PlayerId,
    },
    BecameRonin {
        player: PlayerId,
    },
    TokensDrawn {
        player: PlayerId,
        count: u8,
        /// Empty for other viewers.
        tokens: Vec<(TokenId, TokenFace)>,
    },
    RegionCardPassed {
        player: PlayerId,
    },
    PlacementStarted {
        first: PlayerId,
    },
    TokenPlaced {
        player: PlayerId,
        stack: StackId,
        spot: Spot,
        /// `None` for other viewers: the token is face-down.
        token: Option<(TokenId, TokenFace)>,
    },
    BlessingPlaced {
        player: PlayerId,
        stack: StackId,
        token: TokenId,
        face: TokenFace,
    },
    /// A player with tokens left has nowhere legal to place them this round.
    PlacementBlocked {
        player: PlayerId,
    },
    Revealed {
        stacks: Vec<RevealedStack>,
    },
    BluffReturned {
        stack: StackId,
        player: PlayerId,
    },
    StackIllegal {
        stack: StackId,
        reason: IllegalReason,
    },
    /// Only the blessings on this stack were illegal (a ronin's blessings).
    BlessingsIllegal {
        stack: StackId,
    },
    RaidTriggered {
        stack: StackId,
        province: ProvinceIx,
    },
    RaidFizzled {
        stack: StackId,
    },
    DiplomacyResolved {
        stack: StackId,
        province: ProvinceIx,
    },
    StacksDiscarded {
        stacks: Vec<StackId>,
    },
    SpecialPlaced {
        province: ProvinceIx,
        kind: SpecialTokenKind,
    },
    SpecialSupplyExhausted {
        kind: SpecialTokenKind,
    },
    BattleResolved {
        province: ProvinceIx,
        attackers: Vec<(PlayerId, u32)>,
        defender: Option<PlayerId>,
        defense: u32,
        winner: Option<PlayerId>,
        /// Every attacking and defending stack, so the UI can show who fought.
        forces: Vec<BattleForce>,
    },
    SuccessfulDefense {
        player: PlayerId,
        province: ProvinceIx,
    },
    RegionCardClaimed {
        player: PlayerId,
        region: RegionIx,
        /// `None` for viewers other than the new holder (REQ-CRD-02).
        card: Option<RegionCardId>,
    },
    RegionCardPassedOn {
        from: PlayerId,
        to: PlayerId,
        region: RegionIx,
        /// Visible to the old and new holder only.
        card: Option<RegionCardId>,
    },
    RegionCardReturned {
        from: PlayerId,
        region: RegionIx,
        card: Option<RegionCardId>,
    },
    RegionCardPlayed {
        player: PlayerId,
        card: RegionCardId,
        target: CardTarget,
        sacrifice: Option<ProvinceIx>,
    },
    /// One control token removed (Blight sacrifice, T11, B03); the rest stay.
    ControlTokenRemoved {
        player: PlayerId,
        province: ProvinceIx,
        face_up: bool,
    },
    /// T04: the two face-down control tokens changed places.
    ControlExchanged {
        player: PlayerId,
        mine: ProvinceIx,
        opponent: PlayerId,
        theirs: ProvinceIx,
    },
    ScoutsGained {
        player: PlayerId,
        count: u8,
    },
    MysticGained {
        player: PlayerId,
    },
    /// T13: next upkeep draws up to this many.
    HandLimitRaised {
        player: PlayerId,
        hand_limit: u8,
    },
    /// T18: discards shuffled back into the pool (faces are public).
    TokensRecovered {
        player: PlayerId,
        tokens: Vec<TokenFace>,
    },
    /// T09. `objective` is `None` for everyone but the viewer.
    ObjectiveShown {
        viewer: PlayerId,
        owner: PlayerId,
        objective: Option<ObjectiveId>,
    },
    /// Scout or Many Eyes. `face` is `None` for everyone but `player`.
    StackPeeked {
        player: PlayerId,
        stack: StackId,
        source: PeekSource,
        face: Option<TokenFace>,
    },
    /// Mystic, first-player card or Wailing Mists: revealed to all and discarded. A
    /// bluff is set aside until next round instead (REQ-RES-04).
    StackDiscardedByCard {
        player: PlayerId,
        stack: StackId,
        owner: PlayerId,
        source: CardDiscardSource,
        face: TokenFace,
        set_aside: bool,
    },
    /// Horse's Swift Rotation.
    StacksSwapped {
        player: PlayerId,
        first: StackId,
        second: StackId,
    },
    /// Serpent's Coiled Mind: one extra token drawn. Hidden from others.
    ExtraTokenDrawn {
        player: PlayerId,
        token: Option<(TokenId, TokenFace)>,
    },
    /// Serpent's Coiled Mind: one hand token back into the pool. Hidden from others.
    TokenReturnedToPool {
        player: PlayerId,
        token: Option<(TokenId, TokenFace)>,
    },
    /// A clan ability that acts on its own fired (Stone Patience).
    AbilityTriggered {
        player: PlayerId,
        ability: AbilityId,
    },
    RoundEnded {
        round: u8,
    },
    GameEnded {
        result: GameResult,
    },
    /// A dev action ran (REQ-DEV-02). Not redacted: only a dev game has them, and the
    /// dev already sees everything.
    DevActionApplied {
        player: PlayerId,
        action: crate::dev::DevAction,
    },
}

impl Event {
    /// The event as `viewer` may see it.
    pub fn redacted_for(&self, viewer: PlayerId) -> Event {
        let mut event = self.clone();
        match &mut event {
            Event::ObjectiveChosen { player, objective } if *player != viewer => {
                *objective = None;
            }
            Event::TokensDrawn { player, tokens, .. } if *player != viewer => tokens.clear(),
            Event::TokenPlaced { player, token, .. } if *player != viewer => *token = None,
            Event::RegionCardClaimed { player, card, .. } if *player != viewer => *card = None,
            Event::RegionCardPassedOn { from, to, card, .. }
                if *from != viewer && *to != viewer =>
            {
                *card = None;
            }
            Event::RegionCardReturned { from, card, .. } if *from != viewer => *card = None,
            Event::ObjectiveShown {
                viewer: who,
                objective,
                ..
            } if *who != viewer => *objective = None,
            Event::StackPeeked { player, face, .. } if *player != viewer => *face = None,
            Event::ExtraTokenDrawn { player, token }
            | Event::TokenReturnedToPool { player, token }
                if *player != viewer =>
            {
                *token = None;
            }
            _ => {}
        }
        event
    }
}
