//! One single-player game: the engine state, the human's seat and a bot per other seat
//! (REQ-SP-02). This is the server side of the UI: it holds the full `GameState`, hands
//! the UI only the human's view and redacted events (REQ-ARC-04), and runs bots one
//! action at a time so the UI can pace them across frames (REQ-SP-03).

use mockugan_ai::{Ai, Intent, Level, new_ai};
use mockugan_core::rng::GameRng;
use mockugan_core::{
    Action, DevAction, DevReveal, Event, GameConfig, GameState, MAX_PLAYERS, MIN_PLAYERS, PlayerId,
    PlayerView, apply, is_dev_game, is_type_legal_now, legal_actions, new_game, reveal_all, view,
};
use mockugan_data::ids::Clan;
use serde::{Deserialize, Serialize};

/// Save format version (REQ-SP-04). A save is a replay: seats, seed and every action
/// in order (REQ-ARC-03), so it stays small and never stores hidden state twice.
pub const SAVE_VERSION: u32 = 1;

/// An autosave. `engine` records the build that wrote it; replays depend on the rules
/// and map order, so a save from another build may fail to load (it is then rejected,
/// never half-loaded).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFile {
    pub version: u32,
    pub engine: String,
    pub seed: u64,
    pub seats: Vec<SavedSeat>,
    pub actions: Vec<(PlayerId, Action)>,
    /// Dev mode was used (REQ-DEV-01). Also implied by a `Dev` action in `actions`;
    /// kept here so a save list can show it without replaying.
    #[serde(default)]
    pub dev_game: bool,
    /// How many times the player used undo (REQ-SP-05). The undo itself is not an
    /// action (the save is the cut list), so the count travels separately and the
    /// game stays marked as an undone game.
    #[serde(default)]
    pub undos: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedSeat {
    pub clan: Clan,
    /// `None` for the human seat; otherwise the level name ("Easy", "Medium").
    pub level: Option<String>,
}

/// Bot level by its display name.
pub fn parse_level(text: &str) -> Result<Option<Level>, String> {
    match text {
        "" | "human" => Ok(None),
        other => Level::ALL
            .into_iter()
            .find(|level| level.to_string() == other)
            .map(Some)
            .ok_or_else(|| format!("unknown level {other}")),
    }
}

/// One seat of the new-game screen (REQ-SP-01). `clan: None` = random.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatSetup {
    pub clan: Option<Clan>,
    /// `None` for the human seat.
    pub level: Option<Level>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSetup {
    /// Seat 0 is the human; the rest are bots.
    pub seats: Vec<SeatSetup>,
    pub seed: u64,
}

/// Who the game waits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    Human,
    Bot(PlayerId),
    /// Game over (or, defensively, nobody can act).
    Nobody,
}

pub struct Session {
    state: GameState,
    seed: u64,
    human: PlayerId,
    bots: Vec<Option<Box<dyn Ai>>>,
    levels: Vec<Option<Level>>,
    clans: Vec<Clan>,
    /// Every action applied so far, for the autosave.
    history: Vec<(PlayerId, Action)>,
    /// The human's legal actions right now; the UI picks one by index.
    human_actions: Vec<Action>,
    /// History length and round just before the human's latest placement-phase
    /// action: where an undo goes back to (REQ-SP-05).
    undo_point: Option<(usize, u8)>,
    /// Undos used in this game so far (REQ-SP-05).
    undos: u32,
}

/// Parses the new-game seed box: a number is used as is, other text is hashed, so
/// "dragon" is a valid, repeatable seed.
pub fn parse_seed(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some(text.parse().unwrap_or_else(|_| {
        text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }))
}

/// Fills random seats with clans nobody picked, seeded so a seed repeats its clans.
fn resolve_clans(seats: &[SeatSetup], seed: u64) -> Result<Vec<Clan>, String> {
    let chosen: Vec<Clan> = seats.iter().filter_map(|s| s.clan).collect();
    for (i, clan) in chosen.iter().enumerate() {
        if chosen.iter().skip(i + 1).any(|c| c == clan) {
            return Err(format!("{clan} is picked for two seats"));
        }
    }
    let mut free: Vec<Clan> = Clan::ALL
        .into_iter()
        .filter(|c| !chosen.contains(c))
        .collect();
    let mut rng = GameRng::seeded(seed ^ 0x5eed_c1a5);
    rng.shuffle(&mut free);
    let mut free = free.into_iter();
    seats
        .iter()
        .map(|seat| {
            seat.clan
                .or_else(|| free.next())
                .ok_or_else(|| "not enough clans".to_string())
        })
        .collect()
}

impl Session {
    pub fn new(setup: &SessionSetup) -> Result<Self, String> {
        let players = setup.seats.len();
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&players) {
            return Err(format!(
                "{players} players; pick {MIN_PLAYERS} to {MAX_PLAYERS}"
            ));
        }
        if setup.seats.first().is_none_or(|s| s.level.is_some())
            || setup.seats.iter().skip(1).any(|s| s.level.is_none())
        {
            return Err("seat 0 must be the human and the others bots".into());
        }
        let clans = resolve_clans(&setup.seats, setup.seed)?;
        let state = new_game(
            GameConfig {
                clans: clans.clone(),
            },
            setup.seed,
        )
        .map_err(|error| error.to_string())?;
        let levels: Vec<Option<Level>> = setup.seats.iter().map(|s| s.level).collect();
        let bots = levels
            .iter()
            .enumerate()
            .map(|(seat, level)| level.map(|level| new_ai(level, bot_seed(setup.seed, seat))))
            .collect();
        let mut session = Self {
            state,
            seed: setup.seed,
            human: PlayerId(0),
            bots,
            levels,
            clans,
            history: Vec::new(),
            human_actions: Vec::new(),
            undo_point: None,
            undos: 0,
        };
        session.refresh_human_actions();
        Ok(session)
    }

    /// The game so far as a save file (REQ-SP-04).
    pub fn save(&self) -> SaveFile {
        SaveFile {
            version: SAVE_VERSION,
            engine: mockugan_core::engine_banner(),
            seed: self.seed,
            seats: self
                .clans
                .iter()
                .zip(&self.levels)
                .map(|(clan, level)| SavedSeat {
                    clan: *clan,
                    level: level.map(|l| l.to_string()),
                })
                .collect(),
            actions: self.history.clone(),
            dev_game: is_dev_game(&self.state),
            undos: self.undos,
        }
    }

    /// Rebuilds a game from a save by replaying its actions. Returns the session and
    /// every event so far, redacted for the human (for the log). Bots decide from the
    /// view and their seed only, so play continues exactly as it would have (REQ-AI-07).
    #[cfg(test)]
    pub fn restore(save: &SaveFile) -> Result<(Self, Vec<Event>), String> {
        let mut events = Vec::new();
        let session = Self::restore_with(save, |_, mut new| events.append(&mut new))?;
        Ok((session, events))
    }

    /// Like [`Self::restore`], calling `after_step` with the session and the (redacted)
    /// events after each replayed action.
    pub fn restore_with(
        save: &SaveFile,
        mut after_step: impl FnMut(&Self, Vec<Event>),
    ) -> Result<Self, String> {
        if save.version != SAVE_VERSION {
            return Err(format!(
                "save format {} is not supported (expected {SAVE_VERSION})",
                save.version
            ));
        }
        let seats = save
            .seats
            .iter()
            .map(|seat| {
                Ok(SeatSetup {
                    clan: Some(seat.clan),
                    level: parse_level(seat.level.as_deref().unwrap_or_default())?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let mut session = Self::new(&SessionSetup {
            seats,
            seed: save.seed,
        })?;
        for (step, (player, action)) in save.actions.iter().enumerate() {
            let new = session
                .apply(*player, action)
                .map_err(|e| format!("save does not replay at step {step}: {e}"))?;
            after_step(&session, new);
        }
        session.undos = save.undos;
        Ok(session)
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn level(&self, player: PlayerId) -> Option<Level> {
        self.levels.get(player.index()).copied().flatten()
    }

    pub fn view(&self) -> PlayerView {
        view(&self.state, self.human)
    }

    /// Full state, for tests that check nothing hidden reaches the UI.
    #[cfg(test)]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    pub fn human_actions(&self) -> &[Action] {
        &self.human_actions
    }

    /// Whether the human's placement would be legal for its token type right now; a
    /// `false` gets a warning in the UI (REQ-LEG-05, human only).
    pub fn type_legal(&self, action: &Action) -> bool {
        is_type_legal_now(&self.state, self.human, action)
    }

    /// The human goes first when several players may act at once (objective choice),
    /// so a click on the objective panel is never ignored while bots are still choosing.
    pub fn actor(&self) -> Actor {
        if self.state.is_over() {
            return Actor::Nobody;
        }
        let to_act = self.state.players_to_act();
        if to_act.contains(&self.human) && !self.human_actions.is_empty() {
            return Actor::Human;
        }
        match to_act.iter().find(|p| **p != self.human) {
            Some(bot) => Actor::Bot(*bot),
            None => Actor::Nobody,
        }
    }

    /// Applies the human's choice `index` of [`Self::human_actions`].
    pub fn play_human(&mut self, index: usize) -> Result<Vec<Event>, String> {
        let action = self
            .human_actions
            .get(index)
            .cloned()
            .ok_or_else(|| format!("no action {index}"))?;
        self.apply(self.human, &action)
    }

    /// Lets the next bot take one action. `Ok(None)` when no bot is due.
    pub fn step_bot(&mut self) -> Result<Option<(PlayerId, Vec<Event>)>, String> {
        let Actor::Bot(player) = self.actor() else {
            return Ok(None);
        };
        let bot_view = view(&self.state, player);
        let action = self
            .bots
            .get_mut(player.index())
            .and_then(|bot| bot.as_mut())
            .and_then(|bot| bot.decide(&bot_view))
            .ok_or_else(|| format!("bot {player} has no action"))?;
        self.apply(player, &action)
            .map(|events| Some((player, events)))
    }

    pub fn is_dev_game(&self) -> bool {
        is_dev_game(&self.state)
    }

    /// Runs a dev action for the human seat (REQ-DEV-02); it is recorded like any action.
    pub fn play_dev(&mut self, action: DevAction) -> Result<Vec<Event>, String> {
        self.apply(self.human, &Action::Dev(action))
    }

    /// Every hidden thing, only in a dev game (REQ-DEV-03). Bots never get this.
    pub fn dev_reveal(&self) -> Option<DevReveal> {
        reveal_all(&self.state)
    }

    /// Each bot's plan from its own view, only in a dev game (REQ-DEV-03). During
    /// placement a bot that is not on turn is asked as if it were (`false` marks that),
    /// so the overlay shows what it is about to do, not "nothing".
    pub fn bot_intents(&self) -> Vec<(PlayerId, Level, Intent, bool)> {
        if !self.is_dev_game() {
            return Vec::new();
        }
        let to_act = self.state.players_to_act();
        self.state
            .player_ids()
            .filter_map(|player| {
                let bot = self.bots.get(player.index())?.as_ref()?;
                let mut seen = view(&self.state, player);
                let on_turn = to_act.contains(&player);
                if !on_turn && matches!(seen.phase, mockugan_core::Phase::Placement { .. }) {
                    seen.phase = mockugan_core::Phase::Placement { turn: player };
                    seen.to_act = vec![player];
                }
                Some((player, bot.level(), bot.intent(&seen), on_turn))
            })
            .collect()
    }

    /// Every action so far, in order (the dev history list, REQ-DEV-05).
    pub fn history(&self) -> &[(PlayerId, Action)] {
        &self.history
    }

    /// The earliest step a dev undo may go back to: just after `DevAction::Enable`, so
    /// an undo never clears the dev-game flag (REQ-DEV-05). `None` outside a dev game.
    pub fn undo_floor(&self) -> Option<usize> {
        self.history
            .iter()
            .position(|(_, a)| *a == Action::Dev(DevAction::Enable))
            .map(|i| i + 1)
    }

    /// The save of this game cut back to its first `step` actions (REQ-DEV-05).
    pub fn save_until(&self, step: usize) -> Result<SaveFile, String> {
        let floor = self.undo_floor().ok_or("undo needs a dev game")?;
        if step < floor || step > self.history.len() {
            return Err(format!(
                "can only undo to steps {floor}..={}",
                self.history.len()
            ));
        }
        let mut save = self.save();
        save.actions.truncate(step);
        Ok(save)
    }

    /// Undo is offered only when every AI seat is Easy (REQ-SP-05).
    fn easy_only(&self) -> bool {
        self.levels
            .iter()
            .flatten()
            .all(|level| matches!(level, Level::Easy | Level::Random))
    }

    /// The step a player undo goes back to (REQ-SP-05): just before the human's latest
    /// own action in this round's placement, bot moves after it included. Repeating it
    /// walks back one own action at a time; nothing before the current round's
    /// placement (so never across a resolution). `None` when undo is not allowed.
    pub fn undo_step(&self) -> Option<usize> {
        let placing = matches!(self.state.phase(), mockugan_core::Phase::Placement { .. });
        if !placing || !self.easy_only() {
            return None;
        }
        self.undo_point
            .filter(|(_, round)| *round == self.state.round())
            .map(|(step, _)| step)
    }

    /// Undos used so far; a game with any is marked as undone (REQ-SP-05).
    pub fn undos(&self) -> u32 {
        self.undos
    }

    /// The save of this game with the human's latest placement-phase action taken
    /// back (REQ-SP-05). It reuses the dev undo (REQ-DEV-05): cut the action list,
    /// replay it. The save counts one more undo.
    pub fn save_undone(&self) -> Result<SaveFile, String> {
        let step = self.undo_step().ok_or(
            "nothing to undo (undo needs all AI seats on Easy and works only during placement)",
        )?;
        let mut save = self.save();
        save.actions.truncate(step);
        save.undos += 1;
        Ok(save)
    }

    /// Every region's card slot, in region order (dev board editor).
    pub fn region_slots(&self) -> Vec<mockugan_core::state::RegionCardSlot> {
        (0..u8::MAX)
            .map_while(|i| self.state.region_card(mockugan_core::RegionIx(i)).cloned())
            .collect()
    }

    /// Unlimited (scouts, mystics) for the human, as set by dev actions.
    pub fn dev_unlimited(&self) -> (bool, bool) {
        self.state.dev().map_or((false, false), |dev| {
            (
                dev.unlimited_scouts.contains(&self.human),
                dev.unlimited_mystics.contains(&self.human),
            )
        })
    }

    fn apply(&mut self, player: PlayerId, action: &Action) -> Result<Vec<Event>, String> {
        let before = (self.history.len(), self.state.round());
        let placing = matches!(self.state.phase(), mockugan_core::Phase::Placement { .. });
        let events = apply(&mut self.state, player, action).map_err(|e| e.to_string())?;
        if player == self.human && placing && !matches!(action, Action::Dev(_)) {
            self.undo_point = Some(before);
        }
        self.history.push((player, action.clone()));
        self.refresh_human_actions();
        Ok(events
            .iter()
            .map(|event| event.redacted_for(self.human))
            .collect())
    }

    fn refresh_human_actions(&mut self) {
        self.human_actions = legal_actions(&self.state, self.human);
    }
}

fn bot_seed(seed: u64, seat: usize) -> u64 {
    seed.rotate_left(17) ^ (seat as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(players: usize, level: Level, seed: u64) -> SessionSetup {
        let mut seats = vec![SeatSetup {
            clan: None,
            level: None,
        }];
        seats.extend((1..players).map(|_| SeatSetup {
            clan: None,
            level: Some(level),
        }));
        SessionSetup { seats, seed }
    }

    /// Plays the human seat with its first legal action, bots as configured.
    fn play_out(session: &mut Session) -> Result<usize, String> {
        for step in 0..5_000 {
            match session.actor() {
                Actor::Nobody => return Ok(step),
                Actor::Bot(_) => {
                    session.step_bot()?;
                }
                Actor::Human => {
                    session.play_human(0)?;
                }
            }
        }
        Err("game did not end".into())
    }

    #[test]
    fn test_req_sp_02_human_plays_full_game_against_bots() {
        for players in 2..=5 {
            for level in [Level::Easy, Level::Medium] {
                let mut session = Session::new(&setup(players, level, 7 + players as u64))
                    .unwrap_or_else(|e| unreachable!("{e}"));
                play_out(&mut session).unwrap_or_else(|e| unreachable!("{e}"));
                assert!(session.view().result.is_some());
            }
        }
    }

    #[test]
    fn test_req_sp_04_save_replays_to_the_same_game() {
        let mut session =
            Session::new(&setup(4, Level::Medium, 21)).unwrap_or_else(|e| unreachable!("{e}"));
        for _ in 0..120 {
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
        let save = session.save();
        assert_eq!(save.version, SAVE_VERSION);
        let text = serde_json::to_string(&save).unwrap_or_else(|e| unreachable!("{e}"));
        let loaded: SaveFile = serde_json::from_str(&text).unwrap_or_else(|e| unreachable!("{e}"));
        let (mut restored, events) =
            Session::restore(&loaded).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(restored.state(), session.state());
        assert!(!events.is_empty());
        // Both continue identically: bots repeat their choices after a load.
        play_out(&mut session).unwrap_or_else(|e| unreachable!("{e}"));
        play_out(&mut restored).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(restored.state(), session.state());
    }

    #[test]
    fn test_req_sp_04_rejects_other_versions_and_broken_saves() {
        let session =
            Session::new(&setup(3, Level::Easy, 5)).unwrap_or_else(|e| unreachable!("{e}"));
        let mut save = session.save();
        save.version += 1;
        assert!(Session::restore(&save).is_err());
        let mut save = session.save();
        save.actions.push((PlayerId(1), Action::PassRegionCard));
        assert!(Session::restore(&save).is_err());
        assert_eq!(parse_level("Medium"), Ok(Some(Level::Medium)));
        assert!(parse_level("Hard").is_err());
    }

    #[test]
    fn test_req_sp_01_random_clans_are_distinct_and_seeded() {
        let mut seats = setup(5, Level::Easy, 1).seats;
        seats[2].clan = Some(Clan::Crow);
        let a = resolve_clans(&seats, 42).unwrap_or_else(|e| unreachable!("{e}"));
        let b = resolve_clans(&seats, 42).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(a, b);
        assert_eq!(a[2], Clan::Crow);
        let mut sorted = a.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 5);
    }

    #[test]
    fn test_req_sp_01_rejects_duplicate_clans_and_bad_counts() {
        let mut duplicate = setup(3, Level::Easy, 1);
        duplicate.seats[0].clan = Some(Clan::Tiger);
        duplicate.seats[1].clan = Some(Clan::Tiger);
        assert!(Session::new(&duplicate).is_err());
        assert!(Session::new(&setup(1, Level::Easy, 1)).is_err());
        assert!(Session::new(&setup(6, Level::Easy, 1)).is_err());
    }

    #[test]
    fn test_req_sp_01_seed_text_is_repeatable() {
        assert_eq!(parse_seed(" 123 "), Some(123));
        assert_eq!(parse_seed("dragon"), parse_seed("dragon"));
        assert_ne!(parse_seed("dragon"), parse_seed("tiger"));
        assert_eq!(parse_seed("  "), None);
    }

    #[test]
    fn test_req_arc_04_events_reaching_the_ui_hide_bot_tokens() {
        let mut session =
            Session::new(&setup(4, Level::Medium, 3)).unwrap_or_else(|e| unreachable!("{e}"));
        for _ in 0..2_000 {
            match session.actor() {
                Actor::Nobody => break,
                Actor::Human => {
                    session
                        .play_human(0)
                        .unwrap_or_else(|e| unreachable!("{e}"));
                }
                Actor::Bot(bot) => {
                    let (_, events) = session
                        .step_bot()
                        .unwrap_or_else(|e| unreachable!("{e}"))
                        .unwrap_or_else(|| unreachable!("bot due"));
                    for event in events {
                        if let Event::TokenPlaced { token, player, .. } = event {
                            assert_eq!(player, bot);
                            assert!(token.is_none(), "bot token leaked to the UI");
                        }
                    }
                }
            }
        }
    }

    fn placing(session: &Session) -> bool {
        matches!(session.view().phase, mockugan_core::Phase::Placement { .. })
    }

    /// Steps bots and plays the human's first choice until `stop` holds.
    fn run_until(session: &mut Session, stop: impl Fn(&Session) -> bool) {
        for _ in 0..5_000 {
            if stop(session) {
                return;
            }
            match session.actor() {
                Actor::Nobody => return,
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
    }

    fn human_placing(session: &Session) -> bool {
        placing(session) && session.actor() == Actor::Human
    }

    #[test]
    fn test_req_sp_05_undo_takes_back_own_placement_on_easy() {
        let mut session =
            Session::new(&setup(3, Level::Easy, 7)).unwrap_or_else(|e| unreachable!("{e}"));
        run_until(&mut session, human_placing);
        assert_eq!(session.undo_step(), None, "nothing placed yet");
        let before = session.save();
        let view_before = session.view();
        session
            .play_human(0)
            .unwrap_or_else(|e| unreachable!("{e}"));
        // Bots move on; the undo takes their moves back too.
        run_until(&mut session, |s| {
            s.actor() != Actor::Bot(PlayerId(1)) && s.actor() != Actor::Bot(PlayerId(2))
        });
        assert_eq!(session.undo_step(), Some(before.actions.len()));
        let undone = session
            .save_undone()
            .unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(undone.actions, before.actions);
        assert_eq!(undone.undos, 1, "the undo is counted");
        let (restored, _) = Session::restore(&undone).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(restored.view(), view_before);
        assert_eq!(restored.undos(), 1);
        assert_eq!(restored.save().undos, 1, "the mark survives save and load");
    }

    #[test]
    fn test_req_sp_05_no_undo_against_medium_or_across_a_resolution() {
        let mut medium =
            Session::new(&setup(3, Level::Medium, 7)).unwrap_or_else(|e| unreachable!("{e}"));
        run_until(&mut medium, human_placing);
        medium.play_human(0).unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(medium.undo_step(), None, "Medium seats: no undo");
        assert!(medium.save_undone().is_err());

        let mut easy =
            Session::new(&setup(2, Level::Easy, 11)).unwrap_or_else(|e| unreachable!("{e}"));
        run_until(&mut easy, human_placing);
        easy.play_human(0).unwrap_or_else(|e| unreachable!("{e}"));
        assert!(easy.undo_step().is_some());
        let round = easy.view().round;
        run_until(&mut easy, |s| s.view().round > round);
        assert_eq!(easy.undo_step(), None, "resolution happened: no undo");
        run_until(&mut easy, human_placing);
        assert_eq!(easy.undo_step(), None, "new round, nothing placed yet");
    }
}
