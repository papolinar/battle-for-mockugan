//! Region cards in play as UI records (REQ-ANIM-08): which provinces, tokens and clans
//! a played card touched, so the UI can flip the card and then zoom onto its effect.
//! Everything comes from the card's target and the events the engine emitted for it;
//! nothing here decides rules.

use mockugan_core::{CardTarget, Event, PlayerId};
use serde_json::{Value, json};

use crate::model::stack_key;

/// Where the camera goes after a card flips: provinces and stacks on the board, or,
/// for cards that only change a hand (scouts, mystic, draw size), the clans involved.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Focus {
    pub provinces: Vec<u8>,
    pub stacks: Vec<String>,
    pub seats: Vec<u8>,
}

impl Focus {
    fn province(&mut self, province: u8) {
        if !self.provinces.contains(&province) {
            self.provinces.push(province);
        }
    }

    fn seat(&mut self, seat: PlayerId) {
        if !self.seats.contains(&seat.0) {
            self.seats.push(seat.0);
        }
    }

    pub fn to_json(&self) -> Value {
        json!({ "provinces": self.provinces, "stacks": self.stacks, "seats": self.seats })
    }
}

/// The focus of one card play: its target, its sacrifice, then what `effects` (the
/// events right after `RegionCardPlayed`) changed. A card that touched nothing on the
/// board focuses on the clans it changed, or on the player who played it.
pub fn focus(
    player: PlayerId,
    target: &CardTarget,
    sacrifice: Option<u8>,
    effects: &[Event],
) -> Focus {
    let mut focus = Focus::default();
    match target {
        CardTarget::Province(p) => focus.province(p.0),
        CardTarget::Provinces(ps) => ps.iter().for_each(|p| focus.province(p.0)),
        CardTarget::Exchange { mine, theirs } => {
            focus.province(mine.0);
            focus.province(theirs.0);
        }
        CardTarget::Stack(s) => focus.stacks.push(stack_key(*s)),
        CardTarget::Player(p) => focus.seat(*p),
        CardTarget::None | CardTarget::Discards(_) => {}
    }
    if let Some(p) = sacrifice {
        focus.province(p);
    }
    for event in &effects[..effect_len(effects)] {
        add_effect(&mut focus, event);
    }
    if focus.provinces.is_empty() && focus.stacks.is_empty() && focus.seats.is_empty() {
        focus.seat(player);
    }
    focus
}

/// How many of `events` (starting right after a card play) are that card's effects.
pub fn effect_len(events: &[Event]) -> usize {
    events.iter().take_while(|e| is_card_effect(e)).count()
}

fn is_card_effect(event: &Event) -> bool {
    matches!(
        event,
        Event::SpecialPlaced { .. }
            | Event::SpecialSupplyExhausted { .. }
            | Event::ControlPlaced { .. }
            | Event::ControlRemoved { .. }
            | Event::ControlTokenRemoved { .. }
            | Event::ControlSupplyExhausted { .. }
            | Event::ControlExchanged { .. }
            | Event::StackDiscardedByCard { .. }
            | Event::StackPeeked { .. }
            | Event::ScoutsGained { .. }
            | Event::MysticGained { .. }
            | Event::HandLimitRaised { .. }
            | Event::TokensRecovered { .. }
            | Event::ObjectiveShown { .. }
            | Event::FirstPlayerChosen { .. }
    )
}

fn add_effect(focus: &mut Focus, event: &Event) {
    match event {
        Event::SpecialPlaced { province, .. }
        | Event::ControlPlaced { province, .. }
        | Event::ControlRemoved { province, .. }
        | Event::ControlTokenRemoved { province, .. } => focus.province(province.0),
        Event::ControlExchanged { mine, theirs, .. } => {
            focus.province(mine.0);
            focus.province(theirs.0);
        }
        Event::StackDiscardedByCard { stack, .. } | Event::StackPeeked { stack, .. } => {
            let key = stack_key(*stack);
            if !focus.stacks.contains(&key) {
                focus.stacks.push(key);
            }
        }
        Event::ScoutsGained { player, .. }
        | Event::MysticGained { player }
        | Event::HandLimitRaised { player, .. }
        | Event::TokensRecovered { player, .. }
        | Event::FirstPlayerChosen { player, .. } => focus.seat(*player),
        Event::ObjectiveShown { owner, .. } => focus.seat(*owner),
        _ => {}
    }
}

/// Adds each card play's `focus` to its record; `records` and `events` line up one
/// to one.
pub fn add_focus(records: &mut [Value], events: &[Event]) {
    for (i, event) in events.iter().enumerate() {
        let Event::RegionCardPlayed {
            player,
            target,
            sacrifice,
            ..
        } = event
        else {
            continue;
        };
        let focus = focus(*player, target, sacrifice.map(|p| p.0), &events[i + 1..]);
        if let Value::Object(map) = &mut records[i] {
            map.insert("focus".into(), focus.to_json());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockugan_core::{ProvinceIx, StackId};
    use mockugan_data::tokens::SpecialTokenKind;

    const ME: PlayerId = PlayerId(1);

    #[test]
    fn test_req_anim_08_province_cards_focus_their_target_and_effect() {
        let effects = [
            Event::SpecialPlaced {
                province: ProvinceIx(4),
                kind: SpecialTokenKind::Shrine,
            },
            Event::RoundStarted { round: 2 },
            Event::ControlPlaced {
                player: ME,
                province: ProvinceIx(9),
                face_up: true,
            },
        ];
        let f = focus(ME, &CardTarget::Province(ProvinceIx(4)), Some(7), &effects);
        assert_eq!(
            f.provinces,
            vec![4, 7],
            "the next round's events are not the card's"
        );
        assert!(f.seats.is_empty());
    }

    #[test]
    fn test_req_anim_08_untargeted_board_cards_focus_what_they_changed() {
        let effects = [
            Event::ControlRemoved {
                player: PlayerId(2),
                province: ProvinceIx(3),
            },
            Event::ControlTokenRemoved {
                player: PlayerId(0),
                province: ProvinceIx(5),
                face_up: true,
            },
        ];
        let f = focus(ME, &CardTarget::None, None, &effects);
        assert_eq!(f.provinces, vec![3, 5]);
    }

    #[test]
    fn test_req_anim_08_stack_and_exchange_cards_focus_tokens_and_both_provinces() {
        let stack = StackId(12);
        let f = focus(ME, &CardTarget::Stack(stack), None, &[]);
        assert_eq!(f.stacks, vec![stack_key(stack)]);
        let swap = CardTarget::Exchange {
            mine: ProvinceIx(1),
            theirs: ProvinceIx(2),
        };
        assert_eq!(focus(ME, &swap, None, &[]).provinces, vec![1, 2]);
    }

    #[test]
    fn test_req_anim_08_hand_cards_focus_the_clan() {
        let scouts = [Event::ScoutsGained {
            player: ME,
            count: 2,
        }];
        assert_eq!(focus(ME, &CardTarget::None, None, &scouts).seats, vec![1]);
        let peek = CardTarget::Player(PlayerId(3));
        assert_eq!(focus(ME, &peek, None, &[]).seats, vec![3]);
        assert_eq!(focus(ME, &CardTarget::None, None, &[]).seats, vec![1]);
    }
}
