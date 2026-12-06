//! Rebuilds a full [`GameState`] from one player's [`PlayerView`] (REQ-AI-01).
//!
//! Everything the view shows is copied exactly; everything it hides (opponents' hands,
//! pools, face-down tokens and objectives, unclaimed region cards, the initiative deck,
//! the RNG) is sampled at random from what is still possible. Two uses:
//! - [`legal_actions_from_view`]: the acting player's legal actions never depend on
//!   hidden information, so any sample gives the same list as the real state.
//! - Determinization for search AIs (Hard, M7): each sample is one possible world.
//!
//! Token ids follow setup: each seat owns a contiguous block in clan-mix order, so an
//! id's face is public knowledge once its owner is; the view hides which id sits where.

use crate::action::Action;
use crate::error::RuleError;
use crate::ids::{PlayerId, StackId, TokenId};
use crate::rng::GameRng;
use crate::rules::Rules;
use crate::state::{GameConfig, GameState, Peek, PlayerState, RegionCardSlot, Stack, TokenInfo};
use crate::view::{PlayerView, PublicPlayer, RegionCardView};
use mockugan_data::cards::InitiativeKind;
use mockugan_data::ids::{InitiativeCardId, ObjectiveId};
use mockugan_data::tokens::{CombatTokenKind, TokenFace};
use std::collections::BTreeMap;

/// Every action the viewing player may take now, computed from their view alone.
/// Equal to [`crate::legal_actions`] on the real state.
pub fn legal_actions_from_view(view: &PlayerView) -> Vec<Action> {
    determinize(view, 0)
        .map(|state| crate::legal_actions(&state, view.me))
        .unwrap_or_default()
}

/// The faces an opponent may hold hidden (hand, pool and face-down board tokens the
/// viewer hasn't seen): clan mix minus public discards, set-aside bluffs, face-up
/// blessings and peeked tokens. For the viewer it is their pool plus hand.
pub fn hidden_tokens(view: &PlayerView, owner: PlayerId) -> Vec<TokenFace> {
    let Ok(rules) = crate::rules() else {
        return Vec::new();
    };
    let mut ids = IdBook::for_player(rules, view, owner);
    if owner == view.me {
        let mut faces = view.pool.clone();
        faces.extend(view.hand.iter().map(|(_, f)| *f));
        return faces;
    }
    // Every face is taken from a fresh book, so these takes cannot fail on real views.
    let _ = take_public_faces(&mut ids, view, owner);
    ids.remaining_faces()
}

/// One full game state consistent with `view`, hidden parts sampled with `seed`.
pub fn determinize(view: &PlayerView, seed: u64) -> Result<GameState, RuleError> {
    let rules = crate::rules()?;
    let mut rng = GameRng::seeded(seed);
    let config = GameConfig {
        clans: view.players.iter().map(|p| p.clan).collect(),
    };
    let mut tokens = Vec::new();
    for public in &view.players {
        for face in rules.clan_mix(public.clan) {
            tokens.push(TokenInfo {
                owner: public.id,
                face,
            });
        }
    }

    let mut bases: BTreeMap<StackId, TokenId> = BTreeMap::new();
    let mut blessings: BTreeMap<StackId, Vec<TokenId>> = BTreeMap::new();
    let mut objectives = Objectives::new(rules, view);
    let mut players = Vec::with_capacity(view.players.len());
    for public in &view.players {
        let mut ids = IdBook::for_player(rules, view, public.id);
        let hidden = if public.id == view.me {
            own_tokens(&mut ids, view, &mut bases, &mut blessings)?
        } else {
            other_tokens(&mut ids, view, public, &mut rng, &mut bases, &mut blessings)?
        };
        let (objective, objective_options) = if public.id == view.me {
            (view.objective.clone(), view.objective_options.clone())
        } else {
            objectives.sample(public, &mut rng)
        };
        players.push(PlayerState {
            clan: public.clan,
            pool: hidden.pool,
            hand: hidden.hand,
            discard: hidden.discard,
            set_aside: hidden.set_aside,
            objective_options,
            objective,
            scouts: public.scouts,
            mystics: public.mystics,
            region_cards_played: public.region_cards_played,
            setup_control_left: public.setup_control_left,
            ronin: public.ronin,
            out_of_placements: public.out_of_placements,
            hand_limit: public.hand_limit,
            ability_used: public.ability_used,
        });
    }

    let mut stacks = Vec::with_capacity(view.stacks.len());
    for stack in &view.stacks {
        let base = bases
            .get(&stack.id)
            .copied()
            .ok_or_else(|| inconsistent("stack without a base token"))?;
        stacks.push(Stack {
            id: stack.id,
            owner: stack.owner,
            spot: stack.spot,
            base,
            blessings: blessings.remove(&stack.id).unwrap_or_default(),
        });
    }

    Ok(GameState {
        config,
        rng: GameRng::seeded(seed ^ 0x9e37_79b9_7f4a_7c15),
        round: view.round,
        phase: view.phase,
        first_player: view.first_player,
        players,
        tokens,
        provinces: view.provinces.clone(),
        stacks,
        next_stack: view.next_stack,
        region_cards: region_cards(rules, view, &mut rng),
        initiative_deck: initiative_deck(rules, view, &mut rng),
        initiative_revealed: view.initiative_revealed.clone(),
        special_supply: view.special_supply.clone(),
        scout_supply: view.scout_supply,
        mystic_supply: view.mystic_supply,
        result: view.result.clone(),
        peeks: view
            .stacks
            .iter()
            .filter(|s| s.peeked.is_some())
            .map(|s| Peek {
                viewer: view.me,
                stack: s.id,
            })
            .collect(),
        known_objectives: view
            .known_objectives
            .iter()
            .map(|(owner, _)| (view.me, *owner))
            .collect(),
        first_player_card_used: view.first_player_card_used,
        card_plays: view.card_plays.clone(),
        dev: view.dev_game.then(crate::dev::DevState::default),
    })
}

fn inconsistent(message: &str) -> RuleError {
    RuleError::InconsistentView(message.to_string())
}

/// Token ids of one player not yet assigned to a place, by face.
struct IdBook {
    unused: BTreeMap<TokenFace, Vec<TokenId>>,
}

impl IdBook {
    fn for_player(rules: &Rules, view: &PlayerView, owner: PlayerId) -> Self {
        let first: usize = view
            .players
            .iter()
            .take(owner.index())
            .map(|p| rules.clan_mix(p.clan).len())
            .sum();
        let mix = view
            .players
            .get(owner.index())
            .map(|p| rules.clan_mix(p.clan))
            .unwrap_or_default();
        let mut unused: BTreeMap<TokenFace, Vec<TokenId>> = BTreeMap::new();
        for (offset, face) in mix.iter().enumerate() {
            if let Ok(id) = u16::try_from(first + offset) {
                unused.entry(*face).or_default().push(TokenId(id));
            }
        }
        Self { unused }
    }

    fn take_face(&mut self, face: TokenFace) -> Result<TokenId, RuleError> {
        self.unused
            .get_mut(&face)
            .and_then(Vec::pop)
            .ok_or_else(|| inconsistent("more tokens of a face than the clan mix has"))
    }

    fn take_id(&mut self, id: TokenId) -> Result<TokenId, RuleError> {
        for ids in self.unused.values_mut() {
            if let Some(index) = ids.iter().position(|t| *t == id) {
                ids.remove(index);
                return Ok(id);
            }
        }
        Err(inconsistent("token id used twice or not owned"))
    }

    fn remaining_faces(&self) -> Vec<TokenFace> {
        self.unused
            .iter()
            .flat_map(|(face, ids)| std::iter::repeat_n(*face, ids.len()))
            .collect()
    }

    fn remaining_ids(&self) -> Vec<TokenId> {
        self.unused.values().flatten().copied().collect()
    }
}

/// Where one player's tokens sit.
struct Placed {
    pool: Vec<TokenId>,
    hand: Vec<TokenId>,
    discard: Vec<TokenId>,
    set_aside: Vec<TokenId>,
}

fn own_tokens(
    ids: &mut IdBook,
    view: &PlayerView,
    bases: &mut BTreeMap<StackId, TokenId>,
    blessings: &mut BTreeMap<StackId, Vec<TokenId>>,
) -> Result<Placed, RuleError> {
    let public = view
        .players
        .get(view.me.index())
        .ok_or_else(|| inconsistent("viewer not seated"))?;
    let hand = view
        .hand
        .iter()
        .map(|(id, _)| ids.take_id(*id))
        .collect::<Result<Vec<_>, _>>()?;
    let discard = view
        .discard_ids
        .iter()
        .map(|id| ids.take_id(*id))
        .collect::<Result<Vec<_>, _>>()?;
    let set_aside = take_faces(ids, &public.set_aside)?;
    for stack in view.stacks.iter().filter(|s| s.owner == view.me) {
        let (base, _) = stack
            .base
            .ok_or_else(|| inconsistent("own stack without its face"))?;
        bases.insert(stack.id, ids.take_id(base)?);
        blessings.insert(stack.id, take_faces(ids, &stack.blessings)?);
    }
    let pool = take_faces(ids, &view.pool)?;
    Ok(Placed {
        pool,
        hand,
        discard,
        set_aside,
    })
}

fn take_faces(ids: &mut IdBook, faces: &[TokenFace]) -> Result<Vec<TokenId>, RuleError> {
    faces.iter().map(|f| ids.take_face(*f)).collect()
}

/// Takes the faces the viewer can see of `owner`: discards, set-aside bluffs, face-up
/// blessings and peeked bases. Returns the peeked bases by stack.
fn take_public_faces(
    ids: &mut IdBook,
    view: &PlayerView,
    owner: PlayerId,
) -> Result<PublicTaken, RuleError> {
    let public = view
        .players
        .get(owner.index())
        .ok_or_else(|| inconsistent("unknown owner"))?;
    let discard = take_faces(ids, &public.discard)?;
    let set_aside = take_faces(ids, &public.set_aside)?;
    let mut known_bases = BTreeMap::new();
    let mut blessings = BTreeMap::new();
    for stack in view.stacks.iter().filter(|s| s.owner == owner) {
        blessings.insert(stack.id, take_faces(ids, &stack.blessings)?);
        if let Some(face) = stack.peeked {
            known_bases.insert(stack.id, ids.take_face(face)?);
        }
    }
    Ok(PublicTaken {
        discard,
        set_aside,
        known_bases,
        blessings,
    })
}

struct PublicTaken {
    discard: Vec<TokenId>,
    set_aside: Vec<TokenId>,
    known_bases: BTreeMap<StackId, TokenId>,
    blessings: BTreeMap<StackId, Vec<TokenId>>,
}

/// Samples an opponent's hidden tokens. The bluff never sits in the pool, so it goes
/// to the hand or an unseen board stack.
fn other_tokens(
    ids: &mut IdBook,
    view: &PlayerView,
    public: &PublicPlayer,
    rng: &mut GameRng,
    bases: &mut BTreeMap<StackId, TokenId>,
    blessings: &mut BTreeMap<StackId, Vec<TokenId>>,
) -> Result<Placed, RuleError> {
    let taken = take_public_faces(ids, view, public.id)?;
    blessings.extend(taken.blessings);
    bases.extend(taken.known_bases.iter().map(|(s, t)| (*s, *t)));
    let unseen: Vec<StackId> = view
        .stacks
        .iter()
        .filter(|s| s.owner == public.id && !taken.known_bases.contains_key(&s.id))
        .map(|s| s.id)
        .collect();
    let hand_size = usize::from(public.hand_size);
    let pool_size = usize::from(public.pool_size);
    let mut rest = ids.remaining_ids();
    if rest.len() != unseen.len() + hand_size + pool_size {
        return Err(inconsistent("hidden token count mismatch"));
    }
    let bluff = rest
        .iter()
        .position(|t| view_face(view, *t).is_some_and(|f| f.kind == CombatTokenKind::Bluff))
        .map(|i| rest.remove(i));
    rng.shuffle(&mut rest);
    let slots = unseen.len() + hand_size;
    if let Some(bluff) = bluff {
        if slots == 0 {
            return Err(inconsistent("bluff has nowhere to be"));
        }
        let at = rng.below(slots).min(rest.len());
        rest.insert(at, bluff);
    }
    let pool = rest.split_off(slots.min(rest.len()));
    let mut placed = rest.into_iter();
    for stack in unseen {
        let base = placed
            .next()
            .ok_or_else(|| inconsistent("too few hidden tokens"))?;
        bases.insert(stack, base);
    }
    Ok(Placed {
        pool,
        hand: placed.collect(),
        discard: taken.discard,
        set_aside: taken.set_aside,
    })
}

/// Face of a token id from the public clan mixes.
fn view_face(view: &PlayerView, token: TokenId) -> Option<TokenFace> {
    let rules = crate::rules().ok()?;
    let mut offset = token.index();
    for public in &view.players {
        let mix = rules.clan_mix(public.clan);
        if offset < mix.len() {
            return mix.get(offset).copied();
        }
        offset -= mix.len();
    }
    None
}

/// Objectives the viewer hasn't seen, dealt to opponents.
struct Objectives {
    unseen: Vec<ObjectiveId>,
    known: Vec<(PlayerId, ObjectiveId)>,
}

impl Objectives {
    fn new(rules: &Rules, view: &PlayerView) -> Self {
        let seen = |id: &ObjectiveId| {
            view.objective.as_ref() == Some(id)
                || view.objective_options.contains(id)
                || view.known_objectives.iter().any(|(_, o)| o == id)
        };
        Self {
            unseen: rules
                .data
                .cards
                .objectives
                .iter()
                .map(|o| o.id.clone())
                .filter(|id| !seen(id))
                .collect(),
            known: view.known_objectives.clone(),
        }
    }

    fn draw(&mut self, rng: &mut GameRng) -> Option<ObjectiveId> {
        if self.unseen.is_empty() {
            return None;
        }
        let index = rng.below(self.unseen.len());
        Some(self.unseen.swap_remove(index))
    }

    /// `(objective, options)` for an opponent.
    fn sample(
        &mut self,
        public: &PublicPlayer,
        rng: &mut GameRng,
    ) -> (Option<ObjectiveId>, Vec<ObjectiveId>) {
        if let Some((_, known)) = self.known.iter().find(|(p, _)| *p == public.id) {
            return (Some(known.clone()), Vec::new());
        }
        if public.objective_chosen {
            (self.draw(rng), Vec::new())
        } else {
            let options = (0..2).filter_map(|_| self.draw(rng)).collect();
            (None, options)
        }
    }
}

fn region_cards(rules: &Rules, view: &PlayerView, rng: &mut GameRng) -> Vec<RegionCardSlot> {
    rules
        .region_ixs()
        .zip(&view.region_cards)
        .map(|(region, card)| {
            let mut sample = || {
                rules
                    .region(region)
                    .and_then(|r| rng.pick(&r.cards).cloned())
            };
            match card {
                RegionCardView::Empty => RegionCardSlot::Empty,
                RegionCardView::AtRegion => {
                    sample().map_or(RegionCardSlot::Empty, RegionCardSlot::AtRegion)
                }
                RegionCardView::HeldByMe(card) => RegionCardSlot::Held {
                    card: card.clone(),
                    by: view.me,
                },
                RegionCardView::HeldBy(by) => sample().map_or(RegionCardSlot::Empty, |card| {
                    RegionCardSlot::Held { card, by: *by }
                }),
                RegionCardView::Played(card) => RegionCardSlot::Played(card.clone()),
            }
        })
        .collect()
}

/// Unrevealed initiative cards of clans in play and neutral ones, as many as are left.
fn initiative_deck(rules: &Rules, view: &PlayerView, rng: &mut GameRng) -> Vec<InitiativeCardId> {
    let in_play = |kind: &InitiativeKind| match kind {
        InitiativeKind::Clan(clan) => view.players.iter().any(|p| p.clan == *clan),
        InitiativeKind::Neutral(_) => true,
    };
    let mut cards: Vec<InitiativeCardId> = rules
        .data
        .cards
        .initiative
        .iter()
        .filter(|card| in_play(&card.kind) && !view.initiative_revealed.contains(&card.id))
        .map(|card| card.id.clone())
        .collect();
    rng.shuffle(&mut cards);
    cards.truncate(usize::from(view.initiative_left));
    cards
}
