//! AI tournaments: win rates per level, per clan and per player count, plus decision
//! times, written as a Markdown report.

use mockugan_ai::{Ai, Level, new_ai, play_game};
use mockugan_core::rng::GameRng;
use mockugan_core::{
    AbilityUse, Action, GameConfig, GameState, PlayerView, determinize, is_type_legal_now,
};
use mockugan_data::ids::Clan;
use mockugan_data::tokens::CombatTokenKind;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Which levels sit at the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lineup {
    /// Two levels, alternating seats (rotated every game).
    HeadToHead(Level, Level),
    /// Every seat the same level (clan balance).
    All(Level),
}

impl Lineup {
    fn name(self) -> String {
        match self {
            Lineup::HeadToHead(a, b) => format!("{a} vs {b}"),
            Lineup::All(level) => format!("all {level}"),
        }
    }

    fn levels(self, players: usize, game: u64) -> Vec<Level> {
        (0..players)
            .map(|seat| match self {
                Lineup::HeadToHead(a, b) => {
                    if (seat as u64 + game).is_multiple_of(2) {
                        a
                    } else {
                        b
                    }
                }
                Lineup::All(level) => level,
            })
            .collect()
    }
}

/// Wins (shared wins split) and seats taken.
#[derive(Debug, Default, Clone, Copy)]
struct Tally {
    wins: f64,
    seats: u64,
}

impl Tally {
    fn rate(self) -> f64 {
        100.0 * self.wins / self.seats.max(1) as f64
    }
}

#[derive(Debug, Default)]
struct Batch {
    games: u64,
    by_level: BTreeMap<Level, Tally>,
    by_clan: BTreeMap<Clan, Tally>,
    score_by_level: BTreeMap<Level, (u64, u64)>,
}

/// Decision times and chosen action kinds per level.
#[derive(Debug, Default)]
pub struct Timings {
    samples: BTreeMap<(Level, usize), Vec<Duration>>,
    /// Per level: seats played and counts per behavior column.
    behavior: BTreeMap<Level, (u64, [u64; BEHAVIORS.len()])>,
}

const BEHAVIORS: [&str; 7] = [
    "scout",
    "mystic",
    "first-player card",
    "region card",
    "clan ability",
    "type-illegal placement",
    "bluff token placed",
];

impl Timings {
    fn record(&mut self, level: Level, players: usize, took: Duration) {
        self.samples.entry((level, players)).or_default().push(took);
    }

    fn count(&mut self, level: Level, view: &PlayerView, action: &Action) {
        let column = match action {
            Action::PlayScout(_) => Some(0),
            Action::PlayMystic(_) => Some(1),
            Action::UseFirstPlayerCard(_) => Some(2),
            Action::PlayRegionCard { .. } => Some(3),
            Action::UseClanAbility(AbilityUse::ManyEyes(_) | AbilityUse::SwiftRotation(..)) => {
                Some(4)
            }
            Action::PlaceToken { token, .. } | Action::PlaceBlessing { token, .. } => {
                let bluff = view
                    .hand
                    .iter()
                    .any(|(t, f)| t == token && f.kind == CombatTokenKind::Bluff);
                let honest = determinize(view, 0)
                    .is_ok_and(|world| is_type_legal_now(&world, view.me, action));
                if bluff {
                    Some(6)
                } else if honest {
                    None
                } else {
                    Some(5)
                }
            }
            _ => None,
        };
        let entry = self.behavior.entry(level).or_default();
        if let Some(column) = column
            && let Some(slot) = entry.1.get_mut(column)
        {
            *slot += 1;
        }
    }

    fn seat_played(&mut self, level: Level) {
        self.behavior.entry(level).or_default().0 += 1;
    }
}

/// Wraps a bot and times each decision.
struct Timed {
    inner: Box<dyn Ai>,
    players: usize,
    timings: Rc<RefCell<Timings>>,
}

impl Ai for Timed {
    fn level(&self) -> Level {
        self.inner.level()
    }

    fn decide(&mut self, view: &PlayerView) -> Option<Action> {
        let start = Instant::now();
        let action = self.inner.decide(view);
        let took = start.elapsed();
        let mut timings = self.timings.borrow_mut();
        timings.record(self.inner.level(), self.players, took);
        if let Some(action) = &action {
            timings.count(self.inner.level(), view, action);
        }
        action
    }

    fn intent(&self, view: &PlayerView) -> mockugan_ai::Intent {
        self.inner.intent(view)
    }
}

pub struct Options {
    pub games: u64,
    pub player_counts: Vec<usize>,
    pub seed: u64,
}

fn random_clans(players: usize, rng: &mut GameRng) -> Vec<Clan> {
    let mut clans = Clan::ALL.to_vec();
    rng.shuffle(&mut clans);
    clans.truncate(players);
    clans
}

fn run_batch(
    lineup: Lineup,
    players: usize,
    options: &Options,
    timings: &Rc<RefCell<Timings>>,
) -> Result<Batch, String> {
    let mut batch = Batch::default();
    for game in 0..options.games {
        let seed = options
            .seed
            .wrapping_mul(1_000_003)
            .wrapping_add(game)
            .wrapping_add((players as u64) << 32);
        let mut rng = GameRng::seeded(seed ^ 0x5eed);
        let clans = random_clans(players, &mut rng);
        let levels = lineup.levels(players, game);
        let mut bots: Vec<Box<dyn Ai>> = levels
            .iter()
            .enumerate()
            .map(|(seat, level)| {
                Box::new(Timed {
                    inner: new_ai(*level, seed.wrapping_add(seat as u64 * 7919)),
                    players,
                    timings: Rc::clone(timings),
                }) as Box<dyn Ai>
            })
            .collect();
        let state = play_game(GameConfig { clans }, seed, &mut bots, |_, _, _| {})
            .map_err(|e| format!("{} {players}p seed {seed}: {e:?}", lineup.name()))?;
        batch.add(&state, &levels);
        for level in &levels {
            timings.borrow_mut().seat_played(*level);
        }
    }
    Ok(batch)
}

impl Batch {
    fn add(&mut self, state: &GameState, levels: &[Level]) {
        self.games += 1;
        let Some(result) = state.result() else {
            return;
        };
        let share = 1.0 / result.winners.len().max(1) as f64;
        for line in &result.scores {
            let won = result.winners.contains(&line.player);
            let level = levels.get(line.player.index()).copied();
            if let Some(level) = level {
                let tally = self.by_level.entry(level).or_default();
                tally.seats += 1;
                let score = self.score_by_level.entry(level).or_default();
                score.0 += u64::from(line.total);
                score.1 += 1;
                if won {
                    tally.wins += share;
                }
            }
            if let Some(clan) = state.clan(line.player) {
                let tally = self.by_clan.entry(clan).or_default();
                tally.seats += 1;
                if won {
                    tally.wins += share;
                }
            }
        }
    }
}

/// Runs every lineup for every player count and returns the Markdown report.
pub fn run(options: &Options) -> Result<String, String> {
    let lineups = [
        Lineup::HeadToHead(Level::Easy, Level::Random),
        Lineup::HeadToHead(Level::Medium, Level::Easy),
        Lineup::HeadToHead(Level::Medium, Level::Random),
        Lineup::All(Level::Medium),
    ];
    let timings = Rc::new(RefCell::new(Timings::default()));
    let mut level_rows = String::new();
    let mut clan_rows: BTreeMap<Clan, Vec<String>> = BTreeMap::new();
    for &players in &options.player_counts {
        for lineup in lineups {
            let started = Instant::now();
            let batch = run_batch(lineup, players, options, &timings)?;
            eprintln!(
                "{players}p {}: {} games in {:.1}s",
                lineup.name(),
                batch.games,
                started.elapsed().as_secs_f64()
            );
            match lineup {
                Lineup::HeadToHead(a, b) => {
                    let row = |level: Level| {
                        let tally = batch.by_level.get(&level).copied().unwrap_or_default();
                        let (total, count) =
                            batch.score_by_level.get(&level).copied().unwrap_or((0, 1));
                        (tally.rate(), total as f64 / count.max(1) as f64)
                    };
                    let ((rate_a, score_a), (rate_b, score_b)) = (row(a), row(b));
                    let _ = writeln!(
                        level_rows,
                        "| {players} | {a} vs {b} | {} | {rate_a:.1}% | {rate_b:.1}% | {:.1}% | {score_a:.1} / {score_b:.1} |",
                        batch.games,
                        100.0 / players as f64
                    );
                }
                Lineup::All(_) => {
                    for clan in Clan::ALL {
                        let tally = batch.by_clan.get(&clan).copied().unwrap_or_default();
                        clan_rows.entry(clan).or_default().push(format!(
                            "{:.0}% ({})",
                            tally.rate(),
                            tally.seats
                        ));
                    }
                }
            }
        }
    }
    Ok(report(options, &level_rows, &clan_rows, &timings.borrow()))
}

fn report(
    options: &Options,
    level_rows: &str,
    clan_rows: &BTreeMap<Clan, Vec<String>>,
    timings: &Timings,
) -> String {
    let mut out = String::new();
    let counts: Vec<String> = options
        .player_counts
        .iter()
        .map(|p| format!("{p}p"))
        .collect();
    let plain: Vec<String> = options
        .player_counts
        .iter()
        .map(ToString::to_string)
        .collect();
    let _ = writeln!(out, "# AI tournament report\n");
    let _ = writeln!(
        out,
        "Generated by `cargo run --release -p mockugan-sim -- --tournament --games {} --players {} --seed {}`. {} games per lineup and player count; clans random; seats rotate between the two levels every game. Shared wins count as a fraction.\n",
        options.games,
        if options.player_counts.len() == 4 {
            "all".to_string()
        } else {
            plain.join(",")
        },
        options.seed,
        options.games
    );
    let _ = writeln!(out, "## Win rate per level\n");
    let _ = writeln!(
        out,
        "Win rate per seat. \"Even\" is what every seat would get if the levels were equal.\n"
    );
    let _ = writeln!(
        out,
        "| Players | Lineup | Games | First level | Second level | Even | Avg score |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|---|");
    out.push_str(level_rows);
    let _ = writeln!(out, "\n## Win rate per clan (all Medium)\n");
    let _ = writeln!(out, "Win rate per seat (seats in brackets).\n");
    let _ = writeln!(out, "| Clan | {} |", counts.join(" | "));
    let _ = writeln!(
        out,
        "|---|{}",
        counts.iter().map(|_| "---|").collect::<String>()
    );
    for (clan, cells) in clan_rows {
        let _ = writeln!(out, "| {clan} | {} |", cells.join(" | "));
    }
    let _ = writeln!(out, "\n## Behavior per seat and game\n");
    let _ = writeln!(out, "| Level | {} |", BEHAVIORS.join(" | "));
    let _ = writeln!(
        out,
        "|---|{}",
        BEHAVIORS.iter().map(|_| "---|").collect::<String>()
    );
    for (level, (seats, counts)) in &timings.behavior {
        let cells: Vec<String> = counts
            .iter()
            .map(|c| format!("{:.2}", *c as f64 / (*seats).max(1) as f64))
            .collect();
        let _ = writeln!(out, "| {level} | {} |", cells.join(" | "));
    }
    let _ = writeln!(out, "\n## Decision time (desktop release build)\n");
    let _ = writeln!(
        out,
        "| Level | Players | Decisions | p50 ms | p99 ms | max ms |"
    );
    let _ = writeln!(out, "|---|---|---|---|---|---|");
    for ((level, players), samples) in &timings.samples {
        let mut sorted = samples.clone();
        sorted.sort_unstable();
        let at = |q: f64| {
            let index = ((sorted.len() as f64 - 1.0) * q).round() as usize;
            sorted.get(index).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
        };
        let _ = writeln!(
            out,
            "| {level} | {players} | {} | {:.2} | {:.2} | {:.2} |",
            sorted.len(),
            at(0.5),
            at(0.99),
            at(1.0)
        );
    }
    out
}
