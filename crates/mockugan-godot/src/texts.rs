//! Player-facing rules text that has no home in the content data: what each token and
//! special token does, when each clan ability applies, and objective progress wording.
//! One table each, shared by the Codex, hand tooltips and cards so they can't disagree.

use mockugan_core::ObjectiveProgress;
use mockugan_data::cards::ObjectiveCondition;
use mockugan_data::clans::AbilityId;
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind};

pub const COMBAT_KINDS: [CombatTokenKind; 7] = [
    CombatTokenKind::Army,
    CombatTokenKind::Navy,
    CombatTokenKind::Shinobi,
    CombatTokenKind::Blessing,
    CombatTokenKind::Diplomacy,
    CombatTokenKind::Raid,
    CombatTokenKind::Bluff,
];

/// Lower-case id used in page ids and colors: "army".
pub fn kind_id(kind: CombatTokenKind) -> &'static str {
    match kind {
        CombatTokenKind::Army => "army",
        CombatTokenKind::Navy => "navy",
        CombatTokenKind::Shinobi => "shinobi",
        CombatTokenKind::Blessing => "blessing",
        CombatTokenKind::Diplomacy => "diplomacy",
        CombatTokenKind::Raid => "raid",
        CombatTokenKind::Bluff => "bluff",
    }
}

/// "Army", "Navy": the token type's display name.
pub fn kind_title(kind: CombatTokenKind) -> &'static str {
    match kind {
        CombatTokenKind::Army => "Army",
        CombatTokenKind::Navy => "Navy",
        CombatTokenKind::Shinobi => "Shinobi",
        CombatTokenKind::Blessing => "Blessing",
        CombatTokenKind::Diplomacy => "Diplomacy",
        CombatTokenKind::Raid => "Raid",
        CombatTokenKind::Bluff => "Bluff",
    }
}

/// Where a combat token may legally sit (SPEC §8).
pub fn token_where(kind: CombatTokenKind) -> &'static str {
    match kind {
        CombatTokenKind::Army => {
            "On a land border of a province you control (it attacks the other side), or inside a province you control."
        }
        CombatTokenKind::Navy => {
            "On the sea border of any coastal province, or inside a coastal province you control."
        }
        CombatTokenKind::Shinobi => "Inside any province. Never on a border.",
        CombatTokenKind::Blessing => {
            "Face-up on top of your own face-down army, navy or shinobi already on the board."
        }
        CombatTokenKind::Diplomacy => "Inside a province you control.",
        CombatTokenKind::Raid => "Inside a province you don't control (enemy or empty).",
        CombatTokenKind::Bluff => "Anywhere another token of yours could go.",
    }
}

/// What a combat token does at resolution (SPEC §8-9).
pub fn token_does(kind: CombatTokenKind) -> &'static str {
    match kind {
        CombatTokenKind::Army => "Attacks with its strength from a border, or defends inside.",
        CombatTokenKind::Navy => "Attacks from the sea, or defends a coastal province.",
        CombatTokenKind::Shinobi => {
            "Defends if you control the province, otherwise attacks it from inside."
        }
        CombatTokenKind::Blessing => {
            "Adds its strength to the token under it. On a raid, diplomacy or bluff the whole stack is illegal."
        }
        CombatTokenKind::Diplomacy => {
            "Discards every combat token in the province and on its borders (yours too) and places peace."
        }
        CombatTokenKind::Raid => {
            "If you have a shinobi there or control an adjacent non-peace province: discards every token there and on its borders, removes all control and places scorched earth. Otherwise it fizzles."
        }
        CombatTokenKind::Bluff => {
            "Strength 0. At reveal it goes back to your hand (Tiger's Feint excepted)."
        }
    }
}

pub fn special_id(kind: SpecialTokenKind) -> &'static str {
    match kind {
        SpecialTokenKind::Peace => "peace",
        SpecialTokenKind::ScorchedEarth => "scorched",
        SpecialTokenKind::HonorBonus => "honor_bonus",
        SpecialTokenKind::DefenseBonus => "defense_bonus",
        SpecialTokenKind::Shrine => "shrine",
        SpecialTokenKind::Harbor => "harbor",
        SpecialTokenKind::Battlefield => "battlefield",
    }
}

/// Effect of a special token on the board (SPEC §10).
pub fn special_does(kind: SpecialTokenKind) -> &'static str {
    match kind {
        SpecialTokenKind::Peace => {
            "Permanent. No combat tokens in or on the borders of this province; its controller can't attack out of it. Gives no adjacency for placement or raids (it still counts for objectives)."
        }
        SpecialTokenKind::ScorchedEarth => {
            "Permanent. Can't be controlled, attacked or entered. A region with scorched provinces is held by holding all its other provinces."
        }
        SpecialTokenKind::HonorBonus => "+2 honor to its controller at game end.",
        SpecialTokenKind::DefenseBonus => {
            "+2 defense in battle, and +1 honor to its controller at game end."
        }
        SpecialTokenKind::Shrine => {
            "No enemy tokens in or on the borders of this province. Its controller can still attack out of it."
        }
        SpecialTokenKind::Harbor => {
            "The province counts as coastal: navies may defend it and enemy navies may attack it."
        }
        SpecialTokenKind::Battlefield => "No raids or diplomacy in this province.",
    }
}

/// When a clan ability applies, and whether it is spent for the round once used.
/// `passive` abilities are never played by hand: they apply on their own (REQ-HAND-04).
pub struct AbilityTiming {
    pub when: &'static str,
    pub once_per_round: bool,
    pub passive: bool,
}

/// One line for the hand's ability card hover (REQ-HAND-04).
pub fn ability_summary(ability: AbilityId) -> &'static str {
    match ability {
        AbilityId::StonePatience => {
            "Defend a Shellwall province: gain 2 face-up control tokens instead of 1."
        }
        AbilityId::CourtlyGrace => "You win every battle tie.",
        AbilityId::CoiledMind => "Upkeep: draw 1 extra token, then return 1 to your pool.",
        AbilityId::Feint => "Your bluffs in your own provinces defend with strength 1.",
        AbilityId::AshSight => "Ignore a capital's printed defense when you attack it.",
        AbilityId::ManyEyes => "Look at 1 face-down enemy token at the start of your turn.",
        AbilityId::SwiftRotation => "Swap 2 of your board tokens at the start of your turn.",
    }
}

pub fn ability_timing(ability: AbilityId) -> AbilityTiming {
    let (when, once_per_round) = match ability {
        AbilityId::StonePatience => (
            "Automatic, once per round: resolution, when you successfully defend a Shellwall province.",
            true,
        ),
        AbilityId::CourtlyGrace => ("Automatic: every battle you take part in.", false),
        AbilityId::CoiledMind => (
            "Upkeep, once per round: after your draw you return 1 token to your pool.",
            true,
        ),
        AbilityId::Feint => (
            "Automatic: at reveal, for your bluffs inside provinces you control.",
            false,
        ),
        AbilityId::AshSight => ("Automatic: whenever you attack a capital.", false),
        AbilityId::ManyEyes | AbilityId::SwiftRotation => (
            "Placement, once per round: at the start of one of your turns, before you place.",
            true,
        ),
    };
    AbilityTiming {
        when,
        once_per_round,
        passive: when.starts_with("Automatic"),
    }
}

/// What the progress numbers of an objective count.
fn objective_unit(condition: &ObjectiveCondition) -> &'static str {
    match condition {
        ObjectiveCondition::CoastalProvinces { .. } => "coastal provinces",
        ObjectiveCondition::RegionsWithProvince { .. } => "regions with a province of yours",
        ObjectiveCondition::OtherClanCapital => "other clans' capitals",
        ObjectiveCondition::FewestProvinces => "provinces",
        ObjectiveCondition::Provinces { .. } => "provinces",
        ObjectiveCondition::ProvincesWithSpecialToken { .. } => "provinces with a special token",
        ObjectiveCondition::FaceUpControlTokens { .. } => "face-up control tokens",
        ObjectiveCondition::WholeHomeRegion => "home provinces (not scorched)",
        ObjectiveCondition::BlightProvinces { .. } => "Blight provinces",
        ObjectiveCondition::ProvincesInRegion { .. } => "provinces there",
        ObjectiveCondition::Flowers { .. } => "printed honor",
    }
}

/// The exact condition with live numbers, e.g. "4 / 6 coastal provinces now".
pub fn objective_progress_text(
    condition: &ObjectiveCondition,
    progress: &ObjectiveProgress,
) -> String {
    let unit = objective_unit(condition);
    match condition {
        ObjectiveCondition::FewestProvinces => format!(
            "You hold {} {unit}; the fewest any other player holds is {}",
            progress.current, progress.target
        ),
        _ => format!("{} / {} {unit} now", progress.current, progress.target),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_req_card_01_objective_progress_names_the_exact_numbers() {
        let progress = ObjectiveProgress {
            current: 4,
            target: 6,
            met: false,
        };
        let text =
            objective_progress_text(&ObjectiveCondition::CoastalProvinces { min: 6 }, &progress);
        assert_eq!(text, "4 / 6 coastal provinces now");
        let fewest = objective_progress_text(&ObjectiveCondition::FewestProvinces, &progress);
        assert!(fewest.contains('4') && fewest.contains('6'), "{fewest}");
    }

    #[test]
    fn test_req_ux_06_every_token_kind_has_placement_and_effect_text() {
        for kind in COMBAT_KINDS {
            assert!(!token_where(kind).is_empty());
            assert!(!token_does(kind).is_empty());
        }
    }
}
