//! The full game state, hidden information included. Only the engine reads it; the UI
//! and AIs get a [`crate::PlayerView`] (REQ-ARC-04, REQ-AI-01).

use crate::action::Spot;
use crate::ids::{PlayerId, ProvinceIx, RegionIx, StackId, TokenId};
use crate::rng::GameRng;
use crate::scoring::GameResult;
use mockugan_data::ids::{Clan, InitiativeCardId, ObjectiveId, RegionCardId};
use mockugan_data::tokens::{SpecialTokenKind, TokenFace};
use serde::{Deserialize, Serialize};

/// Seats in turn order; seat 0 is clockwise before seat 1, and so on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    pub clans: Vec<Clan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Every player keeps 1 of 2 objectives, in any order.
    ChooseObjectives,
    /// Players place set-aside control tokens in turn.
    SetupControl {
        turn: PlayerId,
    },
    /// Upkeep: the Serpent player returns one token after Coiled Mind's extra draw.
    ReturnToken {
        turn: PlayerId,
    },
    /// Upkeep region-card round (REQ-UPK-04).
    RegionCards {
        turn: PlayerId,
        passes_in_row: u8,
    },
    Placement {
        turn: PlayerId,
    },
    GameOver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenInfo {
    pub owner: PlayerId,
    pub face: TokenFace,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerState {
    pub clan: Clan,
    /// Face-down pool; the last element is drawn first.
    pub pool: Vec<TokenId>,
    pub hand: Vec<TokenId>,
    /// Public discard pile (REQ-RES-02).
    pub discard: Vec<TokenId>,
    /// Bluffs discarded during placement, back in hand next round (REQ-RES-04).
    pub set_aside: Vec<TokenId>,
    pub objective_options: Vec<ObjectiveId>,
    pub objective: Option<ObjectiveId>,
    pub scouts: u8,
    pub mystics: u8,
    pub region_cards_played: u8,
    pub setup_control_left: u8,
    pub ronin: bool,
    /// Set once the player has no legal placement left this round.
    pub out_of_placements: bool,
    /// Tokens drawn up to at the next upkeep (6; T13 raises it once).
    pub hand_limit: u8,
    /// Once-per-round clan ability spent (Stone Patience, Coiled Mind, Many Eyes,
    /// Swift Rotation).
    pub ability_used: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Control {
    pub player: PlayerId,
    pub face_down: u8,
    pub face_up: u8,
}

impl Control {
    pub fn tokens(&self) -> u32 {
        u32::from(self.face_down) + u32::from(self.face_up)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvinceState {
    pub control: Option<Control>,
    pub special: Option<SpecialTokenKind>,
}

impl ProvinceState {
    pub fn controller(&self) -> Option<PlayerId> {
        self.control.map(|c| c.player)
    }

    /// Peace and scorched earth shut a province to all combat tokens (REQ-LEG-02).
    pub fn is_closed(&self) -> bool {
        matches!(
            self.special,
            Some(SpecialTokenKind::Peace | SpecialTokenKind::ScorchedEarth)
        )
    }

    pub fn is_scorched(&self) -> bool {
        self.special == Some(SpecialTokenKind::ScorchedEarth)
    }
}

/// A placed combat token and the blessings on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    pub id: StackId,
    pub owner: PlayerId,
    pub spot: Spot,
    pub base: TokenId,
    pub blessings: Vec<TokenId>,
}

/// The one region card a region holds this game (REQ-SET-01 step 1, REQ-CRD-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionCardSlot {
    /// No card for this region in the data.
    Empty,
    AtRegion(RegionCardId),
    Held {
        card: RegionCardId,
        by: PlayerId,
    },
    Played(RegionCardId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameState {
    pub(crate) config: GameConfig,
    pub(crate) rng: GameRng,
    /// 0 during setup, then 1..=5.
    pub(crate) round: u8,
    pub(crate) phase: Phase,
    pub(crate) first_player: PlayerId,
    pub(crate) players: Vec<PlayerState>,
    /// Every combat token in the game, indexed by [`TokenId`].
    pub(crate) tokens: Vec<TokenInfo>,
    pub(crate) provinces: Vec<ProvinceState>,
    pub(crate) stacks: Vec<Stack>,
    pub(crate) next_stack: u16,
    /// Indexed by [`RegionIx`].
    pub(crate) region_cards: Vec<RegionCardSlot>,
    /// Top card is the last element.
    pub(crate) initiative_deck: Vec<InitiativeCardId>,
    pub(crate) initiative_revealed: Vec<InitiativeCardId>,
    pub(crate) special_supply: Vec<(SpecialTokenKind, u8)>,
    pub(crate) scout_supply: u8,
    pub(crate) mystic_supply: u8,
    pub(crate) result: Option<GameResult>,
    /// Stacks a player looked at this round (scout, Many Eyes). Cleared each round.
    pub(crate) peeks: Vec<Peek>,
    /// Archive of Ages: `(viewer, target)` pairs, for the rest of the game.
    pub(crate) known_objectives: Vec<(PlayerId, PlayerId)>,
    pub(crate) first_player_card_used: bool,
    /// Public history of cards played, in order (REQ-CARD-04).
    #[serde(default)]
    pub(crate) card_plays: Vec<CardPlay>,
    /// `Some` once dev mode was used (REQ-DEV-01).
    #[serde(default)]
    pub(crate) dev: Option<crate::dev::DevState>,
}

/// A card someone played. Every play is announced, so the history is public.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayedCard {
    Region(RegionCardId),
    Scout,
    Mystic,
    FirstPlayer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPlay {
    pub round: u8,
    pub player: PlayerId,
    pub card: PlayedCard,
}

/// A face-down stack one player may see this round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peek {
    pub viewer: PlayerId,
    pub stack: StackId,
}

impl GameState {
    pub fn config(&self) -> &GameConfig {
        &self.config
    }

    pub fn round(&self) -> u8 {
        self.round
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn first_player(&self) -> PlayerId {
        self.first_player
    }

    pub fn player_count(&self) -> usize {
        self.players.len()
    }

    pub fn player_ids(&self) -> impl Iterator<Item = PlayerId> + use<> {
        let count = u8::try_from(self.players.len()).unwrap_or(0);
        (0..count).map(PlayerId)
    }

    pub fn clan(&self, player: PlayerId) -> Option<Clan> {
        self.players.get(player.index()).map(|p| p.clan)
    }

    pub fn is_over(&self) -> bool {
        self.phase == Phase::GameOver
    }

    /// Dev flags, in a dev game only (REQ-DEV-01).
    pub fn dev(&self) -> Option<&crate::dev::DevState> {
        self.dev.as_ref()
    }

    /// Final scores, once the game is over.
    pub fn result(&self) -> Option<&GameResult> {
        self.result.as_ref()
    }

    /// Public board state of a province.
    pub fn province(&self, province: ProvinceIx) -> Option<&ProvinceState> {
        self.provinces.get(province.index())
    }

    pub fn region_card(&self, region: RegionIx) -> Option<&RegionCardSlot> {
        self.region_cards.get(region.index())
    }

    /// Players allowed to act now (several while objectives are chosen).
    pub fn players_to_act(&self) -> Vec<PlayerId> {
        match self.phase {
            Phase::ChooseObjectives => self
                .player_ids()
                .filter(|p| self.player(*p).is_some_and(|s| s.objective.is_none()))
                .collect(),
            Phase::SetupControl { turn }
            | Phase::ReturnToken { turn }
            | Phase::RegionCards { turn, .. }
            | Phase::Placement { turn } => vec![turn],
            Phase::GameOver => Vec::new(),
        }
    }

    /// Combat tokens owned by a player in pool, hand, board, discard and set-aside.
    /// Constant over the game (REQ-TST-02).
    pub fn token_count(&self, player: PlayerId) -> usize {
        let Some(state) = self.player(player) else {
            return 0;
        };
        let on_board: usize = self
            .stacks
            .iter()
            .filter(|s| s.owner == player)
            .map(|s| 1 + s.blessings.len())
            .sum();
        state.pool.len() + state.hand.len() + state.discard.len() + state.set_aside.len() + on_board
    }

    pub(crate) fn player(&self, player: PlayerId) -> Option<&PlayerState> {
        self.players.get(player.index())
    }

    pub(crate) fn player_mut(&mut self, player: PlayerId) -> Option<&mut PlayerState> {
        self.players.get_mut(player.index())
    }

    pub(crate) fn face(&self, token: TokenId) -> Option<TokenFace> {
        self.tokens.get(token.index()).map(|t| t.face)
    }

    pub(crate) fn controller(&self, province: ProvinceIx) -> Option<PlayerId> {
        self.province(province).and_then(ProvinceState::controller)
    }

    pub(crate) fn controls(&self, player: PlayerId, province: ProvinceIx) -> bool {
        self.controller(province) == Some(player)
    }

    pub(crate) fn special(&self, province: ProvinceIx) -> Option<SpecialTokenKind> {
        self.province(province).and_then(|p| p.special)
    }

    /// Next seat clockwise.
    pub(crate) fn next_seat(&self, player: PlayerId) -> PlayerId {
        let count = self.players.len().max(1);
        let next = (player.index() + 1) % count;
        PlayerId(u8::try_from(next).unwrap_or(0))
    }

    /// Seats in turn order starting at `start`.
    pub(crate) fn seats_from(&self, start: PlayerId) -> Vec<PlayerId> {
        let mut seats = Vec::with_capacity(self.players.len());
        let mut seat = start;
        for _ in 0..self.players.len() {
            seats.push(seat);
            seat = self.next_seat(seat);
        }
        seats
    }

    pub(crate) fn stack(&self, id: StackId) -> Option<&Stack> {
        self.stacks.iter().find(|s| s.id == id)
    }

    /// Control tokens a player has on the board (face-up and face-down).
    pub(crate) fn control_tokens_on_board(&self, player: PlayerId) -> u32 {
        self.provinces
            .iter()
            .filter_map(|p| p.control)
            .filter(|c| c.player == player)
            .map(|c| c.tokens())
            .sum()
    }

    pub(crate) fn provinces_controlled(&self, player: PlayerId) -> u32 {
        let count = self
            .provinces
            .iter()
            .filter(|p| p.controller() == Some(player))
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    pub(crate) fn region_cards_held(&self, player: PlayerId) -> u32 {
        let held = self
            .region_cards
            .iter()
            .filter(|slot| matches!(slot, RegionCardSlot::Held { by, .. } if *by == player))
            .count();
        u32::try_from(held).unwrap_or(u32::MAX)
    }
}
