//! Resolution (SPEC §7.3, §8.1, §8.2, §9). Runs without decisions once placement ends.

use crate::abilities::has_ability;
use crate::board;
use crate::event::{BattleForce, Event, IllegalReason, RevealedStack};
use crate::ids::{PlayerId, ProvinceIx, RegionIx, StackId};
use crate::legality;
use crate::rules::{ROUNDS, Rules};
use crate::scoring;
use crate::state::{GameState, Phase, RegionCardSlot, Stack};
use crate::upkeep;
use mockugan_data::clans::AbilityId;
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind};
use std::collections::BTreeMap;

/// REQ-RES-01 steps 1-7.
pub(crate) fn resolve(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    reveal(state, events);
    let really_attacked = remove_bluffs_and_illegal(state, rules, events);
    resolve_raids(state, rules, events);
    resolve_diplomacy(state, events);
    resolve_battles(state, rules, &really_attacked, events);
    let leftovers = board::discard_stacks_where(state, |_, _| true);
    if !leftovers.is_empty() {
        events.push(Event::StacksDiscarded { stacks: leftovers });
    }
    claim_region_cards(state, rules, events);
    finish_round(state, rules, events);
}

fn reveal(state: &GameState, events: &mut Vec<Event>) {
    let stacks = state
        .stacks
        .iter()
        .filter_map(|stack| {
            Some(RevealedStack {
                stack: stack.id,
                owner: stack.owner,
                spot: stack.spot,
                base: state.face(stack.base)?,
                blessings: stack
                    .blessings
                    .iter()
                    .filter_map(|t| state.face(*t))
                    .collect(),
            })
        })
        .collect();
    events.push(Event::Revealed { stacks });
}

enum Verdict {
    Keep,
    Bluff,
    Illegal(IllegalReason),
    DropBlessings,
}

/// Step 2. Checks every stack against the board as revealed, before anything is removed.
/// Returns, per province, whether a real attack (legal, not a bluff) was aimed at it.
fn remove_bluffs_and_illegal(
    state: &mut GameState,
    rules: &Rules,
    events: &mut Vec<Event>,
) -> Vec<bool> {
    let verdicts: Vec<(StackId, Verdict)> = state
        .stacks
        .iter()
        .map(|stack| (stack.id, verdict(state, rules, stack)))
        .collect();
    for (id, verdict) in &verdicts {
        match verdict {
            Verdict::Keep => {}
            Verdict::Bluff => {
                let owner = state.stack(*id).map_or(PlayerId(0), |s| s.owner);
                events.push(Event::BluffReturned {
                    stack: *id,
                    player: owner,
                });
            }
            Verdict::Illegal(reason) => events.push(Event::StackIllegal {
                stack: *id,
                reason: *reason,
            }),
            Verdict::DropBlessings => events.push(Event::BlessingsIllegal { stack: *id }),
        }
    }
    let leaving: Vec<StackId> = verdicts
        .iter()
        .filter(|(_, v)| matches!(v, Verdict::Bluff | Verdict::Illegal(_)))
        .map(|(id, _)| *id)
        .collect();
    board::discard_stacks_where(state, |_, stack| leaving.contains(&stack.id));
    for (id, verdict) in &verdicts {
        if matches!(verdict, Verdict::DropBlessings)
            && let Some(stack) = state.stacks.iter_mut().find(|s| s.id == *id)
        {
            let blessings = std::mem::take(&mut stack.blessings);
            let owner = stack.owner;
            if let Some(owner) = state.player_mut(owner) {
                owner.discard.extend(blessings);
            }
        }
    }

    let mut attacked = vec![false; rules.province_count()];
    for stack in &state.stacks {
        if let Some(target) = legality::attack_target(state, stack)
            && let Some(flag) = attacked.get_mut(target.index())
        {
            *flag = true;
        }
    }
    attacked
}

fn verdict(state: &GameState, rules: &Rules, stack: &Stack) -> Verdict {
    let Some(base) = state.face(stack.base) else {
        return Verdict::Illegal(IllegalReason::TypeMismatch);
    };
    if legality::is_feint(state, rules, stack) {
        return Verdict::Keep;
    }
    if base.kind == CombatTokenKind::Bluff {
        return Verdict::Bluff;
    }
    if let Err(reason) = legality::check_stack(state, rules, stack) {
        return Verdict::Illegal(reason);
    }
    let ronin = state.player(stack.owner).is_some_and(|p| p.ronin);
    if ronin && !stack.blessings.is_empty() {
        return Verdict::DropBlessings;
    }
    Verdict::Keep
}

fn stacks_of_kind(
    state: &GameState,
    kind: CombatTokenKind,
) -> Vec<(StackId, PlayerId, ProvinceIx)> {
    state
        .stacks
        .iter()
        .filter_map(|stack| match stack.spot {
            crate::action::Spot::Province(p)
                if state.face(stack.base).is_some_and(|f| f.kind == kind) =>
            {
                Some((stack.id, stack.owner, p))
            }
            _ => None,
        })
        .collect()
}

/// REQ-RAD-01: a raid triggers with the raider's shinobi in the province or control of
/// an adjacent non-peace province (REQ-LEG-06). All raids are judged on the board after
/// step 2, then applied together.
fn raid_triggers(state: &GameState, rules: &Rules, owner: PlayerId, province: ProvinceIx) -> bool {
    let shinobi_there = state.stacks.iter().any(|stack| {
        stack.owner == owner
            && stack.spot == crate::action::Spot::Province(province)
            && state
                .face(stack.base)
                .is_some_and(|f| f.kind == CombatTokenKind::Shinobi)
    });
    let adjacent_control = rules.province(province).is_some_and(|p| {
        p.neighbors().iter().any(|n| {
            state.controls(owner, *n) && state.special(*n) != Some(SpecialTokenKind::Peace)
        })
    });
    shinobi_there || adjacent_control
}

fn resolve_raids(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    let raids = stacks_of_kind(state, CombatTokenKind::Raid);
    let mut targets: Vec<ProvinceIx> = Vec::new();
    let mut fizzled: Vec<StackId> = Vec::new();
    for (id, owner, province) in raids {
        if raid_triggers(state, rules, owner, province) {
            events.push(Event::RaidTriggered {
                stack: id,
                province,
            });
            if !targets.contains(&province) {
                targets.push(province);
            }
        } else {
            events.push(Event::RaidFizzled { stack: id });
            fizzled.push(id);
        }
    }
    board::discard_stacks_where(state, |_, stack| fizzled.contains(&stack.id));
    for province in targets {
        let gone = board::discard_stacks_where(state, |_, stack| stack.spot.touches(province));
        events.push(Event::StacksDiscarded { stacks: gone });
        board::clear_control(state, province, events);
        board::place_special(state, province, SpecialTokenKind::ScorchedEarth, events);
    }
}

/// REQ-DIP-01.
fn resolve_diplomacy(state: &mut GameState, events: &mut Vec<Event>) {
    for (id, _, province) in stacks_of_kind(state, CombatTokenKind::Diplomacy) {
        if state.stack(id).is_none() {
            continue;
        }
        events.push(Event::DiplomacyResolved {
            stack: id,
            province,
        });
        let gone = board::discard_stacks_where(state, |_, stack| stack.spot.touches(province));
        events.push(Event::StacksDiscarded { stacks: gone });
        board::place_special(state, province, SpecialTokenKind::Peace, events);
    }
}

/// Strength a Feint defends with (SPEC §4).
const FEINT_STRENGTH: u32 = 1;

fn strength(state: &GameState, rules: &Rules, stack: &Stack) -> u32 {
    if legality::is_feint(state, rules, stack) {
        return FEINT_STRENGTH;
    }
    std::iter::once(stack.base)
        .chain(stack.blessings.iter().copied())
        .filter_map(|t| state.face(t))
        .map(|f| u32::from(f.strength))
        .sum()
}

/// Defense of a province: printed + bonus token, plus face-up control and defending
/// tokens when someone controls it (REQ-BAT-02).
fn defense(state: &GameState, rules: &Rules, province: ProvinceIx) -> u32 {
    let printed = rules.province(province).map_or(0, |p| u32::from(p.defense));
    let bonus = state
        .special(province)
        .map_or(0, |kind| rules.special_defense(kind));
    let face_up = state
        .province(province)
        .and_then(|p| p.control)
        .map_or(0, |c| u32::from(c.face_up));
    let defenders: u32 = state
        .stacks
        .iter()
        .filter(|s| legality::defends(state, rules, s) == Some(province))
        .map(|s| strength(state, rules, s))
        .sum();
    printed + bonus + face_up + defenders
}

/// Attack totals per clan on a province, by seat (REQ-BAT-02).
fn attack_totals(state: &GameState, rules: &Rules, province: ProvinceIx) -> Vec<(PlayerId, u32)> {
    let mut totals: BTreeMap<PlayerId, u32> = BTreeMap::new();
    for stack in &state.stacks {
        if legality::attack_target(state, stack) == Some(province) {
            *totals.entry(stack.owner).or_default() += strength(state, rules, stack);
        }
    }
    totals.into_iter().collect()
}

/// The stacks attacking or defending a province, in board order.
fn battle_forces(state: &GameState, rules: &Rules, province: ProvinceIx) -> Vec<BattleForce> {
    state
        .stacks
        .iter()
        .filter_map(|stack| {
            let attacking = if legality::attack_target(state, stack) == Some(province) {
                true
            } else if legality::defends(state, rules, stack) == Some(province) {
                false
            } else {
                return None;
            };
            Some(BattleForce {
                stack: stack.id,
                owner: stack.owner,
                strength: strength(state, rules, stack),
                attacking,
            })
        })
        .collect()
}

/// Sole highest attacker who beats the defense; ties go to the defender (REQ-BAT-03).
/// Courtly Grace wins every tie its holder is part of, against the defender or between
/// attackers; Ash Sight ignores a capital's printed defense (SPEC §4).
fn battle_winner(
    state: &GameState,
    rules: &Rules,
    province: ProvinceIx,
    attackers: &[(PlayerId, u32)],
    defense: u32,
) -> Option<PlayerId> {
    let best = attackers.iter().map(|(_, t)| *t).max()?;
    let top: Vec<PlayerId> = attackers
        .iter()
        .filter(|(_, t)| *t == best)
        .map(|(p, _)| *p)
        .collect();
    let graceful = |p: &PlayerId| has_ability(state, rules, *p, AbilityId::CourtlyGrace);
    let contender = match top.as_slice() {
        [only] => *only,
        _ => *top.iter().find(|p| graceful(p))?,
    };
    let needed = if has_ability(state, rules, contender, AbilityId::AshSight) {
        defense.saturating_sub(printed_capital_defense(rules, province))
    } else {
        defense
    };
    let wins = if graceful(&contender) {
        best >= needed
    } else {
        best > needed
    };
    wins.then_some(contender)
}

fn printed_capital_defense(rules: &Rules, province: ProvinceIx) -> u32 {
    rules
        .province(province)
        .filter(|p| p.capital_of.is_some())
        .map_or(0, |p| u32::from(p.defense))
}

/// Step 5: all battles judged on one board, then applied (REQ-BAT-07). Successful
/// defenses per REQ-BAT-05.
fn resolve_battles(
    state: &mut GameState,
    rules: &Rules,
    really_attacked: &[bool],
    events: &mut Vec<Event>,
) {
    let mut conquests: Vec<(ProvinceIx, PlayerId)> = Vec::new();
    let mut defended: Vec<(ProvinceIx, PlayerId)> = Vec::new();
    for province in rules.province_ixs() {
        let Some(board) = state.province(province) else {
            continue;
        };
        if board.is_closed() {
            continue;
        }
        let defender = board.controller();
        let attackers = attack_totals(state, rules, province);
        if attackers.is_empty() {
            let was_attacked = really_attacked.get(province.index()).copied() == Some(true);
            let guarded = state.stacks.iter().any(|s| {
                legality::defends(state, rules, s) == Some(province)
                    && !legality::is_feint(state, rules, s)
            });
            if let Some(defender) = defender
                && (was_attacked || guarded)
            {
                defended.push((province, defender));
            }
            continue;
        }
        let defense = defense(state, rules, province);
        let winner = battle_winner(state, rules, province, &attackers, defense);
        let forces = battle_forces(state, rules, province);
        events.push(Event::BattleResolved {
            province,
            attackers,
            defender,
            defense,
            winner,
            forces,
        });
        match (winner, defender) {
            (Some(winner), _) => conquests.push((province, winner)),
            (None, Some(defender)) => defended.push((province, defender)),
            (None, None) => {}
        }
    }
    for (province, winner) in conquests {
        board::clear_control(state, province, events);
        board::place_control(state, rules, winner, province, false, events);
    }
    for (province, player) in defended {
        events.push(Event::SuccessfulDefense { player, province });
        board::place_control(state, rules, player, province, true, events);
        if stone_patience_applies(state, rules, player, province) {
            if let Some(me) = state.player_mut(player) {
                me.ability_used = true;
            }
            events.push(Event::AbilityTriggered {
                player,
                ability: AbilityId::StonePatience,
            });
            board::place_control(state, rules, player, province, true, events);
        }
    }
}

/// Stone Patience: once per round, a successful defense in the clan's home region
/// places a second face-up token (SPEC §4).
fn stone_patience_applies(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    province: ProvinceIx,
) -> bool {
    let home = state.clan(player).and_then(|c| rules.home_region(c));
    let in_home = rules.province(province).map(|p| p.region) == home && home.is_some();
    in_home
        && has_ability(state, rules, player, AbilityId::StonePatience)
        && state.player(player).is_some_and(|p| !p.ability_used)
}

/// Who controls every non-scorched province of a region (at least one must be left).
pub(crate) fn region_controller(
    state: &GameState,
    rules: &Rules,
    region: RegionIx,
) -> Option<PlayerId> {
    let mut controller = None;
    for province in &rules.region(region)?.provinces {
        let board = state.province(*province)?;
        if board.is_scorched() {
            continue;
        }
        let owner = board.controller()?;
        if controller.is_some_and(|c| c != owner) {
            return None;
        }
        controller = Some(owner);
    }
    controller
}

/// Step 6 (REQ-CRD-01).
fn claim_region_cards(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    for region in rules.region_ixs() {
        let controller = region_controller(state, rules, region);
        let Some(slot) = state.region_cards.get_mut(region.index()) else {
            continue;
        };
        match slot.clone() {
            RegionCardSlot::AtRegion(card) => {
                if let Some(player) = controller {
                    *slot = RegionCardSlot::Held {
                        card: card.clone(),
                        by: player,
                    };
                    events.push(Event::RegionCardClaimed {
                        player,
                        region,
                        card: Some(card),
                    });
                }
            }
            RegionCardSlot::Held { card, by } if controller != Some(by) => match controller {
                Some(to) => {
                    *slot = RegionCardSlot::Held {
                        card: card.clone(),
                        by: to,
                    };
                    events.push(Event::RegionCardPassedOn {
                        from: by,
                        to,
                        region,
                        card: Some(card),
                    });
                }
                None => {
                    *slot = RegionCardSlot::AtRegion(card.clone());
                    events.push(Event::RegionCardReturned {
                        from: by,
                        region,
                        card: Some(card),
                    });
                }
            },
            _ => {}
        }
    }
}

/// Step 7.
fn finish_round(state: &mut GameState, rules: &Rules, events: &mut Vec<Event>) {
    events.push(Event::RoundEnded { round: state.round });
    if state.round >= ROUNDS {
        let result = scoring::score(state, rules);
        state.result = Some(result.clone());
        state.phase = Phase::GameOver;
        events.push(Event::GameEnded { result });
    } else {
        upkeep::start_round(state, rules, events);
    }
}
