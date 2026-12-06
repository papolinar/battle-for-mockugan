//! Objective choice by reachability (REQ-AI-04): honor × an estimate of how likely the
//! condition holds at the end, from map distances to my capital and the number of
//! setup control tokens I can still spread.

use mockugan_core::rules::Rules;
use mockugan_core::{PlayerView, ProvinceIx};
use mockugan_data::cards::{Objective, ObjectiveCondition};

/// Expected honor of keeping `objective`.
pub(crate) fn expected_honor(rules: &Rules, view: &PlayerView, objective: &Objective) -> f64 {
    f64::from(objective.honor) * reach(rules, view, objective)
}

fn reach(rules: &Rules, view: &PlayerView, objective: &Objective) -> f64 {
    let players = view.players.len().max(1) as f64;
    let me = view.players.get(view.me.index());
    let clan = me.map(|p| p.clan);
    let setup_tokens = me.map_or(4.0, |p| f64::from(p.setup_control_left));
    let distance = clan
        .and_then(|c| rules.capital(c))
        .map(|capital| distances(rules, capital))
        .unwrap_or_default();
    let fair_share = rules.province_count() as f64 / players;
    let closeness = |provinces: Vec<ProvinceIx>, needed: usize| -> f64 {
        let mut ds: Vec<f64> = provinces
            .iter()
            .map(|p| distance.get(p.index()).copied().unwrap_or(4.0))
            .collect();
        ds.sort_by(f64::total_cmp);
        let needed = needed.max(1);
        let near: f64 = ds.iter().take(needed).map(|d| 1.0 / (1.0 + 0.35 * d)).sum();
        near / needed as f64
    };
    let all = || rules.province_ixs();
    match &objective.condition {
        ObjectiveCondition::CoastalProvinces { min } => {
            let coastal = all().filter(|p| rules.province(*p).is_some_and(|i| i.coastal));
            0.8 * closeness(coastal.collect(), usize::from(*min))
        }
        ObjectiveCondition::RegionsWithProvince { min } => {
            0.75 * ((setup_tokens + 1.0) / f64::from(*min)).min(1.0)
        }
        ObjectiveCondition::OtherClanCapital => 0.7,
        ObjectiveCondition::FewestProvinces => 0.2,
        ObjectiveCondition::Provinces { min } => {
            0.8 * (fair_share / f64::from(*min)).min(1.0).powi(2)
        }
        ObjectiveCondition::ProvincesWithSpecialToken { .. } => 0.1,
        ObjectiveCondition::FaceUpControlTokens { .. } => 0.55,
        ObjectiveCondition::WholeHomeRegion => 0.6,
        ObjectiveCondition::BlightProvinces { min } => {
            let blight = all().filter(|p| rules.province(*p).is_some_and(|i| i.blight));
            0.85 * closeness(blight.collect(), usize::from(*min))
        }
        ObjectiveCondition::ProvincesInRegion { region, min } => {
            let inside = all().filter(|p| {
                rules
                    .province(*p)
                    .and_then(|i| rules.region(i.region))
                    .is_some_and(|r| &r.id == region)
            });
            0.85 * closeness(inside.collect(), usize::from(*min))
        }
        ObjectiveCondition::Flowers { min } => 0.7 * (fair_share * 2.0 / f64::from(*min)).min(1.0),
    }
}

/// Land distance from `start` to every province (islands count as 4 away).
pub(crate) fn distances(rules: &Rules, start: ProvinceIx) -> Vec<f64> {
    let mut distance = vec![4.0; rules.province_count()];
    let mut frontier = vec![start];
    if let Some(d) = distance.get_mut(start.index()) {
        *d = 0.0;
    }
    let mut steps = 0.0;
    let mut seen = vec![false; rules.province_count()];
    if let Some(s) = seen.get_mut(start.index()) {
        *s = true;
    }
    while !frontier.is_empty() {
        steps += 1.0;
        let mut next = Vec::new();
        for province in frontier {
            for n in rules
                .province(province)
                .map(|p| p.neighbors())
                .unwrap_or_default()
            {
                if let Some(s) = seen.get_mut(n.index())
                    && !*s
                {
                    *s = true;
                    if let Some(d) = distance.get_mut(n.index()) {
                        *d = f64::min(steps, 4.0);
                    }
                    next.push(*n);
                }
            }
        }
        frontier = next;
    }
    distance
}
