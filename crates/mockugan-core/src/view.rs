//! What one player may see (REQ-ARC-04, REQ-AI-01). Hidden: other players' hands,
//! pools, objectives and held region cards, face-down token identities, and which card
//! an unclaimed region holds (REQ-CRD-02). Exceptions a player earned: stacks they
//! scouted or peeked this round, and objectives shown to them by Archive of Ages.

use crate::action::Spot;
use crate::ids::{PlayerId, ProvinceIx, RegionIx, StackId, TokenId};
use crate::scoring::{GameResult, ObjectiveProgress, objective_progress, score_player};
use crate::state::{CardPlay, GameState, Phase, ProvinceState, RegionCardSlot};
use mockugan_data::ids::{Clan, InitiativeCardId, ObjectiveId, RegionCardId};
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicPlayer {
    pub id: PlayerId,
    pub clan: Clan,
    pub hand_size: u8,
    pub pool_size: u8,
    /// Public discard pile (REQ-INF-02).
    pub discard: Vec<TokenFace>,
    /// Bluffs set aside face-up until next round (REQ-RES-04).
    pub set_aside: Vec<TokenFace>,
    pub scouts: u8,
    pub mystics: u8,
    pub region_cards_held: u32,
    pub region_cards_played: u8,
    pub ronin: bool,
    pub objective_chosen: bool,
    pub setup_control_left: u8,
    pub provinces: u32,
    pub control_tokens: u32,
    /// Once-per-round clan ability already used (public: its use is announced).
    pub ability_used: bool,
    /// No legal placement left this round (announced as `PlacementBlocked`).
    pub out_of_placements: bool,
    /// Tokens drawn up to at the next upkeep (Remounts raises it; announced).
    pub hand_limit: u8,
    /// Scoring (non-Blight) regions held now.
    pub regions: u32,
    /// Honor if the game ended now, without the secret objective (REQ-INF-02): every
    /// part of it is on the board for all to see.
    pub visible_honor: u32,
}

/// A stack on the board. `base` is `None` while it is someone else's face-down token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackView {
    pub id: StackId,
    pub owner: PlayerId,
    pub spot: Spot,
    pub base: Option<(TokenId, TokenFace)>,
    /// Blessings are face-up.
    pub blessings: Vec<TokenFace>,
    /// Someone else's stack I scouted or peeked at this round.
    pub peeked: Option<TokenFace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegionCardView {
    Empty,
    /// Face-down at its region; nobody knows which card it is.
    AtRegion,
    HeldByMe(RegionCardId),
    /// Held by someone else; which card stays hidden until played.
    HeldBy(PlayerId),
    Played(RegionCardId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    pub me: PlayerId,
    pub round: u8,
    pub phase: Phase,
    pub first_player: PlayerId,
    pub to_act: Vec<PlayerId>,
    pub players: Vec<PublicPlayer>,
    pub hand: Vec<(TokenId, TokenFace)>,
    /// My pool by face, sorted; draw order stays hidden.
    pub pool: Vec<TokenFace>,
    /// My discard pile by token, in the order of `players[me].discard`.
    pub discard_ids: Vec<TokenId>,
    pub objective: Option<ObjectiveId>,
    pub objective_options: Vec<ObjectiveId>,
    /// Live progress towards my objective (REQ-INF-01).
    pub objective_progress: Option<ObjectiveProgress>,
    /// Other players' objectives I was shown (Archive of Ages).
    pub known_objectives: Vec<(PlayerId, ObjectiveId)>,
    /// The first-player card was used this round.
    pub first_player_card_used: bool,
    /// Indexed by region.
    pub region_cards: Vec<RegionCardView>,
    /// Indexed by province: control tokens and special token are public.
    pub provinces: Vec<ProvinceState>,
    pub stacks: Vec<StackView>,
    pub initiative_revealed: Vec<InitiativeCardId>,
    pub initiative_left: u8,
    pub special_supply: Vec<(SpecialTokenKind, u8)>,
    /// Scout and mystic cards left in the shared supply (region cards draw from it).
    pub scout_supply: u8,
    pub mystic_supply: u8,
    /// Id the next placed stack gets (stack ids are public, in placement order).
    pub next_stack: u16,
    /// Final scores with every objective revealed (REQ-SCR-03).
    pub result: Option<GameResult>,
    /// Every card played so far, in order (REQ-CARD-04).
    pub card_plays: Vec<CardPlay>,
    /// Spots a special token opens or closes for me right now (REQ-GLOW-02).
    #[serde(default)]
    pub special_spots: Vec<SpecialSpot>,
    /// Dev mode was used in this game (REQ-DEV-01). Public; dev-only details are not.
    #[serde(default)]
    pub dev_game: bool,
}

/// A placement spot whose legality a special token flips (REQ-GLOW-02): `opens` when
/// the token makes it legal (harbor), otherwise it closes it (shrine, peace, scorched).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpecialSpot {
    pub spot: Spot,
    /// Where the special token lies.
    pub province: ProvinceIx,
    pub special: SpecialTokenKind,
    pub opens: bool,
}

/// Whether a raid of mine in a province would trigger if resolution came now
/// (REQ-RAD-01): through a province of mine next to it, through my shinobi inside it,
/// or not at all (it then needs a shinobi there by reveal, or it fizzles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RaidSupport {
    Adjacent,
    Shinobi,
    NeedsShinobi,
}

/// One of my provinces that face-down enemy tokens could attack (REQ-THR-01). Built from
/// public facts only: where enemy stacks sit and who controls what. The tokens may be
/// bluffs, so it is a "possible attack".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Threat {
    pub province: ProvinceIx,
    /// Enemy stacks on its borders, on its coast or inside it, face-down to me.
    pub stacks: Vec<StackId>,
    /// I already have a token of my own inside it.
    pub defended: bool,
}

impl PlayerView {
    /// My provinces with face-down enemy stacks that could attack them, in map order
    /// (REQ-THR-01). A scouted stack I know to be a bluff is no threat.
    pub fn threats(&self) -> Vec<Threat> {
        let mine = |p: ProvinceIx| {
            self.provinces
                .get(p.index())
                .and_then(ProvinceState::controller)
                == Some(self.me)
        };
        let mut threats: Vec<Threat> = Vec::new();
        for stack in &self.stacks {
            let possible_attack = stack.owner != self.me
                && stack.base.is_none()
                && stack
                    .peeked
                    .is_none_or(|f| f.kind != CombatTokenKind::Bluff);
            let target = match stack.spot {
                Spot::Province(p) | Spot::Sea(p) | Spot::Border { to: p, .. } => p,
            };
            if !possible_attack || !mine(target) {
                continue;
            }
            match threats.iter_mut().find(|t| t.province == target) {
                Some(threat) => threat.stacks.push(stack.id),
                None => threats.push(Threat {
                    province: target,
                    stacks: vec![stack.id],
                    defended: self
                        .stacks
                        .iter()
                        .any(|s| s.owner == self.me && s.spot == Spot::Province(target)),
                }),
            }
        }
        threats.sort_by_key(|t| t.province.index());
        threats
    }

    /// Seats by visible honor, then provinces controlled, then seat (REQ-LB-01).
    pub fn leaderboard(&self) -> Vec<PlayerId> {
        let mut order: Vec<&PublicPlayer> = self.players.iter().collect();
        order.sort_by(|a, b| {
            b.visible_honor
                .cmp(&a.visible_honor)
                .then(b.provinces.cmp(&a.provinces))
                .then(a.id.cmp(&b.id))
        });
        order.into_iter().map(|p| p.id).collect()
    }

    /// How a raid of mine in `province` would trigger right now (REQ-RAD-01). Uses only
    /// what I see: control, peace tokens and my own face-down shinobi.
    pub fn raid_support(&self, province: ProvinceIx) -> RaidSupport {
        let Ok(rules) = crate::rules() else {
            return RaidSupport::NeedsShinobi;
        };
        let adjacent = rules.province(province).is_some_and(|p| {
            p.neighbors().iter().any(|n| {
                self.provinces.get(n.index()).is_some_and(|state| {
                    state.controller() == Some(self.me)
                        && state.special != Some(SpecialTokenKind::Peace)
                })
            })
        });
        if adjacent {
            return RaidSupport::Adjacent;
        }
        let shinobi = self.stacks.iter().any(|s| {
            s.owner == self.me
                && s.spot == Spot::Province(province)
                && s.base
                    .is_some_and(|(_, f)| f.kind == CombatTokenKind::Shinobi)
        });
        if shinobi {
            RaidSupport::Shinobi
        } else {
            RaidSupport::NeedsShinobi
        }
    }

    /// Non-Blight regions `player` controls, in map order: every province of the region
    /// that is not scorched is theirs (the scoring rule, REQ-SCR-01; REQ-LB-02).
    pub fn scoring_regions_of(&self, player: PlayerId) -> Vec<RegionIx> {
        let Ok(rules) = crate::rules() else {
            return Vec::new();
        };
        rules
            .region_ixs()
            .filter(|r| {
                rules.region(*r).is_some_and(|region| {
                    !region.blight && self.region_controller(&region.provinces) == Some(player)
                })
            })
            .collect()
    }

    fn region_controller(&self, provinces: &[ProvinceIx]) -> Option<PlayerId> {
        let mut controller = None;
        for province in provinces {
            let state = self.provinces.get(province.index())?;
            if state.is_scorched() {
                continue;
            }
            let owner = state.controller()?;
            if controller.is_some_and(|c| c != owner) {
                return None;
            }
            controller = Some(owner);
        }
        controller
    }

    /// The first-player card is in play (3+ players) and `player` holds it this round
    /// (REQ-CLAN-01). Whether it is used is `first_player_card_used`.
    pub fn holds_first_player_card(&self, player: PlayerId) -> bool {
        self.players.len() > 2 && player == self.first_player
    }

    /// `owner`'s tokens this viewer has not seen, grouped by face (REQ-CLAN-01): for me
    /// my pool; for others their clan mix minus every public discard, set-aside bluff,
    /// face-up blessing and stack I peeked, so pool + hand + face-down board tokens.
    pub fn unseen_tokens(&self, owner: PlayerId) -> Vec<(TokenFace, u8)> {
        let mut faces = if owner == self.me {
            self.pool.clone()
        } else {
            crate::hidden_tokens(self, owner)
        };
        faces.sort_unstable();
        let mut grouped: Vec<(TokenFace, u8)> = Vec::new();
        for face in faces {
            match grouped.last_mut() {
                Some((last, n)) if *last == face => *n = n.saturating_add(1),
                _ => grouped.push((face, 1)),
            }
        }
        grouped
    }
}

fn small(n: usize) -> u8 {
    u8::try_from(n).unwrap_or(u8::MAX)
}

pub(crate) fn view(state: &GameState, me: PlayerId) -> PlayerView {
    let faces =
        |ids: &[TokenId]| -> Vec<TokenFace> { ids.iter().filter_map(|t| state.face(*t)).collect() };
    let rules = crate::rules().ok();
    let players = state
        .player_ids()
        .filter_map(|id| {
            let p = state.player(id)?;
            let score = rules.map(|r| score_player(state, r, id));
            Some(PublicPlayer {
                id,
                clan: p.clan,
                hand_size: small(p.hand.len()),
                pool_size: small(p.pool.len()),
                discard: faces(&p.discard),
                set_aside: faces(&p.set_aside),
                scouts: p.scouts,
                mystics: p.mystics,
                region_cards_held: state.region_cards_held(id),
                region_cards_played: p.region_cards_played,
                ronin: p.ronin,
                objective_chosen: p.objective.is_some(),
                setup_control_left: p.setup_control_left,
                provinces: state.provinces_controlled(id),
                control_tokens: state.control_tokens_on_board(id),
                ability_used: p.ability_used,
                out_of_placements: p.out_of_placements,
                hand_limit: p.hand_limit,
                regions: score.as_ref().map_or(0, |s| s.regions),
                visible_honor: score.map_or(0, |s| s.total - s.objective_honor),
            })
        })
        .collect();
    let mine = state.player(me);
    let mut pool = mine.map(|p| faces(&p.pool)).unwrap_or_default();
    pool.sort_unstable();
    let stacks = state
        .stacks
        .iter()
        .map(|stack| StackView {
            id: stack.id,
            owner: stack.owner,
            spot: stack.spot,
            base: (stack.owner == me)
                .then(|| state.face(stack.base).map(|f| (stack.base, f)))
                .flatten(),
            blessings: faces(&stack.blessings),
            peeked: (stack.owner != me
                && state
                    .peeks
                    .iter()
                    .any(|p| p.viewer == me && p.stack == stack.id))
            .then(|| state.face(stack.base))
            .flatten(),
        })
        .collect();
    let region_cards = state
        .region_cards
        .iter()
        .map(|slot| match slot {
            RegionCardSlot::Empty => RegionCardView::Empty,
            RegionCardSlot::AtRegion(_) => RegionCardView::AtRegion,
            RegionCardSlot::Held { card, by } if *by == me => {
                RegionCardView::HeldByMe(card.clone())
            }
            RegionCardSlot::Held { by, .. } => RegionCardView::HeldBy(*by),
            RegionCardSlot::Played(card) => RegionCardView::Played(card.clone()),
        })
        .collect();
    PlayerView {
        me,
        round: state.round,
        phase: state.phase,
        first_player: state.first_player,
        to_act: state.players_to_act(),
        players,
        hand: mine
            .map(|p| {
                p.hand
                    .iter()
                    .filter_map(|t| state.face(*t).map(|f| (*t, f)))
                    .collect()
            })
            .unwrap_or_default(),
        pool,
        discard_ids: mine.map(|p| p.discard.clone()).unwrap_or_default(),
        objective: mine.and_then(|p| p.objective.clone()),
        objective_options: mine
            .map(|p| p.objective_options.clone())
            .unwrap_or_default(),
        objective_progress: mine
            .and_then(|p| p.objective.as_ref())
            .and_then(|id| {
                crate::rules()
                    .ok()
                    .and_then(|r| Some((r, r.objective(id)?)))
            })
            .map(|(rules, objective)| objective_progress(state, rules, me, objective)),
        known_objectives: state
            .known_objectives
            .iter()
            .filter(|(viewer, _)| *viewer == me)
            .filter_map(|(_, owner)| Some((*owner, state.player(*owner)?.objective.clone()?)))
            .collect(),
        first_player_card_used: state.first_player_card_used,
        region_cards,
        provinces: state.provinces.clone(),
        stacks,
        initiative_revealed: state.initiative_revealed.clone(),
        initiative_left: small(state.initiative_deck.len()),
        special_supply: state.special_supply.clone(),
        scout_supply: state.scout_supply,
        mystic_supply: state.mystic_supply,
        next_stack: state.next_stack,
        result: state.result.clone(),
        card_plays: state.card_plays.clone(),
        dev_game: state.dev.is_some(),
        special_spots: rules
            .map(|r| crate::legality::special_spots(state, r, me))
            .unwrap_or_default(),
    }
}
