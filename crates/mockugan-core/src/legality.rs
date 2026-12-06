//! Placement legality (SPEC §8). Two layers:
//! - position rules: where *some* token type could legally go for a player right now
//!   (adjacency, coast, peace, scorched earth, shrine, ronin). Placement enforces these.
//! - type rules: whether this particular token is legal where it stands. Checked at
//!   reveal against the board at that moment (REQ-LEG-03, REQ-LEG-05, REQ-BAT-08).

use crate::action::Spot;
use crate::error::PositionProblem;
use crate::event::IllegalReason;
use crate::ids::{PlayerId, ProvinceIx};
use crate::rules::{Rules, is_fighter};
use crate::state::{GameState, Stack};
use crate::view::SpecialSpot;
use mockugan_data::clans::AbilityId;
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind};

/// Coastal, printed or through the harbor.
pub(crate) fn is_coastal(state: &GameState, rules: &Rules, province: ProvinceIx) -> bool {
    rules.province(province).is_some_and(|p| p.coastal)
        || state.special(province) == Some(SpecialTokenKind::Harbor)
}

/// Peace, scorched earth, or someone else's shrine (REQ-LEG-02).
fn closed_to(state: &GameState, player: PlayerId, province: ProvinceIx) -> Option<PositionProblem> {
    let board = state.province(province)?;
    if board.is_closed() {
        return Some(PositionProblem::Closed);
    }
    if board.special == Some(SpecialTokenKind::Shrine) && board.controller() != Some(player) {
        return Some(PositionProblem::Shrine);
    }
    None
}

fn is_ronin(state: &GameState, player: PlayerId) -> bool {
    state.player(player).is_some_and(|p| p.ronin)
}

fn border_occupied(state: &GameState, spot: Spot) -> bool {
    state
        .stacks
        .iter()
        .any(|stack| stack.spot.same_border(spot))
}

/// Position rules for a new token at `spot` (REQ-LEG-01, 02, 04, 05, 06, REQ-RON-01).
pub(crate) fn check_position(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    spot: Spot,
) -> Result<(), PositionProblem> {
    let ronin = is_ronin(state, player);
    match spot {
        Spot::Province(p) => {
            if rules.province(p).is_none() {
                return Err(PositionProblem::NotAdjacent);
            }
            if ronin {
                return Err(PositionProblem::Ronin);
            }
            closed_to(state, player, p).map_or(Ok(()), Err)
        }
        Spot::Border { from, to } => {
            if !rules.adjacent(from, to) {
                return Err(PositionProblem::NotAdjacent);
            }
            for end in [from, to] {
                if let Some(problem) = closed_to(state, player, end) {
                    return Err(problem);
                }
            }
            if !ronin && !state.controls(player, from) {
                return Err(PositionProblem::NoControlOfSource);
            }
            if state.controls(player, to) {
                return Err(PositionProblem::OwnTarget);
            }
            if border_occupied(state, spot) {
                return Err(PositionProblem::BorderOccupied);
            }
            Ok(())
        }
        Spot::Sea(p) => {
            if rules.province(p).is_none() {
                return Err(PositionProblem::NotAdjacent);
            }
            if !is_coastal(state, rules, p) {
                return Err(PositionProblem::NotCoastal);
            }
            if ronin {
                return Err(PositionProblem::Ronin);
            }
            if let Some(problem) = closed_to(state, player, p) {
                return Err(problem);
            }
            if state.controls(player, p) {
                return Err(PositionProblem::OwnTarget);
            }
            if border_occupied(state, spot) {
                return Err(PositionProblem::BorderOccupied);
            }
            Ok(())
        }
    }
}

/// Every spot that passes the position rules for `player` right now.
pub(crate) fn open_spots(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<Spot> {
    let mut spots = Vec::new();
    for province in rules.province_ixs() {
        let candidates = std::iter::once(Spot::Province(province))
            .chain(std::iter::once(Spot::Sea(province)))
            .chain(
                rules
                    .province(province)
                    .map(|p| p.neighbors().to_vec())
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |to| Spot::Border { from: province, to }),
            );
        spots.extend(candidates.filter(|spot| check_position(state, rules, player, *spot).is_ok()));
    }
    spots
}

/// Spots whose position legality for `player` a special token flips (REQ-GLOW-02): a
/// shrine, peace or scorched earth closes them, a harbor opens a sea spot. Found by
/// checking each spot next to a special token with and without that token.
pub(crate) fn special_spots(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
) -> Vec<SpecialSpot> {
    let mut found: Vec<SpecialSpot> = Vec::new();
    for province in rules.province_ixs() {
        let Some(special) = state.special(province) else {
            continue;
        };
        let mut without = state.clone();
        if let Some(board) = without.provinces.get_mut(usize::from(province.0)) {
            board.special = None;
        }
        for spot in spots_touching(rules, province) {
            let now = check_position(state, rules, player, spot).is_ok();
            let before = check_position(&without, rules, player, spot).is_ok();
            if now != before && !found.iter().any(|s| s.spot == spot) {
                found.push(SpecialSpot {
                    spot,
                    province,
                    special,
                    opens: now,
                });
            }
        }
    }
    found
}

/// The province spot, its sea spot and every border spot into or out of it.
fn spots_touching(rules: &Rules, province: ProvinceIx) -> Vec<Spot> {
    let neighbors = rules
        .province(province)
        .map(|p| p.neighbors().to_vec())
        .unwrap_or_default();
    let mut spots = vec![Spot::Province(province), Spot::Sea(province)];
    for n in neighbors {
        spots.push(Spot::Border {
            from: province,
            to: n,
        });
        spots.push(Spot::Border {
            from: n,
            to: province,
        });
    }
    spots
}

/// Type rules for a token of `kind` owned by `player` at `spot`, on the board as it is.
/// Bluffs are never "legal": they always leave at reveal.
pub(crate) fn check_type(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    kind: CombatTokenKind,
    spot: Spot,
) -> Result<(), IllegalReason> {
    use CombatTokenKind as K;
    for province in spot_provinces(spot) {
        if let Some(problem) = closed_to(state, player, province) {
            return Err(IllegalReason::Position(problem));
        }
    }
    let ronin = is_ronin(state, player);
    if ronin && kind != K::Army {
        return Err(IllegalReason::Ronin);
    }
    let controls = |p| state.controls(player, p);
    let battlefield = |p| state.special(p) == Some(SpecialTokenKind::Battlefield);
    let legal = match (kind, spot) {
        (K::Army, Spot::Border { from, to }) => (ronin || controls(from)) && !controls(to),
        (K::Army, Spot::Province(p)) => !ronin && controls(p),
        (K::Navy, Spot::Sea(p)) => is_coastal(state, rules, p) && !controls(p),
        (K::Navy, Spot::Province(p)) => is_coastal(state, rules, p) && controls(p),
        (K::Shinobi, Spot::Province(_)) => true,
        (K::Diplomacy, Spot::Province(p)) => controls(p) && !battlefield(p),
        (K::Raid, Spot::Province(p)) => !controls(p) && !battlefield(p),
        _ => false,
    };
    if legal {
        Ok(())
    } else {
        Err(IllegalReason::TypeMismatch)
    }
}

/// Reveal-time legality of a whole stack (REQ-LEG-01: a blessing on a non-fighter makes
/// the whole stack illegal). Bluff bases are handled by the caller.
pub(crate) fn check_stack(
    state: &GameState,
    rules: &Rules,
    stack: &Stack,
) -> Result<(), IllegalReason> {
    let Some(base) = state.face(stack.base) else {
        return Err(IllegalReason::TypeMismatch);
    };
    if !stack.blessings.is_empty() && !is_fighter(base.kind) {
        return Err(IllegalReason::BadBlessingBase);
    }
    check_type(state, rules, stack.owner, base.kind, stack.spot)
}

fn spot_provinces(spot: Spot) -> Vec<ProvinceIx> {
    match spot {
        Spot::Province(p) | Spot::Sea(p) => vec![p],
        Spot::Border { from, to } => vec![from, to],
    }
}

/// The province a legal stack attacks, if any (REQ-BAT-01).
pub(crate) fn attack_target(state: &GameState, stack: &Stack) -> Option<ProvinceIx> {
    let kind = state.face(stack.base)?.kind;
    match (kind, stack.spot) {
        (CombatTokenKind::Army, Spot::Border { to, .. }) => Some(to),
        (CombatTokenKind::Navy, Spot::Sea(p)) => Some(p),
        (CombatTokenKind::Shinobi, Spot::Province(p)) if !state.controls(stack.owner, p) => Some(p),
        _ => None,
    }
}

/// The province a legal stack defends, if any. A Feint defends too.
pub(crate) fn defends(state: &GameState, rules: &Rules, stack: &Stack) -> Option<ProvinceIx> {
    let kind = state.face(stack.base)?.kind;
    match stack.spot {
        Spot::Province(p)
            if (is_fighter(kind) || is_feint(state, rules, stack))
                && state.controls(stack.owner, p) =>
        {
            Some(p)
        }
        _ => None,
    }
}

/// Tiger's Feint: an unblessed bluff of a Feint clan inside a province its owner
/// controls. It stays at reveal and defends with strength 1 (SPEC §4).
pub(crate) fn is_feint(state: &GameState, rules: &Rules, stack: &Stack) -> bool {
    let bluff = state
        .face(stack.base)
        .is_some_and(|f| f.kind == CombatTokenKind::Bluff);
    let controlled = matches!(stack.spot, Spot::Province(p) if state.controls(stack.owner, p));
    bluff
        && controlled
        && stack.blessings.is_empty()
        && crate::abilities::has_ability(state, rules, stack.owner, AbilityId::Feint)
}
