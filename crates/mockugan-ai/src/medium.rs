//! Medium (REQ-AI-04): one-step greedy. Every legal action gets a score from
//! [`Analysis`]: the change in expected honor (mine minus weighted opponents'), with
//! threats estimated from public info. Scouts go to the hidden token that matters most,
//! the mystic and first-player card to the biggest enemy attack, objectives by
//! reachability. Sometimes it bluffs, deliberate type-illegal placements included
//! (REQ-LEG-05), but only when its real options are weak.

use crate::analysis::Analysis;
use crate::objectives;
use crate::{Ai, Candidate, Intent, Level, decision_rng, top_candidates};
use mockugan_core::rng::GameRng;
use mockugan_core::rules::{Rules, rules};
use mockugan_core::{
    AbilityUse, Action, CardTarget, GameState, Phase, PlayerView, ProvinceIx, Spot, StackId,
    TokenId, apply, determinize, legal_actions, view,
};
use mockugan_data::cards::RegionCardEffect;
use mockugan_data::tokens::{CombatTokenKind, TokenFace};

/// Chance per placement decision to consider a bluff.
const BLUFF_PERCENT: usize = 20;
/// Cost per strength point of using a token, so weak tokens do cheap jobs.
const STRENGTH_COST: f64 = 0.12;

#[derive(Debug, Clone)]
pub struct MediumAi {
    seed: u64,
}

impl MediumAi {
    pub fn new(seed: u64) -> Self {
        Self { seed }
    }
}

impl Ai for MediumAi {
    fn level(&self) -> Level {
        Level::Medium
    }

    fn decide(&mut self, view: &PlayerView) -> Option<Action> {
        let rules = rules().ok()?;
        let world = determinize(view, 0).ok()?;
        let actions = legal_actions(&world, view.me);
        if actions.is_empty() {
            return None;
        }
        let mut rng = decision_rng(self.seed, view);
        let choice = match view.phase {
            Phase::ChooseObjectives => choose_objective(rules, view, &actions),
            Phase::SetupControl { .. } => setup_control(rules, view, &actions, &mut rng),
            Phase::ReturnToken { .. } => return_token(view, &actions),
            Phase::RegionCards { .. } => upkeep_card(rules, view, &world, &actions),
            Phase::Placement { .. } => placement(rules, view, &world, &actions, &mut rng),
            Phase::GameOver => None,
        };
        choice.or_else(|| actions.first().cloned())
    }

    fn intent(&self, view: &PlayerView) -> Intent {
        let chosen = self.clone().decide(view);
        let (Ok(rules), Ok(world)) = (rules(), determinize(view, 0)) else {
            return Intent::default();
        };
        let actions = legal_actions(&world, view.me);
        let analysis = Analysis::new(rules, view);
        let before = static_value(rules, &world, view.me);
        let rate = |score: &dyn Fn(&Action) -> f64, why: &dyn Fn(&Action) -> &'static str| {
            actions
                .iter()
                .map(|a| Candidate {
                    action: a.clone(),
                    score: score(a),
                    why: why(a).to_string(),
                })
                .collect::<Vec<_>>()
        };
        let mut notes = Vec::new();
        let candidates = match view.phase {
            Phase::ChooseObjectives => rate(
                &|a| match a {
                    Action::ChooseObjective(id) => rules
                        .objective(id)
                        .map_or(0.0, |o| objectives::expected_honor(rules, view, o)),
                    _ => f64::MIN,
                },
                &|_| "expected honor if kept",
            ),
            Phase::RegionCards { .. } => {
                let threshold = if view.round >= 5 { -0.01 } else { 0.3 };
                notes.push(format!(
                    "Plays a card only if it gains more than {threshold:+.2}."
                ));
                rate(
                    &|a| card_play_value(rules, &analysis, &world, a, before),
                    &|_| "honor change + card bonus",
                )
            }
            Phase::Placement { .. } => {
                let mut rng = decision_rng(self.seed, view);
                let bluffing = rng.below(100) < BLUFF_PERCENT;
                notes.push(format!(
                    "Turn-start plays need a score above 0 (value minus threshold). Bluff roll \
                     this turn: {}.",
                    if bluffing { "yes" } else { "no" }
                ));
                rate(
                    &|a| {
                        let play = turn_start_value(rules, &analysis, &world, a, before);
                        if play > f64::MIN {
                            play
                        } else {
                            placement_value(&analysis, a, bluffing)
                        }
                    },
                    &|a| match a {
                        Action::PlaceToken { .. } | Action::PlaceBlessing { .. } => {
                            "expected honor change minus token cost"
                        }
                        _ => "card/ability value minus its threshold",
                    },
                )
            }
            _ => Vec::new(),
        };
        notes.push("Diplomacy: none yet (arrives in M6.7).".to_string());
        Intent {
            chosen,
            candidates: top_candidates(candidates),
            notes,
        }
    }
}

fn argmax(actions: &[Action], mut score: impl FnMut(&Action) -> f64) -> Option<(f64, &Action)> {
    actions
        .iter()
        .map(|a| (score(a), a))
        .max_by(|x, y| x.0.total_cmp(&y.0))
}

fn choose_objective(rules: &Rules, view: &PlayerView, actions: &[Action]) -> Option<Action> {
    argmax(actions, |a| match a {
        Action::ChooseObjective(id) => rules
            .objective(id)
            .map_or(0.0, |o| objectives::expected_honor(rules, view, o)),
        _ => f64::MIN,
    })
    .map(|(_, a)| a.clone())
}

fn setup_control(
    rules: &'static Rules,
    view: &PlayerView,
    actions: &[Action],
    rng: &mut GameRng,
) -> Option<Action> {
    let analysis = Analysis::new(rules, view);
    let me = view.me;
    argmax(actions, |a| {
        let Action::PlaceSetupControl(p) = a else {
            return f64::MIN;
        };
        let neighbors = rules
            .province(*p)
            .map(|info| info.neighbors())
            .unwrap_or_default();
        let mine = neighbors
            .iter()
            .filter(|n| analysis.controls(me, **n))
            .count() as f64;
        let enemy = neighbors
            .iter()
            .filter(|n| analysis.controller(**n).is_some_and(|c| c != me))
            .count() as f64;
        let printed = rules.province(*p).map_or(0.0, |i| f64::from(i.defense));
        analysis.value(me, *p) + 0.6 * mine - 0.4 * enemy
            + 0.5 * printed
            + rng.below(100) as f64 / 500.0
    })
    .map(|(_, a)| a.clone())
}

/// How useful a token is to keep in hand.
fn worth(face: TokenFace) -> f64 {
    let strength = f64::from(face.strength);
    match face.kind {
        CombatTokenKind::Army | CombatTokenKind::Shinobi => strength,
        CombatTokenKind::Navy => strength * 0.8,
        CombatTokenKind::Blessing => strength * 1.3,
        CombatTokenKind::Raid => 1.2,
        CombatTokenKind::Diplomacy => 1.0,
        CombatTokenKind::Bluff => 0.5,
    }
}

fn hand_face(view: &PlayerView, token: TokenId) -> Option<TokenFace> {
    view.hand.iter().find(|(t, _)| *t == token).map(|(_, f)| *f)
}

/// Coiled Mind: return the least useful token.
fn return_token(view: &PlayerView, actions: &[Action]) -> Option<Action> {
    argmax(actions, |a| match a {
        Action::UseClanAbility(AbilityUse::CoiledMind { returned }) => {
            -hand_face(view, *returned).map_or(0.0, worth)
        }
        _ => f64::MIN,
    })
    .map(|(_, a)| a.clone())
}

/// Board value of a state for me: my public honor minus opponents', weighted.
fn static_value(rules: &'static Rules, state: &GameState, me: mockugan_core::PlayerId) -> f64 {
    let seen = view(state, me);
    let analysis = Analysis::new(rules, &seen);
    analysis
        .players()
        .map(|p| {
            let score = analysis.public_score(p);
            if p == me {
                score
            } else {
                -analysis.weight(p) * score
            }
        })
        .sum()
}

/// Value of a card play beyond the board: resources, tempo, protection.
fn card_bonus(analysis: &Analysis<'_>, effect: RegionCardEffect, target: &CardTarget) -> f64 {
    use RegionCardEffect as E;
    let me = analysis.me();
    let protect = |p: ProvinceIx, k: f64| {
        if analysis.controls(me, p) {
            (1.0 - analysis.keep_chance(p)) * analysis.value(me, p) * k + 0.2
        } else {
            -1.0
        }
    };
    match (effect, target) {
        (E::TakeMystic { .. }, _) => 2.5,
        (E::TakeScouts { count }, _) => 0.5 * f64::from(count),
        (E::BecomeFirstPlayer, _) => 0.6,
        (E::LargerDraw { .. }, _) => 1.2,
        (E::PeekObjective, _) => 0.4,
        (E::RecoverDiscards { .. }, CardTarget::Discards(tokens)) => 0.4 * tokens.len() as f64,
        (E::PlacePeace, CardTarget::Province(p)) => protect(*p, 1.0),
        (E::PlaceShrine, CardTarget::Province(p)) => protect(*p, 0.8),
        (E::PlaceDefenseBonus, CardTarget::Province(p)) => protect(*p, 0.5),
        (E::PlaceHarbor, _) => 0.3,
        (E::PlaceBattlefield, _) => 0.1,
        _ => 0.0,
    }
}

/// Region card round: play the best card if it gains enough, else pass.
fn upkeep_card(
    rules: &'static Rules,
    view: &PlayerView,
    world: &GameState,
    actions: &[Action],
) -> Option<Action> {
    let analysis = Analysis::new(rules, view);
    let before = static_value(rules, world, view.me);
    let threshold = if view.round >= 5 { -0.01 } else { 0.3 };
    let best = argmax(actions, |a| {
        card_play_value(rules, &analysis, world, a, before)
    });
    match best {
        Some((value, action)) if value > threshold => Some(action.clone()),
        _ if actions.contains(&Action::PassRegionCard) => Some(Action::PassRegionCard),
        _ => actions.first().cloned(),
    }
}

fn card_play_value(
    rules: &'static Rules,
    analysis: &Analysis<'_>,
    world: &GameState,
    action: &Action,
    before: f64,
) -> f64 {
    let Action::PlayRegionCard { card, target, .. } = action else {
        return f64::MIN;
    };
    let mut after = world.clone();
    if apply(&mut after, analysis.me(), action).is_err() {
        return f64::MIN;
    }
    let effect = rules.region_card(card).map(|c| c.effect);
    static_value(rules, &after, analysis.me()) - before
        + effect.map_or(0.0, |e| card_bonus(analysis, e, target))
}

fn placement(
    rules: &'static Rules,
    view: &PlayerView,
    world: &GameState,
    actions: &[Action],
    rng: &mut GameRng,
) -> Option<Action> {
    let analysis = Analysis::new(rules, view);
    let before = static_value(rules, world, view.me);
    let play = argmax(actions, |a| {
        turn_start_value(rules, &analysis, world, a, before)
    });
    if let Some((value, action)) = play
        && value > 0.0
    {
        return Some(action.clone());
    }
    let bluffing = rng.below(100) < BLUFF_PERCENT;
    argmax(actions, |a| {
        placement_value(&analysis, a, bluffing) + rng.below(100) as f64 / 2000.0
    })
    .filter(|(v, _)| *v > f64::MIN)
    .map(|(_, a)| a.clone())
}

/// Net value of a start-of-turn play over its threshold; `f64::MIN` for placements.
fn turn_start_value(
    rules: &'static Rules,
    analysis: &Analysis<'_>,
    world: &GameState,
    action: &Action,
    before: f64,
) -> f64 {
    let round = analysis.view.round;
    let removal = |stack: StackId| analysis.delta(&[], &[stack]);
    match action {
        Action::PlayMystic(stack) => {
            let threshold = if round >= 5 { 1.0 } else { 2.5 };
            removal(*stack) - threshold
        }
        Action::UseFirstPlayerCard(stack) => removal(*stack) - 0.8,
        Action::PlayScout(stack) => {
            let threshold = if round <= 2 { 1.6 } else { 1.0 };
            insight(analysis, *stack) - threshold
        }
        Action::UseClanAbility(AbilityUse::ManyEyes(stack)) => insight(analysis, *stack) - 0.2,
        Action::UseClanAbility(AbilityUse::SwiftRotation(a, b)) => {
            swap_value(analysis, *a, *b) - 0.5
        }
        Action::PlayRegionCard { .. } => {
            card_play_value(rules, analysis, world, action, before) - 1.0
        }
        _ => f64::MIN,
    }
}

/// How much knowing a hidden stack could change my evaluation.
fn insight(analysis: &Analysis<'_>, stack: StackId) -> f64 {
    let spread: f64 = analysis
        .stack_contributions(stack)
        .iter()
        .map(|(_, c)| c.strength.var.sqrt())
        .sum();
    analysis.delta(&[], &[stack]).abs() * 0.5 + spread * 0.2
}

fn own_stack(analysis: &Analysis<'_>, id: StackId) -> Option<(TokenFace, u8, Spot)> {
    analysis
        .view
        .stacks
        .iter()
        .find(|s| s.id == id && s.owner == analysis.me())
        .and_then(|s| {
            let blessing = s.blessings.iter().map(|b| b.strength).sum();
            s.base.map(|(_, f)| (f, blessing, s.spot))
        })
}

fn swap_value(analysis: &Analysis<'_>, a: StackId, b: StackId) -> f64 {
    let (Some((face_a, bless_a, spot_a)), Some((face_b, bless_b, spot_b))) =
        (own_stack(analysis, a), own_stack(analysis, b))
    else {
        return f64::MIN;
    };
    let me = analysis.me();
    let mut added = analysis.token_effects(me, Some(face_a), bless_a, spot_b, Some(a));
    added.extend(analysis.token_effects(me, Some(face_b), bless_b, spot_a, Some(b)));
    analysis.delta(&added, &[a, b])
}

fn placement_value(analysis: &Analysis<'_>, action: &Action, bluffing: bool) -> f64 {
    let me = analysis.me();
    match action {
        Action::PlaceToken { token, spot } => {
            let Some(face) = hand_face(analysis.view, *token) else {
                return f64::MIN;
            };
            let effects = analysis.token_effects(me, Some(face), 0, *spot, None);
            let cost = STRENGTH_COST * f64::from(face.strength);
            if effects.is_empty() || face.kind == CombatTokenKind::Bluff {
                return bluff_value(analysis, face, *spot, bluffing) - cost;
            }
            analysis.delta(&effects, &[]) - cost
        }
        Action::PlaceBlessing { token, stack } => {
            let (Some(blessing), Some((face, blessed, spot))) = (
                hand_face(analysis.view, *token),
                own_stack(analysis, *stack),
            ) else {
                return f64::MIN;
            };
            let total = blessed.saturating_add(blessing.strength);
            let effects = analysis.token_effects(me, Some(face), total, spot, Some(*stack));
            if effects.is_empty() {
                return -1.0;
            }
            analysis.delta(&effects, &[*stack]) + 0.1 - STRENGTH_COST * f64::from(blessing.strength)
        }
        _ => f64::MIN,
    }
}

/// A token that does nothing where it goes. Worth a little as a decoy when bluffing
/// next to a valuable enemy province; otherwise slightly negative.
fn bluff_value(analysis: &Analysis<'_>, face: TokenFace, spot: Spot, bluffing: bool) -> f64 {
    let me = analysis.me();
    let target = match spot {
        Spot::Border { to, .. } => Some(to),
        Spot::Sea(p) => Some(p),
        Spot::Province(p) if !analysis.controls(me, p) => Some(p),
        Spot::Province(_) => None,
    };
    let enemy_value = target
        .and_then(|p| {
            analysis
                .controller(p)
                .filter(|c| *c != me)
                .map(|c| analysis.value(c, p))
        })
        .unwrap_or(0.0);
    let decoy = face.kind == CombatTokenKind::Bluff
        || matches!(
            face.kind,
            CombatTokenKind::Raid | CombatTokenKind::Diplomacy
        );
    if bluffing && decoy && enemy_value > 0.0 {
        0.5 + 0.12 * enemy_value
    } else if face.kind == CombatTokenKind::Bluff {
        0.0
    } else {
        -0.4
    }
}
