//! End-of-game scoring and tie-break (SPEC §12) and secret objective checks (§11.2).

use crate::ids::{PlayerId, ProvinceIx};
use crate::legality;
use crate::resolution::region_controller;
use crate::rules::{REGION_HONOR, Rules};
use crate::state::GameState;
use mockugan_data::cards::{Objective, ObjectiveCondition};
use mockugan_data::ids::ObjectiveId;
use mockugan_data::tokens::SpecialTokenKind;
use serde::{Deserialize, Serialize};

/// One player's honor, line by line (REQ-SCR-03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreLine {
    pub player: PlayerId,
    pub flowers: u32,
    pub face_up_control: u32,
    pub regions: u32,
    pub region_honor: u32,
    pub bonus_tokens: u32,
    pub objective: Option<ObjectiveId>,
    pub objective_met: bool,
    pub objective_honor: u32,
    pub provinces: u32,
    pub total: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    pub scores: Vec<ScoreLine>,
    /// More than one on a full tie (REQ-SCR-02).
    pub winners: Vec<PlayerId>,
}

fn controlled(state: &GameState, rules: &Rules, player: PlayerId) -> Vec<ProvinceIx> {
    rules
        .province_ixs()
        .filter(|p| state.controls(player, *p))
        .collect()
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Non-Blight regions the player controls (REQ-SCR-01).
fn scoring_regions(state: &GameState, rules: &Rules, player: PlayerId) -> u32 {
    count(
        rules
            .region_ixs()
            .filter(|r| rules.region(*r).is_some_and(|r| !r.blight))
            .filter(|r| region_controller(state, rules, *r) == Some(player))
            .count(),
    )
}

/// REQ-SCR-01.
pub fn score_player(state: &GameState, rules: &Rules, player: PlayerId) -> ScoreLine {
    let provinces = controlled(state, rules, player);
    let mut flowers = 0;
    let mut face_up_control = 0;
    let mut bonus_tokens = 0;
    for province in &provinces {
        let Some(info) = rules.province(*province) else {
            continue;
        };
        flowers += u32::from(info.flowers);
        let board = state.province(*province).copied().unwrap_or_default();
        if !info.blight {
            face_up_control += board.control.map_or(0, |c| u32::from(c.face_up));
        }
        bonus_tokens += board.special.map_or(0, |kind| rules.special_honor(kind));
    }
    let regions = scoring_regions(state, rules, player);
    let objective = state.player(player).and_then(|p| p.objective.clone());
    let objective_card = objective.as_ref().and_then(|id| rules.objective(id));
    let objective_met = objective_card.is_some_and(|o| objective_met(state, rules, player, o));
    let objective_honor = if objective_met {
        objective_card.map_or(0, |o| u32::from(o.honor))
    } else {
        0
    };
    let region_honor = regions * REGION_HONOR;
    ScoreLine {
        player,
        flowers,
        face_up_control,
        regions,
        region_honor,
        bonus_tokens,
        objective,
        objective_met,
        objective_honor,
        provinces: count(provinces.len()),
        total: flowers + face_up_control + region_honor + bonus_tokens + objective_honor,
    }
}

/// Scores everyone; winners by honor, then regions, then provinces, else shared (REQ-SCR-02).
pub fn score(state: &GameState, rules: &Rules) -> GameResult {
    let scores: Vec<ScoreLine> = state
        .player_ids()
        .map(|p| score_player(state, rules, p))
        .collect();
    let winners = winners(&scores);
    GameResult { scores, winners }
}

/// Highest honor; ties broken by regions, then provinces; still tied = shared win.
pub(crate) fn winners(scores: &[ScoreLine]) -> Vec<PlayerId> {
    let key = |line: &ScoreLine| (line.total, line.regions, line.provinces);
    let best = scores.iter().map(key).max();
    scores
        .iter()
        .filter(|line| Some(key(line)) == best)
        .map(|line| line.player)
        .collect()
}

/// How far a player is towards an objective, for the "My cards" panel (REQ-INF-01):
/// e.g. `current: 4, target: 6` for "4 / 6 coastal provinces".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveProgress {
    pub current: u32,
    /// For Humble Path: the fewest provinces any other player controls.
    pub target: u32,
    pub met: bool,
}

/// Whether `player` meets an objective on the current board.
pub fn objective_met(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    objective: &Objective,
) -> bool {
    objective_progress(state, rules, player, objective).met
}

/// Progress towards an objective on the current board. Thresholds are "at least"
/// (REQ-OBJ-01). Adjacency plays no part, so peace provinces count normally (REQ-LEG-06).
pub fn objective_progress(
    state: &GameState,
    rules: &Rules,
    player: PlayerId,
    objective: &Objective,
) -> ObjectiveProgress {
    let mine = controlled(state, rules, player);
    let at_least = |current: usize, min: u8| {
        let current = count(current);
        ObjectiveProgress {
            current,
            target: u32::from(min),
            met: current >= u32::from(min),
        }
    };
    match &objective.condition {
        ObjectiveCondition::CoastalProvinces { min } => at_least(
            mine.iter()
                .filter(|p| legality::is_coastal(state, rules, **p))
                .count(),
            *min,
        ),
        ObjectiveCondition::RegionsWithProvince { min } => {
            let mut regions: Vec<_> = mine
                .iter()
                .filter_map(|p| rules.province(*p).map(|info| info.region))
                .collect();
            regions.sort_unstable();
            regions.dedup();
            at_least(regions.len(), *min)
        }
        ObjectiveCondition::OtherClanCapital => {
            let own = state.clan(player);
            let captured = mine
                .iter()
                .filter(|p| {
                    rules
                        .province(**p)
                        .and_then(|info| info.capital_of)
                        .is_some_and(|clan| Some(clan) != own)
                })
                .count();
            at_least(captured, 1)
        }
        ObjectiveCondition::FewestProvinces => {
            let others_fewest = state
                .player_ids()
                .filter(|p| *p != player)
                .map(|p| state.provinces_controlled(p))
                .min()
                .unwrap_or(u32::MAX);
            let current = count(mine.len());
            ObjectiveProgress {
                current,
                target: others_fewest,
                met: current <= others_fewest,
            }
        }
        ObjectiveCondition::Provinces { min } => at_least(mine.len(), *min),
        ObjectiveCondition::ProvincesWithSpecialToken { min } => at_least(
            mine.iter()
                .filter(|p| {
                    state
                        .special(**p)
                        .is_some_and(|k| k != SpecialTokenKind::ScorchedEarth)
                })
                .count(),
            *min,
        ),
        ObjectiveCondition::FaceUpControlTokens { min } => {
            let face_up: u32 = state
                .provinces
                .iter()
                .filter_map(|p| p.control)
                .filter(|c| c.player == player)
                .map(|c| u32::from(c.face_up))
                .sum();
            ObjectiveProgress {
                current: face_up,
                target: u32::from(*min),
                met: face_up >= u32::from(*min),
            }
        }
        ObjectiveCondition::WholeHomeRegion => home_region_progress(state, rules, player),
        ObjectiveCondition::BlightProvinces { min } => at_least(
            mine.iter()
                .filter(|p| rules.province(**p).is_some_and(|info| info.blight))
                .count(),
            *min,
        ),
        ObjectiveCondition::ProvincesInRegion { region, min } => at_least(
            mine.iter()
                .filter(|p| {
                    rules
                        .province(**p)
                        .and_then(|info| rules.region(info.region))
                        .is_some_and(|r| &r.id == region)
                })
                .count(),
            *min,
        ),
        ObjectiveCondition::Flowers { min } => {
            let flowers: u32 = mine
                .iter()
                .filter_map(|p| rules.province(*p))
                .map(|info| u32::from(info.flowers))
                .sum();
            ObjectiveProgress {
                current: flowers,
                target: u32::from(*min),
                met: flowers >= u32::from(*min),
            }
        }
    }
}

/// Heartland: non-scorched home provinces held out of those left.
fn home_region_progress(state: &GameState, rules: &Rules, player: PlayerId) -> ObjectiveProgress {
    let Some(region) = state.clan(player).and_then(|clan| rules.home_region(clan)) else {
        return ObjectiveProgress {
            current: 0,
            target: 0,
            met: false,
        };
    };
    let open: Vec<ProvinceIx> = rules
        .region(region)
        .map(|r| r.provinces.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| state.province(*p).is_some_and(|b| !b.is_scorched()))
        .collect();
    ObjectiveProgress {
        current: count(open.iter().filter(|p| state.controls(player, **p)).count()),
        target: count(open.len()),
        met: region_controller(state, rules, region) == Some(player),
    }
}
