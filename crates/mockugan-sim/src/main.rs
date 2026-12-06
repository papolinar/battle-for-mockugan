//! Headless CLI: plays random-vs-random games and prints scores and simple stats, or
//! runs an AI tournament and writes a Markdown report.
//!
//! Usage: `mockugan-sim [--games N] [--players 2-5|all] [--seed S] [--bluff PCT] [--verbose]`
//! or `mockugan-sim --tournament [--games N] [--players ...] [--seed S] [--report PATH]`

mod tournament;

use mockugan_core::random_play::{RandomGame, play_random_game};
use mockugan_core::rng::GameRng;
use mockugan_core::{Action, Event, GameConfig};
use mockugan_data::ids::Clan;
use std::collections::BTreeMap;
use std::process::ExitCode;

#[derive(Debug, Clone)]
struct Options {
    games: u64,
    player_counts: Vec<usize>,
    seed: u64,
    bluff_percent: usize,
    verbose: bool,
    tournament: bool,
    report: Option<String>,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        games: 100,
        player_counts: vec![2, 3, 4, 5],
        seed: 1,
        bluff_percent: 10,
        verbose: false,
        tournament: false,
        report: None,
    };
    let mut args = args.peekable();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--games" => options.games = parse(&value()?)?,
            "--seed" => options.seed = parse(&value()?)?,
            "--bluff" => options.bluff_percent = parse(&value()?)?,
            "--players" => {
                let value = value()?;
                options.player_counts = if value == "all" {
                    vec![2, 3, 4, 5]
                } else {
                    vec![parse(&value)?]
                };
            }
            "--verbose" => options.verbose = true,
            "--tournament" => options.tournament = true,
            "--report" => options.report = Some(value()?),
            "--help" | "-h" => {
                return Err(
                    "usage: mockugan-sim [--games N] [--players 2-5|all] [--seed S] [--bluff PCT] [--verbose]\n       mockugan-sim --tournament [--games N] [--players 2-5|all] [--seed S] [--report PATH]"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(options)
}

fn parse<T: std::str::FromStr>(text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("not a number: {text}"))
}

/// Totals over a batch of games with one player count.
#[derive(Debug, Default)]
struct Stats {
    games: u64,
    actions: u64,
    battles: u64,
    raids: u64,
    peace: u64,
    region_cards: u64,
    player_cards: u64,
    abilities: u64,
    shared_wins: u64,
    winning_score: u64,
    all_scores: u64,
    scores_counted: u64,
    wins_by_clan: BTreeMap<Clan, f64>,
    seats_by_clan: BTreeMap<Clan, u64>,
    wins_by_seat: BTreeMap<u8, f64>,
}

impl Stats {
    fn add(&mut self, game: &RandomGame) {
        self.games += 1;
        self.actions += game.replay.actions.len() as u64;
        for (_, action) in &game.replay.actions {
            match action {
                Action::PlayRegionCard { .. } => self.region_cards += 1,
                Action::PlayScout(_) | Action::PlayMystic(_) | Action::UseFirstPlayerCard(_) => {
                    self.player_cards += 1;
                }
                Action::UseClanAbility(_) => self.abilities += 1,
                _ => {}
            }
        }
        for event in &game.events {
            match event {
                Event::BattleResolved { .. } => self.battles += 1,
                Event::RaidTriggered { .. } => self.raids += 1,
                Event::DiplomacyResolved { .. } => self.peace += 1,
                Event::AbilityTriggered { .. } => self.abilities += 1,
                _ => {}
            }
        }
        let Some(result) = game.state.result() else {
            return;
        };
        if result.winners.len() > 1 {
            self.shared_wins += 1;
        }
        let share = 1.0 / result.winners.len().max(1) as f64;
        for line in &result.scores {
            self.all_scores += u64::from(line.total);
            self.scores_counted += 1;
            if let Some(clan) = game.state.clan(line.player) {
                *self.seats_by_clan.entry(clan).or_default() += 1;
                if result.winners.contains(&line.player) {
                    self.winning_score += u64::from(line.total);
                    *self.wins_by_seat.entry(line.player.0).or_default() += share;
                    *self.wins_by_clan.entry(clan).or_default() += share;
                }
            }
        }
    }

    fn print(&self, players: usize) {
        let games = self.games.max(1) as f64;
        println!("== {players} players, {} games ==", self.games);
        println!(
            "  avg actions {:.0}, battles {:.1}, raids {:.1}, peace {:.1} per game",
            self.actions as f64 / games,
            self.battles as f64 / games,
            self.raids as f64 / games,
            self.peace as f64 / games
        );
        println!(
            "  region cards {:.1}, scout/mystic/first-player {:.1}, clan abilities {:.1} per game",
            self.region_cards as f64 / games,
            self.player_cards as f64 / games,
            self.abilities as f64 / games
        );
        println!(
            "  avg score {:.1}, avg winning score {:.1}, shared wins {}",
            self.all_scores as f64 / self.scores_counted.max(1) as f64,
            self.winning_score as f64 / games,
            self.shared_wins
        );
        let rates: Vec<String> = self
            .seats_by_clan
            .iter()
            .map(|(clan, seats)| {
                let wins = self.wins_by_clan.get(clan).copied().unwrap_or(0.0);
                format!("{clan} {:.0}%", 100.0 * wins / (*seats).max(1) as f64)
            })
            .collect();
        println!("  win rate by clan: {}", rates.join(", "));
        let seats: Vec<String> = self
            .wins_by_seat
            .iter()
            .map(|(seat, wins)| format!("seat {seat} {:.0}%", 100.0 * wins / games))
            .collect();
        println!("  win rate by seat: {}", seats.join(", "));
    }
}

fn random_clans(players: usize, rng: &mut GameRng) -> Vec<Clan> {
    let mut clans = Clan::ALL.to_vec();
    rng.shuffle(&mut clans);
    clans.truncate(players);
    clans
}

fn run(options: &Options) -> Result<(), String> {
    for &players in &options.player_counts {
        let mut stats = Stats::default();
        for game in 0..options.games {
            let seed = options.seed.wrapping_mul(1_000_003).wrapping_add(game);
            let mut seat_rng = GameRng::seeded(seed ^ 0x5eed);
            let config = GameConfig {
                clans: random_clans(players, &mut seat_rng),
            };
            let finished =
                play_random_game(config, seed, seed.wrapping_add(1), options.bluff_percent)
                    .map_err(|error| format!("{players}p game seed {seed}: {error:?}"))?;
            if options.verbose
                && let Some(result) = finished.state.result()
            {
                let line: Vec<String> = result
                    .scores
                    .iter()
                    .map(|s| {
                        let clan = finished
                            .state
                            .clan(s.player)
                            .map_or("?".into(), |c| c.to_string());
                        format!("{clan} {}", s.total)
                    })
                    .collect();
                println!(
                    "seed {seed}: {} | winners {:?}",
                    line.join(", "),
                    result.winners
                );
            }
            stats.add(&finished);
        }
        stats.print(players);
    }
    Ok(())
}

fn run_tournament(options: &Options) -> Result<(), String> {
    let report = tournament::run(&tournament::Options {
        games: options.games,
        player_counts: options.player_counts.clone(),
        seed: options.seed,
    })?;
    match &options.report {
        Some(path) => std::fs::write(path, &report).map_err(|e| format!("{path}: {e}")),
        None => {
            print!("{report}");
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let options = match parse_args(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let outcome = if options.tournament {
        run_tournament(&options)
    } else {
        run(&options)
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
