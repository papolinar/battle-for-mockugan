//! Baseline bot: random legal actions. Plays an offered card 30% of the time and makes
//! a deliberate type-illegal placement 10% of the time.

use crate::{Ai, Level, decision_rng, pick};
use mockugan_core::random_play::is_card_or_ability;
use mockugan_core::{Action, PlayerView, determinize, is_type_legal_now, legal_actions};

const CARD_PERCENT: usize = 30;
const BLUFF_PERCENT: usize = 10;

#[derive(Debug, Clone)]
pub struct RandomAi {
    seed: u64,
}

impl RandomAi {
    pub fn new(seed: u64) -> Self {
        Self { seed }
    }
}

impl Ai for RandomAi {
    fn level(&self) -> Level {
        Level::Random
    }

    fn decide(&mut self, view: &PlayerView) -> Option<Action> {
        let mut rng = decision_rng(self.seed, view);
        let world = determinize(view, 0).ok()?;
        let actions = legal_actions(&world, view.me);
        let cards: Vec<Action> = actions
            .iter()
            .filter(|a| is_card_or_ability(a))
            .cloned()
            .collect();
        if rng.below(100) < CARD_PERCENT
            && let Some(card) = pick(&mut rng, &cards)
        {
            return Some(card);
        }
        if rng.below(100) >= BLUFF_PERCENT {
            let honest: Vec<Action> = actions
                .iter()
                .filter(|a| !is_card_or_ability(a) && is_type_legal_now(&world, view.me, a))
                .cloned()
                .collect();
            if let Some(action) = pick(&mut rng, &honest) {
                return Some(action);
            }
        }
        pick(&mut rng, &actions)
    }

    fn intent(&self, view: &PlayerView) -> crate::Intent {
        crate::Intent {
            chosen: self.clone().decide(view),
            candidates: Vec::new(),
            notes: vec![format!(
                "Random: plays a card {CARD_PERCENT}% of the time, else any legal move \
                 ({BLUFF_PERCENT}% chance it may be type-illegal)."
            )],
        }
    }
}
