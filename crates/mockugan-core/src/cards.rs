//! Region cards (SPEC §11.1) and player cards (§11.3: scout, mystic, first-player card).
//!
//! Every card with a choice lists its concrete targets for [`crate::legal_actions`];
//! the same validators check a played card, so a listed action is always accepted.
//! No card targets a peace or scorched-earth province (REQ-SPC-02) or a blessed stack
//! (REQ-CLN-02).

use crate::action::{Action, CardTarget};
use crate::board;
use crate::error::RuleError;
use crate::event::{CardDiscardSource, Event, PeekSource};
use crate::ids::{PlayerId, ProvinceIx, StackId, TokenId};
use crate::legality::is_coastal;
use crate::rules::Rules;
use crate::state::{GameState, Peek, RegionCardSlot, Stack};
use mockugan_data::cards::{PlayTiming, RegionCardEffect};
use mockugan_data::ids::RegionCardId;
use mockugan_data::tokens::{SpecialTokenKind, TokenFace};

/// Players needed for the first-player card to be in use (§11.3).
const FIRST_PLAYER_CARD_MIN_PLAYERS: usize = 3;

fn is_capital(rules: &Rules, province: ProvinceIx) -> bool {
    rules
        .province(province)
        .is_some_and(|p| p.capital_of.is_some())
}

/// Cards may only target provinces without peace or scorched earth (REQ-SPC-02).
fn targetable(state: &GameState, province: ProvinceIx) -> bool {
    state.province(province).is_some_and(|p| !p.is_closed())
}

fn controlled_targetable(state: &GameState, player: PlayerId, province: ProvinceIx) -> bool {
    targetable(state, province) && state.controls(player, province)
}

fn no_control_no_special(state: &GameState, province: ProvinceIx) -> bool {
    state
        .province(province)
        .is_some_and(|p| p.control.is_none() && p.special.is_none())
}

/// An enemy stack cards and abilities may act on: not yours, not blessed.
pub(crate) fn enemy_target(stack: &Stack, player: PlayerId) -> bool {
    stack.owner != player && stack.blessings.is_empty()
}

fn check_enemy_target(
    state: &GameState,
    player: PlayerId,
    stack: StackId,
) -> Result<&Stack, RuleError> {
    let target = state.stack(stack).ok_or(RuleError::UnknownStack)?;
    if target.owner == player {
        return Err(RuleError::InvalidTarget);
    }
    if !target.blessings.is_empty() {
        return Err(RuleError::StackBlessed);
    }
    Ok(target)
}

/// Whether a stack sits in or on a border of a province `player` controls.
fn near_own_province(state: &GameState, rules: &Rules, player: PlayerId, stack: &Stack) -> bool {
    rules
        .province_ixs()
        .any(|p| stack.spot.touches(p) && state.controls(player, p))
}

fn card_held_by(state: &GameState, card: &RegionCardId, player: PlayerId) -> Option<usize> {
    state.region_cards.iter().position(
        |slot| matches!(slot, RegionCardSlot::Held { card: c, by } if c == card && *by == player),
    )
}

/// Region cards `player` holds that play at `timing`.
fn held_cards(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    timing: PlayTiming,
) -> Vec<RegionCardId> {
    state
        .region_cards
        .iter()
        .filter_map(|slot| match slot {
            RegionCardSlot::Held { card, by } if *by == player => Some(card),
            _ => None,
        })
        .filter(|card| rules.region_card(card).is_some_and(|c| c.play == timing))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------------
// Region card targets
// ---------------------------------------------------------------------------------

/// Whether `target` fits the card's effect on the board as it is.
fn target_valid(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    effect: RegionCardEffect,
    target: &CardTarget,
) -> bool {
    use RegionCardEffect as E;
    match (effect, target) {
        (
            E::TakeMystic { .. }
            | E::TakeScouts { .. }
            | E::BecomeFirstPlayer
            | E::LargerDraw { .. },
            CardTarget::None,
        ) => true,
        (E::PlaceDefenseBonus | E::PlaceShrine | E::PlaceHonorBonus, CardTarget::Province(p)) => {
            controlled_targetable(state, player, *p)
        }
        (E::PlaceHarbor, CardTarget::Province(p)) => {
            controlled_targetable(state, player, *p)
                && rules.province(*p).is_some_and(|info| !info.coastal)
                && state.special(*p) != Some(SpecialTokenKind::Harbor)
        }
        (E::PlacePeace, CardTarget::Province(p)) => {
            targetable(state, *p) && rules.province(*p).is_some() && !is_capital(rules, *p)
        }
        (E::PlaceBattlefield, CardTarget::Province(p)) => {
            targetable(state, *p) && rules.province(*p).is_some()
        }
        (E::SwapControlTokens, CardTarget::Exchange { mine, theirs }) => {
            exchange_valid(state, rules, player, *mine, *theirs)
        }
        (E::AddFaceUpControl { provinces }, CardTarget::Provinces(list)) => {
            !list.is_empty()
                && list.len() <= usize::from(provinces)
                && distinct(list)
                && list
                    .iter()
                    .all(|p| controlled_targetable(state, player, *p))
        }
        (E::PeekObjective, CardTarget::Player(other)) => {
            *other != player && state.player(*other).is_some_and(|p| p.objective.is_some())
        }
        (E::RemoveFaceUpControl, CardTarget::Province(p)) => {
            targetable(state, *p)
                && !is_capital(rules, *p)
                && state
                    .province(*p)
                    .and_then(|b| b.control)
                    .is_some_and(|c| c.player != player && c.face_up > 0)
        }
        (E::ScorchAdjacentEmpty, CardTarget::Province(p)) => {
            targetable(state, *p)
                && !is_capital(rules, *p)
                && state.province(*p).is_some_and(|b| b.control.is_none())
                && rules
                    .province(*p)
                    .is_some_and(|info| info.neighbors().iter().any(|n| state.controls(player, *n)))
        }
        (E::ClearCoastalFaceUp, CardTarget::Province(p)) => {
            is_coastal(state, rules, *p)
                && state.province(*p).is_some_and(|b| {
                    b.special.is_none() && b.control.is_some_and(|c| c.face_up > 0)
                })
        }
        (E::RecoverDiscards { count }, CardTarget::Discards(tokens)) => {
            let discard = state.player(player).map(|p| &p.discard);
            !tokens.is_empty()
                && tokens.len() <= usize::from(count)
                && distinct(tokens)
                && discard.is_some_and(|d| tokens.iter().all(|t| d.contains(t)))
        }
        (E::PlaceControlInEmpty, CardTarget::Province(p)) => {
            no_control_no_special(state, *p) && !is_capital(rules, *p)
        }
        (E::DiscardEnemyToken, CardTarget::Stack(stack)) => state
            .stack(*stack)
            .is_some_and(|s| enemy_target(s, player) && near_own_province(state, rules, player, s)),
        (E::RemoveCoastalControl, CardTarget::Province(p)) => {
            targetable(state, *p)
                && is_coastal(state, rules, *p)
                && state.controller(*p).is_some_and(|owner| owner != player)
        }
        (E::ScorchEmpty, CardTarget::Province(p)) => no_control_no_special(state, *p),
        _ => false,
    }
}

fn distinct<T: PartialEq>(items: &[T]) -> bool {
    items
        .iter()
        .enumerate()
        .all(|(i, a)| items.iter().skip(i + 1).all(|b| a != b))
}

/// T04: your province and an adjacent opponent province, each held by a single
/// face-down control token.
fn exchange_valid(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    mine: ProvinceIx,
    theirs: ProvinceIx,
) -> bool {
    let lone_face_down = |p: ProvinceIx| {
        state
            .province(p)
            .and_then(|b| b.control)
            .filter(|c| c.face_down == 1 && c.face_up == 0)
            .map(|c| c.player)
    };
    rules.adjacent(mine, theirs)
        && targetable(state, mine)
        && targetable(state, theirs)
        && lone_face_down(mine) == Some(player)
        && lone_face_down(theirs).is_some_and(|other| other != player)
}

/// Candidate targets for an effect, before validation.
fn candidates(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    effect: RegionCardEffect,
) -> Vec<CardTarget> {
    use RegionCardEffect as E;
    let provinces = || rules.province_ixs().map(CardTarget::Province).collect();
    match effect {
        E::TakeMystic { .. }
        | E::TakeScouts { .. }
        | E::BecomeFirstPlayer
        | E::LargerDraw { .. } => {
            vec![CardTarget::None]
        }
        E::SwapControlTokens => rules
            .province_ixs()
            .flat_map(|mine| {
                rules
                    .province(mine)
                    .map(|p| p.neighbors().to_vec())
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |theirs| CardTarget::Exchange { mine, theirs })
            })
            .collect(),
        E::AddFaceUpControl { provinces } => {
            let mine: Vec<ProvinceIx> = rules
                .province_ixs()
                .filter(|p| controlled_targetable(state, player, *p))
                .collect();
            subsets_up_to(&mine, usize::from(provinces))
                .into_iter()
                .map(CardTarget::Provinces)
                .collect()
        }
        E::PeekObjective => state.player_ids().map(CardTarget::Player).collect(),
        E::RecoverDiscards { count } => {
            let discard = state
                .player(player)
                .map(|p| p.discard.clone())
                .unwrap_or_default();
            subsets_up_to(&one_per_face(state, &discard), usize::from(count))
                .into_iter()
                .map(CardTarget::Discards)
                .chain(duplicate_face_pairs(state, &discard, usize::from(count)))
                .collect()
        }
        E::DiscardEnemyToken => state
            .stacks
            .iter()
            .map(|s| CardTarget::Stack(s.id))
            .collect(),
        E::PlaceDefenseBonus
        | E::PlaceHarbor
        | E::PlacePeace
        | E::PlaceShrine
        | E::PlaceBattlefield
        | E::RemoveFaceUpControl
        | E::ScorchAdjacentEmpty
        | E::PlaceHonorBonus
        | E::ClearCoastalFaceUp
        | E::PlaceControlInEmpty
        | E::RemoveCoastalControl
        | E::ScorchEmpty => provinces(),
    }
}

/// Non-empty subsets of `items` with at most `max` elements (max ≤ 2 in the data).
fn subsets_up_to<T: Copy>(items: &[T], max: usize) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = Vec::new();
    if max >= 1 {
        out.extend(items.iter().map(|a| vec![*a]));
    }
    if max >= 2 {
        for (i, a) in items.iter().enumerate() {
            out.extend(items.iter().skip(i + 1).map(|b| vec![*a, *b]));
        }
    }
    out
}

/// One token per distinct face: choosing between equal faces changes nothing.
fn one_per_face(state: &GameState, tokens: &[TokenId]) -> Vec<TokenId> {
    let mut seen: Vec<TokenFace> = Vec::new();
    let mut out = Vec::new();
    for token in tokens {
        if let Some(face) = state.face(*token)
            && !seen.contains(&face)
        {
            seen.push(face);
            out.push(*token);
        }
    }
    out
}

/// Pairs of two tokens with the same face (missed by [`one_per_face`]).
fn duplicate_face_pairs(state: &GameState, tokens: &[TokenId], max: usize) -> Vec<CardTarget> {
    if max < 2 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for first in one_per_face(state, tokens) {
        let face = state.face(first);
        if let Some(second) = tokens
            .iter()
            .find(|t| **t != first && state.face(**t) == face)
        {
            out.push(CardTarget::Discards(vec![first, *second]));
        }
    }
    out
}

fn valid_targets(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    effect: RegionCardEffect,
) -> Vec<CardTarget> {
    candidates(state, rules, player, effect)
        .into_iter()
        .filter(|t| target_valid(state, rules, player, effect, t))
        .collect()
}

/// Provinces whose control token a Blight card may sacrifice: face-up tokens first; a
/// face-down one only when the player has no face-up token at all (§11.1).
fn sacrifice_options(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<ProvinceIx> {
    let mine = |p: ProvinceIx| {
        state
            .province(p)
            .and_then(|b| b.control)
            .filter(|c| c.player == player)
    };
    let any_face_up = rules
        .province_ixs()
        .any(|p| mine(p).is_some_and(|c| c.face_up > 0));
    rules
        .province_ixs()
        .filter(|p| {
            mine(*p).is_some_and(|c| {
                if any_face_up {
                    c.face_up > 0
                } else {
                    c.face_down > 0
                }
            })
        })
        .collect()
}

/// Removes the sacrificed token; [`sacrifice_options`] already picked face-up or not.
fn sacrifice(state: &mut GameState, province: ProvinceIx, events: &mut Vec<Event>) {
    board::remove_control_token(state, province, events);
}

/// Upkeep region-card plays for the player whose turn it is (REQ-UPK-04).
pub(crate) fn upkeep_plays(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<Action> {
    let mut actions = Vec::new();
    for card in held_cards(state, rules, player, PlayTiming::Upkeep) {
        let Some(effect) = rules.region_card(&card).map(|c| c.effect) else {
            continue;
        };
        actions.extend(
            valid_targets(state, rules, player, effect)
                .into_iter()
                .map(|target| Action::PlayRegionCard {
                    card: card.clone(),
                    target,
                    sacrifice: None,
                }),
        );
    }
    actions
}

/// Blight card plays at the start of a placement turn, sacrifice included.
fn blight_plays(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<Action> {
    let mut actions = Vec::new();
    for card in held_cards(state, rules, player, PlayTiming::PlacementWithSacrifice) {
        let Some(effect) = rules.region_card(&card).map(|c| c.effect) else {
            continue;
        };
        for province in sacrifice_options(state, rules, player) {
            let mut after = state.clone();
            sacrifice(&mut after, province, &mut Vec::new());
            actions.extend(
                valid_targets(&after, rules, player, effect)
                    .into_iter()
                    .map(|target| Action::PlayRegionCard {
                        card: card.clone(),
                        target,
                        sacrifice: Some(province),
                    }),
            );
        }
    }
    actions
}

/// Plays a region card. `timing` is when it is being played. Works on a copy and
/// commits only on success, so a rejected play leaves the state unchanged.
pub(crate) fn play_region_card(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    timing: PlayTiming,
    (card, target, sacrifice_at): (&RegionCardId, &CardTarget, Option<ProvinceIx>),
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    let slot = card_held_by(state, card, player).ok_or(RuleError::CardNotHeld)?;
    let info = rules.region_card(card).ok_or(RuleError::CardNotHeld)?;
    if info.play != timing {
        return Err(RuleError::WrongTiming);
    }
    let mut work = state.clone();
    let mut new_events = Vec::new();
    match (timing, sacrifice_at) {
        (PlayTiming::PlacementWithSacrifice, Some(province)) => {
            if !sacrifice_options(&work, rules, player).contains(&province) {
                return Err(RuleError::InvalidSacrifice);
            }
            sacrifice(&mut work, province, &mut new_events);
        }
        (PlayTiming::Upkeep, None) => {}
        _ => return Err(RuleError::InvalidSacrifice),
    }
    if !target_valid(&work, rules, player, info.effect, target) {
        return Err(RuleError::InvalidTarget);
    }
    if let Some(slot) = work.region_cards.get_mut(slot) {
        *slot = RegionCardSlot::Played(card.clone());
    }
    if let Some(me) = work.player_mut(player) {
        me.region_cards_played = me.region_cards_played.saturating_add(1);
    }
    let mut effect_events = Vec::new();
    apply_effect(
        &mut work,
        rules,
        player,
        info.effect,
        target,
        &mut effect_events,
    );
    events.push(Event::RegionCardPlayed {
        player,
        card: card.clone(),
        target: target.clone(),
        sacrifice: sacrifice_at,
    });
    events.append(&mut new_events);
    events.append(&mut effect_events);
    *state = work;
    Ok(())
}

fn apply_effect(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    effect: RegionCardEffect,
    target: &CardTarget,
    events: &mut Vec<Event>,
) {
    use RegionCardEffect as E;
    let province = match target {
        CardTarget::Province(p) => Some(*p),
        _ => None,
    };
    let place = |state: &mut GameState, kind, events: &mut Vec<Event>| {
        if let Some(p) = province {
            board::place_special(state, p, kind, events);
        }
    };
    match effect {
        E::PlaceDefenseBonus => place(state, SpecialTokenKind::DefenseBonus, events),
        E::PlaceHarbor => place(state, SpecialTokenKind::Harbor, events),
        E::PlacePeace => place(state, SpecialTokenKind::Peace, events),
        E::PlaceShrine => place(state, SpecialTokenKind::Shrine, events),
        E::PlaceBattlefield => place(state, SpecialTokenKind::Battlefield, events),
        E::PlaceHonorBonus => place(state, SpecialTokenKind::HonorBonus, events),
        E::ScorchAdjacentEmpty | E::ScorchEmpty => {
            place(state, SpecialTokenKind::ScorchedEarth, events);
        }
        E::SwapControlTokens => {
            if let CardTarget::Exchange { mine, theirs } = target {
                exchange_control(state, player, *mine, *theirs, events);
            }
        }
        E::TakeMystic { scouts_if_none } => {
            if state.mystic_supply > 0 {
                state.mystic_supply -= 1;
                if let Some(me) = state.player_mut(player) {
                    me.mystics = me.mystics.saturating_add(1);
                }
                events.push(Event::MysticGained { player });
            } else {
                take_scouts(state, player, scouts_if_none, events);
            }
        }
        E::TakeScouts { count } => take_scouts(state, player, count, events),
        E::AddFaceUpControl { .. } => {
            if let CardTarget::Provinces(list) = target {
                for p in list {
                    board::place_control(state, rules, player, *p, true, events);
                }
            }
        }
        E::PeekObjective => {
            if let CardTarget::Player(owner) = target {
                if !state.known_objectives.contains(&(player, *owner)) {
                    state.known_objectives.push((player, *owner));
                }
                events.push(Event::ObjectiveShown {
                    viewer: player,
                    owner: *owner,
                    objective: state.player(*owner).and_then(|p| p.objective.clone()),
                });
            }
        }
        E::RemoveFaceUpControl => {
            if let Some(p) = province {
                board::remove_control_token(state, p, events);
            }
        }
        E::BecomeFirstPlayer => {
            state.first_player = player;
            events.push(Event::FirstPlayerChosen { player, card: None });
        }
        E::LargerDraw { hand_size } => {
            if let Some(me) = state.player_mut(player) {
                me.hand_limit = hand_size;
            }
            events.push(Event::HandLimitRaised {
                player,
                hand_limit: hand_size,
            });
        }
        E::ClearCoastalFaceUp => {
            if let Some(p) = province {
                board::clear_face_up(state, p, events);
            }
        }
        E::RecoverDiscards { .. } => {
            if let CardTarget::Discards(tokens) = target {
                recover(state, player, tokens, events);
            }
        }
        E::PlaceControlInEmpty => {
            if let Some(p) = province {
                board::place_control(state, rules, player, p, false, events);
            }
        }
        E::DiscardEnemyToken => {
            if let CardTarget::Stack(stack) = target {
                discard_enemy(
                    state,
                    player,
                    *stack,
                    CardDiscardSource::WailingMists,
                    events,
                );
            }
        }
        E::RemoveCoastalControl => {
            if let Some(p) = province {
                board::remove_control_token(state, p, events);
            }
        }
    }
}

fn take_scouts(state: &mut GameState, player: PlayerId, count: u8, events: &mut Vec<Event>) {
    let gained = count.min(state.scout_supply);
    state.scout_supply -= gained;
    if let Some(me) = state.player_mut(player) {
        me.scouts = me.scouts.saturating_add(gained);
    }
    events.push(Event::ScoutsGained {
        player,
        count: gained,
    });
}

fn exchange_control(
    state: &mut GameState,
    player: PlayerId,
    mine: ProvinceIx,
    theirs: ProvinceIx,
    events: &mut Vec<Event>,
) {
    let Some(opponent) = state.controller(theirs) else {
        return;
    };
    for (province, new_owner) in [(mine, opponent), (theirs, player)] {
        if let Some(control) = state
            .provinces
            .get_mut(province.index())
            .and_then(|b| b.control.as_mut())
        {
            control.player = new_owner;
        }
    }
    events.push(Event::ControlExchanged {
        player,
        mine,
        opponent,
        theirs,
    });
}

fn recover(state: &mut GameState, player: PlayerId, tokens: &[TokenId], events: &mut Vec<Event>) {
    let faces = tokens.iter().filter_map(|t| state.face(*t)).collect();
    let GameState { rng, players, .. } = state;
    if let Some(me) = players.get_mut(player.index()) {
        me.discard.retain(|t| !tokens.contains(t));
        me.pool.extend_from_slice(tokens);
        rng.shuffle(&mut me.pool);
    }
    events.push(Event::TokensRecovered {
        player,
        tokens: faces,
    });
}

/// Reveals and discards an enemy stack during placement; a bluff is set aside until
/// next round (REQ-RES-04).
fn discard_enemy(
    state: &mut GameState,
    player: PlayerId,
    stack: StackId,
    source: CardDiscardSource,
    events: &mut Vec<Event>,
) {
    if let Some((owner, face, set_aside)) = board::discard_during_placement(state, stack) {
        events.push(Event::StackDiscardedByCard {
            player,
            stack,
            owner,
            source,
            face,
            set_aside,
        });
    }
}

// ---------------------------------------------------------------------------------
// Start of a placement turn: scout, mystic, first-player card, Blight cards
// ---------------------------------------------------------------------------------

fn peeked(state: &GameState, viewer: PlayerId, stack: StackId) -> bool {
    state
        .peeks
        .iter()
        .any(|p| p.viewer == viewer && p.stack == stack)
}

/// Enemy stacks `player` may still look at this round.
pub(crate) fn peek_targets(state: &GameState, player: PlayerId) -> Vec<StackId> {
    state
        .stacks
        .iter()
        .filter(|s| enemy_target(s, player) && !peeked(state, player, s.id))
        .map(|s| s.id)
        .collect()
}

fn first_player_card_open(state: &GameState, player: PlayerId) -> bool {
    state.first_player == player
        && !state.first_player_card_used
        && state.player_count() >= FIRST_PLAYER_CARD_MIN_PLAYERS
}

/// Card plays open at the start of `player`'s placement turn (REQ-PLC-02).
pub(crate) fn turn_start_plays(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<Action> {
    let Some(me) = state.player(player) else {
        return Vec::new();
    };
    let mut actions = Vec::new();
    if me.scouts > 0 {
        actions.extend(
            peek_targets(state, player)
                .into_iter()
                .map(Action::PlayScout),
        );
    }
    let enemies = || state.stacks.iter().filter(|s| enemy_target(s, player));
    if me.mystics > 0 {
        actions.extend(enemies().map(|s| Action::PlayMystic(s.id)));
    }
    if first_player_card_open(state, player) {
        actions.extend(
            enemies()
                .filter(|s| near_own_province(state, rules, player, s))
                .map(|s| Action::UseFirstPlayerCard(s.id)),
        );
    }
    actions.extend(blight_plays(state, rules, player));
    actions
}

/// Records a look at a face-down stack (scout, Many Eyes).
pub(crate) fn peek(
    state: &mut GameState,
    player: PlayerId,
    stack: StackId,
    source: PeekSource,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    let face = state.face(check_enemy_target(state, player, stack)?.base);
    if !peeked(state, player, stack) {
        state.peeks.push(Peek {
            viewer: player,
            stack,
        });
    }
    events.push(Event::StackPeeked {
        player,
        stack,
        source,
        face,
    });
    Ok(())
}

pub(crate) fn play_scout(
    state: &mut GameState,
    player: PlayerId,
    stack: StackId,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if state.player(player).is_none_or(|p| p.scouts == 0) {
        return Err(RuleError::NoScoutLeft);
    }
    peek(state, player, stack, PeekSource::Scout, events)?;
    if let Some(me) = state.player_mut(player) {
        me.scouts -= 1;
    }
    Ok(())
}

pub(crate) fn play_mystic(
    state: &mut GameState,
    player: PlayerId,
    stack: StackId,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if state.player(player).is_none_or(|p| p.mystics == 0) {
        return Err(RuleError::NoMysticLeft);
    }
    check_enemy_target(state, player, stack)?;
    if let Some(me) = state.player_mut(player) {
        me.mystics -= 1;
    }
    discard_enemy(state, player, stack, CardDiscardSource::Mystic, events);
    Ok(())
}

pub(crate) fn use_first_player_card(
    state: &mut GameState,
    rules: &Rules,
    player: PlayerId,
    stack: StackId,
    events: &mut Vec<Event>,
) -> Result<(), RuleError> {
    if !first_player_card_open(state, player) {
        return Err(RuleError::FirstPlayerCardUnavailable);
    }
    let target = check_enemy_target(state, player, stack)?;
    if !near_own_province(state, rules, player, target) {
        return Err(RuleError::InvalidTarget);
    }
    state.first_player_card_used = true;
    discard_enemy(
        state,
        player,
        stack,
        CardDiscardSource::FirstPlayerCard,
        events,
    );
    Ok(())
}
