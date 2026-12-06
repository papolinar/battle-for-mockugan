//! Easy (REQ-AI-03): a light heuristic over legal actions (defend the own capital,
//! attack weak adjacent provinces) plus 30% random choice. Plays cards at random legal
//! moments; picks its objective at random.

use crate::{Ai, Candidate, Intent, Level, decision_rng, pick, top_candidates};
use mockugan_core::random_play::is_card_or_ability;
use mockugan_core::rng::GameRng;
use mockugan_core::rules::{Rules, rules};
use mockugan_core::{
    Action, GameState, Phase, PlayerView, ProvinceIx, Spot, determinize, is_type_legal_now,
    legal_actions,
};
use mockugan_data::tokens::CombatTokenKind;

const RANDOM_PERCENT: usize = 30;
/// Chance to play an offered card or ability at a given moment.
const CARD_PERCENT: usize = 15;
/// Chance to play a region card during upkeep when it can.
const UPKEEP_CARD_PERCENT: usize = 50;

#[derive(Debug, Clone)]
pub struct EasyAi {
    seed: u64,
}

impl EasyAi {
    pub fn new(seed: u64) -> Self {
        Self { seed }
    }
}

impl Ai for EasyAi {
    fn level(&self) -> Level {
        Level::Easy
    }

    fn decide(&mut self, view: &PlayerView) -> Option<Action> {
        let rules = rules().ok()?;
        let world = determinize(view, 0).ok()?;
        let actions = legal_actions(&world, view.me);
        let mut rng = decision_rng(self.seed, view);
        match view.phase {
            Phase::ChooseObjectives | Phase::ReturnToken { .. } => pick(&mut rng, &actions),
            Phase::RegionCards { .. } => {
                let plays: Vec<Action> = actions
                    .iter()
                    .filter(|a| **a != Action::PassRegionCard)
                    .cloned()
                    .collect();
                if rng.below(100) < UPKEEP_CARD_PERCENT
                    && let Some(play) = pick(&mut rng, &plays)
                {
                    return Some(play);
                }
                actions
                    .contains(&Action::PassRegionCard)
                    .then_some(Action::PassRegionCard)
                    .or_else(|| pick(&mut rng, &actions))
            }
            Phase::SetupControl { .. } => best(&actions, &mut rng, |a| setup_score(rules, view, a)),
            Phase::Placement { .. } => placement(rules, view, &world, &actions, &mut rng),
            Phase::GameOver => None,
        }
    }

    fn intent(&self, view: &PlayerView) -> Intent {
        let chosen = self.clone().decide(view);
        let Some(rules) = rules().ok() else {
            return Intent::default();
        };
        let Ok(world) = determinize(view, 0) else {
            return Intent::default();
        };
        let actions = legal_actions(&world, view.me);
        let scored = |score: &dyn Fn(&Action) -> f64, why: &str| {
            actions
                .iter()
                .filter(|a| !is_card_or_ability(a))
                .map(|a| Candidate {
                    action: a.clone(),
                    score: score(a),
                    why: why.to_string(),
                })
                .collect::<Vec<_>>()
        };
        let (candidates, note) = match view.phase {
            Phase::SetupControl { .. } => (
                scored(&|a| setup_score(rules, view, a), "flowers, next to mine"),
                "Easy: best score plus up to 1 point of noise.".to_string(),
            ),
            Phase::Placement { .. } => (
                scored(
                    &|a| {
                        placement_score(rules, view, a)
                            - if is_type_legal_now(&world, view.me, a) {
                                0.0
                            } else {
                                1.5
                            }
                    },
                    "defend capital/threats, attack weaker neighbors",
                ),
                format!(
                    "Easy: {CARD_PERCENT}% chance to play a card first, then \
                     {RANDOM_PERCENT}% chance of a random placement; else the best score \
                     plus up to 1 point of noise."
                ),
            ),
            Phase::RegionCards { .. } => (
                Vec::new(),
                format!("Easy: plays a random card {UPKEEP_CARD_PERCENT}% of the time."),
            ),
            _ => (Vec::new(), "Easy: picks at random here.".to_string()),
        };
        Intent {
            chosen,
            candidates: top_candidates(candidates),
            notes: vec![note],
        }
    }
}

fn placement(
    rules: &Rules,
    view: &PlayerView,
    world: &GameState,
    actions: &[Action],
    rng: &mut GameRng,
) -> Option<Action> {
    let cards: Vec<Action> = actions
        .iter()
        .filter(|a| is_card_or_ability(a))
        .cloned()
        .collect();
    if rng.below(100) < CARD_PERCENT
        && let Some(card) = pick(rng, &cards)
    {
        return Some(card);
    }
    let placements: Vec<Action> = actions
        .iter()
        .filter(|a| !is_card_or_ability(a))
        .cloned()
        .collect();
    if rng.below(100) < RANDOM_PERCENT {
        // Random among type-legal placements: Easy is careless, not self-defeating.
        let honest: Vec<Action> = placements
            .iter()
            .filter(|a| is_type_legal_now(world, view.me, a))
            .cloned()
            .collect();
        return pick(rng, &honest)
            .or_else(|| pick(rng, &placements))
            .or_else(|| pick(rng, actions));
    }
    best(&placements, rng, |a| {
        placement_score(rules, view, a)
            - if is_type_legal_now(world, view.me, a) {
                0.0
            } else {
                1.5
            }
    })
    .or_else(|| pick(rng, actions))
}

/// Highest score plus up to 1 point of noise.
fn best(actions: &[Action], rng: &mut GameRng, score: impl Fn(&Action) -> f64) -> Option<Action> {
    actions
        .iter()
        .map(|a| (score(a) + rng.below(1000) as f64 / 1000.0, a))
        .max_by(|x, y| x.0.total_cmp(&y.0))
        .map(|(_, a)| a.clone())
}

fn setup_score(rules: &Rules, view: &PlayerView, action: &Action) -> f64 {
    let Action::PlaceSetupControl(province) = action else {
        return 0.0;
    };
    let near_mine = rules
        .province(*province)
        .map(|p| p.neighbors())
        .unwrap_or_default()
        .iter()
        .any(|n| controls(view, *n));
    let flowers = rules
        .province(*province)
        .map_or(0.0, |p| f64::from(p.flowers));
    flowers * 0.3 + if near_mine { 1.0 } else { 0.0 }
}

fn controls(view: &PlayerView, province: ProvinceIx) -> bool {
    view.provinces
        .get(province.index())
        .and_then(|p| p.controller())
        == Some(view.me)
}

/// Defend the own capital and threatened provinces, attack weak provinces next door.
fn placement_score(rules: &Rules, view: &PlayerView, action: &Action) -> f64 {
    let Action::PlaceToken { token, spot } = action else {
        return 0.5;
    };
    let Some(face) = view.hand.iter().find(|(t, _)| t == token).map(|(_, f)| *f) else {
        return 0.0;
    };
    let strength = f64::from(face.strength);
    let capital = view
        .players
        .get(view.me.index())
        .and_then(|p| rules.capital(p.clan));
    let threatened = |p: ProvinceIx| {
        view.stacks
            .iter()
            .any(|s| s.owner != view.me && s.spot.touches(p))
    };
    match (face.kind, *spot) {
        (CombatTokenKind::Diplomacy, Spot::Province(p)) if threatened(p) => 1.5,
        (CombatTokenKind::Raid, Spot::Province(p)) => {
            let enemy = view
                .provinces
                .get(p.index())
                .and_then(|b| b.controller())
                .is_some_and(|c| c != view.me);
            if enemy { 0.8 } else { 0.0 }
        }
        (CombatTokenKind::Army | CombatTokenKind::Navy | CombatTokenKind::Shinobi, spot) => {
            fighter_score(rules, view, spot, strength, capital, &threatened)
        }
        _ => 0.0,
    }
}

fn fighter_score(
    rules: &Rules,
    view: &PlayerView,
    spot: Spot,
    strength: f64,
    capital: Option<ProvinceIx>,
    threatened: &dyn Fn(ProvinceIx) -> bool,
) -> f64 {
    match spot {
        Spot::Province(p) if controls(view, p) => {
            let base = match (Some(p) == capital, threatened(p)) {
                (true, true) => 4.0,
                (false, true) => 2.5,
                (true, false) => 1.5,
                (false, false) => 0.8,
            };
            base - 0.1 * strength
        }
        Spot::Border { to: target, .. } | Spot::Sea(target) | Spot::Province(target) => {
            let defense = defense_estimate(rules, view, target);
            let flowers = rules.province(target).map_or(0.0, |p| f64::from(p.flowers));
            if strength > defense {
                1.0 + flowers * 0.5
            } else {
                0.2
            }
        }
    }
}

/// Printed defense, face-up tokens, and one point per enemy token inside.
fn defense_estimate(rules: &Rules, view: &PlayerView, province: ProvinceIx) -> f64 {
    let printed = rules
        .province(province)
        .map_or(0.0, |p| f64::from(p.defense));
    let board = view
        .provinces
        .get(province.index())
        .copied()
        .unwrap_or_default();
    let face_up = board.control.map_or(0.0, |c| f64::from(c.face_up));
    let inside = view
        .stacks
        .iter()
        .filter(|s| s.owner != view.me && s.spot == Spot::Province(province))
        .count() as f64;
    printed + face_up + inside
}
