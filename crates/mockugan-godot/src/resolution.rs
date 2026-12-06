//! Resolution as the UI plays it (REQ-ANIM-04..06). The engine reports a round's
//! resolution as one event list: all raids, then all diplomacy, then every battle, then
//! the control changes those battles caused. The UI shows it one province at a time,
//! so this module regroups that list into ordered *beats* (reveal, removals, one per
//! raided / pacified / fought-over province, defenses, clean-up, region cards) and
//! builds the summary window from them. It only regroups what the events say; it
//! decides nothing (REQ-ARC-05).

use crate::model::{Narrator, face_short, kind_name, stack_key};
use mockugan_core::{BattleForce, Event, PlayerId, PlayerView, ProvinceIx, StackId};
use serde_json::{Map, Value, json};

/// Where a batch's resolution starts and ends: from the reveal to the end of the round
/// (inclusive). `None` when the batch has no reveal.
pub fn window(events: &[Event]) -> Option<(usize, usize)> {
    let start = events
        .iter()
        .position(|e| matches!(e, Event::Revealed { .. }))?;
    let end = events[start..]
        .iter()
        .position(|e| matches!(e, Event::RoundEnded { .. }))
        .map_or(events.len() - 1, |offset| start + offset);
    Some((start, end))
}

/// The UI record for one resolution: `{kind: "resolution", round, beats, summary}`.
pub fn record(narrator: &mut Narrator, events: &[Event]) -> Value {
    let mut builder = Builder::default();
    let mut round = 0;
    for event in events {
        let mut entry = narrator.event_json(event);
        let text = entry["text"].as_str().unwrap_or_default().to_string();
        let index = builder.add(narrator, event, &mut entry);
        if let Event::RoundEnded { round: r } = event {
            round = *r;
        }
        builder.log(index, text);
    }
    let summary = summary(&builder.beats, round);
    let beats: Vec<Value> = builder.beats.into_iter().map(Beat::into_json).collect();
    json!({
        "kind": "resolution",
        "round": round,
        "beats": beats,
        "summary": summary,
    })
}

#[derive(Default)]
struct Beat {
    kind: &'static str,
    province: Option<ProvinceIx>,
    fields: Map<String, Value>,
    /// Stacks that act in this beat (raid / diplomacy tokens).
    actors: Vec<StackId>,
    removed: Vec<String>,
    /// Face-up control tokens a successful defense added here (Stone Patience: two).
    face_up_added: u32,
    from: Option<PlayerId>,
    to: Option<PlayerId>,
    log: Vec<String>,
}

impl Beat {
    fn new(kind: &'static str, province: Option<ProvinceIx>) -> Self {
        Self {
            kind,
            province,
            ..Self::default()
        }
    }

    fn into_json(self) -> Value {
        let mut map = self.fields;
        map.insert("kind".into(), json!(self.kind));
        if let Some(p) = self.province {
            map.insert("province".into(), json!(p.0));
        }
        map.insert("removed".into(), json!(self.removed));
        map.insert("face_up_added".into(), json!(self.face_up_added));
        map.insert("from".into(), json!(seat(self.from)));
        map.insert("to".into(), json!(seat(self.to)));
        map.insert("changed".into(), json!(self.from != self.to));
        map.insert("log".into(), json!(self.log));
        Value::Object(map)
    }
}

fn seat(player: Option<PlayerId>) -> i32 {
    player.map_or(-1, |p| i32::from(p.0))
}

#[derive(Default)]
struct Builder {
    beats: Vec<Beat>,
}

impl Builder {
    fn log(&mut self, index: Option<usize>, text: String) {
        if text.is_empty() {
            return;
        }
        let index = index.unwrap_or(self.beats.len().saturating_sub(1));
        if let Some(beat) = self.beats.get_mut(index) {
            beat.log.push(text);
        }
    }

    fn province_beat(&self, province: ProvinceIx) -> Option<usize> {
        self.beats
            .iter()
            .rposition(|b| b.province == Some(province))
    }

    /// The last beat when it is of `kind`, else a new one (removals, clean-up and
    /// region cards are shown together).
    fn last_of_kind(&mut self, kind: &'static str) -> usize {
        if self.beats.last().is_none_or(|b| b.kind != kind) {
            self.beats.push(Beat::new(kind, None));
        }
        self.beats.len() - 1
    }

    fn push(&mut self, beat: Beat) -> usize {
        self.beats.push(beat);
        self.beats.len() - 1
    }

    /// Files the event under a beat; returns the beat its log line belongs to.
    fn add(&mut self, narrator: &Narrator, event: &Event, entry: &mut Value) -> Option<usize> {
        match event {
            Event::Revealed { .. } => {
                let mut beat = Beat::new("reveal", None);
                beat.fields.insert("stacks".into(), entry["stacks"].take());
                Some(self.push(beat))
            }
            Event::BluffReturned { stack, .. }
            | Event::StackIllegal { stack, .. }
            | Event::RaidFizzled { stack } => {
                let index = self.last_of_kind("remove");
                self.beats[index].removed.push(stack_key(*stack));
                Some(index)
            }
            Event::BlessingsIllegal { .. } => Some(self.last_of_kind("remove")),
            Event::RaidTriggered { stack, province } => {
                Some(self.open_province("raid", *province, *stack, narrator))
            }
            Event::DiplomacyResolved { stack, province } => {
                Some(self.open_province("peace", *province, *stack, narrator))
            }
            Event::StacksDiscarded { stacks } => Some(self.discard(stacks, narrator)),
            Event::BattleResolved {
                province,
                attackers,
                defender,
                defense,
                winner,
                forces,
            } => {
                let mut beat = Beat::new("battle", Some(*province));
                beat.from = *defender;
                beat.to = *defender;
                beat.fields
                    .insert("title".into(), json!(narrator.province(*province)));
                beat.fields.insert(
                    "sides".into(),
                    sides(narrator, attackers, *defender, *defense, forces),
                );
                beat.fields.insert("winner".into(), json!(seat(*winner)));
                beat.fields
                    .insert("defender".into(), json!(seat(*defender)));
                Some(self.push(beat))
            }
            Event::ControlRemoved { player, province } => {
                let index = self.province_beat(*province)?;
                let beat = &mut self.beats[index];
                if beat.from.is_none() && beat.kind != "battle" {
                    beat.from = Some(*player);
                }
                beat.to = None;
                Some(index)
            }
            Event::ControlPlaced {
                player,
                province,
                face_up,
            } => {
                let index = self.province_beat(*province)?;
                let beat = &mut self.beats[index];
                beat.to = Some(*player);
                if *face_up {
                    beat.face_up_added += 1;
                }
                Some(index)
            }
            Event::SuccessfulDefense { player, province } => {
                if let Some(index) = self.province_beat(*province) {
                    return Some(index);
                }
                let mut beat = Beat::new("defense", Some(*province));
                beat.from = Some(*player);
                beat.to = Some(*player);
                beat.fields
                    .insert("title".into(), json!(narrator.province(*province)));
                beat.fields.insert("seat".into(), json!(player.0));
                Some(self.push(beat))
            }
            Event::SpecialPlaced { province, .. } | Event::ControlTokenRemoved { province, .. } => {
                self.province_beat(*province)
            }
            Event::RegionCardClaimed { .. }
            | Event::RegionCardPassedOn { .. }
            | Event::RegionCardReturned { .. } => Some(self.last_of_kind("cards")),
            Event::RoundEnded { .. } => Some(self.last_of_kind("end")),
            _ => None,
        }
    }

    /// A raid or diplomacy beat for a province; a second raid on the same province
    /// joins the first.
    fn open_province(
        &mut self,
        kind: &'static str,
        province: ProvinceIx,
        stack: StackId,
        narrator: &Narrator,
    ) -> usize {
        let owner = narrator.stack_owner(stack);
        let existing = self
            .beats
            .iter()
            .position(|b| b.kind == kind && b.province == Some(province));
        let index = existing.unwrap_or_else(|| {
            let mut beat = Beat::new(kind, Some(province));
            beat.fields
                .insert("title".into(), json!(narrator.province(province)));
            beat.fields.insert("seats".into(), json!([]));
            self.push(beat)
        });
        let beat = &mut self.beats[index];
        beat.actors.push(stack);
        push_seat(&mut beat.fields, owner);
        beat.fields.insert(
            "stacks".into(),
            json!(
                beat.actors
                    .iter()
                    .map(|s| stack_key(*s))
                    .collect::<Vec<_>>()
            ),
        );
        index
    }

    /// Discards after a raid or diplomacy go to its beat (they include its own token);
    /// the end-of-round clean-up gets a beat of its own.
    ///
    /// A raid or peace beat also lists the other tokens it cancelled, with owner and
    /// face (`cancelled`), for the summary.
    fn discard(&mut self, stacks: &[StackId], narrator: &Narrator) -> usize {
        let keys: Vec<String> = stacks.iter().map(|s| stack_key(*s)).collect();
        let index = self
            .beats
            .iter()
            .rposition(|b| b.actors.iter().any(|a| stacks.contains(a)))
            .unwrap_or_else(|| self.last_of_kind("discard"));
        let beat = &mut self.beats[index];
        beat.removed.extend(keys);
        if beat.kind == "raid" || beat.kind == "peace" {
            let cancelled: Vec<Value> = stacks
                .iter()
                .filter(|s| !beat.actors.contains(s))
                .map(|s| {
                    let face = narrator.stack_face(*s);
                    json!({
                        "seat": seat(narrator.stack_owner(*s)),
                        "face": face.map(face_short).unwrap_or_default(),
                        "kind": face.map(|f| kind_name(f.kind)).unwrap_or_default(),
                    })
                })
                .collect();
            if let Some(Value::Array(list)) = beat.fields.get_mut("cancelled") {
                list.extend(cancelled);
            } else {
                beat.fields
                    .insert("cancelled".into(), Value::Array(cancelled));
            }
        }
        index
    }
}

fn push_seat(fields: &mut Map<String, Value>, owner: Option<PlayerId>) {
    if let Some(Value::Array(seats)) = fields.get_mut("seats") {
        let value = json!(seat(owner));
        if !seats.contains(&value) {
            seats.push(value);
        }
    }
}

/// One side per attacking clan (in seat order) and the defense last, each with its
/// stacks and their strengths.
fn sides(
    narrator: &Narrator,
    attackers: &[(PlayerId, u32)],
    defender: Option<PlayerId>,
    defense: u32,
    forces: &[BattleForce],
) -> Value {
    let stacks_of = |owner: Option<PlayerId>, attacking: bool| -> Vec<Value> {
        forces
            .iter()
            .filter(|f| f.attacking == attacking && (!attacking || Some(f.owner) == owner))
            .map(|f| {
                let face = narrator.stack_face(f.stack);
                json!({
                    "key": stack_key(f.stack),
                    "seat": f.owner.0,
                    "strength": f.strength,
                    "face": face.map(face_short).unwrap_or_default(),
                    "kind": face.map(|f| kind_name(f.kind)).unwrap_or_default(),
                })
            })
            .collect()
    };
    let mut sides: Vec<Value> = attackers
        .iter()
        .map(|(player, total)| {
            json!({
                "seat": player.0,
                "name": narrator.player(*player),
                "role": "attack",
                "total": total,
                "stacks": stacks_of(Some(*player), true),
            })
        })
        .collect();
    let defenders = stacks_of(defender, false);
    let from_tokens: u64 = defenders
        .iter()
        .map(|s| s["strength"].as_u64().unwrap_or(0))
        .sum();
    sides.push(json!({
        "seat": seat(defender),
        "name": defender.map_or_else(|| "Defense".into(), |d| narrator.player(d)),
        "role": "defend",
        "total": defense,
        "base": u64::from(defense).saturating_sub(from_tokens),
        "stacks": defenders,
    }));
    Value::Array(sides)
}

/// REQ-ANIM-06: the round in resolution order. `raids` and `peace` first, then
/// `claims` (provinces nobody held that an attacker took), then `battles`: one row per
/// fought-over or defended province held by someone, plus failed attacks on unheld
/// provinces. `changes` lists every change of owner.
fn summary(beats: &[Beat], round: u8) -> Value {
    let field = |beat: &Beat, key: &str| beat.fields.get(key).cloned().unwrap_or(Value::Null);
    let province = |beat: &Beat| beat.province.map_or(-1, |p| i64::from(p.0));
    let mut raids = Vec::new();
    let mut peace = Vec::new();
    let mut claims = Vec::new();
    let mut battles = Vec::new();
    let mut changes = Vec::new();
    for beat in beats {
        let base = json!({ "province": province(beat), "title": field(beat, "title") });
        let with = |extra: Value| {
            let mut map = base.as_object().cloned().unwrap_or_default();
            if let Value::Object(more) = extra {
                map.extend(more);
            }
            Value::Object(map)
        };
        match beat.kind {
            "raid" => raids.push(with(json!({
                "seats": field(beat, "seats"),
                "from": seat(beat.from),
                "cancelled": cancelled(beat),
            }))),
            "peace" => peace.push(with(json!({
                "seats": field(beat, "seats"),
                "cancelled": cancelled(beat),
            }))),
            "battle" => {
                let sides = field(beat, "sides");
                let all = sides.as_array().cloned().unwrap_or_default();
                let attackers: Vec<Value> = all
                    .iter()
                    .filter(|s| s["role"] == "attack")
                    .cloned()
                    .collect();
                let defense = all.iter().find(|s| s["role"] == "defend").cloned();
                if beat.from.is_none() && beat.to.is_some() {
                    claims.push(with(json!({
                        "to": seat(beat.to),
                        "attackers": attackers,
                        "defense": defense,
                    })));
                } else {
                    battles.push(with(json!({
                        "defender": seat(beat.from),
                        "defense": defense,
                        "attackers": attackers,
                        "winner": field(beat, "winner"),
                        "to": seat(beat.to),
                        "result": battle_result(beat),
                        "face_up_added": beat.face_up_added,
                    })));
                }
            }
            "defense" => battles.push(with(json!({
                "defender": seat(beat.from),
                "defense": Value::Null,
                "attackers": [],
                "winner": -1,
                "to": seat(beat.to),
                "result": "held",
                "face_up_added": beat.face_up_added,
            }))),
            _ => continue,
        }
        if beat.from != beat.to {
            changes.push(with(json!({
                "from": seat(beat.from),
                "to": seat(beat.to),
                "cause": beat.kind,
            })));
        }
    }
    json!({
        "round": round,
        "raids": raids,
        "peace": peace,
        "claims": claims,
        "battles": battles,
        "changes": changes,
    })
}

/// The other tokens a raid or peace discarded (REQ-ANIM-06).
fn cancelled(beat: &Beat) -> Value {
    beat.fields
        .get("cancelled")
        .cloned()
        .unwrap_or_else(|| json!([]))
}

/// "taken", "defended" (the holder kept it), or "not_taken" (an unheld province stood).
fn battle_result(beat: &Beat) -> &'static str {
    match (beat.from, beat.to) {
        (from, Some(to)) if from != Some(to) => "taken",
        (Some(_), Some(_)) => "defended",
        _ => "not_taken",
    }
}

/// The leaderboard as the summary compares it: `[{seat, honor, provinces, regions}]`
/// in leaderboard order (REQ-LB-01).
pub fn standings(view: &PlayerView) -> Value {
    let rows: Vec<Value> = view
        .leaderboard()
        .iter()
        .filter_map(|id| view.players.get(id.index()))
        .map(|p| {
            json!({
                "seat": p.id.0,
                "honor": p.visible_honor,
                "provinces": p.provinces,
                "regions": p.regions,
            })
        })
        .collect();
    Value::Array(rows)
}

/// Puts the standings before and after a resolution into its summary.
pub fn add_standings(record: &mut Value, before: &Value, after: &Value) {
    if let Some(summary) = record.get_mut("summary").and_then(Value::as_object_mut) {
        summary.insert("standings_before".into(), before.clone());
        summary.insert("standings".into(), after.clone());
    }
}

#[cfg(test)]
mod tests {
    use crate::api::Game;
    use serde_json::Value;

    const SETUP: &str = r#"{"seats":[{"clan":"Tiger","level":""},{"clan":"","level":"Medium"},{"clan":"","level":"Medium"},{"clan":"","level":"Medium"},{"clan":"","level":"Medium"}],"seed":"","fallback_seed":7}"#;

    /// Plays a 5-player game with the human taking the first choice each time, and
    /// returns every resolution record the UI received.
    fn resolutions() -> Vec<Value> {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        let mut found = Vec::new();
        for _ in 0..8_000 {
            let snapshot = game.snapshot();
            let result = match snapshot["actor"].as_str() {
                Some("human") => {
                    let first = snapshot["choices"]["objectives"][0]["action"]
                        .as_i64()
                        .or_else(|| snapshot["choices"]["provinces"][0]["action"].as_i64())
                        .or_else(|| snapshot["choices"]["pass"].as_i64().filter(|i| *i >= 0))
                        .unwrap_or(0);
                    game.act(first)
                }
                Some("bot") => game.step(),
                _ => break,
            };
            for record in result["events"].as_array().into_iter().flatten() {
                assert_ne!(
                    record["kind"], "revealed",
                    "reveals come inside a resolution"
                );
                if record["kind"] == "resolution" {
                    found.push(record.clone());
                }
            }
        }
        found
    }

    #[test]
    fn test_req_anim_04_resolution_plays_one_province_per_beat() {
        let all = resolutions();
        assert_eq!(all.len(), 5, "one resolution per round");
        let mut battles = 0;
        for resolution in &all {
            let beats = resolution["beats"].as_array().cloned().unwrap_or_default();
            assert_eq!(beats[0]["kind"], "reveal");
            let mut seen: Vec<i64> = Vec::new();
            for beat in &beats {
                let kind = beat["kind"].as_str().unwrap_or_default();
                if let Some(p) = beat["province"].as_i64()
                    && kind != "defense"
                {
                    assert!(!seen.contains(&p), "province {p} has one beat");
                    seen.push(p);
                }
                if kind == "battle" {
                    battles += 1;
                    let sides = beat["sides"].as_array().cloned().unwrap_or_default();
                    for side in &sides {
                        let tokens: u64 = side["stacks"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|s| s["strength"].as_u64().unwrap_or(0))
                            .sum();
                        let base = side["base"].as_u64().unwrap_or(0);
                        assert_eq!(side["total"].as_u64(), Some(tokens + base), "{side}");
                    }
                    let winner = beat["winner"].as_i64().unwrap_or(-1);
                    if winner >= 0 {
                        assert_eq!(beat["to"].as_i64(), Some(winner));
                    }
                }
                assert!(beat["log"].as_array().is_some());
            }
        }
        assert!(battles > 0, "a 5-player game has battles");
    }

    #[test]
    fn test_req_anim_06_summary_lists_battles_raids_peace_and_changes() {
        let all = resolutions();
        let mut changes = 0;
        for resolution in &all {
            let summary = &resolution["summary"];
            let beats = resolution["beats"].as_array().cloned().unwrap_or_default();
            let count = |kind: &str| beats.iter().filter(|b| b["kind"] == kind).count();
            let rows = summary["battles"].as_array().map_or(0, Vec::len)
                + summary["claims"].as_array().map_or(0, Vec::len);
            assert_eq!(rows, count("battle") + count("defense"));
            assert_eq!(
                summary["raids"].as_array().map(Vec::len),
                Some(count("raid"))
            );
            assert_eq!(
                summary["peace"].as_array().map(Vec::len),
                Some(count("peace"))
            );
            let changed = beats.iter().filter(|b| b["changed"] == true).count();
            assert_eq!(summary["changes"].as_array().map(Vec::len), Some(changed));
            changes += changed;
            for change in summary["changes"].as_array().into_iter().flatten() {
                assert_ne!(change["from"], change["to"]);
                assert!(change["title"].is_string());
            }
            assert_eq!(summary["round"], resolution["round"]);
            for line in summary["raids"].as_array().into_iter().flatten() {
                assert!(line["cancelled"].is_array(), "{line}");
            }
            for claim in summary["claims"].as_array().into_iter().flatten() {
                assert!(claim["to"].as_i64().is_some_and(|to| to >= 0));
            }
            for row in summary["battles"].as_array().into_iter().flatten() {
                let result = row["result"].as_str().unwrap_or_default();
                assert!(["taken", "defended", "held", "not_taken"].contains(&result));
                assert!(row["face_up_added"].is_u64(), "{row}");
            }
            let before = summary["standings_before"].as_array().map_or(0, Vec::len);
            assert_eq!(summary["standings"].as_array().map(Vec::len), Some(5));
            assert!(before == 5, "standings before the round are known");
        }
        assert!(changes > 0, "some province changed hands");
    }

    #[test]
    fn test_req_anim_06_resumed_game_has_every_round_summary() {
        let mut game = Game::start(SETUP).unwrap_or_else(|e| unreachable!("{e}"));
        let mut last_round = 0;
        for _ in 0..3_000 {
            let snapshot = game.snapshot();
            let result = match snapshot["actor"].as_str() {
                Some("human") => {
                    let first = snapshot["choices"]["objectives"][0]["action"]
                        .as_i64()
                        .or_else(|| snapshot["choices"]["provinces"][0]["action"].as_i64())
                        .or_else(|| snapshot["choices"]["pass"].as_i64().filter(|i| *i >= 0))
                        .unwrap_or(0);
                    game.act(first)
                }
                Some("bot") => game.step(),
                _ => break,
            };
            if let Some(r) = result["events"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["kind"] == "resolution")
            {
                last_round = r["round"].as_u64().unwrap_or(0);
                break;
            }
        }
        assert_eq!(last_round, 1);
        let save = game.save_json().to_string();
        let (_, snapshot) = Game::load(&save).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(snapshot["summaries"][0]["round"], 1);
        assert_eq!(
            snapshot["summaries"][0]["standings"]
                .as_array()
                .map(Vec::len),
            Some(5)
        );
        assert_eq!(
            snapshot["summaries"][0]["standings_before"]
                .as_array()
                .map(Vec::len),
            Some(5)
        );
    }
}
