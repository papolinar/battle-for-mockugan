//! Dev mode data for the UI (REQ-DEV-03): the reveal-all overlay, bot intents and the
//! board editor's option lists. Only built for a dev game; the hidden parts come from
//! the session's full state and never pass through a bot's `PlayerView`.

use crate::geometry::spot_key;
use crate::model::{Narrator, face_long, face_short, kind_name, special_name, stack_key};
use crate::session::Session;
use mockugan_core::state::RegionCardSlot;
use mockugan_core::{DevReveal, RegionIx, Rules};
use mockugan_data::tokens::SpecialTokenKind;
use serde_json::{Value, json};

/// Everything the dev panel shows. `{"dev_game": false}` outside a dev game.
pub fn overlay_json(session: &Session, narrator: &Narrator, rules: &Rules) -> Value {
    let Some(reveal) = session.dev_reveal() else {
        return json!({ "dev_game": false });
    };
    let (scouts, mystics) = session.dev_unlimited();
    json!({
        "dev_game": true,
        "unlimited": { "scouts": scouts, "mystics": mystics },
        "reveal": reveal_json(&reveal, narrator, rules),
        "intents": intents_json(session, narrator),
        "regions": regions_json(session, narrator, rules),
        "specials": SpecialTokenKind::ALL.iter().map(|k| json!({
            "id": serde_json::to_value(k).unwrap_or_default(),
            "name": special_name(*k),
        })).collect::<Vec<_>>(),
    })
}

fn reveal_json(reveal: &DevReveal, narrator: &Narrator, rules: &Rules) -> Value {
    let players: Vec<Value> = reveal
        .players
        .iter()
        .map(|p| {
            json!({
                "seat": p.player.0,
                "name": narrator.player(p.player),
                "clan": p.clan.to_string(),
                "hand": p.hand.iter().map(|(t, f)| json!({
                    "token": t.0, "face": face_short(*f), "face_long": face_long(*f),
                    "kind": kind_name(f.kind),
                })).collect::<Vec<_>>(),
                "pool": p.pool.iter().map(|f| face_short(*f)).collect::<Vec<_>>(),
                "objective": p.objective.as_ref().map(|o| narrator.objective(o)).unwrap_or_default(),
                "objective_options": p.objective_options.iter().map(|o| narrator.objective(o)).collect::<Vec<_>>(),
                "held_cards": p.held_cards.iter().map(|c| narrator.card(c)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let stacks: Vec<Value> = reveal
        .stacks
        .iter()
        .map(|s| {
            json!({
                "key": stack_key(s.stack),
                "stack": s.stack.0,
                "owner": s.owner.0,
                "spot": spot_key(s.spot),
                "where": narrator.spot(s.spot),
                "face": face_short(s.base),
                "face_long": face_long(s.base),
                "kind": kind_name(s.base.kind),
                "blessings": s.blessings.iter().map(|b| face_short(*b)).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "players": players,
        "stacks": stacks,
        "initiative_deck": reveal.initiative_deck.iter().map(|c| narrator.initiative(c)).collect::<Vec<_>>(),
        "unclaimed": reveal.unclaimed_cards.iter().map(|(r, c)| json!({
            "region": rules.region(*r).map(|x| x.name.clone()).unwrap_or_default(),
            "card": narrator.card(c),
        })).collect::<Vec<_>>(),
    })
}

fn intents_json(session: &Session, narrator: &Narrator) -> Value {
    let state_hand = |player| view_hand(session, player);
    let intents: Vec<Value> = session
        .bot_intents()
        .into_iter()
        .map(|(player, level, intent, on_turn)| {
            let hand = state_hand(player);
            json!({
                "seat": player.0,
                "name": narrator.player(player),
                "level": level.to_string(),
                "on_turn": on_turn,
                "chosen": intent.chosen.as_ref().map(|a| narrator.action_text(a, &hand)).unwrap_or_default(),
                "candidates": intent.candidates.iter().map(|c| json!({
                    "text": narrator.action_text(&c.action, &hand),
                    "score": (c.score * 100.0).round() / 100.0,
                    "why": c.why,
                })).collect::<Vec<_>>(),
                "notes": intent.notes,
            })
        })
        .collect();
    json!(intents)
}

/// A bot's hand faces, so its candidate moves can name their tokens.
fn view_hand(
    session: &Session,
    player: mockugan_core::PlayerId,
) -> Vec<(mockugan_core::TokenId, mockugan_data::tokens::TokenFace)> {
    session
        .dev_reveal()
        .and_then(|r| r.players.into_iter().find(|p| p.player == player))
        .map(|p| p.hand)
        .unwrap_or_default()
}

fn regions_json(session: &Session, narrator: &Narrator, rules: &Rules) -> Value {
    let slots = session.region_slots();
    let regions: Vec<Value> = rules
        .regions()
        .iter()
        .enumerate()
        .filter_map(|(i, region)| {
            let ix = RegionIx(u8::try_from(i).ok()?);
            let (state, card, holder) = match slots.get(i)? {
                RegionCardSlot::Empty => ("empty", None, -1),
                RegionCardSlot::AtRegion(card) => ("region", Some(card), -1),
                RegionCardSlot::Held { card, by } => ("held", Some(card), i32::from(by.0)),
                RegionCardSlot::Played(card) => ("played", Some(card), -1),
            };
            Some(json!({
                "index": ix.0,
                "name": region.name,
                "card": card.map(|c| narrator.card(c)).unwrap_or_default(),
                "state": state,
                "holder": holder,
            }))
        })
        .collect();
    json!(regions)
}

/// Fills hidden stack faces into a snapshot's view for the reveal-all overlay. Marked
/// `dev_revealed` so the board can tell them from real peeks.
pub fn reveal_on_board(snapshot: &mut Value, session: &Session) {
    let Some(reveal) = session.dev_reveal() else {
        return;
    };
    let Some(stacks) = snapshot["view"]["stacks"].as_array_mut() else {
        return;
    };
    for stack in stacks {
        let known = stack["face"].as_str().is_some_and(|f| !f.is_empty())
            || stack["peeked"].as_str().is_some_and(|f| !f.is_empty());
        if known {
            continue;
        }
        let key = stack["key"].as_str().unwrap_or_default().to_string();
        if let Some(hidden) = reveal.stacks.iter().find(|s| stack_key(s.stack) == key)
            && let Value::Object(map) = stack
        {
            map.insert("peeked".into(), json!(face_short(hidden.base)));
            map.insert("peeked_kind".into(), json!(kind_name(hidden.base.kind)));
            map.insert("dev_revealed".into(), json!(true));
        }
    }
}
