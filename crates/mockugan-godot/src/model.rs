//! Turns the human's [`PlayerView`], legal actions and events into plain JSON for
//! GDScript: names instead of ids, display strings, spot keys, and an index per legal
//! action. GDScript draws this and sends back action indices; it never sees a
//! `GameState` (REQ-ARC-04) and holds no rules (REQ-ARC-05).

use crate::codex::{card_page, clan_page, objective_page, province_page, region_page};
use crate::geometry::{BoardGeometry, spot_key};
use crate::session::Session;
use crate::texts;
use mockugan_core::view::{RegionCardView, StackView};
use mockugan_core::{
    AbilityUse, Action, CardDiscardSource, CardTarget, DevAction, Event, GameResult, IllegalReason,
    Phase, PlayedCard, PlayerId, PlayerView, ProvinceIx, RaidSupport, RegionIx, Rules, ScoreLine,
    Spot, StackId,
};
use mockugan_data::cards::PlayTiming;
use mockugan_data::clans::AbilityId;
use mockugan_data::ids::{Clan, InitiativeCardId, ObjectiveId, RegionCardId};
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub fn stack_key(stack: StackId) -> String {
    format!("k{}", stack.0)
}

fn province_key(province: ProvinceIx) -> String {
    format!("p{}", province.0)
}

/// "A3", "N1", "+2", "D", "R", "B": the label on a token disc.
fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

pub fn face_short(face: TokenFace) -> String {
    match face.kind {
        CombatTokenKind::Army => format!("A{}", face.strength),
        CombatTokenKind::Navy => format!("N{}", face.strength),
        CombatTokenKind::Shinobi => format!("S{}", face.strength),
        CombatTokenKind::Blessing => format!("+{}", face.strength),
        CombatTokenKind::Diplomacy => "D".into(),
        CombatTokenKind::Raid => "R".into(),
        CombatTokenKind::Bluff => "B".into(),
    }
}

/// "Army 3", "Blessing +1", "Raid".
pub fn face_long(face: TokenFace) -> String {
    match face.kind {
        CombatTokenKind::Army => format!("Army {}", face.strength),
        CombatTokenKind::Navy => format!("Navy {}", face.strength),
        CombatTokenKind::Shinobi => format!("Shinobi {}", face.strength),
        CombatTokenKind::Blessing => format!("Blessing +{}", face.strength),
        CombatTokenKind::Diplomacy => "Diplomacy".into(),
        CombatTokenKind::Raid => "Raid".into(),
        CombatTokenKind::Bluff => "Bluff".into(),
    }
}

pub(crate) fn kind_name(kind: CombatTokenKind) -> &'static str {
    texts::kind_id(kind)
}

/// Hand-token tooltip (REQ-UX-06): type, strength, where it goes, what it does.
pub fn face_tip(face: TokenFace) -> String {
    let strength = if face.kind.has_strength() {
        format!(" (strength {})", face.strength)
    } else {
        String::new()
    };
    format!(
        "{}{strength}\nWhere: {}\nDoes: {}",
        texts::kind_title(face.kind),
        texts::token_where(face.kind),
        texts::token_does(face.kind)
    )
}

pub fn special_name(kind: SpecialTokenKind) -> &'static str {
    match kind {
        SpecialTokenKind::Peace => "Peace",
        SpecialTokenKind::ScorchedEarth => "Scorched earth",
        SpecialTokenKind::HonorBonus => "Honor bonus",
        SpecialTokenKind::DefenseBonus => "Defense bonus",
        SpecialTokenKind::Shrine => "Shrine",
        SpecialTokenKind::Harbor => "Harbor",
        SpecialTokenKind::Battlefield => "Battlefield",
    }
}

/// Why a special token opens or closes a placement spot (REQ-GLOW-02).
fn special_spot_text(spot: &mockugan_core::SpecialSpot, narrator: &Narrator) -> String {
    let at = narrator.province(spot.province);
    let name = special_name(spot.special);
    match (spot.special, spot.opens) {
        (SpecialTokenKind::Shrine, false) => format!(
            "{name} in {at}: only the clan controlling it may place tokens in it or on its borders."
        ),
        (SpecialTokenKind::Peace | SpecialTokenKind::ScorchedEarth, false) => {
            format!("{name} in {at}: no tokens may be placed in it or on its borders.")
        }
        (SpecialTokenKind::Harbor, true) => {
            format!("{name} in {at}: it counts as coastal, so navies may sail to it.")
        }
        (_, true) => format!("{name} in {at} opens this spot."),
        (_, false) => format!("{name} in {at} closes this spot."),
    }
}

/// Names and per-stack memory for describing events. Stacks are remembered from the
/// view and from events, so a discarded stack can still be named in the log.
pub struct Narrator {
    rules: &'static Rules,
    human: PlayerId,
    clans: Vec<Clan>,
    stack_spots: BTreeMap<StackId, (PlayerId, Spot)>,
    stack_faces: BTreeMap<StackId, TokenFace>,
}

impl Narrator {
    pub fn new(rules: &'static Rules, view: &PlayerView) -> Self {
        let mut narrator = Self {
            rules,
            human: view.me,
            clans: view.players.iter().map(|p| p.clan).collect(),
            stack_spots: BTreeMap::new(),
            stack_faces: BTreeMap::new(),
        };
        narrator.remember(view);
        narrator
    }

    /// Records the stacks visible in `view`.
    pub fn remember(&mut self, view: &PlayerView) {
        for stack in &view.stacks {
            self.stack_spots.insert(stack.id, (stack.owner, stack.spot));
            if let Some(face) = stack.base.map(|(_, f)| f).or(stack.peeked) {
                self.stack_faces.insert(stack.id, face);
            }
        }
    }

    fn clan_name(&self, player: PlayerId) -> String {
        self.clans
            .get(player.index())
            .map_or_else(|| player.to_string(), |c| c.to_string())
    }

    /// The clan name, with "(You)" for the human: "Tiger (You)".
    pub fn player(&self, player: PlayerId) -> String {
        if player == self.human {
            format!("{} (You)", self.clan_name(player))
        } else {
            self.clan_name(player)
        }
    }

    fn possessive(&self, player: PlayerId) -> String {
        format!("{}'s", self.player(player))
    }

    pub fn province(&self, province: ProvinceIx) -> String {
        self.rules
            .province(province)
            .map_or_else(|| format!("province {}", province.0), |p| p.name.clone())
    }

    fn region(&self, region: RegionIx) -> String {
        self.rules
            .region(region)
            .map_or_else(|| format!("region {}", region.0), |r| r.name.clone())
    }

    pub fn spot(&self, spot: Spot) -> String {
        match spot {
            Spot::Province(p) => format!("in {}", self.province(p)),
            Spot::Border { from, to } => {
                format!("from {} into {}", self.province(from), self.province(to))
            }
            Spot::Sea(p) => format!("at sea off {}", self.province(p)),
        }
    }

    fn stack(&self, stack: StackId) -> String {
        match self.stack_spots.get(&stack) {
            Some((owner, spot)) => {
                format!("{} token {}", self.possessive(*owner), self.spot(*spot))
            }
            None => format!("token #{}", stack.0),
        }
    }

    pub(crate) fn stack_owner(&self, stack: StackId) -> Option<PlayerId> {
        self.stack_spots.get(&stack).map(|(owner, _)| *owner)
    }

    fn stack_province(&self, stack: StackId) -> Option<ProvinceIx> {
        self.stack_spots.get(&stack).map(|(_, spot)| match spot {
            Spot::Province(p) | Spot::Sea(p) => *p,
            Spot::Border { to, .. } => *to,
        })
    }

    /// The face of a stack once it was revealed or seen by the human.
    pub(crate) fn stack_face(&self, stack: StackId) -> Option<TokenFace> {
        self.stack_faces.get(&stack).copied()
    }

    pub fn card(&self, card: &RegionCardId) -> String {
        self.rules
            .region_card(card)
            .map_or_else(|| card.as_str().to_string(), |c| c.name.clone())
    }

    pub fn objective(&self, objective: &ObjectiveId) -> String {
        self.rules
            .objective(objective)
            .map_or_else(|| objective.as_str().to_string(), |o| o.name.clone())
    }

    pub fn initiative(&self, card: &InitiativeCardId) -> String {
        self.rules
            .data
            .cards
            .initiative
            .iter()
            .find(|c| &c.id == card)
            .map_or_else(|| card.as_str().to_string(), |c| c.name.clone())
    }

    fn ability(&self, ability: AbilityId) -> String {
        self.rules
            .data
            .clans
            .iter()
            .find(|c| c.ability == ability)
            .map_or_else(|| format!("{ability:?}"), |c| c.ability_name.clone())
    }

    fn faces(faces: &[TokenFace]) -> String {
        faces
            .iter()
            .map(|f| face_long(*f))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Plain words for a card target (option labels and the log).
    pub fn target(&self, target: &CardTarget) -> String {
        match target {
            CardTarget::None => String::new(),
            CardTarget::Province(p) => self.province(*p),
            CardTarget::Provinces(ps) => ps
                .iter()
                .map(|p| self.province(*p))
                .collect::<Vec<_>>()
                .join(" + "),
            CardTarget::Exchange { mine, theirs } => {
                format!("{} for {}", self.province(*mine), self.province(*theirs))
            }
            CardTarget::Player(p) => format!("{} objective", self.possessive(*p)),
            CardTarget::Discards(tokens) => format!("{} discarded token(s)", tokens.len()),
            CardTarget::Stack(s) => self.stack(*s),
        }
    }

    /// Updates stack memory from an event, then describes it as one log line.
    pub fn describe(&mut self, event: &Event) -> String {
        self.track(event);
        let p = |player: &PlayerId| self.player(*player);
        match event {
            Event::ObjectiveChosen { player, objective } => match objective {
                Some(o) => format!("{} chose the objective {}", p(player), self.objective(o)),
                None => format!("{} chose a secret objective", p(player)),
            },
            Event::FirstPlayerChosen { player, card } => match card {
                Some(card) => format!("{}: {} is first player", self.initiative(card), p(player)),
                None => format!("{} is first player", p(player)),
            },
            Event::ControlPlaced {
                player,
                province,
                face_up,
            } => format!(
                "{} placed a {} control token in {}",
                p(player),
                if *face_up { "face-up" } else { "face-down" },
                self.province(*province)
            ),
            Event::ControlRemoved { player, province } => {
                format!("{} lost {}", p(player), self.province(*province))
            }
            Event::ControlSupplyExhausted { player } => {
                format!("{} has no control tokens left to place", p(player))
            }
            Event::RoundStarted { round } => format!("Round {round} begins"),
            Event::InitiativeRevealed { card, first_player } => format!(
                "Initiative card {}: {} is first player",
                self.initiative(card),
                p(first_player)
            ),
            Event::BecameRonin { player } => format!("{} is ronin this round", p(player)),
            Event::TokensDrawn {
                player,
                count,
                tokens,
            } => {
                if tokens.is_empty() {
                    format!("{} drew {count} token(s)", p(player))
                } else {
                    let faces: Vec<TokenFace> = tokens.iter().map(|(_, f)| *f).collect();
                    format!("{} drew {}", p(player), Self::faces(&faces))
                }
            }
            Event::RegionCardPassed { player } => format!("{} passed", p(player)),
            Event::PlacementStarted { first } => {
                format!("Placement: {} goes first", p(first))
            }
            Event::TokenPlaced {
                player,
                spot,
                token,
                ..
            } => match token {
                Some((_, face)) => format!(
                    "{} placed {} {}",
                    p(player),
                    face_long(*face),
                    self.spot(*spot)
                ),
                None => format!("{} placed a token {}", p(player), self.spot(*spot)),
            },
            Event::BlessingPlaced {
                player,
                stack,
                face,
                ..
            } => format!(
                "{} placed {} on {}",
                p(player),
                face_long(*face),
                self.stack(*stack)
            ),
            Event::PlacementBlocked { player } => {
                format!("{} has nowhere left to place this round", p(player))
            }
            Event::Revealed { .. } => "All tokens are revealed".into(),
            Event::BluffReturned { stack, player } => {
                format!(
                    "{} bluff {} goes back to hand",
                    self.possessive(*player),
                    self.stack_spot_words(*stack)
                )
            }
            Event::StackIllegal { stack, reason } => format!(
                "{} is illegal ({}) and discarded",
                self.stack_with_face(*stack),
                reason_words(*reason)
            ),
            Event::BlessingsIllegal { stack } => {
                format!("Blessings on {} are discarded (ronin)", self.stack(*stack))
            }
            Event::RaidTriggered { stack, province } => format!(
                "{} raid scorches {}",
                self.stack_owner(*stack)
                    .map_or_else(|| "A".into(), |o| self.possessive(o)),
                self.province(*province)
            ),
            Event::RaidFizzled { stack } => {
                format!("{} fizzles", self.stack_with_face(*stack))
            }
            Event::DiplomacyResolved { stack, province } => format!(
                "{} diplomacy brings peace to {}",
                self.stack_owner(*stack)
                    .map_or_else(|| "A".into(), |o| self.possessive(o)),
                self.province(*province)
            ),
            Event::StacksDiscarded { stacks } => {
                format!("{} token(s) discarded", stacks.len())
            }
            Event::SpecialPlaced { province, kind } => {
                format!(
                    "{} placed in {}",
                    special_name(*kind),
                    self.province(*province)
                )
            }
            Event::SpecialSupplyExhausted { kind } => {
                format!("No {} tokens left in the supply", special_name(*kind))
            }
            Event::BattleResolved { province, .. } => {
                format!(
                    "Battle at {}: {}",
                    self.province(*province),
                    self.battle_summary(event)
                )
            }
            Event::SuccessfulDefense { player, province } => format!(
                "{} defended {} (+1 face-up control)",
                p(player),
                self.province(*province)
            ),
            Event::RegionCardClaimed {
                player,
                region,
                card,
            } => match card {
                Some(card) => format!(
                    "{} claimed {} ({})",
                    p(player),
                    self.card(card),
                    self.region(*region)
                ),
                None => format!("{} claimed the {} card", p(player), self.region(*region)),
            },
            Event::RegionCardPassedOn {
                from, to, region, ..
            } => format!(
                "The {} card passes from {} to {}",
                self.region(*region),
                p(from),
                p(to)
            ),
            Event::RegionCardReturned { from, region, .. } => format!(
                "The {} card returns from {} to its region",
                self.region(*region),
                p(from)
            ),
            Event::RegionCardPlayed {
                player,
                card,
                target,
                sacrifice,
            } => {
                let mut text = format!("{} played {}", p(player), self.card(card));
                let target = self.target(target);
                if !target.is_empty() {
                    text.push_str(&format!(" on {target}"));
                }
                if let Some(s) = sacrifice {
                    text.push_str(&format!(", sacrificing control in {}", self.province(*s)));
                }
                text
            }
            Event::ControlTokenRemoved {
                player,
                province,
                face_up,
            } => format!(
                "{} lost a {} control token in {}",
                p(player),
                if *face_up { "face-up" } else { "face-down" },
                self.province(*province)
            ),
            Event::ControlExchanged {
                player,
                mine,
                opponent,
                theirs,
            } => format!(
                "{} swapped control of {} with {} {}",
                p(player),
                self.province(*mine),
                self.possessive(*opponent),
                self.province(*theirs)
            ),
            Event::ScoutsGained { player, count } => {
                format!("{} gained {count} scout card(s)", p(player))
            }
            Event::MysticGained { player } => format!("{} gained a mystic card", p(player)),
            Event::HandLimitRaised { player, hand_limit } => format!(
                "{} will draw up to {hand_limit} tokens next upkeep",
                p(player)
            ),
            Event::TokensRecovered { player, tokens } => format!(
                "{} shuffled {} back into their pool",
                p(player),
                Self::faces(tokens)
            ),
            Event::ObjectiveShown {
                viewer,
                owner,
                objective,
            } => match objective {
                Some(o) => format!(
                    "{} looked at {} objective: {}",
                    p(viewer),
                    self.possessive(*owner),
                    self.objective(o)
                ),
                None => format!(
                    "{} looked at {} objective",
                    p(viewer),
                    self.possessive(*owner)
                ),
            },
            Event::StackPeeked {
                player,
                stack,
                source,
                face,
            } => {
                let how = match source {
                    mockugan_core::PeekSource::Scout => "scouted",
                    mockugan_core::PeekSource::ManyEyes => "peeked at (Many Eyes)",
                };
                match face {
                    Some(face) => format!(
                        "{} {} {}: {}",
                        p(player),
                        how,
                        self.stack(*stack),
                        face_long(*face)
                    ),
                    None => format!("{} {} {}", p(player), how, self.stack(*stack)),
                }
            }
            Event::StackDiscardedByCard {
                player,
                stack,
                source,
                face,
                set_aside,
                ..
            } => {
                let source = match source {
                    CardDiscardSource::Mystic => "a mystic card",
                    CardDiscardSource::FirstPlayerCard => "the first-player card",
                    CardDiscardSource::WailingMists => "Wailing Mists",
                };
                format!(
                    "{} used {} on {}: {}, {}",
                    p(player),
                    source,
                    self.stack(*stack),
                    face_long(*face),
                    if *set_aside {
                        "set aside until next round"
                    } else {
                        "discarded"
                    }
                )
            }
            Event::StacksSwapped {
                player,
                first,
                second,
            } => format!(
                "{} swapped two tokens (Swift Rotation): now {} and {}",
                p(player),
                self.stack_spot_words(*first),
                self.stack_spot_words(*second)
            ),
            Event::ExtraTokenDrawn { player, token } => match token {
                Some((_, face)) => format!(
                    "{} drew an extra {} (Coiled Mind)",
                    p(player),
                    face_long(*face)
                ),
                None => format!("{} drew an extra token (Coiled Mind)", p(player)),
            },
            Event::TokenReturnedToPool { player, token } => match token {
                Some((_, face)) => {
                    format!("{} returned {} to the pool", p(player), face_long(*face))
                }
                None => format!("{} returned a token to their pool", p(player)),
            },
            Event::AbilityTriggered { player, ability } => {
                format!(
                    "{} {} triggers",
                    self.possessive(*player),
                    self.ability(*ability)
                )
            }
            Event::RoundEnded { round } => format!("Round {round} ends"),
            Event::GameEnded { result } => {
                let names: Vec<String> = result.winners.iter().map(p).collect();
                format!("Game over. Winner: {}", names.join(" and "))
            }
            Event::DevActionApplied { player, action } => {
                format!("[Dev] {}: {}", p(player), self.dev_text(action))
            }
        }
    }

    /// Plain words for any action; `hand` supplies the faces of the actor's tokens (the
    /// dev intent overlay, REQ-DEV-03).
    pub fn action_text(
        &self,
        action: &Action,
        hand: &[(mockugan_core::TokenId, TokenFace)],
    ) -> String {
        let face = |token: &mockugan_core::TokenId| {
            hand.iter()
                .find(|(t, _)| t == token)
                .map_or_else(|| "a token".into(), |(_, f)| face_long(*f))
        };
        match action {
            Action::ChooseObjective(id) => format!("Keep {}", self.objective(id)),
            Action::PlaceSetupControl(p) => format!("Control token on {}", self.province(*p)),
            Action::PassRegionCard => "Pass".into(),
            Action::PlayRegionCard { card, target, .. } => {
                let target = self.target(target);
                if target.is_empty() {
                    format!("Play {}", self.card(card))
                } else {
                    format!("Play {} on {target}", self.card(card))
                }
            }
            Action::PlaceToken { token, spot } => format!("{} {}", face(token), self.spot(*spot)),
            Action::PlaceBlessing { token, stack } => {
                format!("{} on {}", face(token), self.stack(*stack))
            }
            Action::PlayScout(s) => format!("Scout {}", self.stack(*s)),
            Action::PlayMystic(s) => format!("Mystic on {}", self.stack(*s)),
            Action::UseFirstPlayerCard(s) => format!("First-player card on {}", self.stack(*s)),
            Action::UseClanAbility(AbilityUse::CoiledMind { returned }) => {
                format!("Coiled Mind: return {}", face(returned))
            }
            Action::UseClanAbility(AbilityUse::ManyEyes(s)) => {
                format!("Many Eyes on {}", self.stack(*s))
            }
            Action::UseClanAbility(AbilityUse::SwiftRotation(a, b)) => {
                format!("Swift Rotation: {} and {}", self.stack(*a), self.stack(*b))
            }
            Action::Dev(dev) => self.dev_text(dev),
        }
    }

    /// One line for a dev action (REQ-DEV-02 log).
    pub fn dev_text(&self, action: &DevAction) -> String {
        let who =
            |player: &Option<PlayerId>| player.map_or_else(|| "nobody".into(), |p| self.player(p));
        match action {
            DevAction::Enable => "dev mode on; this game is flagged".into(),
            DevAction::SetUnlimited { scouts, mystics } => {
                format!(
                    "unlimited scouts {}, mystics {}",
                    on_off(*scouts),
                    on_off(*mystics)
                )
            }
            DevAction::SwapPlacedToken { stack, .. } => {
                format!("swapped the token {}", self.stack_spot_words(*stack))
            }
            DevAction::SetControl { province, control } => match control {
                Some(c) => format!(
                    "{} set to {} ({} face-down, {} face-up)",
                    self.province(*province),
                    self.player(c.player),
                    c.face_down,
                    c.face_up
                ),
                None => format!("{} emptied", self.province(*province)),
            },
            DevAction::SetSpecial { province, special } => match special {
                Some(kind) => format!("{} on {}", special_name(*kind), self.province(*province)),
                None => format!("special token removed from {}", self.province(*province)),
            },
            DevAction::SetRegionCard { region, holder } => {
                format!("{} card goes to {}", self.region(*region), who(holder))
            }
            DevAction::EndRound => "ended the round".into(),
            DevAction::JumpToRound(round) => format!("jumped to round {round}"),
        }
    }

    fn stack_spot_words(&self, stack: StackId) -> String {
        self.stack_spots
            .get(&stack)
            .map_or_else(|| format!("#{}", stack.0), |(_, spot)| self.spot(*spot))
    }

    fn stack_with_face(&self, stack: StackId) -> String {
        match self.stack_faces.get(&stack) {
            Some(face) => format!(
                "{} {} {}",
                self.stack_owner(stack)
                    .map_or_else(|| "A".into(), |o| self.possessive(o)),
                face_long(*face),
                self.stack_spot_words(stack)
            ),
            None => self.stack(stack),
        }
    }

    fn battle_summary(&self, event: &Event) -> String {
        let Event::BattleResolved {
            attackers,
            defender,
            defense,
            winner,
            ..
        } = event
        else {
            return String::new();
        };
        let attacks: Vec<String> = attackers
            .iter()
            .map(|(a, total)| format!("{} {total}", self.player(*a)))
            .collect();
        let defending = match defender {
            Some(d) => format!("{} defends {defense}", self.player(*d)),
            None => format!("defense {defense}"),
        };
        let outcome = match (winner, defender) {
            (Some(w), Some(d)) if w == d => format!("{} holds", self.player(*w)),
            (Some(w), _) => format!("{} wins", self.player(*w)),
            (None, _) => "nobody takes it".into(),
        };
        format!("{} vs {defending}. {outcome}", attacks.join(", "))
    }

    fn track(&mut self, event: &Event) {
        match event {
            Event::TokenPlaced {
                player,
                stack,
                spot,
                token,
            } => {
                self.stack_spots.insert(*stack, (*player, *spot));
                if let Some((_, face)) = token {
                    self.stack_faces.insert(*stack, *face);
                }
            }
            Event::Revealed { stacks } => {
                for s in stacks {
                    self.stack_spots.insert(s.stack, (s.owner, s.spot));
                    self.stack_faces.insert(s.stack, s.base);
                }
            }
            Event::StackPeeked {
                stack,
                face: Some(face),
                ..
            } => {
                self.stack_faces.insert(*stack, *face);
            }
            Event::DevActionApplied {
                action: DevAction::SwapPlacedToken { stack, .. },
                ..
            } => {
                self.stack_faces.remove(stack);
            }
            Event::StacksSwapped { first, second, .. } => {
                if let (Some(a), Some(b)) = (
                    self.stack_spots.get(first).copied(),
                    self.stack_spots.get(second).copied(),
                ) {
                    self.stack_spots.insert(*first, (a.0, b.1));
                    self.stack_spots.insert(*second, (b.0, a.1));
                }
            }
            _ => {}
        }
    }

    /// The event as a UI record: log text plus what to animate.
    pub fn event_json(&mut self, event: &Event) -> Value {
        let text = self.describe(event);
        let mut record = json!({ "kind": "log", "text": text });
        let mut set = |key: &str, value: Value| {
            if let Value::Object(map) = &mut record {
                map.insert(key.into(), value);
            }
        };
        match event {
            Event::TokenPlaced { stack, .. } => {
                set("kind", json!("placed"));
                set("stack", json!(stack_key(*stack)));
            }
            Event::BlessingPlaced { stack, .. } => {
                set("kind", json!("placed"));
                set("stack", json!(stack_key(*stack)));
                set("blessing", json!(true));
            }
            Event::Revealed { stacks } => {
                set("kind", json!("revealed"));
                let faces: Vec<Value> = stacks
                    .iter()
                    .map(|s| {
                        json!({
                            "key": stack_key(s.stack),
                            "owner": s.owner.0,
                            "spot": spot_key(s.spot),
                            "face": face_short(s.base),
                            "kind": kind_name(s.base.kind),
                            "blessings": s.blessings.iter().map(|b| face_short(*b)).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                set("stacks", json!(faces));
            }
            Event::BluffReturned { stack, .. }
            | Event::StackIllegal { stack, .. }
            | Event::RaidFizzled { stack } => {
                set("kind", json!("remove"));
                set("stacks", json!([stack_key(*stack)]));
            }
            Event::StacksDiscarded { stacks } => {
                set("kind", json!("remove"));
                set(
                    "stacks",
                    json!(stacks.iter().map(|s| stack_key(*s)).collect::<Vec<_>>()),
                );
            }
            Event::StackDiscardedByCard {
                player,
                stack,
                owner,
                source,
                face,
                ..
            } => {
                set("kind", json!("remove"));
                set("stacks", json!([stack_key(*stack)]));
                if let Some(p) = self.stack_province(*stack) {
                    set("province", json!(p.0));
                }
                set("seat", json!(player.0));
                let mut reveal = reveal_json(*face, Some(*owner));
                if let Value::Object(map) = &mut reveal {
                    let source = match source {
                        CardDiscardSource::Mystic => "Mystic",
                        CardDiscardSource::FirstPlayerCard => "First-player card",
                        CardDiscardSource::WailingMists => "Wailing Mists",
                    };
                    map.insert("source".into(), json!(source));
                }
                set("reveal", reveal);
            }
            Event::RaidTriggered { province, .. } => {
                set("kind", json!("raid"));
                set("province", json!(province.0));
            }
            Event::DiplomacyResolved { province, .. } => {
                set("kind", json!("diplomacy"));
                set("province", json!(province.0));
            }
            Event::BattleResolved {
                province,
                attackers,
                defender,
                defense,
                winner,
                ..
            } => {
                set("kind", json!("battle"));
                set("province", json!(province.0));
                let mut lines: Vec<Value> = attackers
                    .iter()
                    .map(|(a, total)| {
                        json!({ "seat": a.0, "name": self.player(*a), "total": total, "role": "attack" })
                    })
                    .collect();
                lines.push(json!({
                    "seat": defender.map_or(-1, |d| i32::from(d.0)),
                    "name": defender.map_or_else(|| "Defense".into(), |d| self.player(d)),
                    "total": defense,
                    "role": "defend",
                }));
                set("lines", json!(lines));
                set("winner", json!(winner.map_or(-1, |w| i32::from(w.0))));
                set("title", json!(self.province(*province)));
                set("summary", json!(self.battle_summary(event)));
            }
            Event::SuccessfulDefense { province, .. }
            | Event::ControlPlaced { province, .. }
            | Event::ControlRemoved { province, .. }
            | Event::SpecialPlaced { province, .. }
            | Event::ControlTokenRemoved { province, .. } => {
                set("kind", json!("province"));
                set("province", json!(province.0));
            }
            Event::StackPeeked {
                player,
                stack,
                source,
                face,
            } => {
                set("kind", json!("peek"));
                set("stack", json!(stack_key(*stack)));
                set("seat", json!(player.0));
                set(
                    "source",
                    json!(match source {
                        mockugan_core::PeekSource::Scout => "Scout",
                        mockugan_core::PeekSource::ManyEyes => "Many Eyes",
                    }),
                );
                if let Some(p) = self.stack_province(*stack) {
                    set("province", json!(p.0));
                }
                // Redacted events carry no face: only the scouting player sees the result.
                if let Some(face) = face {
                    set("reveal", reveal_json(*face, self.stack_owner(*stack)));
                }
            }
            Event::RegionCardPlayed { player, card, .. } => {
                set("kind", json!("card_played"));
                set("seat", json!(player.0));
                if let Some(card) = self.rules.region_card(card) {
                    set("card", region_card_json(card, self.rules));
                }
            }
            Event::RoundStarted { round } => {
                set("kind", json!("round"));
                set("round", json!(round));
            }
            Event::GameEnded { .. } => set("kind", json!("game_over")),
            _ => {}
        }
        record
    }
}

/// The face shown by a scout / mystic reveal (REQ-ANIM-07).
fn reveal_json(face: TokenFace, owner: Option<PlayerId>) -> Value {
    json!({
        "face": face_short(face),
        "face_long": face_long(face),
        "kind": kind_name(face.kind),
        "strength": face.strength,
        "has_strength": face.kind.has_strength(),
        "bluff": face.kind == CombatTokenKind::Bluff,
        "owner": owner.map_or(-1, |o| i32::from(o.0)),
    })
}

fn reason_words(reason: IllegalReason) -> &'static str {
    match reason {
        IllegalReason::TypeMismatch => "wrong token type for that spot",
        IllegalReason::BadBlessingBase => "blessing on a token that can't take one",
        IllegalReason::Position(_) => "that spot is no longer open",
        IllegalReason::Ronin => "ronin may only place armies",
    }
}

/// Static board data: provinces, regions, edges and spot positions.
pub fn board_json(rules: &Rules, geometry: &BoardGeometry) -> Value {
    let map = &rules.data.map;
    let home_of = |region: &str| {
        rules
            .data
            .clans
            .iter()
            .find(|c| c.home_region.as_str() == region)
            .map(|c| c.clan.to_string())
    };
    let regions: Vec<Value> = map
        .regions
        .iter()
        .map(|r| {
            json!({
                "id": r.id.as_str(),
                "page": region_page(r.id.as_str()),
                "name": r.name,
                "blight": r.blight,
                "clan": home_of(r.id.as_str()).unwrap_or_default(),
            })
        })
        .collect();
    let provinces: Vec<Value> = map
        .provinces
        .iter()
        .zip(rules.provinces())
        .zip(&geometry.anchors)
        .map(|((data, info), anchor)| {
            json!({
                "id": data.id.as_str(),
                "page": province_page(data.id.as_str()),
                "name": data.name,
                "region": info.region.0,
                "coastal": info.coastal,
                "flowers": info.flowers,
                "defense": info.defense,
                "blight": info.blight,
                "capital_of": info.capital_of.map(|c| c.to_string()).unwrap_or_default(),
                "attributes": crate::codex::province_attributes(info),
                "outline": data.outline.iter().map(|(x, y)| [*x, *y]).collect::<Vec<_>>(),
                "anchor": anchor.point,
                "room": anchor.room,
                "neighbors": info.neighbors().iter().map(|n| n.0).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "width": map.board.width,
        "height": map.board.height,
        "regions": regions,
        "provinces": provinces,
        "edges": geometry.edges,
        "spots": geometry.spots,
    })
}

/// Clans for the new-game screen.
pub fn clans_json(rules: &Rules) -> Value {
    let clans: Vec<Value> = rules
        .data
        .clans
        .iter()
        .map(|c| {
            json!({
                "clan": c.clan.to_string(),
                "theme": c.theme,
                "ability": c.ability_name,
                "ability_text": c.ability_text,
                "token": face_long(c.clan_token),
            })
        })
        .collect();
    json!(clans)
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::ChooseObjectives => "Setup: objectives",
        Phase::SetupControl { .. } => "Setup: control tokens",
        Phase::ReturnToken { .. } => "Upkeep: Coiled Mind",
        Phase::RegionCards { .. } => "Upkeep: region cards",
        Phase::Placement { .. } => "Placement",
        Phase::GameOver => "Game over",
    }
}

fn stack_json(stack: &StackView, me: PlayerId) -> Value {
    json!({
        "key": stack_key(stack.id),
        "owner": stack.owner.0,
        "mine": stack.owner == me,
        "spot": spot_key(stack.spot),
        "face": stack.base.map(|(_, f)| face_short(f)).unwrap_or_default(),
        "face_long": stack.base.map(|(_, f)| face_long(f)).unwrap_or_default(),
        "kind": stack.base.map(|(_, f)| kind_name(f.kind)).unwrap_or_default(),
        "blessings": stack.blessings.iter().map(|b| face_short(*b)).collect::<Vec<_>>(),
        "peeked": stack.peeked.map(face_short).unwrap_or_default(),
        "peeked_kind": stack.peeked.map(|f| kind_name(f.kind)).unwrap_or_default(),
    })
}

/// Final score lines best first (REQ-SCR-03): winners on top, then by total honor,
/// regions and provinces (the tie-break order of REQ-SCR-02), then seat.
fn ranked(result: &GameResult) -> Vec<&ScoreLine> {
    let mut lines: Vec<&ScoreLine> = result.scores.iter().collect();
    lines.sort_by_key(|s| {
        (
            !result.winners.contains(&s.player),
            std::cmp::Reverse((s.total, s.regions, s.provinces)),
            s.player.0,
        )
    });
    lines
}

fn score_json(line: &ScoreLine, narrator: &Narrator, rules: &Rules) -> Value {
    let objective = line.objective.as_ref();
    json!({
        "seat": line.player.0,
        "name": narrator.player(line.player),
        "flowers": line.flowers,
        "face_up": line.face_up_control,
        "regions": line.regions,
        "region_honor": line.region_honor,
        "bonus": line.bonus_tokens,
        "objective": objective.map(|o| narrator.objective(o)).unwrap_or_default(),
        "objective_text": objective.and_then(|o| rules.objective(o)).map(|o| o.text.clone()).unwrap_or_default(),
        "objective_met": line.objective_met,
        "objective_honor": line.objective_honor,
        "provinces": line.provinces,
        "total": line.total,
    })
}

/// The human's view as UI data.
pub fn view_json(session: &Session, narrator: &Narrator, rules: &Rules) -> Value {
    let view = session.view();
    let me = view.me;
    let players: Vec<Value> = view
        .players
        .iter()
        .map(|p| {
            json!({
                "seat": p.id.0,
                "clan": p.clan.to_string(),
                "name": narrator.player(p.id),
                "human": p.id == me,
                "level": session.level(p.id).map(|l| l.to_string()).unwrap_or_default(),
                "hand": p.hand_size,
                "pool": p.pool_size,
                "discards": p.discard.len(),
                "discard": p.discard.iter().map(|f| face_long(*f)).collect::<Vec<_>>(),
                "regions": p.regions,
                "honor": p.visible_honor,
                "hand_limit": p.hand_limit,
                "cards_played": p.region_cards_played,
                "page": clan_page(p.clan),
                "set_aside": p.set_aside.iter().map(|f| face_short(*f)).collect::<Vec<_>>(),
                "scouts": p.scouts,
                "mystics": p.mystics,
                "cards": p.region_cards_held,
                "provinces": p.provinces,
                "control_tokens": p.control_tokens,
                "ronin": p.ronin,
                "ability_used": p.ability_used,
                "out": p.out_of_placements,
                "first": p.id == view.first_player,
                "holds_first_card": view.holds_first_player_card(p.id),
                "to_act": view.to_act.contains(&p.id),
                "details": clan_details_json(&view, p.id, rules),
            })
        })
        .collect();
    let provinces: Vec<Value> = view
        .provinces
        .iter()
        .zip(rules.provinces())
        .map(|(state, info)| {
            let control = state.control;
            let special_defense = state.special.map_or(0, |k| rules.special_defense(k));
            let face_up = control.map_or(0, |c| u32::from(c.face_up));
            json!({
                "controller": control.map_or(-1, |c| i32::from(c.player.0)),
                "face_down": control.map_or(0, |c| c.face_down),
                "face_up": face_up,
                "special": state.special.map(special_name).unwrap_or_default(),
                "defense_total": u32::from(info.defense) + face_up + special_defense,
            })
        })
        .collect();
    let my_cards: Vec<Value> = view
        .region_cards
        .iter()
        .filter_map(|slot| match slot {
            RegionCardView::HeldByMe(card) => rules.region_card(card),
            _ => None,
        })
        .map(|card| region_card_json(card, rules))
        .collect();
    let region_cards: Vec<Value> = view
        .region_cards
        .iter()
        .zip(rules.regions())
        .map(|(slot, region)| region_marker_json(slot, region, narrator, rules))
        .collect();
    let objective = view.objective.as_ref().and_then(|o| rules.objective(o));
    let me_public = view.players.get(me.index());
    let clan = me_public.and_then(|p| rules.clan(p.clan));
    let mut pool: Vec<(String, u32)> = Vec::new();
    for face in &view.pool {
        let name = face_long(*face);
        match pool.last_mut() {
            Some((last, n)) if *last == name => *n += 1,
            _ => pool.push((name, 1)),
        }
    }
    let result = view.result.as_ref().map(|result| {
        json!({
            "winners": result.winners.iter().map(|w| w.0).collect::<Vec<_>>(),
            "scores": ranked(result).into_iter().map(|s| score_json(s, narrator, rules)).collect::<Vec<_>>(),
        })
    });
    json!({
        "round": view.round,
        "phase": phase_name(view.phase),
        "me": me.0,
        "first_player": view.first_player.0,
        "players": players,
        "provinces": provinces,
        "region_cards": region_cards,
        "stacks": view.stacks.iter().map(|s| stack_json(s, me)).collect::<Vec<_>>(),
        "hand": view.hand.iter().map(|(t, f)| json!({
            "token": t.0, "face": face_short(*f), "face_long": face_long(*f), "kind": kind_name(f.kind),
            "tip": face_tip(*f), "page": crate::codex::token_page(f.kind),
        })).collect::<Vec<_>>(),
        "pool": pool.iter().map(|(name, n)| json!({ "face": name, "count": n })).collect::<Vec<_>>(),
        "objective": objective.map(|o| json!({
            "name": o.name,
            "text": o.text,
            "honor": o.honor,
            "page": objective_page(o.id.as_str()),
            "current": view.objective_progress.map_or(0, |p| p.current),
            "target": view.objective_progress.map_or(0, |p| p.target),
            "met": view.objective_progress.is_some_and(|p| p.met),
            "progress": view.objective_progress.map(|p| texts::objective_progress_text(&o.condition, &p)).unwrap_or_default(),
        })),
        "known_objectives": view.known_objectives.iter().map(|(p, o)| json!({
            "name": narrator.player(*p), "objective": narrator.objective(o),
        })).collect::<Vec<_>>(),
        "my_cards": my_cards,
        "ability": clan.map(|c| {
            let timing = texts::ability_timing(c.ability);
            let used = me_public.is_some_and(|p| p.ability_used);
            json!({
                "name": c.ability_name,
                "text": c.ability_text,
                "clan": c.name,
                "theme": c.theme,
                "token": face_long(c.clan_token),
                "page": clan_page(c.clan),
                "when": timing.when,
                "passive": timing.passive,
                "summary": texts::ability_summary(c.ability),
                "used": used,
                "status": match (timing.once_per_round, used) {
                    (false, _) => "Always active",
                    (true, true) => "Used this round",
                    (true, false) => "Ready this round",
                },
            })
        }),
        "special_spots": view.special_spots.iter().map(|s| json!({
            "key": spot_key(s.spot),
            "special": special_name(s.special),
            "opens": s.opens,
            "text": special_spot_text(s, narrator),
        })).collect::<Vec<_>>(),
        "card_plays": view.card_plays.iter().map(|play| {
            let (name, page) = played_card_name(&play.card, rules);
            json!({ "round": play.round, "seat": play.player.0, "who": narrator.player(play.player), "card": name, "page": page })
        }).collect::<Vec<_>>(),
        "initiative": {
            "revealed": view.initiative_revealed.iter().map(|c| narrator.initiative(c)).collect::<Vec<_>>(),
            "left": view.initiative_left,
        },
        "scout_supply": view.scout_supply,
        "mystic_supply": view.mystic_supply,
        "first_player_card": {
            "in_game": view.players.len() > 2,
            "used": view.first_player_card_used,
        },
        "leaderboard": view.leaderboard().iter().map(|p| p.0).collect::<Vec<_>>(),
        "threats": view.threats().iter().map(|t| json!({
            "province": t.province.0,
            "name": narrator.province(t.province),
            "keys": t.stacks.iter().map(|s| stack_key(*s)).collect::<Vec<_>>(),
            "defended": t.defended,
        })).collect::<Vec<_>>(),
        "special_supply": view.special_supply.iter().map(|(k, n)| json!({ "name": special_name(*k), "count": n })).collect::<Vec<_>>(),
        "result": result,
        "seed": session.seed().to_string(),
        "dev_game": view.dev_game,
    })
}

/// Public facts for a clan's "See details" panel (REQ-CLAN-01): regions held, clan
/// ability and token, and the tokens this viewer has not seen (for me: my pool).
fn clan_details_json(view: &PlayerView, player: PlayerId, rules: &Rules) -> Value {
    let regions: Vec<Value> = view
        .scoring_regions_of(player)
        .into_iter()
        .filter_map(|r| rules.region(r))
        .map(|r| json!({ "id": r.id.as_str(), "name": r.name, "page": region_page(r.id.as_str()) }))
        .collect();
    let unseen: Vec<Value> = view
        .unseen_tokens(player)
        .into_iter()
        .map(|(face, count)| {
            json!({ "face": face_long(face), "kind": kind_name(face.kind), "count": count })
        })
        .collect();
    let clan = view
        .players
        .get(player.index())
        .and_then(|p| rules.clan(p.clan));
    json!({
        "regions": regions,
        "unseen": unseen,
        "ability": clan.map(|c| {
            let timing = texts::ability_timing(c.ability);
            json!({
                "name": c.ability_name,
                "text": c.ability_text,
                "summary": texts::ability_summary(c.ability),
                "when": timing.when,
                "passive": timing.passive,
            })
        }),
        "clan_token": clan.map(|c| face_long(c.clan_token)).unwrap_or_default(),
        "theme": clan.map(|c| c.theme.clone()).unwrap_or_default(),
    })
}

fn region_card_json(card: &mockugan_data::cards::RegionCard, rules: &Rules) -> Value {
    let region = rules
        .region_ix(&card.region)
        .and_then(|r| rules.region(r))
        .map_or_else(String::new, |r| r.name.clone());
    json!({
        "id": card.id.as_str(),
        "name": card.name,
        "text": card.text,
        "region": region,
        "page": card_page(card.id.as_str()),
        "when": match card.play {
            PlayTiming::Upkeep => "Upkeep: region-card round",
            PlayTiming::PlacementWithSacrifice => "Start of your placement turn, with a sacrifice",
        },
    })
}

/// One region's card marker (REQ-CARD-03). Only public facts: the card's identity is
/// there only when it is mine or already played.
fn region_marker_json(
    slot: &RegionCardView,
    region: &mockugan_core::rules::RegionRules,
    narrator: &Narrator,
    rules: &Rules,
) -> Value {
    let (state, holder, card) = match slot {
        RegionCardView::Empty => ("none", -1, None),
        RegionCardView::AtRegion => ("board", -1, None),
        RegionCardView::HeldByMe(card) => ("mine", i32::from(narrator.human.0), Some(card)),
        RegionCardView::HeldBy(p) => ("held", i32::from(p.0), None),
        RegionCardView::Played(card) => ("played", -1, Some(card)),
    };
    let card = card.and_then(|c| rules.region_card(c));
    let text = match slot {
        RegionCardView::Empty => "No card".to_string(),
        RegionCardView::AtRegion => "Card on the board, unclaimed (face-down)".into(),
        RegionCardView::HeldByMe(_) => format!("You hold {}", card.map_or("", |c| c.name.as_str())),
        RegionCardView::HeldBy(p) => {
            format!("Held by {} (hidden until played)", narrator.player(*p))
        }
        RegionCardView::Played(_) => format!("Played: {}", card.map_or("", |c| c.name.as_str())),
    };
    json!({
        "region": region.name,
        "page": region_page(region.id.as_str()),
        "blight": region.blight,
        "state": state,
        "holder": holder,
        "card": card.map_or_else(String::new, |c| c.name.clone()),
        "card_page": card.map_or_else(String::new, |c| card_page(c.id.as_str())),
        "text": text,
    })
}

fn played_card_name(card: &PlayedCard, rules: &Rules) -> (String, String) {
    let cards = &rules.data.cards;
    match card {
        PlayedCard::Region(id) => (
            rules
                .region_card(id)
                .map_or_else(|| id.to_string(), |c| c.name.clone()),
            card_page(id.as_str()),
        ),
        PlayedCard::Scout => (cards.scout.name.clone(), card_page("scout")),
        PlayedCard::Mystic => (cards.mystic.name.clone(), card_page("mystic")),
        PlayedCard::FirstPlayer => (cards.first_player.name.clone(), card_page("first-player")),
    }
}

/// A card or ability with its target options, for the action buttons.
struct Play {
    label: String,
    options: Vec<Value>,
}

/// Rules text and Codex page of a play button (card, player card or ability).
fn play_info(label: &str, rules: &Rules) -> (String, String) {
    let cards = &rules.data.cards;
    if let Some(card) = cards.region_cards.iter().find(|c| c.name == label) {
        return (card.text.clone(), card_page(card.id.as_str()));
    }
    if let Some(clan) = rules.data.clans.iter().find(|c| c.ability_name == label) {
        return (clan.ability_text.clone(), clan_page(clan.clan));
    }
    match label {
        "Scout" => (cards.scout.text.clone(), card_page("scout")),
        "Mystic" => (cards.mystic.text.clone(), card_page("mystic")),
        "First-player card" => (cards.first_player.text.clone(), card_page("first-player")),
        _ => (String::new(), String::new()),
    }
}

fn play_group<'a>(plays: &'a mut Vec<Play>, label: &str) -> &'a mut Vec<Value> {
    let index = match plays.iter().position(|p| p.label == label) {
        Some(index) => index,
        None => {
            plays.push(Play {
                label: label.into(),
                options: Vec::new(),
            });
            plays.len() - 1
        }
    };
    match plays.get_mut(index) {
        Some(play) => &mut play.options,
        None => unreachable!("index is in range"),
    }
}

fn target_keys(target: &CardTarget) -> Vec<String> {
    match target {
        CardTarget::Province(p) => vec![province_key(*p)],
        CardTarget::Provinces(ps) => ps.iter().map(|p| province_key(*p)).collect(),
        CardTarget::Exchange { mine, theirs } => vec![province_key(*mine), province_key(*theirs)],
        CardTarget::Stack(s) => vec![stack_key(*s)],
        CardTarget::None | CardTarget::Player(_) | CardTarget::Discards(_) => Vec::new(),
    }
}

/// What the human can do now: a prompt and every legal action by index, grouped the
/// way the UI asks for them.
pub fn choices_json(session: &Session, narrator: &Narrator, rules: &Rules) -> Value {
    let view = session.view();
    let actions = session.human_actions();
    let hand_face = |token: mockugan_core::TokenId| {
        view.hand
            .iter()
            .find(|(t, _)| *t == token)
            .map(|(_, f)| face_long(*f))
            .unwrap_or_default()
    };
    let mut objectives = Vec::new();
    let mut provinces = Vec::new();
    let mut returns = Vec::new();
    let mut place: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut plays: Vec<Play> = Vec::new();
    let mut pass = -1_i64;
    for (index, action) in actions.iter().enumerate() {
        let index = index as i64;
        match action {
            Action::ChooseObjective(id) => {
                if let Some(o) = rules.objective(id) {
                    objectives.push(json!({
                        "action": index, "name": o.name, "text": o.text, "honor": o.honor,
                        "page": objective_page(o.id.as_str()),
                    }));
                }
            }
            Action::PlaceSetupControl(p) => {
                provinces.push(json!({ "action": index, "key": province_key(*p), "name": narrator.province(*p) }));
            }
            Action::UseClanAbility(AbilityUse::CoiledMind { returned }) => {
                returns.push(json!({
                    "action": index, "token": returned.0, "label": hand_face(*returned),
                }));
            }
            Action::PassRegionCard => pass = index,
            Action::PlaceToken { token, spot } => {
                place.entry(token.0.to_string()).or_default().push(json!({
                    "action": index, "key": spot_key(*spot), "legal": session.type_legal(action),
                    "where": narrator.spot(*spot),
                    "needs_shinobi": raid_needs_shinobi(&view, *token, *spot),
                }));
            }
            Action::PlaceBlessing { token, stack } => {
                place.entry(token.0.to_string()).or_default().push(json!({
                    "action": index, "key": stack_key(*stack), "legal": session.type_legal(action),
                    "where": format!("on {}", narrator.stack_label(*stack)),
                }));
            }
            Action::PlayRegionCard {
                card,
                target,
                sacrifice,
            } => {
                let mut label = narrator.target(target);
                if let Some(s) = sacrifice {
                    label = format!("{label} (sacrifice {})", narrator.province(*s));
                }
                if label.trim().is_empty() {
                    label = "Play".into();
                }
                let mut keys = target_keys(target);
                if let Some(s) = sacrifice {
                    keys.push(province_key(*s));
                }
                play_group(&mut plays, &narrator.card(card))
                    .push(json!({ "action": index, "label": label, "keys": keys }));
            }
            Action::PlayScout(stack) => stack_option(&mut plays, "Scout", *stack, index, narrator),
            Action::PlayMystic(stack) => {
                stack_option(&mut plays, "Mystic", *stack, index, narrator);
            }
            Action::UseFirstPlayerCard(stack) => {
                stack_option(&mut plays, "First-player card", *stack, index, narrator);
            }
            Action::UseClanAbility(AbilityUse::ManyEyes(stack)) => {
                stack_option(&mut plays, "Many Eyes", *stack, index, narrator);
            }
            Action::UseClanAbility(AbilityUse::SwiftRotation(a, b)) => {
                play_group(&mut plays, "Swift Rotation").push(json!({
                    "action": index,
                    "label": format!("{} and {}", narrator.spot_of(*a), narrator.spot_of(*b)),
                    "keys": [stack_key(*a), stack_key(*b)],
                }));
            }
            Action::Dev(_) => {}
        }
    }
    let kind = match view.phase {
        _ if actions.is_empty() => "wait",
        Phase::ChooseObjectives => "objective",
        Phase::SetupControl { .. } => "setup_control",
        Phase::ReturnToken { .. } => "return_token",
        Phase::RegionCards { .. } => "region_cards",
        Phase::Placement { .. } => "placement",
        Phase::GameOver => "game_over",
    };
    let setup_left = view
        .players
        .get(view.me.index())
        .map_or(0, |p| p.setup_control_left);
    let prompt = match kind {
        "objective" => "Choose your secret objective".to_string(),
        "setup_control" => {
            format!("Place a control token in a highlighted province ({setup_left} left)")
        }
        "return_token" => "Coiled Mind: pick a token to return to your pool".into(),
        "region_cards" => "Play a region card, or pass".into(),
        "placement" => "Your turn: pick a token, then a highlighted spot".into(),
        "game_over" => "Game over".into(),
        _ => view.to_act.first().map_or_else(String::new, |p| {
            format!("{} to act...", narrator.player(*p))
        }),
    };
    let hand_cards = hand_cards_json(&view, rules, narrator, &plays);
    json!({
        "kind": kind,
        "prompt": prompt,
        "hand_cards": hand_cards,
        "objectives": objectives,
        "provinces": provinces,
        "returns": returns,
        "place": place,
        "help": step_help(kind, setup_left),
        "plays": plays.into_iter().map(|p| {
            let (text, page) = play_info(&p.label, rules);
            json!({ "label": p.label, "text": text, "page": page, "options": p.options })
        }).collect::<Vec<_>>(),
        "pass": pass,
    })
}

/// A raid placed here would fizzle unless I also get a shinobi inside by reveal: no
/// province of mine (not at peace) borders it and no shinobi of mine is there yet.
fn raid_needs_shinobi(view: &PlayerView, token: mockugan_core::TokenId, spot: Spot) -> bool {
    let is_raid = view
        .hand
        .iter()
        .any(|(t, f)| *t == token && f.kind == CombatTokenKind::Raid);
    match spot {
        Spot::Province(p) if is_raid => view.raid_support(p) == RaidSupport::NeedsShinobi,
        _ => false,
    }
}

/// Every card and ability I own, with whether it is playable now and, if not, when it
/// will be (REQ-HAND-01). `label` matches the play group the card's actions are in.
fn hand_cards_json(
    view: &PlayerView,
    rules: &Rules,
    narrator: &Narrator,
    plays: &[Play],
) -> Vec<Value> {
    const TURN_START: &str = "Start of your placement turn";
    let Some(me) = view.players.get(view.me.index()) else {
        return Vec::new();
    };
    let playable = |label: &str| plays.iter().any(|p| p.label == label);
    let mut cards = Vec::new();
    let mut push = |kind: &str, label: String, count: u32, when: &str, used: bool, page: String| {
        let now = playable(&label);
        let status = if now {
            "Playable now".to_string()
        } else if used {
            "Used this round".to_string()
        } else {
            when.to_string()
        };
        cards.push(json!({
            "kind": kind, "label": label, "count": count, "when": when,
            "playable": now, "status": status, "page": page,
        }));
    };
    for slot in &view.region_cards {
        if let RegionCardView::HeldByMe(id) = slot
            && let Some(card) = rules.region_card(id)
        {
            let when = match card.play {
                PlayTiming::Upkeep => "Upkeep: the region-card round",
                PlayTiming::PlacementWithSacrifice => {
                    "Start of your placement turn, with a sacrifice"
                }
            };
            push(
                "region",
                narrator.card(id),
                1,
                when,
                false,
                card_page(id.as_str()),
            );
        }
    }
    if me.scouts > 0 {
        push(
            "scout",
            "Scout".into(),
            u32::from(me.scouts),
            TURN_START,
            false,
            card_page("scout"),
        );
    }
    if me.mystics > 0 {
        push(
            "mystic",
            "Mystic".into(),
            u32::from(me.mystics),
            TURN_START,
            false,
            card_page("mystic"),
        );
    }
    if me.id == view.first_player && view.players.len() > 2 {
        push(
            "first_player",
            "First-player card".into(),
            1,
            "Start of your placement turn, once per round",
            view.first_player_card_used,
            card_page("first-player"),
        );
    }
    if let Some(clan) = rules.clan(me.clan) {
        let timing = texts::ability_timing(clan.ability);
        push(
            "ability",
            clan.ability_name.clone(),
            1,
            timing.when,
            timing.once_per_round && me.ability_used,
            clan_page(clan.clan),
        );
        // The ability is pushed last; mark always-on ones "Passive" (REQ-HAND-04).
        if let Some(Value::Object(card)) = cards.last_mut() {
            card.insert("passive".into(), json!(timing.passive));
            card.insert(
                "summary".into(),
                json!(texts::ability_summary(clan.ability)),
            );
            if timing.passive {
                card.insert("status".into(), json!("Passive: always active"));
            }
        }
    }
    cards
}

/// The popover text for a new step (REQ-UX-02).
fn step_help(kind: &str, setup_left: u8) -> String {
    match kind {
        "objective" => "Choose your secret objective. Pick one of the two cards, then press Confirm. It scores its honor at the end if you meet it; nobody else sees which one you kept.".into(),
        "setup_control" => format!("Place your starting control tokens ({setup_left} left). Click a highlighted province, check the preview, then press the check mark. Provinces next to each other let you attack later."),
        "return_token" => "Coiled Mind: you drew 1 extra token. Pick a token in your hand to return to your pool, then confirm.".into(),
        "region_cards" => "Region-card round. Play a region card from your hand (the glowing cards right of your tokens: click it, press Use, pick a target, confirm), or press Pass in the side panel. Passing doesn't lock you out if the round comes back to you.".into(),
        "placement" => "Placement. Each turn you place 1 token: click a token in your hand, click a highlighted spot (green fits, amber is the wrong type), then press the check mark. Glowing cards (right of your tokens) and your clan ability card (left) are played before you place: click one, press Use, pick a target, confirm. Keep your last token for next round.".into(),
        _ => String::new(),
    }
}

fn stack_option(plays: &mut Vec<Play>, label: &str, stack: StackId, index: i64, n: &Narrator) {
    play_group(plays, label).push(json!({
        "action": index,
        "label": n.stack_label(stack),
        "keys": [stack_key(stack)],
    }));
}

impl Narrator {
    fn spot_of(&self, stack: StackId) -> String {
        self.stack_spot_words(stack)
    }

    fn stack_label(&self, stack: StackId) -> String {
        self.stack(stack)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::board_geometry;
    use crate::session::{Actor, SeatSetup, SessionSetup};
    use mockugan_ai::Level;

    fn rules() -> &'static Rules {
        mockugan_core::rules().unwrap_or_else(|e| unreachable!("{e}"))
    }

    fn session(players: usize, seed: u64) -> Session {
        let mut seats = vec![SeatSetup {
            clan: None,
            level: None,
        }];
        seats.extend((1..players).map(|_| SeatSetup {
            clan: None,
            level: Some(Level::Medium),
        }));
        Session::new(&SessionSetup { seats, seed }).unwrap_or_else(|e| unreachable!("{e}"))
    }

    /// Every card or ability play offered is one of the hand cards, marked playable;
    /// the clan ability is always shown (REQ-HAND-01).
    #[test]
    fn test_req_hand_01_hand_cards_cover_every_play() {
        let rules = rules();
        let mut session = session(4, 11);
        let mut checked = 0;
        for _ in 0..3_000 {
            match session.actor() {
                Actor::Nobody => break,
                Actor::Bot(_) => {
                    session.step_bot().unwrap_or_else(|e| unreachable!("{e}"));
                }
                Actor::Human => {
                    let narrator = Narrator::new(rules, &session.view());
                    let choices = choices_json(&session, &narrator, rules);
                    let cards = choices["hand_cards"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    assert!(cards.iter().any(|c| c["kind"] == "ability"));
                    for play in choices["plays"].as_array().into_iter().flatten() {
                        assert!(
                            cards
                                .iter()
                                .any(|c| c["label"] == play["label"] && c["playable"] == true),
                            "{} has no playable hand card",
                            play["label"]
                        );
                        checked += 1;
                    }
                    for card in &cards {
                        assert!(card["status"].as_str().is_some_and(|s| !s.is_empty()));
                    }
                    // Prefer a card play when one is offered, so cards get used.
                    let index = choices["plays"][0]["options"][0]["action"]
                        .as_u64()
                        .and_then(|i| usize::try_from(i).ok())
                        .unwrap_or(0);
                    session
                        .play_human(index)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                }
            }
        }
        assert!(checked > 0, "no card play was offered in the whole game");
    }

    #[test]
    fn test_req_thr_01_view_json_threat_keys_are_enemy_stacks() {
        let rules = rules();
        let mut session = session(4, 5);
        let mut seen = 0;
        for _ in 0..3_000 {
            if session.actor() == Actor::Nobody {
                break;
            }
            let narrator = Narrator::new(rules, &session.view());
            let view = view_json(&session, &narrator, rules);
            for threat in view["threats"].as_array().into_iter().flatten() {
                let province = threat["province"].as_u64().unwrap_or(u64::MAX);
                assert_eq!(view["provinces"][province as usize]["controller"], 0);
                for key in threat["keys"].as_array().into_iter().flatten() {
                    let stack = view["stacks"]
                        .as_array()
                        .and_then(|s| s.iter().find(|s| s["key"] == *key))
                        .unwrap_or_else(|| unreachable!("threat key {key} not on board"));
                    assert_eq!(stack["mine"], false);
                    assert_eq!(stack["face"], "");
                    seen += 1;
                }
            }
            let order = view["leaderboard"].as_array().map_or(0, Vec::len);
            assert_eq!(order, 4);
            match session.actor() {
                Actor::Bot(_) => {
                    session.step_bot().unwrap_or_else(|e| unreachable!("{e}"));
                }
                _ => {
                    session
                        .play_human(0)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                }
            }
        }
        assert!(seen > 0, "no threat in a whole game");
    }

    /// REQ-TERM-01: no "flowers" in any text a player reads: Codex, card and clan text,
    /// objective progress, the log. (JSON keys may keep the data name.)
    #[test]
    fn test_req_term_01_player_text_says_honor_never_flowers() {
        let rules = rules();
        let codex = crate::codex::Codex::build(rules).to_json().to_string();
        assert!(
            !codex.to_lowercase().contains("flower"),
            "Codex says flowers"
        );
        let data = &rules.data;
        let texts = data
            .cards
            .region_cards
            .iter()
            .map(|c| format!("{} {}", c.name, c.text))
            .chain(
                data.cards
                    .objectives
                    .iter()
                    .map(|o| format!("{} {}", o.name, o.text)),
            )
            .chain(
                data.clans
                    .iter()
                    .map(|c| format!("{} {}", c.ability_name, c.ability_text)),
            );
        for text in texts {
            assert!(!text.to_lowercase().contains("flower"), "{text}");
        }
        let progress = mockugan_core::ObjectiveProgress {
            current: 3,
            target: 10,
            met: false,
        };
        let line = texts::objective_progress_text(
            &mockugan_data::cards::ObjectiveCondition::Flowers { min: 10 },
            &progress,
        );
        assert_eq!(line, "3 / 10 printed honor now");
        let board = board_json(rules, &crate::geometry::board_geometry(rules));
        let attributes = board["provinces"][0]["attributes"].as_str().unwrap_or("");
        assert!(attributes.contains("coastal") || attributes.contains("landlocked"));
    }

    /// REQ-HAND-04: the ability card says whether it is passive and has a summary;
    /// passive abilities are never offered as a play.
    #[test]
    fn test_req_hand_04_ability_card_marks_passive_abilities() {
        let rules = rules();
        for clan in &rules.data.clans {
            let mut session = Session::new(&SessionSetup {
                seats: vec![
                    SeatSetup {
                        clan: Some(clan.clan),
                        level: None,
                    },
                    SeatSetup {
                        clan: None,
                        level: Some(Level::Easy),
                    },
                    SeatSetup {
                        clan: None,
                        level: Some(Level::Easy),
                    },
                ],
                seed: 4,
            })
            .unwrap_or_else(|e| unreachable!("{e}"));
            for _ in 0..400 {
                match session.actor() {
                    Actor::Nobody => break,
                    Actor::Bot(_) => {
                        session.step_bot().unwrap_or_else(|e| unreachable!("{e}"));
                    }
                    Actor::Human => {
                        let narrator = Narrator::new(rules, &session.view());
                        let choices = choices_json(&session, &narrator, rules);
                        let cards = choices["hand_cards"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default();
                        let ability = cards
                            .iter()
                            .find(|c| c["kind"] == "ability")
                            .unwrap_or_else(|| unreachable!("no ability card"));
                        let passive = ability["passive"]
                            .as_bool()
                            .unwrap_or_else(|| unreachable!());
                        assert!(!ability["summary"].as_str().unwrap_or("").is_empty());
                        if passive {
                            assert_eq!(ability["playable"], false, "{}", clan.ability_name);
                            assert!(
                                ability["status"]
                                    .as_str()
                                    .unwrap_or("")
                                    .starts_with("Passive")
                            );
                        }
                        session
                            .play_human(0)
                            .unwrap_or_else(|e| unreachable!("{e}"));
                    }
                }
            }
        }
    }

    /// REQ-ANIM-07: a scout's result reaches the UI only for the scouting player; others
    /// get the event without a face. Mystic reveals are public.
    #[test]
    fn test_req_anim_07_scout_reveal_only_for_the_scouting_player() {
        let rules = rules();
        let session = session(3, 5);
        let mut narrator = Narrator::new(rules, &session.view());
        let peek = Event::StackPeeked {
            player: PlayerId(0),
            stack: StackId(0),
            source: mockugan_core::PeekSource::Scout,
            face: Some(TokenFace {
                kind: CombatTokenKind::Bluff,
                strength: 0,
            }),
        };
        let mine = narrator.event_json(&peek.redacted_for(PlayerId(0)));
        assert_eq!(mine["kind"], "peek");
        assert_eq!(mine["reveal"]["bluff"], true);
        let theirs = narrator.event_json(&peek.redacted_for(PlayerId(1)));
        assert_eq!(theirs["kind"], "peek");
        assert!(theirs.get("reveal").is_none(), "{theirs}");
        assert_eq!(theirs["source"], "Scout");
        let mystic = Event::StackDiscardedByCard {
            player: PlayerId(1),
            stack: StackId(0),
            source: CardDiscardSource::Mystic,
            owner: PlayerId(2),
            face: TokenFace {
                kind: CombatTokenKind::Army,
                strength: 3,
            },
            set_aside: false,
        };
        let shown = narrator.event_json(&mystic.redacted_for(PlayerId(0)));
        assert_eq!(shown["reveal"]["face"], "A3");
        assert_eq!(shown["reveal"]["source"], "Mystic");
    }

    /// REQ-CLAN-01: every clan has a details block with public facts only.
    #[test]
    fn test_req_clan_01_view_json_has_public_clan_details() {
        let rules = rules();
        let mut session = session(4, 8);
        for _ in 0..600 {
            match session.actor() {
                Actor::Nobody => break,
                Actor::Bot(_) => {
                    session.step_bot().unwrap_or_else(|e| unreachable!("{e}"));
                }
                Actor::Human => {
                    session
                        .play_human(0)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                }
            }
        }
        let narrator = Narrator::new(rules, &session.view());
        let view = view_json(&session, &narrator, rules);
        let mut first_cards = 0;
        for p in view["players"].as_array().into_iter().flatten() {
            let details = &p["details"];
            assert!(details["ability"]["name"].is_string());
            assert!(!details["clan_token"].as_str().unwrap_or("").is_empty());
            assert_eq!(
                details["regions"].as_array().map_or(0, Vec::len) as u64,
                p["regions"].as_u64().unwrap_or(99)
            );
            let unseen: u64 = details["unseen"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|u| u["count"].as_u64().unwrap_or(0))
                .sum();
            if p["human"] == true {
                assert_eq!(unseen, p["pool"].as_u64().unwrap_or(0));
            } else {
                assert!(
                    unseen >= p["pool"].as_u64().unwrap_or(0) + p["hand"].as_u64().unwrap_or(0)
                );
            }
            if p["holds_first_card"] == true {
                first_cards += 1;
                assert_eq!(p["first"], true);
            }
        }
        assert_eq!(first_cards, 1);
    }

    /// REQ-RAD-01 (UI): raid spots without a supporting province or shinobi are marked;
    /// no other token's spot ever is.
    #[test]
    fn test_req_rad_01_choices_mark_raid_spots_that_need_a_shinobi() {
        let rules = rules();
        let mut session = session(3, 17);
        let (mut marked, mut raid_spots) = (0, 0);
        for _ in 0..3_000 {
            match session.actor() {
                Actor::Nobody => break,
                Actor::Bot(_) => {
                    session.step_bot().unwrap_or_else(|e| unreachable!("{e}"));
                }
                Actor::Human => {
                    let view = session.view();
                    let narrator = Narrator::new(rules, &view);
                    let choices = choices_json(&session, &narrator, rules);
                    for (token, options) in choices["place"].as_object().into_iter().flatten() {
                        let kind = view
                            .hand
                            .iter()
                            .find(|(t, _)| t.0.to_string() == *token)
                            .map(|(_, f)| f.kind);
                        for option in options.as_array().into_iter().flatten() {
                            let needs = option["needs_shinobi"] == true;
                            if kind != Some(CombatTokenKind::Raid) {
                                assert!(!needs, "{option}");
                                continue;
                            }
                            let key = option["key"].as_str().unwrap_or("");
                            if let Some(p) =
                                key.strip_prefix('p').and_then(|n| n.parse::<u8>().ok())
                            {
                                raid_spots += 1;
                                let expected =
                                    view.raid_support(ProvinceIx(p)) == RaidSupport::NeedsShinobi;
                                assert_eq!(needs, expected, "{option}");
                                marked += usize::from(needs);
                            }
                        }
                    }
                    session
                        .play_human(0)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                }
            }
        }
        assert!(
            raid_spots > 0 && marked > 0,
            "raid spots {raid_spots}, marked {marked}"
        );
    }

    #[test]
    fn test_req_ui_01_board_json_lists_every_province_and_spot() {
        let rules = rules();
        let board = board_json(rules, &board_geometry(rules));
        let provinces = board["provinces"].as_array().map_or(0, Vec::len);
        assert_eq!(provinces, rules.province_count());
        assert!(board["spots"]["p0"].is_array());
    }

    /// Every action index the UI can send comes from the choices, and every choice in
    /// the placement phase points at a spot the board can draw (REQ-UI-02).
    #[test]
    fn test_req_ui_02_choices_cover_every_legal_action_with_drawable_keys() {
        let rules = rules();
        let geometry = board_geometry(rules);
        let mut session = session(3, 11);
        let mut narrator = Narrator::new(rules, &session.view());
        let mut checked = 0;
        for _ in 0..3_000 {
            match session.actor() {
                Actor::Nobody => break,
                Actor::Bot(_) => {
                    if let Ok(Some((_, events))) = session.step_bot() {
                        for e in &events {
                            narrator.event_json(e);
                        }
                    }
                }
                Actor::Human => {
                    let choices = choices_json(&session, &narrator, rules);
                    let mut indices = Vec::new();
                    collect_actions(&choices, &mut indices);
                    indices.sort_unstable();
                    indices.dedup();
                    assert_eq!(indices.len(), session.human_actions().len(), "{choices}");
                    if let Some(place) = choices["place"].as_object() {
                        for option in place
                            .values()
                            .flat_map(|v| v.as_array().into_iter().flatten())
                        {
                            let key = option["key"].as_str().unwrap_or_default();
                            assert!(
                                key.starts_with('k') || geometry.spots.contains_key(key),
                                "{key}"
                            );
                        }
                    }
                    checked += 1;
                    let events = session
                        .play_human(0)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                    for e in &events {
                        narrator.event_json(e);
                    }
                }
            }
        }
        assert!(checked > 10);
    }

    fn collect_actions(value: &Value, out: &mut Vec<i64>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    if key == "action" {
                        out.extend(inner.as_i64());
                    } else if key == "pass" {
                        out.extend(inner.as_i64().filter(|i| *i >= 0));
                    } else {
                        collect_actions(inner, out);
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|i| collect_actions(i, out)),
            _ => {}
        }
    }

    #[test]
    fn test_req_ui_05_log_lines_name_players_and_places() {
        let rules = rules();
        let session = session(2, 5);
        let mut narrator = Narrator::new(rules, &session.view());
        let placed = Event::TokenPlaced {
            player: PlayerId(1),
            stack: StackId(0),
            spot: Spot::Border {
                from: ProvinceIx(0),
                to: ProvinceIx(1),
            },
            token: None,
        };
        let line = narrator.describe(&placed);
        let clan = session.view().players[1].clan.to_string();
        assert!(line.starts_with(&clan), "{line}");
        assert!(line.contains(&narrator.province(ProvinceIx(0))), "{line}");
        assert!(line.contains(&narrator.province(ProvinceIx(1))), "{line}");
    }

    #[test]
    fn test_req_scr_03_results_list_winner_first_then_by_total() {
        let line = |seat: u8, total: u32, regions: u32| ScoreLine {
            player: PlayerId(seat),
            flowers: 0,
            face_up_control: 0,
            regions,
            region_honor: 0,
            bonus_tokens: 0,
            objective: None,
            objective_met: false,
            objective_honor: 0,
            provinces: 0,
            total,
        };
        let result = GameResult {
            scores: vec![
                line(0, 12, 0),
                line(1, 30, 1),
                line(2, 30, 2),
                line(3, 25, 0),
            ],
            winners: vec![PlayerId(2)],
        };
        let order: Vec<u8> = ranked(&result).iter().map(|s| s.player.0).collect();
        assert_eq!(order, vec![2, 1, 3, 0]);
    }

    #[test]
    fn test_req_scr_03_final_view_has_breakdown_and_objectives() {
        let rules = rules();
        let mut session = session(4, 21);
        for _ in 0..5_000 {
            match session.actor() {
                Actor::Nobody => break,
                Actor::Bot(_) => {
                    session.step_bot().unwrap_or_else(|e| unreachable!("{e}"));
                }
                Actor::Human => {
                    session
                        .play_human(0)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                }
            }
        }
        let narrator = Narrator::new(rules, &session.view());
        let view = view_json(&session, &narrator, rules);
        let scores = view["result"]["scores"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(scores.len(), 4);
        for line in &scores {
            assert!(!line["objective"].as_str().unwrap_or_default().is_empty());
            assert!(line["total"].is_u64());
        }
        let totals: Vec<u64> = scores.iter().filter_map(|l| l["total"].as_u64()).collect();
        assert!(
            totals.windows(2).all(|w| w[0] >= w[1]),
            "best total first: {totals:?}"
        );
        assert_eq!(
            scores[0]["seat"], view["result"]["winners"][0],
            "the winner is on top"
        );
    }

    /// REQ-CARD-03/04, REQ-INF-02: markers, tray and opponent rows carry only public
    /// facts. Region cards held by bots and bots' objectives never reach the UI JSON.
    #[test]
    fn test_req_card_03_view_json_never_reveals_hidden_cards() {
        let rules = rules();
        let mut session = session(4, 33);
        let mut narrator = Narrator::new(rules, &session.view());
        let mut held_seen = 0;
        for _ in 0..5_000 {
            if session.actor() == Actor::Nobody {
                break;
            }
            let view = view_json(&session, &narrator, rules);
            let text = view.to_string();
            let mine = session.view();
            let public = |name: &str| {
                mine.region_cards.iter().any(|slot| match slot {
                    RegionCardView::HeldByMe(c) | RegionCardView::Played(c) => {
                        narrator.card(c) == name
                    }
                    _ => false,
                })
            };
            for seat in 1..4u8 {
                let bot = mockugan_core::view(session.state(), PlayerId(seat));
                for (i, slot) in bot.region_cards.iter().enumerate() {
                    if let RegionCardView::HeldByMe(card) = slot {
                        held_seen += 1;
                        assert_eq!(view["region_cards"][i]["state"], "held");
                        assert_eq!(view["region_cards"][i]["card"], "");
                        let name = narrator.card(card);
                        assert!(
                            public(&name) || !text.contains(&format!("\"{name}\"")),
                            "{name} leaked"
                        );
                    }
                }
                let shown_to_me = |o: &ObjectiveId| {
                    mine.objective.as_ref() == Some(o)
                        || mine.objective_options.contains(o)
                        || mine.known_objectives.iter().any(|(_, k)| k == o)
                };
                if let Some(o) = bot.objective.as_ref().filter(|o| !shown_to_me(o))
                    && mine.result.is_none()
                {
                    assert!(!text.contains(&narrator.objective(o)), "objective leaked");
                }
            }
            let players = view["players"].as_array().cloned().unwrap_or_default();
            assert!(
                players
                    .iter()
                    .all(|p| p["honor"].is_u64() && p["discard"].is_array())
            );
            let events = match session.actor() {
                Actor::Human => session.play_human(0),
                _ => session
                    .step_bot()
                    .map(|r| r.map(|(_, e)| e).unwrap_or_default()),
            }
            .unwrap_or_else(|e| unreachable!("{e}"));
            for e in &events {
                narrator.event_json(e);
            }
        }
        assert!(held_seen > 0, "a bot claimed a region card in this game");
    }
}
