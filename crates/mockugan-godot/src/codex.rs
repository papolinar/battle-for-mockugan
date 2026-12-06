//! The in-game Codex (REQ-WIKI-01..06). Pages are generated from the same content data
//! the engine runs on (clans, tokens, map, cards) plus prose in `data/codex/*.md`, so the
//! rules text can't drift from the data (REQ-WIKI-04). It is built from [`Rules`] alone:
//! no game state goes in, so no hidden information can come out (REQ-WIKI-03).
//!
//! Bodies are Godot BBCode. Names of provinces, regions, clans, abilities, cards and
//! tokens become `[url=<page id>]` links (REQ-WIKI-05); [`Codex::linkify`] does the same
//! for any UI text.

use crate::texts::{
    COMBAT_KINDS, ability_timing, kind_id, kind_title, special_does, special_id, token_does,
    token_where,
};
use mockugan_core::{ProvinceIx, Rules};
use mockugan_data::cards::{InitiativeKind, NeutralInitiative, PlayTiming};
use mockugan_data::ids::Clan;
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind};
use serde_json::{Value, json};
use std::fmt::Write;

/// Prose pages: (file stem, markdown). The stem is the page id after `rules/`.
const PROSE: [(&str, &str); 9] = [
    (
        "01-overview",
        include_str!("../../../data/codex/01-overview.md"),
    ),
    ("02-setup", include_str!("../../../data/codex/02-setup.md")),
    ("03-round", include_str!("../../../data/codex/03-round.md")),
    (
        "04-scoring",
        include_str!("../../../data/codex/04-scoring.md"),
    ),
    (
        "05-placement",
        include_str!("../../../data/codex/05-placement.md"),
    ),
    (
        "06-battles",
        include_str!("../../../data/codex/06-battles.md"),
    ),
    (
        "07-control",
        include_str!("../../../data/codex/07-control.md"),
    ),
    (
        "08-interface",
        include_str!("../../../data/codex/08-interface.md"),
    ),
    (
        "09-glossary",
        include_str!("../../../data/codex/09-glossary.md"),
    ),
];

pub const CATEGORIES: [&str; 9] = [
    "Rules",
    "Combat tokens",
    "Special tokens",
    "Clans",
    "Regions",
    "Provinces",
    "Region cards",
    "Objectives",
    "Other cards",
];

#[derive(Debug, Clone)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub category: &'static str,
    pub body: String,
    /// The card itself, for card pages (REQ-WIKI-11): kind, title, type_line, text,
    /// footer, values, background / sprite. The body then holds only what the card
    /// doesn't show.
    pub card: Option<Value>,
}

pub struct Codex {
    pub pages: Vec<Page>,
    /// (name, page id), longest name first so "Harbor Works" wins over "Harbor".
    names: Vec<(String, String)>,
}

pub fn province_page(id: &str) -> String {
    format!("province/{id}")
}

pub fn region_page(id: &str) -> String {
    format!("region/{id}")
}

pub fn clan_page(clan: Clan) -> String {
    format!("clan/{clan}")
}

pub fn card_page(id: &str) -> String {
    format!("card/{id}")
}

pub fn objective_page(id: &str) -> String {
    format!("objective/{id}")
}

pub fn token_page(kind: CombatTokenKind) -> String {
    format!("token/{}", kind_id(kind))
}

fn special_page(kind: SpecialTokenKind) -> String {
    format!("special/{}", special_id(kind))
}

pub fn special_title(kind: SpecialTokenKind) -> &'static str {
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

fn neutral_text(stat: NeutralInitiative) -> &'static str {
    match stat {
        NeutralInitiative::MostRegionCards => "most region cards held or played",
        NeutralInitiative::MostProvinces => "most provinces",
        NeutralInitiative::MostControlTokens => "most control tokens on the board",
    }
}

fn link(page: &str, text: &str) -> String {
    format!("[url={page}]{text}[/url]")
}

fn heading(text: &str) -> String {
    format!("\n[font_size=17][b]{text}[/b][/font_size]\n")
}

/// A picture at the top of a page (REQ-WIKI-08). GDScript (`Art.decorate`) turns
/// `{art:<kind>:<name>}` into the image, so the Codex names art without knowing files.
fn art(kind: &str, name: &str) -> String {
    format!("{{art:{kind}:{name}}}\n")
}

fn fact(label: &str, value: &str) -> String {
    format!("[color=#9aa4ad]{label}:[/color] {value}\n")
}

impl Codex {
    pub fn build(rules: &Rules) -> Self {
        let mut pages = Vec::new();
        for (stem, markdown) in PROSE {
            let (title, body) = markdown_to_bbcode(markdown);
            pages.push(Page {
                id: format!("rules/{stem}"),
                title,
                category: "Rules",
                card: None,
                body,
            });
        }
        pages.extend(token_pages(rules));
        pages.extend(clan_pages(rules));
        pages.extend(region_pages(rules));
        pages.extend(province_pages(rules));
        pages.extend(region_card_pages(rules));
        pages.extend(objective_pages(rules));
        pages.extend(other_card_pages(rules));
        let mut codex = Self {
            pages,
            names: link_names(rules),
        };
        codex.pages.insert(0, codex.home_page());
        for i in 0..codex.pages.len() {
            let page = &codex.pages[i];
            let body = codex.linkify_except(&page.body, &page.id);
            let card_text = page
                .card
                .as_ref()
                .and_then(|c| c["text"].as_str())
                .map(|text| codex.linkify_except(text, &page.id));
            codex.pages[i].body = body;
            if let (Some(Value::Object(card)), Some(text)) = (&mut codex.pages[i].card, card_text) {
                card.insert("text".into(), json!(text));
            }
        }
        codex
    }

    fn home_page(&self) -> Page {
        let mut body = String::from(
            "Rules, tokens, clans, the map and every card. Search above, or pick a page.\nThe Codex shows card [i]definitions[/i] only, never what another player holds.\n",
        );
        for category in CATEGORIES {
            body.push_str(&heading(category));
            let links: Vec<String> = self
                .pages
                .iter()
                .filter(|p| p.category == category)
                .map(|p| link(&p.id, &p.title))
                .collect();
            let separator = if category == "Rules" { "\n" } else { " · " };
            body.push_str(&links.join(separator));
            body.push('\n');
        }
        Page {
            id: "home".into(),
            title: "Codex".into(),
            category: "Rules",
            card: None,
            body,
        }
    }

    #[cfg(test)]
    pub fn page(&self, id: &str) -> Option<&Page> {
        self.pages.iter().find(|p| p.id == id)
    }

    /// Wraps every known name in `text` in a link to its page.
    pub fn linkify(&self, text: &str) -> String {
        self.linkify_except(text, "")
    }

    fn linkify_except(&self, text: &str, own_page: &str) -> String {
        let mut out = String::with_capacity(text.len() + 32);
        let mut rest = text;
        let mut previous: Option<char> = None;
        while let Some(c) = rest.chars().next() {
            if c == '[' || c == '{' {
                let skip = skip_markup(rest);
                out.push_str(&rest[..skip]);
                rest = &rest[skip..];
                previous = Some(']');
                continue;
            }
            if previous.is_none_or(|p| !p.is_ascii_alphanumeric())
                && let Some((name, page)) = self.names.iter().find(|(name, page)| {
                    page != own_page
                        && rest.starts_with(name.as_str())
                        && rest[name.len()..]
                            .chars()
                            .next()
                            .is_none_or(|next| !next.is_ascii_alphanumeric())
                })
            {
                out.push_str(&link(page, name));
                rest = &rest[name.len()..];
                previous = name.chars().last();
                continue;
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
            previous = Some(c);
        }
        out
    }

    pub fn to_json(&self) -> Value {
        json!({
            "categories": CATEGORIES,
            "pages": self.pages.iter().map(|p| json!({
                "id": p.id,
                "title": p.title,
                "category": p.category,
                "body": p.body,
                "card": p.card,
                "search": format!(
                    "{} {} {}",
                    p.title,
                    p.card.as_ref().and_then(|c| c["text"].as_str()).map(strip_markup).unwrap_or_default(),
                    strip_markup(&p.body)
                )
                .to_lowercase(),
            })).collect::<Vec<_>>(),
        })
    }
}

/// Length of the markup at the start of `text` that linkify must copy unchanged: a
/// whole `[url]...[/url]` or `[code]...[/code]`, an art marker `{...}`, else one `[tag]`.
fn skip_markup(text: &str) -> usize {
    if text.starts_with('{') {
        return text.find('}').map_or(text.len(), |end| end + 1);
    }
    for (open, close) in [("[url", "[/url]"), ("[code]", "[/code]")] {
        if text.starts_with(open) {
            return text.find(close).map_or(text.len(), |end| end + close.len());
        }
    }
    text.find(']').map_or(text.len(), |end| end + 1)
}

/// BBCode body as plain text, for search (tags and art markers removed).
pub fn strip_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '[' | '{' => in_tag = true,
            ']' | '}' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn link_names(rules: &Rules) -> Vec<(String, String)> {
    let data = &rules.data;
    let mut names: Vec<(String, String)> = Vec::new();
    let mut add = |name: &str, page: String| names.push((name.to_string(), page));
    for province in rules.provinces() {
        add(&province.name, province_page(province.id.as_str()));
    }
    for region in rules.regions() {
        add(&region.name, region_page(region.id.as_str()));
    }
    for clan in &data.clans {
        add(&clan.name, clan_page(clan.clan));
        add(&clan.ability_name, clan_page(clan.clan));
    }
    for card in &data.cards.region_cards {
        add(&card.name, card_page(card.id.as_str()));
    }
    for objective in &data.cards.objectives {
        add(&objective.name, objective_page(objective.id.as_str()));
    }
    for card in &data.cards.initiative {
        add(&card.name, "initiative".into());
    }
    add(&data.cards.scout.name, card_page("scout"));
    add(&data.cards.mystic.name, card_page("mystic"));
    add(&data.cards.first_player.name, card_page("first-player"));
    add("First-player card", card_page("first-player"));
    for kind in COMBAT_KINDS {
        add(kind_title(kind), token_page(kind));
    }
    for kind in SpecialTokenKind::ALL {
        add(special_title(kind), special_page(kind));
    }
    names.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
    names.dedup_by(|a, b| a.0 == b.0);
    names
}

fn token_pages(rules: &Rules) -> Vec<Page> {
    let data = &rules.data;
    let mut pages: Vec<Page> = COMBAT_KINDS
        .into_iter()
        .map(|kind| {
            let mix: Vec<String> = data
                .tokens
                .base_mix
                .iter()
                .filter(|s| s.kind == kind)
                .map(|s| {
                    if kind.has_strength() {
                        format!("{}× strength {}", s.count, s.strength)
                    } else {
                        format!("{}×", s.count)
                    }
                })
                .collect();
            let clan_tokens: Vec<String> = data
                .clans
                .iter()
                .filter(|c| c.clan_token.kind == kind)
                .map(|c| {
                    if kind.has_strength() {
                        format!("{} (strength {})", c.name, c.clan_token.strength)
                    } else {
                        c.name.clone()
                    }
                })
                .collect();
            let mut body = art("unit", kind_id(kind));
            body.push_str(&fact("Where", token_where(kind)));
            body.push_str(&fact("Does", token_does(kind)));
            body.push_str(&fact("In every clan's mix", &mix.join(", ")));
            if !clan_tokens.is_empty() {
                body.push_str(&fact("Extra clan token", &clan_tokens.join(", ")));
            }
            if kind == CombatTokenKind::Bluff {
                body.push_str("\nThe bluff starts in your hand and never goes into the pool.\n");
            }
            body.push_str("\nSee also: [url=rules/05-placement]Where tokens may go[/url].\n");
            Page {
                id: token_page(kind),
                title: kind_title(kind).into(),
                category: "Combat tokens",
                card: None,
                body,
            }
        })
        .collect();
    pages.extend(SpecialTokenKind::ALL.into_iter().map(|kind| {
        let supply = data.tokens.supply(kind);
        let mut body = art("icon", special_id(kind));
        body.push_str("Special token: at most 1 per province.\n");
        body.push_str(&fact("Effect", special_does(kind)));
        if let Some(supply) = supply {
            body.push_str(&fact("In the supply", &supply.count.to_string()));
        }
        Page {
            id: special_page(kind),
            title: special_title(kind).into(),
            category: "Special tokens",
            card: None,
            body,
        }
    }));
    pages
}

fn province_link(rules: &Rules, province: ProvinceIx) -> String {
    rules.province(province).map_or_else(String::new, |p| {
        link(&province_page(p.id.as_str()), &p.name)
    })
}

fn clan_pages(rules: &Rules) -> Vec<Page> {
    rules
        .data
        .clans
        .iter()
        .map(|clan| {
            let timing = ability_timing(clan.ability);
            let region = rules
                .home_region(clan.clan)
                .and_then(|r| rules.region(r))
                .map_or_else(String::new, |r| r.name.clone());
            let capital = rules
                .capital(clan.clan)
                .map_or_else(String::new, |p| province_link(rules, p));
            let mut mix: Vec<String> = rules
                .data
                .tokens
                .base_mix
                .iter()
                .map(|s| {
                    let face = crate::model::face_long(s.face());
                    format!("{}× {face}", s.count)
                })
                .collect();
            mix.push(format!(
                "1× {} (clan token)",
                crate::model::face_long(clan.clan_token)
            ));
            let banner = rules
                .data
                .cards
                .initiative
                .iter()
                .find(|c| c.kind == InitiativeKind::Clan(clan.clan))
                .map_or_else(String::new, |c| c.name.clone());
            let mut body = art("clan", &clan.clan.to_string());
            let _ = writeln!(body, "[i]{}[/i]", clan.theme);
            body.push_str(&heading(&format!("Ability: {}", clan.ability_name)));
            body.push_str(&clan.ability_text);
            body.push('\n');
            body.push_str(&fact("When", timing.when));
            body.push_str(&heading("Facts"));
            body.push_str(&fact("Home region", &region));
            body.push_str(&fact("Capital", &capital));
            body.push_str(&fact(
                "Clan token",
                &crate::model::face_long(clan.clan_token),
            ));
            body.push_str(&fact("Initiative card", &banner));
            body.push_str(&heading("Full token mix (27)"));
            body.push_str(&mix.join("\n"));
            body.push('\n');
            Page {
                id: clan_page(clan.clan),
                title: clan.name.clone(),
                category: "Clans",
                card: None,
                body,
            }
        })
        .collect()
}

fn region_pages(rules: &Rules) -> Vec<Page> {
    rules
        .regions()
        .iter()
        .map(|region| {
            let home = rules
                .data
                .clans
                .iter()
                .find(|c| c.home_region == region.id)
                .map_or_else(|| "Neutral".to_string(), |c| c.name.clone());
            let provinces: Vec<String> = region
                .provinces
                .iter()
                .map(|p| province_link(rules, *p))
                .collect();
            let cards: Vec<String> = region
                .cards
                .iter()
                .filter_map(|id| rules.region_card(id))
                .map(|c| c.name.clone())
                .collect();
            let mut body = art("banner", region.id.as_str());
            body.push_str(&fact("Home of", &home));
            body.push_str(&fact("Provinces", &provinces.join(", ")));
            if region.blight {
                body.push_str("\nBlight region: no region honor and no honor for face-up control tokens. Its province has printed defense 1.\n");
            } else {
                body.push_str("\nHold every province here that is not scorched to score 5 honor at the end and claim the region card.\n");
            }
            body.push_str(&heading("Region card"));
            body.push_str(&format!(
                "At setup this region gets 1 of these {} cards at random, face-down; the other leaves the game unseen. Which one it holds stays hidden until someone claims it.\n",
                cards.len()
            ));
            body.push_str(&cards.join(" or "));
            body.push('\n');
            Page {
                id: region_page(region.id.as_str()),
                title: region.name.clone(),
                category: "Regions",
                card: None,
                body,
            }
        })
        .collect()
}

fn province_pages(rules: &Rules) -> Vec<Page> {
    rules
        .provinces()
        .iter()
        .map(|province| {
            let region_rules = rules.region(province.region);
            let region = region_rules.map_or_else(String::new, |r| r.name.clone());
            let neighbors: Vec<String> = province
                .neighbors()
                .iter()
                .map(|n| province_link(rules, *n))
                .collect();
            let mut body = region_rules.map_or_else(String::new, |r| art("banner", r.id.as_str()));
            body.push_str(&fact("Region", &region));
            body.push_str(&fact("Honor", &province.flowers.to_string()));
            body.push_str(&fact("Printed defense", &province.defense.to_string()));
            body.push_str(&fact("Attributes", &province_attributes(province)));
            body.push_str(&fact("Borders", &neighbors.join(", ")));
            Page {
                id: province_page(province.id.as_str()),
                title: province.name.clone(),
                category: "Provinces",
                card: None,
                body,
            }
        })
        .collect()
}

/// Province facts other than honor and defense (REQ-TERM-01): coastal or landlocked,
/// capital, Blight.
pub fn province_attributes(province: &mockugan_core::rules::ProvinceRules) -> String {
    let mut attributes = vec![if province.coastal {
        "coastal (navies can attack and defend it)".to_string()
    } else {
        "landlocked".to_string()
    }];
    if let Some(clan) = province.capital_of {
        attributes.push(format!("capital of {clan}"));
    }
    if province.blight {
        attributes.push("Blight".into());
    }
    attributes.join(", ")
}

fn region_card_pages(rules: &Rules) -> Vec<Page> {
    rules
        .data
        .cards
        .region_cards
        .iter()
        .map(|card| {
            let region = rules
                .region_ix(&card.region)
                .and_then(|r| rules.region(r))
                .map_or_else(String::new, |r| r.name.clone());
            let timing = match card.play {
                PlayTiming::Upkeep => "Upkeep, in the region-card round. One use.",
                PlayTiming::PlacementWithSacrifice => {
                    "Start of your placement turn. Costs a sacrifice: remove 1 of your face-up control tokens (face-down if you have none). One use."
                }
            };
            let region_id = rules
                .region_ix(&card.region)
                .and_then(|r| rules.region(r))
                .map_or("", |r| r.id.as_str());
            let body = fact(
                "Claimed by",
                "whoever controls every non-scorched province of the region at resolution. An unplayed card returns (or passes to the new holder) when its holder loses the region.",
            );
            let kind = match card.play {
                PlayTiming::Upkeep => "region",
                PlayTiming::PlacementWithSacrifice => "blight",
            };
            Page {
                id: card_page(card.id.as_str()),
                title: card.name.clone(),
                category: "Region cards",
                card: Some(json!({
                    "kind": kind,
                    "title": card.name,
                    "type_line": format!("Region card · {region}"),
                    "text": card.text,
                    "footer": format!("[b]Play:[/b] {timing}"),
                    "background": format!("regions/{region_id}"),
                })),
                body,
            }
        })
        .collect()
}

fn objective_pages(rules: &Rules) -> Vec<Page> {
    rules
        .data
        .cards
        .objectives
        .iter()
        .map(|objective| {
            let mut body = fact(
                "Checked",
                "at game end. Thresholds are \"at least\"; more still counts.",
            );
            body.push_str("\nEach player keeps 1 of 2 dealt objectives, in secret.\n");
            Page {
                id: objective_page(objective.id.as_str()),
                title: objective.name.clone(),
                category: "Objectives",
                card: Some(json!({
                    "kind": "objective",
                    "title": objective.name,
                    "type_line": "Secret objective",
                    "text": objective.text,
                    "values": [{ "icon": "honor", "text": objective.honor.to_string() }],
                    "sprite": "scroll",
                })),
                body,
            }
        })
        .collect()
}

fn other_card_pages(rules: &Rules) -> Vec<Page> {
    let cards = &rules.data.cards;
    let player_card = |id: &str, card: &mockugan_data::cards::PlayerCard| {
        let body = fact(
            "Copies",
            &format!(
                "{} in the game, {} dealt to each player",
                card.count, card.per_player
            ),
        );
        Page {
            id: card_page(id),
            title: card.name.clone(),
            category: "Other cards",
            card: Some(json!({
                "kind": "player",
                "title": card.name,
                "type_line": "Player card",
                "text": card.text,
                "footer": "[b]Play:[/b] start of your placement turn, before you place. Played cards are gone.",
                "sprite": id,
            })),
            body,
        }
    };
    let mut initiative = art("card", "initiative");
    initiative.push_str(
        "From round 2, upkeep starts by revealing the top initiative card. The deck holds the banners of the clans in play plus neutral cards, 4 cards in all at setup.\n",
    );
    initiative.push_str(&heading("Clan banners"));
    initiative
        .push_str("The clan named becomes first player. If it isn't in play, nothing changes.\n");
    for card in &cards.initiative {
        if let InitiativeKind::Clan(clan) = card.kind {
            let _ = writeln!(initiative, "{}: {clan}", card.name);
        }
    }
    initiative.push_str(&heading("Neutral cards"));
    initiative.push_str("The leader in the stat becomes first player. Ties: the current first player drops out of the tie; among the rest the one seated closest before them in turn order wins.\n");
    for card in &cards.initiative {
        if let InitiativeKind::Neutral(stat) = card.kind {
            let _ = writeln!(initiative, "{}: {}", card.name, neutral_text(stat));
        }
    }
    vec![
        player_card("scout", &cards.scout),
        player_card("mystic", &cards.mystic),
        Page {
            id: card_page("first-player"),
            title: cards.first_player.name.clone(),
            category: "Other cards",
            card: Some(json!({
                "kind": "player",
                "title": cards.first_player.name,
                "type_line": "Player card",
                "text": cards.first_player.text,
                "sprite": "first_player",
            })),
            body: fact(
                "Held by",
                "the first player; it moves when first player changes.",
            ),
        },
        Page {
            id: "initiative".into(),
            title: "Initiative cards".into(),
            category: "Other cards",
            card: None,
            body: initiative,
        },
    ]
}

/// Converts a Codex markdown page: `# title`, `##`/`###` headings, `- ` lists,
/// `**bold**`, `[[page|text]]` links and `|` tables. Returns (title, BBCode body).
fn markdown_to_bbcode(markdown: &str) -> (String, String) {
    let mut title = String::new();
    let mut body = String::new();
    let mut table: Vec<Vec<String>> = Vec::new();
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('|') {
            let cells: Vec<String> = trimmed
                .trim_matches('|')
                .split('|')
                .map(|c| inline(c.trim()))
                .collect();
            if !cells
                .iter()
                .all(|c| c.chars().all(|ch| ch == '-' || ch == ':'))
            {
                table.push(cells);
            }
            continue;
        }
        if !table.is_empty() {
            body.push_str(&table_bbcode(&table));
            table.clear();
        }
        if let Some(text) = trimmed.strip_prefix("# ") {
            title = text.to_string();
        } else if let Some(text) = trimmed.strip_prefix("## ") {
            body.push_str(&heading(&inline(text)));
        } else if let Some(text) = trimmed.strip_prefix("### ") {
            let _ = writeln!(body, "[b]{}[/b]", inline(text));
        } else if let Some(text) = trimmed.strip_prefix("- ") {
            let _ = writeln!(body, "  •  {}", inline(text));
        } else {
            body.push_str(&inline(trimmed));
            body.push('\n');
        }
    }
    if !table.is_empty() {
        body.push_str(&table_bbcode(&table));
    }
    (title, body.trim().to_string() + "\n")
}

fn table_bbcode(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(1);
    let mut out = format!("[table={columns}]");
    for (i, row) in rows.iter().enumerate() {
        for column in 0..columns {
            let cell = row.get(column).map_or("", String::as_str);
            if i == 0 {
                let _ = write!(out, "[cell padding=2,3,14,3][b]{cell}[/b][/cell]");
            } else {
                let _ = write!(out, "[cell padding=2,3,14,3]{cell}[/cell]");
            }
        }
    }
    out.push_str("[/table]\n");
    out
}

/// `**bold**` and `[[page|text]]` inside one line.
fn inline(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[") {
        out.push_str(&bold(&rest[..start]));
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let inner = &after[..end];
        let (page, label) = inner.split_once('|').unwrap_or((inner, inner));
        out.push_str(&link(page, label));
        rest = &after[end + 2..];
    }
    out.push_str(&bold(rest));
    out
}

fn bold(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in text.split("**").enumerate() {
        if i % 2 == 1 {
            let _ = write!(out, "[b]{part}[/b]");
        } else {
            out.push_str(part);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codex() -> Codex {
        Codex::build(mockugan_core::rules().unwrap_or_else(|e| unreachable!("{e}")))
    }

    fn count(codex: &Codex, category: &str) -> usize {
        codex
            .pages
            .iter()
            .filter(|p| p.category == category)
            .count()
    }

    #[test]
    fn test_req_wiki_02_codex_has_every_required_page() {
        let codex = codex();
        assert_eq!(count(&codex, "Region cards"), 22);
        assert_eq!(count(&codex, "Objectives"), 12);
        assert_eq!(count(&codex, "Clans"), 7);
        assert_eq!(count(&codex, "Regions"), 11);
        assert_eq!(count(&codex, "Provinces"), 30);
        assert_eq!(count(&codex, "Combat tokens"), 7);
        assert_eq!(count(&codex, "Special tokens"), 7);
        for id in [
            "home",
            "card/scout",
            "card/mystic",
            "card/first-player",
            "initiative",
            "rules/03-round",
            "rules/04-scoring",
            "rules/09-glossary",
        ] {
            assert!(codex.page(id).is_some(), "missing {id}");
        }
        let mut ids: Vec<&str> = codex.pages.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        let total = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), total, "page ids are unique");
        assert!(codex.pages.iter().all(|p| !p.title.is_empty()));
    }

    #[test]
    fn test_req_wiki_04_card_and_clan_text_comes_from_the_data_files() {
        let rules = mockugan_core::rules().unwrap_or_else(|e| unreachable!("{e}"));
        let codex = codex();
        let plain = |id: &str| {
            let page = codex.page(id);
            let card = page
                .and_then(|p| p.card.as_ref())
                .and_then(|c| c["text"].as_str())
                .unwrap_or_default();
            strip_markup(&format!(
                "{card}\n{}",
                page.map(|p| p.body.as_str()).unwrap_or_default()
            ))
        };
        for card in &rules.data.cards.region_cards {
            assert!(
                plain(&card_page(card.id.as_str())).contains(&card.text),
                "{}",
                card.name
            );
        }
        for objective in &rules.data.cards.objectives {
            assert!(plain(&objective_page(objective.id.as_str())).contains(&objective.text));
        }
        for clan in &rules.data.clans {
            let page = plain(&clan_page(clan.clan));
            assert!(page.contains(&clan.ability_text), "{}", clan.name);
            assert!(page.contains("Full token mix (27)"));
        }
        assert!(plain("card/scout").contains(&rules.data.cards.scout.text));
    }

    #[test]
    fn test_req_wiki_09_special_tokens_listed_apart_from_combat_tokens() {
        let codex = codex();
        let category = |id: &str| codex.page(id).map(|p| p.category);
        assert_eq!(
            category(&token_page(CombatTokenKind::Army)),
            Some("Combat tokens")
        );
        for kind in SpecialTokenKind::ALL {
            assert_eq!(category(&special_page(kind)), Some("Special tokens"));
        }
        let home = &codex
            .page("home")
            .map(|p| p.body.clone())
            .unwrap_or_default();
        let combat = home.find("Combat tokens").unwrap_or(usize::MAX);
        let special = home.find("Special tokens").unwrap_or(usize::MAX);
        assert!(
            combat < special && special < usize::MAX,
            "two separate sections"
        );
    }

    /// Card pages carry the card itself; the body adds only what the card lacks.
    #[test]
    fn test_req_wiki_11_card_pages_show_the_card_then_only_extras() {
        let codex = codex();
        let card_pages = codex
            .pages
            .iter()
            .filter(|p| ["Region cards", "Objectives", "Other cards"].contains(&p.category))
            .filter(|p| p.id != "initiative");
        let mut seen = 0;
        for page in card_pages {
            let card = page
                .card
                .as_ref()
                .unwrap_or_else(|| unreachable!("{} has no card", page.id));
            let text = strip_markup(card["text"].as_str().unwrap_or_default());
            assert!(!text.is_empty(), "{}", page.id);
            assert_eq!(card["title"], page.title.as_str());
            assert!(
                !strip_markup(&page.body).contains(&text),
                "{} repeats the card text",
                page.id
            );
            seen += 1;
        }
        assert_eq!(seen, 22 + 12 + 3);
    }

    /// The Codex is built from `Rules` alone, so it can't hold a game's hidden state;
    /// a region page names both candidate cards, never which one is in play.
    #[test]
    fn test_req_wiki_03_codex_shows_definitions_only() {
        let rules = mockugan_core::rules().unwrap_or_else(|e| unreachable!("{e}"));
        let codex = codex();
        for region in rules.regions() {
            let page = codex.page(&region_page(region.id.as_str()));
            let body = page.map(|p| strip_markup(&p.body)).unwrap_or_default();
            for card in &region.cards {
                let name = rules.region_card(card).map_or("", |c| c.name.as_str());
                assert!(body.contains(name), "{} lists {name}", region.name);
            }
        }
        assert_eq!(
            Codex::build(rules).to_json(),
            codex.to_json(),
            "same every game"
        );
    }

    #[test]
    fn test_req_wiki_05_names_link_to_their_pages() {
        let codex = codex();
        let text =
            codex.linkify("Tiger placed Army 3 from Goldfield into Pridehold; Harbor Works played");
        assert!(text.contains("[url=clan/Tiger]Tiger[/url]"), "{text}");
        assert!(text.contains("[url=token/army]Army[/url]"), "{text}");
        assert!(
            text.contains("[url=province/goldfield]Goldfield[/url]"),
            "{text}"
        );
        assert!(
            text.contains("[url=card/T02]Harbor Works[/url]"),
            "longest name wins: {text}"
        );
        assert!(!text.contains("[url=special/harbor]"), "{text}");
        let twice = codex.linkify(&text);
        assert_eq!(twice, text, "existing links are left alone");
        assert_eq!(codex.linkify("Tigers"), "Tigers", "whole words only");
        let clan = codex
            .page("clan/Tiger")
            .map(|p| p.body.clone())
            .unwrap_or_default();
        assert!(!clan.contains("[url=clan/Tiger]"), "no self-links");
    }

    #[test]
    fn test_req_wiki_05_every_link_points_at_a_page() {
        let codex = codex();
        for page in &codex.pages {
            let mut rest = page.body.as_str();
            while let Some(start) = rest.find("[url=") {
                let after = &rest[start + 5..];
                let end = after.find(']').unwrap_or(after.len());
                let target = &after[..end];
                assert!(
                    codex.page(target).is_some(),
                    "{} links to {target}",
                    page.id
                );
                rest = &after[end..];
            }
        }
    }

    #[test]
    fn test_req_wiki_04_markdown_converts_headings_lists_links_tables() {
        let (title, body) = markdown_to_bbcode(
            "# T\n## H\n- **a** [[rules/x|X]]\n| A | B |\n|---|---|\n| 1 | 2 |\n",
        );
        assert_eq!(title, "T");
        assert!(body.contains("[b]H[/b]"));
        assert!(body.contains("[b]a[/b] [url=rules/x]X[/url]"));
        assert!(body.contains("[table=2]"));
        assert!(body.contains("[cell padding=2,3,14,3]1[/cell]"));
        assert!(!body.contains("---"));
    }
}
