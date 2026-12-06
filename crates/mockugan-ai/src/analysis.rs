//! Board evaluation from one player's view: expected strength of hidden tokens, battle
//! odds per province, and the expected honor each player gets from each province.
//! Medium scores moves with it (REQ-AI-04); Hard (M7) can reuse it for rollouts.
//!
//! Hidden tokens use public-info pool inference: an opponent's face-down token is drawn
//! from [`mockugan_core::hidden_tokens`] (clan mix − public discards − tokens seen on the
//! board), weighted towards types that are legal where it stands, since most players
//! place honestly.

use mockugan_core::rules::{REGION_HONOR, ROUNDS, Rules};
use mockugan_core::state::ProvinceState;
use mockugan_core::{
    ObjectiveProgress, Phase, PlayerId, PlayerView, ProvinceIx, RegionIx, Spot, StackId,
    hidden_tokens,
};
use mockugan_data::cards::ObjectiveCondition;
use mockugan_data::clans::AbilityId;
use mockugan_data::ids::Clan;
use mockugan_data::tokens::{CombatTokenKind, SpecialTokenKind, TokenFace};

/// Share of opponent tokens assumed to be placed legally for their type.
const HONESTY: f64 = 0.75;
/// How strongly a player's unplaced tokens focus on one target.
const LATENT_FOCUS: f64 = 1.6;
/// How strongly a defender's unplaced tokens answer a visible attack.
const LATENT_RESPONSE: f64 = 1.4;
/// Positional worth of holding a province before the last round (adjacency, stats).
const POSITION_VALUE: f64 = 0.4;

/// Mean and variance of a strength total.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Dist {
    pub mean: f64,
    pub var: f64,
}

impl Dist {
    pub fn exact(value: f64) -> Self {
        Self {
            mean: value,
            var: 0.0,
        }
    }

    fn add(self, other: Dist) -> Dist {
        Dist {
            mean: self.mean + other.mean,
            var: self.var + other.var,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Role {
    Attack,
    Defend,
    /// Scorches the province if it triggers.
    Raid,
    /// Turns the province into peace.
    Peace,
}

/// What one token (or a guess about future tokens) does to one province.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contribution {
    /// `None` for latent tokens not placed yet.
    pub stack: Option<StackId>,
    pub owner: PlayerId,
    pub role: Role,
    /// Chance the token really plays this role (for Raid/Peace: that it happens).
    pub chance: f64,
    /// Strength it adds (zero-strength outcomes included).
    pub strength: Dist,
}

/// Per player: control chance and successful-defense chance after resolution.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub control: Vec<f64>,
    pub defense: Vec<f64>,
}

/// Facts about one seat used by the evaluation.
#[derive(Debug, Clone)]
struct Seat {
    clan: Clan,
    ability: Option<AbilityId>,
    hidden: Vec<TokenFace>,
    /// Placements still to come this round.
    remaining: f64,
    /// Expected strength of one hidden token.
    mean_strength: f64,
    targets: f64,
    threatened: f64,
    weight: f64,
}

/// Board analysis for `view.me`.
pub struct Analysis<'a> {
    pub rules: &'static Rules,
    pub view: &'a PlayerView,
    seats: Vec<Seat>,
    /// Contributions of placed stacks, by province.
    placed: Vec<Vec<Contribution>>,
    /// Contributions of tokens not placed yet, by province.
    latent: Vec<Vec<Contribution>>,
    my_objective: Option<(ObjectiveCondition, f64, ObjectiveProgress)>,
}

impl<'a> Analysis<'a> {
    pub fn new(rules: &'static Rules, view: &'a PlayerView) -> Self {
        let mut analysis = Self {
            rules,
            view,
            seats: Vec::new(),
            placed: vec![Vec::new(); rules.province_count()],
            latent: vec![Vec::new(); rules.province_count()],
            my_objective: None,
        };
        analysis.seats = analysis.build_seats();
        for stack in &view.stacks {
            let face = stack.base.map(|(_, face)| face).or(stack.peeked);
            let blessing: u8 = stack.blessings.iter().map(|b| b.strength).sum();
            for (province, contribution) in
                analysis.token_effects(stack.owner, face, blessing, stack.spot, Some(stack.id))
            {
                if let Some(list) = analysis.placed.get_mut(province.index()) {
                    list.push(contribution);
                }
            }
        }
        analysis.build_latent();
        analysis.my_objective = view
            .objective
            .as_ref()
            .and_then(|id| rules.objective(id))
            .zip(view.objective_progress)
            .map(|(o, progress)| (o.condition.clone(), f64::from(o.honor), progress));
        analysis
    }

    pub fn me(&self) -> PlayerId {
        self.view.me
    }

    pub fn players(&self) -> impl Iterator<Item = PlayerId> + '_ {
        self.view.players.iter().map(|p| p.id)
    }

    fn seat(&self, player: PlayerId) -> Option<&Seat> {
        self.seats.get(player.index())
    }

    pub fn has_ability(&self, player: PlayerId, ability: AbilityId) -> bool {
        self.seat(player)
            .is_some_and(|s| s.ability == Some(ability))
    }

    pub fn board(&self, province: ProvinceIx) -> ProvinceState {
        self.view
            .provinces
            .get(province.index())
            .copied()
            .unwrap_or_default()
    }

    pub fn controller(&self, province: ProvinceIx) -> Option<PlayerId> {
        self.board(province).controller()
    }

    pub fn controls(&self, player: PlayerId, province: ProvinceIx) -> bool {
        self.controller(province) == Some(player)
    }

    fn is_coastal(&self, province: ProvinceIx) -> bool {
        self.rules.province(province).is_some_and(|p| p.coastal)
            || self.board(province).special == Some(SpecialTokenKind::Harbor)
    }

    fn neighbors(&self, province: ProvinceIx) -> &[ProvinceIx] {
        self.rules
            .province(province)
            .map(|p| p.neighbors())
            .unwrap_or_default()
    }

    fn is_ronin(&self, player: PlayerId) -> bool {
        self.view
            .players
            .get(player.index())
            .is_some_and(|p| p.ronin)
    }

    /// Opponents' weight in the evaluation: the honor they gain counts against me.
    pub fn weight(&self, player: PlayerId) -> f64 {
        if player == self.me() {
            1.0
        } else {
            self.seat(player).map_or(0.0, |s| s.weight)
        }
    }

    pub fn rounds_left(&self) -> f64 {
        f64::from(ROUNDS.saturating_sub(self.view.round))
    }

    fn build_seats(&self) -> Vec<Seat> {
        let view = self.view;
        let placing = matches!(view.phase, Phase::Placement { .. });
        let mut seats: Vec<Seat> = view
            .players
            .iter()
            .map(|public| {
                let hidden = hidden_tokens(view, public.id);
                let total: f64 = hidden.iter().map(|f| f64::from(fighter_strength(*f))).sum();
                let remaining = if !placing {
                    5.0
                } else if public.out_of_placements {
                    0.0
                } else {
                    f64::from(public.hand_size.saturating_sub(1))
                };
                Seat {
                    clan: public.clan,
                    ability: self.rules.clan(public.clan).map(|c| c.ability),
                    mean_strength: total / (hidden.len().max(1) as f64),
                    hidden,
                    remaining,
                    targets: 0.0,
                    threatened: 0.0,
                    weight: 0.0,
                }
            })
            .collect();
        for (index, seat) in seats.iter_mut().enumerate() {
            let player = PlayerId(u8::try_from(index).unwrap_or(0));
            seat.targets = self
                .rules
                .province_ixs()
                .filter(|p| !self.controls(player, *p) && self.can_reach(player, *p) >= 1.0)
                .count() as f64;
            seat.threatened = view
                .stacks
                .iter()
                .filter(|s| s.owner != player)
                .filter(|s| match s.spot {
                    Spot::Border { to, .. } => self.controls(player, to),
                    Spot::Sea(p) | Spot::Province(p) => self.controls(player, p),
                })
                .count() as f64;
        }
        let scores: Vec<f64> = view
            .players
            .iter()
            .map(|p| self.public_score(p.id))
            .collect();
        let me = view.me.index();
        let others = seats.len().saturating_sub(1).max(1) as f64;
        let leader = scores
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != me)
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i);
        for (index, seat) in seats.iter_mut().enumerate() {
            seat.weight = if index == me {
                1.0
            } else {
                0.8 / others + if Some(index) == leader { 0.25 } else { 0.0 }
            };
        }
        seats
    }

    /// Honor a player would score now, objective aside.
    pub fn public_score(&self, player: PlayerId) -> f64 {
        let mut total = 0.0;
        for province in self.rules.province_ixs() {
            if !self.controls(player, province) {
                continue;
            }
            let Some(info) = self.rules.province(province) else {
                continue;
            };
            let board = self.board(province);
            total += f64::from(info.flowers);
            if !info.blight {
                total += board.control.map_or(0.0, |c| f64::from(c.face_up));
            }
            total += board
                .special
                .map_or(0.0, |k| f64::from(self.rules.special_honor(k)));
        }
        for region in self.rules.region_ixs() {
            if self.holds_region(player, region, None) {
                total += f64::from(REGION_HONOR);
            }
        }
        total
    }

    /// Whether `player` holds every non-scorched province of a scoring region,
    /// optionally ignoring one province.
    fn holds_region(&self, player: PlayerId, region: RegionIx, except: Option<ProvinceIx>) -> bool {
        let Some(info) = self.rules.region(region) else {
            return false;
        };
        if info.blight {
            return false;
        }
        let mut any = false;
        for p in &info.provinces {
            if Some(*p) == except || self.board(*p).is_scorched() {
                continue;
            }
            if !self.controls(player, *p) {
                return false;
            }
            any = true;
        }
        any
    }

    /// 1 when `player` could attack `province` with an army, less by sea or shinobi.
    fn can_reach(&self, player: PlayerId, province: ProvinceIx) -> f64 {
        let board = self.board(province);
        if board.is_closed() || board.special == Some(SpecialTokenKind::Shrine) {
            return 0.0;
        }
        let by_land = self.is_ronin(player)
            || self.neighbors(province).iter().any(|n| {
                self.controls(player, *n) && self.board(*n).special != Some(SpecialTokenKind::Peace)
            });
        if by_land {
            1.0
        } else if self.is_coastal(province) {
            0.4
        } else {
            0.2
        }
    }

    fn build_latent(&mut self) {
        let me = self.me();
        for province in self.rules.province_ixs() {
            let board = self.board(province);
            if board.is_closed() {
                continue;
            }
            let controller = board.controller();
            let mut list = Vec::new();
            for (index, seat) in self.seats.iter().enumerate() {
                let player = PlayerId(u8::try_from(index).unwrap_or(0));
                if player == me || Some(player) == controller || seat.remaining <= 0.0 {
                    continue;
                }
                let reach = self.can_reach(player, province);
                if reach <= 0.0 {
                    continue;
                }
                let mean = seat.remaining * seat.mean_strength * LATENT_FOCUS * reach
                    / (seat.targets + 1.0);
                list.push(Contribution {
                    stack: None,
                    owner: player,
                    role: Role::Attack,
                    chance: (mean / 3.0).min(0.6),
                    strength: Dist {
                        mean,
                        var: mean * 2.0,
                    },
                });
            }
            if let Some(list_slot) = self.latent.get_mut(province.index()) {
                *list_slot = list;
            }
        }
    }

    /// What a token does where it stands. `face` is `None` when hidden from me.
    pub fn token_effects(
        &self,
        owner: PlayerId,
        face: Option<TokenFace>,
        blessing: u8,
        spot: Spot,
        stack: Option<StackId>,
    ) -> Vec<(ProvinceIx, Contribution)> {
        let mut out = Vec::new();
        let (province, roles) = self.spot_roles(owner, spot);
        let Some(province) = province else {
            return out;
        };
        let contribution = |role, chance, strength| Contribution {
            stack,
            owner,
            role,
            chance,
            strength,
        };
        match face {
            Some(face) => {
                for (role, kinds) in roles {
                    if let Some(strength) = known_strength(self, owner, face, blessing, &kinds) {
                        let chance = if role == Role::Raid {
                            self.raid_trigger_chance(owner, province, stack)
                        } else if face.kind == CombatTokenKind::Bluff {
                            0.0
                        } else {
                            1.0
                        };
                        out.push((province, contribution(role, chance, strength)));
                    }
                }
            }
            None => {
                let Some(seat) = self.seat(owner) else {
                    return out;
                };
                let honesty = if blessing > 0 { 0.97 } else { HONESTY };
                let feint = self.has_ability(owner, AbilityId::Feint);
                let all_kinds: Vec<RoleKinds> = roles.iter().map(|(_, k)| *k).collect();
                for (role, kinds) in roles {
                    let (chance, strength) =
                        hidden_strength(&seat.hidden, &all_kinds, kinds, honesty, blessing, feint);
                    if chance <= 0.0 {
                        continue;
                    }
                    let chance = if role == Role::Raid {
                        chance * self.raid_trigger_chance(owner, province, stack)
                    } else {
                        chance
                    };
                    out.push((province, contribution(role, chance, strength)));
                }
            }
        }
        out
    }

    /// The province a spot acts on and the token kinds that play each role there.
    fn spot_roles(
        &self,
        owner: PlayerId,
        spot: Spot,
    ) -> (Option<ProvinceIx>, Vec<(Role, RoleKinds)>) {
        let ronin = self.is_ronin(owner);
        match spot {
            Spot::Border { from, to } => {
                let ok = (ronin || self.controls(owner, from)) && !self.controls(owner, to);
                let roles = if ok {
                    vec![(Role::Attack, RoleKinds::ARMY)]
                } else {
                    Vec::new()
                };
                (Some(to), roles)
            }
            Spot::Sea(p) => {
                let ok = !ronin && self.is_coastal(p) && !self.controls(owner, p);
                let roles = if ok {
                    vec![(Role::Attack, RoleKinds::NAVY)]
                } else {
                    Vec::new()
                };
                (Some(p), roles)
            }
            Spot::Province(p) => {
                if ronin {
                    return (Some(p), Vec::new());
                }
                let battlefield = self.board(p).special == Some(SpecialTokenKind::Battlefield);
                let mut roles = Vec::new();
                if self.controls(owner, p) {
                    let mut kinds = RoleKinds::ARMY.with(CombatTokenKind::Shinobi);
                    if self.is_coastal(p) {
                        kinds = kinds.with(CombatTokenKind::Navy);
                    }
                    roles.push((Role::Defend, kinds.with_feint()));
                    if !battlefield {
                        roles.push((Role::Peace, RoleKinds::of(CombatTokenKind::Diplomacy)));
                    }
                } else {
                    roles.push((Role::Attack, RoleKinds::of(CombatTokenKind::Shinobi)));
                    if !battlefield {
                        roles.push((Role::Raid, RoleKinds::of(CombatTokenKind::Raid)));
                    }
                }
                (Some(p), roles)
            }
        }
    }

    /// A raid triggers with a shinobi in the province or an adjacent non-peace
    /// province of the raider (REQ-RAD-01). Unknown stacks may be shinobi.
    fn raid_trigger_chance(
        &self,
        owner: PlayerId,
        province: ProvinceIx,
        raid: Option<StackId>,
    ) -> f64 {
        let adjacent = self.neighbors(province).iter().any(|n| {
            self.controls(owner, *n) && self.board(*n).special != Some(SpecialTokenKind::Peace)
        });
        let shinobi = self.view.stacks.iter().any(|s| {
            s.owner == owner
                && Some(s.id) != raid
                && s.spot == Spot::Province(province)
                && s.base
                    .map(|(_, f)| f)
                    .or(s.peeked)
                    .is_none_or(|f| f.kind == CombatTokenKind::Shinobi)
        });
        if adjacent || shinobi { 0.9 } else { 0.05 }
    }

    /// Contributions on a province: placed stacks plus latent ones.
    pub fn contributions(&self, province: ProvinceIx) -> Vec<Contribution> {
        let mut list = self
            .placed
            .get(province.index())
            .cloned()
            .unwrap_or_default();
        if let Some(latent) = self.latent.get(province.index()) {
            list.extend_from_slice(latent);
        }
        list
    }

    /// Printed defense, defense bonus and face-up tokens, as seen by `attacker`.
    fn static_defense(&self, province: ProvinceIx, attacker: PlayerId) -> f64 {
        let Some(info) = self.rules.province(province) else {
            return 0.0;
        };
        let board = self.board(province);
        let ash_sight =
            info.capital_of.is_some() && self.has_ability(attacker, AbilityId::AshSight);
        let printed = if ash_sight {
            0.0
        } else {
            f64::from(info.defense)
        };
        let bonus = board
            .special
            .map_or(0.0, |k| f64::from(self.rules.special_defense(k)));
        let face_up = board.control.map_or(0.0, |c| f64::from(c.face_up));
        printed + bonus + face_up
    }

    /// Who holds the province after resolution, and who gains a successful defense.
    pub fn outcome(&self, province: ProvinceIx, list: &[Contribution]) -> Outcome {
        let n = self.view.players.len();
        let mut control = vec![0.0; n];
        let mut defense = vec![0.0; n];
        let controller = self.controller(province);
        let none_of = |role: Role, by: &dyn Fn(PlayerId) -> bool| -> f64 {
            list.iter()
                .filter(|c| c.role == role && by(c.owner))
                .map(|c| 1.0 - c.chance.clamp(0.0, 1.0))
                .product()
        };
        let no_raid = none_of(Role::Raid, &|o| Some(o) != controller);
        let no_peace = match controller {
            Some(c) => none_of(Role::Peace, &|o| o == c),
            None => 1.0,
        };
        let mut attack = vec![Dist::default(); n];
        let mut defend = Dist::default();
        let mut visible_attack = false;
        let mut no_trigger = 1.0;
        for c in list {
            match c.role {
                Role::Attack if Some(c.owner) != controller => {
                    if let Some(a) = attack.get_mut(c.owner.index()) {
                        *a = a.add(c.strength);
                    }
                    visible_attack |= c.stack.is_some() && c.chance > 0.0;
                    no_trigger *= 1.0 - c.chance.clamp(0.0, 1.0);
                }
                Role::Defend if Some(c.owner) == controller => {
                    defend = defend.add(c.strength);
                    no_trigger *= 1.0 - c.chance.clamp(0.0, 1.0);
                }
                _ => {}
            }
        }
        if let Some(c) = controller
            && visible_attack
            && let Some(seat) = self.seat(c)
            && c != self.me()
        {
            let mean =
                seat.remaining * seat.mean_strength * LATENT_RESPONSE / (seat.threatened + 1.0);
            defend = defend.add(Dist {
                mean,
                var: mean * 2.0,
            });
        }
        let heron = |p: PlayerId| self.has_ability(p, AbilityId::CourtlyGrace);
        let mut wins = vec![0.0; n];
        for (index, a) in attack.iter().enumerate() {
            if a.mean <= 0.01 {
                continue;
            }
            let attacker = PlayerId(u8::try_from(index).unwrap_or(0));
            let need = if heron(attacker) && !controller.is_some_and(heron) {
                -0.5
            } else {
                0.5
            };
            let d = defend.add(Dist::exact(self.static_defense(province, attacker)));
            let mut p = beats(*a, d, need);
            for (other, b) in attack.iter().enumerate() {
                if other != index && b.mean > 0.01 {
                    let tie = if heron(attacker) { -0.5 } else { 0.5 };
                    p *= beats(*a, *b, tie);
                }
            }
            if let Some(w) = wins.get_mut(index) {
                *w = p;
            }
        }
        let total: f64 = wins.iter().sum();
        if total > 1.0 {
            for w in &mut wins {
                *w /= total;
            }
        }
        let keep = (1.0 - total).max(0.0);
        let fight = no_raid * no_peace;
        for (index, w) in wins.iter().enumerate() {
            if let Some(slot) = control.get_mut(index) {
                *slot = fight * w;
            }
        }
        if let Some(c) = controller {
            if let Some(slot) = control.get_mut(c.index()) {
                *slot = no_raid * (1.0 - no_peace + no_peace * keep);
            }
            if let Some(slot) = defense.get_mut(c.index()) {
                *slot = fight * keep * (1.0 - no_trigger);
            }
        }
        Outcome { control, defense }
    }

    /// Weighted expected honor of an outcome: mine minus opponents'.
    pub fn score_outcome(&self, province: ProvinceIx, outcome: &Outcome) -> f64 {
        self.players()
            .map(|player| {
                let i = player.index();
                let control = outcome.control.get(i).copied().unwrap_or(0.0);
                let defense = outcome.defense.get(i).copied().unwrap_or(0.0);
                let ev = control * self.value(player, province)
                    + defense * self.defense_value(player, province);
                if player == self.me() {
                    ev
                } else {
                    -self.weight(player) * ev
                }
            })
            .sum()
    }

    /// Score of a province with its current contributions plus `extra`, minus stacks
    /// in `removed`.
    pub fn province_score(
        &self,
        province: ProvinceIx,
        extra: &[Contribution],
        removed: &[StackId],
    ) -> f64 {
        let mut list: Vec<Contribution> = self
            .contributions(province)
            .into_iter()
            .filter(|c| c.stack.is_none_or(|s| !removed.contains(&s)))
            .collect();
        list.extend_from_slice(extra);
        self.score_outcome(province, &self.outcome(province, &list))
    }

    /// Change in score from adding contributions and removing stacks.
    pub fn delta(&self, added: &[(ProvinceIx, Contribution)], removed: &[StackId]) -> f64 {
        let mut provinces: Vec<ProvinceIx> = added.iter().map(|(p, _)| *p).collect();
        for province in self.rules.province_ixs() {
            let touched = self.placed.get(province.index()).is_some_and(|l| {
                l.iter()
                    .any(|c| c.stack.is_some_and(|s| removed.contains(&s)))
            });
            if touched {
                provinces.push(province);
            }
        }
        provinces.sort_unstable();
        provinces.dedup();
        provinces
            .into_iter()
            .map(|p| {
                let extra: Vec<Contribution> = added
                    .iter()
                    .filter(|(q, _)| *q == p)
                    .map(|(_, c)| *c)
                    .collect();
                self.province_score(p, &extra, removed) - self.province_score(p, &[], &[])
            })
            .sum()
    }

    /// Expected end-of-game honor of holding a province, for `player`.
    pub fn value(&self, player: PlayerId, province: ProvinceIx) -> f64 {
        let Some(info) = self.rules.province(province) else {
            return 0.0;
        };
        let board = self.board(province);
        if board.is_scorched() {
            return 0.0;
        }
        let mut value = f64::from(info.flowers);
        value += board
            .special
            .map_or(0.0, |k| f64::from(self.rules.special_honor(k)));
        if !info.blight && board.controller() == Some(player) {
            value += board.control.map_or(0.0, |c| f64::from(c.face_up));
        }
        let late = (self.rounds_left() / 4.0).min(1.0);
        value += POSITION_VALUE * late + if info.blight { 0.3 } else { 0.0 };
        value += self.region_value(player, province, late);
        if player == self.me() {
            value += self.objective_value(province);
        }
        value
    }

    fn region_value(&self, player: PlayerId, province: ProvinceIx, late: f64) -> f64 {
        let Some(info) = self.rules.province(province) else {
            return 0.0;
        };
        let Some(region) = self.rules.region(info.region) else {
            return 0.0;
        };
        if region.blight {
            return 0.0;
        }
        let others: Vec<ProvinceIx> = region
            .provinces
            .iter()
            .copied()
            .filter(|p| *p != province && !self.board(*p).is_scorched())
            .collect();
        let own = others.iter().filter(|p| self.controls(player, **p)).count() as f64;
        let size = others.len() as f64;
        if own >= size {
            f64::from(REGION_HONOR) + 1.0
        } else {
            f64::from(REGION_HONOR) * (own / size).powi(2) * 0.6 * late
        }
    }

    /// How much holding this province helps my secret objective.
    fn objective_value(&self, province: ProvinceIx) -> f64 {
        let Some((condition, honor, progress)) = &self.my_objective else {
            return 0.0;
        };
        let Some(info) = self.rules.province(province) else {
            return 0.0;
        };
        let mine = self.controls(self.me(), province);
        let relevant = match condition {
            ObjectiveCondition::CoastalProvinces { .. } => self.is_coastal(province),
            ObjectiveCondition::RegionsWithProvince { .. } => !self.rules.province_ixs().any(|p| {
                p != province
                    && self.controls(self.me(), p)
                    && self
                        .rules
                        .province(p)
                        .is_some_and(|q| q.region == info.region)
            }),
            ObjectiveCondition::OtherClanCapital => info
                .capital_of
                .is_some_and(|c| Some(c) != self.seat(self.me()).map(|s| s.clan)),
            ObjectiveCondition::Provinces { .. } => true,
            ObjectiveCondition::WholeHomeRegion => self
                .seat(self.me())
                .and_then(|s| self.rules.home_region(s.clan))
                .is_some_and(|r| r == info.region),
            ObjectiveCondition::BlightProvinces { .. } => info.blight,
            ObjectiveCondition::ProvincesInRegion { region, .. } => self
                .rules
                .region(info.region)
                .is_some_and(|r| &r.id == region),
            ObjectiveCondition::Flowers { .. } => info.flowers > 0,
            ObjectiveCondition::ProvincesWithSpecialToken { .. } => {
                self.board(province).special.is_some()
            }
            ObjectiveCondition::FewestProvinces
            | ObjectiveCondition::FaceUpControlTokens { .. } => false,
        };
        if !relevant {
            return 0.0;
        }
        let units = match condition {
            ObjectiveCondition::Flowers { .. } => f64::from(info.flowers),
            _ => 1.0,
        };
        let current = f64::from(progress.current);
        let target = f64::from(progress.target);
        if mine {
            // Losing it may break a met objective.
            if current - units < target {
                *honor * 0.8
            } else {
                0.3
            }
        } else {
            let need = (target - current).max(units);
            *honor * (units / need).min(1.0) * 0.8
        }
    }

    /// Honor of one successful defense: a face-up token (+1, more for Stone Patience,
    /// +1 defense later); Blight face-up tokens give no honor.
    pub fn defense_value(&self, player: PlayerId, province: ProvinceIx) -> f64 {
        let Some(info) = self.rules.province(province) else {
            return 0.0;
        };
        let mut tokens = 1.0;
        if self.has_ability(player, AbilityId::StonePatience)
            && self
                .seat(player)
                .and_then(|s| self.rules.home_region(s.clan))
                .is_some_and(|r| r == info.region)
        {
            tokens = 2.0;
        }
        let honor = if info.blight { 0.0 } else { 1.0 };
        let wall = match &self.my_objective {
            Some((ObjectiveCondition::FaceUpControlTokens { .. }, h, p))
                if player == self.me() && !p.met =>
            {
                h / f64::from(p.target.max(1))
            }
            _ => 0.0,
        };
        tokens * (honor + 0.3 * (self.rounds_left() / 4.0).min(1.0) + wall)
    }

    /// Chance of keeping a province I control, with current contributions.
    pub fn keep_chance(&self, province: ProvinceIx) -> f64 {
        let outcome = self.outcome(province, &self.contributions(province));
        outcome
            .control
            .get(self.me().index())
            .copied()
            .unwrap_or(0.0)
    }

    /// Placed contributions of a stack.
    pub fn stack_contributions(&self, stack: StackId) -> Vec<(ProvinceIx, Contribution)> {
        let mut out = Vec::new();
        for province in self.rules.province_ixs() {
            if let Some(list) = self.placed.get(province.index()) {
                out.extend(
                    list.iter()
                        .filter(|c| c.stack == Some(stack))
                        .map(|c| (province, *c)),
                );
            }
        }
        out
    }
}

/// Which token kinds play a role at a spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RoleKinds {
    mask: u8,
    feint: bool,
}

impl RoleKinds {
    const ARMY: RoleKinds = RoleKinds {
        mask: 1 << 0,
        feint: false,
    };
    const NAVY: RoleKinds = RoleKinds {
        mask: 1 << 1,
        feint: false,
    };

    fn bit(kind: CombatTokenKind) -> u8 {
        match kind {
            CombatTokenKind::Army => 1 << 0,
            CombatTokenKind::Navy => 1 << 1,
            CombatTokenKind::Shinobi => 1 << 2,
            CombatTokenKind::Blessing => 1 << 3,
            CombatTokenKind::Diplomacy => 1 << 4,
            CombatTokenKind::Raid => 1 << 5,
            CombatTokenKind::Bluff => 1 << 6,
        }
    }

    fn of(kind: CombatTokenKind) -> Self {
        Self {
            mask: Self::bit(kind),
            feint: false,
        }
    }

    fn with(self, kind: CombatTokenKind) -> Self {
        Self {
            mask: self.mask | Self::bit(kind),
            feint: self.feint,
        }
    }

    /// Tiger's Feint: a bluff defends with strength 1 in an own province.
    fn with_feint(self) -> Self {
        Self {
            mask: self.mask,
            feint: true,
        }
    }

    fn contains(self, kind: CombatTokenKind) -> bool {
        self.mask & Self::bit(kind) != 0
    }

    /// Strength of a face in this role, if it plays it.
    fn strength(self, face: TokenFace, feint: bool) -> Option<f64> {
        if self.contains(face.kind) {
            Some(f64::from(face.strength))
        } else if self.feint && feint && face.kind == CombatTokenKind::Bluff {
            Some(1.0)
        } else {
            None
        }
    }
}

fn fighter_strength(face: TokenFace) -> u8 {
    match face.kind {
        CombatTokenKind::Army | CombatTokenKind::Navy | CombatTokenKind::Shinobi => face.strength,
        _ => 0,
    }
}

fn known_strength(
    analysis: &Analysis<'_>,
    owner: PlayerId,
    face: TokenFace,
    blessing: u8,
    kinds: &RoleKinds,
) -> Option<Dist> {
    let feint = analysis.has_ability(owner, AbilityId::Feint) && blessing == 0;
    let base = kinds.strength(face, feint)?;
    let blessed = blessing > 0 && fighter_strength(face) > 0;
    if blessing > 0 && !blessed {
        return None;
    }
    Some(Dist::exact(base + f64::from(blessing)))
}

/// Chance a hidden token plays `kinds`, and its strength mix, given the owner's hidden
/// tokens and that most tokens sit where their type is legal.
fn hidden_strength(
    hidden: &[TokenFace],
    all: &[RoleKinds],
    kinds: RoleKinds,
    honesty: f64,
    blessing: u8,
    feint: bool,
) -> (f64, Dist) {
    if hidden.is_empty() {
        return (0.0, Dist::default());
    }
    let blessed = blessing > 0;
    let fits_any = |f: &TokenFace| {
        all.iter()
            .any(|k| k.strength(*f, feint && !blessed).is_some())
            && (!blessed || fighter_strength(*f) > 0)
    };
    let legal_count = hidden.iter().filter(|f| fits_any(f)).count() as f64;
    let total = hidden.len() as f64;
    let mut chance = 0.0;
    let mut mean = 0.0;
    let mut square = 0.0;
    for face in hidden {
        let mut weight = (1.0 - honesty) / total;
        if legal_count > 0.0 && fits_any(face) {
            weight += honesty / legal_count;
        } else if legal_count == 0.0 {
            weight = 1.0 / total;
        }
        if blessed && fighter_strength(*face) == 0 {
            continue;
        }
        if let Some(s) = kinds.strength(*face, feint && !blessed) {
            let s = s + f64::from(blessing);
            chance += weight;
            mean += weight * s;
            square += weight * s * s;
        }
    }
    (
        chance,
        Dist {
            mean,
            var: (square - mean * mean).max(0.0),
        },
    )
}

/// Chance that strength `a` exceeds `d` by more than `need` (normal approximation).
fn beats(a: Dist, d: Dist, need: f64) -> f64 {
    let spread = (a.var + d.var + 0.35).sqrt();
    let z = (a.mean - d.mean - need) / spread;
    1.0 / (1.0 + (-1.702 * z).exp())
}
