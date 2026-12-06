//! Dev mode (SPEC §14.9): cheats and board edits that run through the engine as
//! [`DevAction`]s, so they land in the replay like any action (REQ-DEV-02).
//!
//! Dev actions are never in [`crate::legal_actions`]: bots and the normal UI path never
//! see them. [`DevAction::Enable`] marks the game as a dev game for good; every other
//! dev action is rejected until then (REQ-DEV-01).

use crate::error::RuleError;
use crate::event::{Event, RevealedStack};
use crate::ids::{PlayerId, ProvinceIx, RegionIx, StackId, TokenId};
use crate::rules::Rules;
use crate::state::{Control, GameState, Phase, RegionCardSlot};
use mockugan_data::ids::{Clan, InitiativeCardId, ObjectiveId, RegionCardId};
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};
use serde::{Deserialize, Serialize};

/// Most rounds a [`DevAction::JumpToRound`] may skip through before it gives up.
const JUMP_STEP_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DevAction {
    /// Flags the game as a dev game. Can't be undone.
    Enable,
    /// Unlimited scouts / mystics for the acting player: they never run out.
    SetUnlimited { scouts: bool, mystics: bool },
    /// Swaps a placed face-down stack's token for one from its owner's hand; the old
    /// token goes back to that hand (e.g. force a bluff). Blessings stay on the stack.
    SwapPlacedToken { stack: StackId, token: TokenId },
    /// Sets a province's control tokens (`None` = empty province).
    SetControl {
        province: ProvinceIx,
        control: Option<Control>,
    },
    /// Puts a special token on a province or takes it off (`None`), via the supply.
    SetSpecial {
        province: ProvinceIx,
        special: Option<SpecialTokenKind>,
    },
    /// Gives a region's card to a player, or returns it to its region (`None`).
    SetRegionCard {
        region: RegionIx,
        holder: Option<PlayerId>,
    },
    /// Ends placement now: resolution runs with the tokens placed so far.
    EndRound,
    /// Plays forward to the upkeep of round `n`: ends each round, passes every
    /// region-card turn and returns the first offered Coiled Mind token.
    JumpToRound(u8),
}

/// Dev-only flags of a dev game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevState {
    pub unlimited_scouts: Vec<PlayerId>,
    pub unlimited_mystics: Vec<PlayerId>,
}

/// Every hidden thing in the game, for the dev reveal-all overlay (REQ-DEV-03). Never
/// part of a [`crate::PlayerView`], so bots can't see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevReveal {
    pub players: Vec<RevealedPlayer>,
    pub stacks: Vec<RevealedStack>,
    /// Next card first.
    pub initiative_deck: Vec<InitiativeCardId>,
    /// Region cards still lying at their region.
    pub unclaimed_cards: Vec<(RegionIx, RegionCardId)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealedPlayer {
    pub player: PlayerId,
    pub clan: Clan,
    pub hand: Vec<(TokenId, TokenFace)>,
    /// Next draw first.
    pub pool: Vec<TokenFace>,
    pub objective: Option<ObjectiveId>,
    pub objective_options: Vec<ObjectiveId>,
    pub held_cards: Vec<RegionCardId>,
}

/// Whether the game is flagged as a dev game.
pub fn is_dev_game(state: &GameState) -> bool {
    state.dev.is_some()
}

/// All hidden information, or `None` outside a dev game.
pub fn reveal_all(state: &GameState) -> Option<DevReveal> {
    state.dev.as_ref()?;
    let faces = |ids: &[TokenId]| -> Vec<(TokenId, TokenFace)> {
        ids.iter()
            .filter_map(|t| state.face(*t).map(|f| (*t, f)))
            .collect()
    };
    let players = state
        .player_ids()
        .filter_map(|id| {
            let p = state.player(id)?;
            Some(RevealedPlayer {
                player: id,
                clan: p.clan,
                hand: faces(&p.hand),
                pool: p.pool.iter().rev().filter_map(|t| state.face(*t)).collect(),
                objective: p.objective.clone(),
                objective_options: p.objective_options.clone(),
                held_cards: state
                    .region_cards
                    .iter()
                    .filter_map(|slot| match slot {
                        RegionCardSlot::Held { card, by } if *by == id => Some(card.clone()),
                        _ => None,
                    })
                    .collect(),
            })
        })
        .collect();
    let stacks = state
        .stacks
        .iter()
        .filter_map(|s| {
            Some(RevealedStack {
                stack: s.id,
                owner: s.owner,
                spot: s.spot,
                base: state.face(s.base)?,
                blessings: s.blessings.iter().filter_map(|t| state.face(*t)).collect(),
            })
        })
        .collect();
    let unclaimed_cards = state
        .region_cards
        .iter()
        .enumerate()
        .filter_map(|(i, slot)| match slot {
            RegionCardSlot::AtRegion(card) => Some((RegionIx(u8::try_from(i).ok()?), card.clone())),
            _ => None,
        })
        .collect();
    Some(DevReveal {
        players,
        stacks,
        initiative_deck: state.initiative_deck.iter().rev().cloned().collect(),
        unclaimed_cards,
    })
}

/// Applies a dev action for `player`, on a copy so a failed jump changes nothing.
pub(crate) fn apply(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    action: &DevAction,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if *action != DevAction::Enable && state.dev.is_none() {
        return Err(RuleError::NotDevGame);
    }
    let mut next = state.clone();
    let mut new_events = vec![Event::DevActionApplied {
        player,
        action: action.clone(),
    }];
    run(&mut next, rules, player, action, &mut new_events)?;
    top_up(&mut next);
    *state = next;
    events.append(&mut new_events);
    Ok(())
}

fn run(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    action: &DevAction,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    match action {
        DevAction::Enable => {
            state.dev.get_or_insert_with(DevState::default);
            Ok(())
        }
        DevAction::SetUnlimited { scouts, mystics } => {
            let dev = state.dev.get_or_insert_with(DevState::default);
            set_member(&mut dev.unlimited_scouts, player, *scouts);
            set_member(&mut dev.unlimited_mystics, player, *mystics);
            Ok(())
        }
        DevAction::SwapPlacedToken { stack, token } => swap_placed_token(state, *stack, *token),
        DevAction::SetControl { province, control } => set_control(state, *province, *control),
        DevAction::SetSpecial { province, special } => set_special(state, *province, *special),
        DevAction::SetRegionCard { region, holder } => set_region_card(state, *region, *holder),
        DevAction::EndRound => end_round(state, rules, events),
        DevAction::JumpToRound(round) => jump_to_round(state, rules, *round, events),
    }
}

fn set_member(list: &mut Vec<PlayerId>, player: PlayerId, on: bool) {
    list.retain(|p| *p != player);
    if on {
        list.push(player);
    }
}

/// Unlimited scouts and mystics: a flagged player always holds at least one.
pub(crate) fn top_up(state: &mut GameState) {
    let Some(dev) = state.dev.clone() else {
        return;
    };
    for player in &dev.unlimited_scouts {
        if let Some(p) = state.player_mut(*player) {
            p.scouts = p.scouts.max(1);
        }
    }
    for player in &dev.unlimited_mystics {
        if let Some(p) = state.player_mut(*player) {
            p.mystics = p.mystics.max(1);
        }
    }
}

fn swap_placed_token(
    state: &mut GameState,
    stack: StackId,
    token: TokenId,
) -> Result<(), RuleError> {
    let ix = state
        .stacks
        .iter()
        .position(|s| s.id == stack)
        .ok_or(RuleError::UnknownStack)?;
    let owner = state.stacks[ix].owner;
    let face = state.face(token).ok_or(RuleError::TokenNotInHand)?;
    if face.kind == CombatTokenKind::Blessing {
        return Err(RuleError::WrongPlacementKind);
    }
    let hand = &mut state
        .player_mut(owner)
        .ok_or(RuleError::UnknownPlayer)?
        .hand;
    let at = hand
        .iter()
        .position(|t| *t == token)
        .ok_or(RuleError::TokenNotInHand)?;
    let old = std::mem::replace(&mut state.stacks[ix].base, token);
    if let Some(p) = state.player_mut(owner) {
        p.hand[at] = old;
    }
    Ok(())
}

fn set_control(
    state: &mut GameState,
    province: ProvinceIx,
    control: Option<Control>,
) -> Result<(), RuleError> {
    let control = control.filter(|c| c.tokens() > 0);
    if let Some(c) = control
        && state.player(c.player).is_none()
    {
        return Err(RuleError::UnknownPlayer);
    }
    state
        .provinces
        .get_mut(province.index())
        .ok_or(RuleError::UnknownProvince)?
        .control = control;
    Ok(())
}

fn set_special(
    state: &mut GameState,
    province: ProvinceIx,
    special: Option<SpecialTokenKind>,
) -> Result<(), RuleError> {
    let old = state
        .provinces
        .get(province.index())
        .ok_or(RuleError::UnknownProvince)?
        .special;
    if let Some(kind) = old {
        supply_add(state, kind, 1);
    }
    if let Some(kind) = special {
        supply_add(state, kind, -1);
    }
    if let Some(p) = state.provinces.get_mut(province.index()) {
        p.special = special;
    }
    Ok(())
}

/// Changes a special token's supply count, never below zero (a dev edit may place a
/// token the supply no longer has).
fn supply_add(state: &mut GameState, kind: SpecialTokenKind, delta: i8) {
    if let Some((_, count)) = state.special_supply.iter_mut().find(|(k, _)| *k == kind) {
        *count = count.saturating_add_signed(delta);
    } else if delta > 0 {
        state.special_supply.push((kind, delta.unsigned_abs()));
    }
}

fn set_region_card(
    state: &mut GameState,
    region: RegionIx,
    holder: Option<PlayerId>,
) -> Result<(), RuleError> {
    if let Some(p) = holder
        && state.player(p).is_none()
    {
        return Err(RuleError::UnknownPlayer);
    }
    let slot = state
        .region_cards
        .get_mut(region.index())
        .ok_or(RuleError::InvalidTarget)?;
    let card = match slot {
        RegionCardSlot::AtRegion(card) | RegionCardSlot::Held { card, .. } => card.clone(),
        RegionCardSlot::Empty | RegionCardSlot::Played(_) => {
            return Err(RuleError::InvalidTarget);
        }
    };
    *slot = match holder {
        Some(by) => RegionCardSlot::Held { card, by },
        None => RegionCardSlot::AtRegion(card),
    };
    Ok(())
}

fn end_round(
    state: &mut GameState,
    rules: &Rules,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if !matches!(state.phase, Phase::Placement { .. }) {
        return Err(RuleError::WrongPhase);
    }
    crate::resolution::resolve(state, rules, events);
    Ok(())
}

fn jump_to_round(
    state: &mut GameState,
    rules: &Rules,
    round: u8,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    let max = crate::rules::ROUNDS;
    if round <= state.round || round > max {
        return Err(RuleError::InvalidTarget);
    }
    for _ in 0..JUMP_STEP_LIMIT {
        if state.round >= round || state.phase == Phase::GameOver {
            return Ok(());
        }
        match state.phase {
            Phase::Placement { .. } => crate::resolution::resolve(state, rules, events),
            Phase::RegionCards { turn, .. } => {
                events.append(&mut crate::apply(
                    state,
                    turn,
                    &crate::Action::PassRegionCard,
                )?);
            }
            Phase::ReturnToken { turn } => {
                let first = crate::legal_actions(state, turn)
                    .into_iter()
                    .next()
                    .ok_or(RuleError::WrongPhase)?;
                events.append(&mut crate::apply(state, turn, &first)?);
            }
            Phase::ChooseObjectives | Phase::SetupControl { .. } | Phase::GameOver => {
                return Err(RuleError::WrongPhase);
            }
        }
    }
    Err(RuleError::WrongPhase)
}
