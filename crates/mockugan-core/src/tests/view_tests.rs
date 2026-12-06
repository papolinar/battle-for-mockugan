use super::*;
use crate::state::RegionCardSlot;
use crate::view::RegionCardView;
use mockugan_data::ids::RegionCardId;

#[test]
fn test_req_arc_04_view_hides_other_players_secrets() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    let mine = put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        3,
        border("greyfield", "cedar_road"),
    );
    bless(&mut state, P0, mine, 1);
    give(&mut state, P0, CombatTokenKind::Raid, 0);
    state.region_cards[0] = RegionCardSlot::Held {
        card: RegionCardId::new("T01"),
        by: P0,
    };

    let theirs = crate::view(&state, P1);
    assert!(
        theirs
            .hand
            .iter()
            .all(|(t, _)| state.tokens[t.index()].owner == P1)
    );
    assert_eq!(theirs.players[0].hand_size, 2);
    assert_eq!(theirs.stacks[0].base, None, "face-down identity hidden");
    assert_eq!(theirs.stacks[0].blessings.len(), 1, "blessings are face-up");
    assert_eq!(theirs.objective, state.players[1].objective);
    assert_ne!(theirs.objective, state.players[0].objective);
    assert_eq!(theirs.region_cards[0], RegionCardView::HeldBy(P0));
    assert!(
        theirs.region_cards[1..]
            .iter()
            .all(|c| *c == RegionCardView::AtRegion)
    );
    assert_eq!(theirs.players[0].region_cards_held, 1);

    let own = crate::view(&state, P0);
    assert!(own.stacks[0].base.is_some());
    assert_eq!(
        own.region_cards[0],
        RegionCardView::HeldByMe(RegionCardId::new("T01"))
    );
    assert_eq!(own.hand.len(), 2);
    assert_eq!(own.pool.len(), state.players[0].pool.len());

    let serialized = ron::to_string(&theirs).unwrap();
    for secret in ["T01", state.players[0].objective.as_ref().unwrap().as_str()] {
        assert!(!serialized.contains(secret), "{secret} leaked");
    }
}

#[test]
fn test_req_arc_04_events_redacted_per_viewer() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    let army = give(&mut state, P0, CombatTokenKind::Army, 1);
    give(&mut state, P0, CombatTokenKind::Army, 2);
    let events = act(
        &mut state,
        P0,
        Action::PlaceToken {
            token: army,
            spot: border("greyfield", "cedar_road"),
        },
    );
    let placed = |viewer| {
        events.iter().find_map(|e| match e.redacted_for(viewer) {
            Event::TokenPlaced { token, .. } => Some(token),
            _ => None,
        })
    };
    assert!(placed(P0).unwrap().is_some());
    assert_eq!(placed(P1).unwrap(), None);
}

#[test]
fn test_req_inf_02_visible_honor_is_the_score_without_the_objective() {
    let mut state = two_players();
    control(&mut state, P0, "ironmouth", 2);
    control(&mut state, P0, "watchfire", 0);
    special(&mut state, "watchfire", SpecialTokenKind::HonorBonus);
    control(&mut state, P1, "gravefen", 3);
    let view = crate::view(&state, P1);
    let flowers = |id: &str| u32::from(rules().province(px(id)).unwrap().flowers);
    assert_eq!(
        view.players[0].visible_honor,
        flowers("ironmouth") + flowers("watchfire") + 2 + 2,
        "flowers + face-up + honor bonus"
    );
    assert_eq!(
        view.players[1].visible_honor, 0,
        "Blight face-up gives no honor"
    );
    for player in [P0, P1] {
        let line = crate::scoring::score_player(&state, rules(), player);
        assert_eq!(
            view.players[player.index()].visible_honor,
            line.total - line.objective_honor
        );
        assert_eq!(view.players[player.index()].regions, line.regions);
    }
}

#[test]
fn test_req_card_04_card_plays_are_public_history() {
    let mut state = two_players();
    let target = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        4,
        inside("cedar_road"),
    );
    state.phase = Phase::Placement { turn: P0 };
    give(&mut state, P0, CombatTokenKind::Army, 1);
    give(&mut state, P0, CombatTokenKind::Army, 2);
    act(&mut state, P0, Action::PlayScout(target));
    let expected = vec![crate::CardPlay {
        round: 1,
        player: P0,
        card: crate::PlayedCard::Scout,
    }];
    assert_eq!(crate::view(&state, P1).card_plays, expected);
    assert_eq!(crate::view(&state, P0).card_plays, expected);
}

#[test]
fn test_req_thr_01_threats_list_face_down_enemy_stacks_next_to_my_provinces() {
    let mut state = three_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P0, "cedar_road", 0);
    control(&mut state, P1, "gravefen", 0);
    let on_border = put(
        &mut state,
        P1,
        CombatTokenKind::Army,
        2,
        border("gravefen", "greyfield"),
    );
    let inside_mine = put(
        &mut state,
        P2,
        CombatTokenKind::Shinobi,
        1,
        inside("greyfield"),
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Army,
        1,
        inside("cedar_road"),
    );
    let at_cedar = put(
        &mut state,
        P2,
        CombatTokenKind::Army,
        2,
        border("greyfield", "cedar_road"),
    );
    // Facing away from my province: no threat to me.
    put(
        &mut state,
        P2,
        CombatTokenKind::Army,
        3,
        border("greyfield", "gravefen"),
    );

    let threats = crate::view(&state, P0).threats();
    assert_eq!(threats.len(), 2);
    let grey = threats
        .iter()
        .find(|t| t.province == px("greyfield"))
        .unwrap();
    assert_eq!(grey.stacks, vec![on_border, inside_mine]);
    assert!(!grey.defended, "red: no defender of mine inside");
    let cedar = threats
        .iter()
        .find(|t| t.province == px("cedar_road"))
        .unwrap();
    assert_eq!(cedar.stacks, vec![at_cedar]);
    assert!(cedar.defended, "yellow: my army is inside");
}

#[test]
fn test_req_thr_01_threats_skip_face_up_and_scouted_bluffs() {
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    control(&mut state, P1, "gravefen", 0);
    let bluff = put(
        &mut state,
        P1,
        CombatTokenKind::Bluff,
        0,
        border("gravefen", "greyfield"),
    );
    let view = crate::view(&state, P0);
    assert_eq!(view.threats().len(), 1, "face-down bluff may be an attack");
    let mut scouted = view.clone();
    let face = state.face(state.stacks[0].base);
    scouted.stacks[0].peeked = face;
    assert!(scouted.threats().is_empty(), "known bluff is no threat");
    let mut revealed = view;
    revealed.stacks[0].base = face.map(|f| (state.stacks[0].base, f));
    assert!(
        revealed.threats().is_empty(),
        "face-up token is no hidden threat"
    );
    assert_eq!(state.stacks[0].id, bluff);
}

#[test]
fn test_req_lb_01_leaderboard_sorts_by_honor_then_provinces() {
    let mut view = crate::view(&three_players(), P0);
    for (p, (honor, provinces)) in view.players.iter_mut().zip([(4, 1), (9, 2), (4, 3)]) {
        p.visible_honor = honor;
        p.provinces = provinces;
    }
    assert_eq!(view.leaderboard(), vec![P1, P2, P0]);
    view.players[2].provinces = 1;
    assert_eq!(
        view.leaderboard(),
        vec![P1, P0, P2],
        "full tie keeps seat order"
    );
}

/// REQ-LB-02, REQ-CLAN-01: the regions listed per clan are exactly the ones scoring
/// counts, at every step of random games.
#[test]
fn test_req_lb_02_scoring_regions_match_public_region_count() {
    for seed in 0..4 {
        let config = config(&[Clan::Tortoise, Clan::Crow, Clan::Heron, Clan::Tiger]);
        let game = crate::random_play::play_random_game(config.clone(), seed, seed + 7, 5)
            .unwrap_or_else(|e| panic!("{e:?}"));
        let mut state = crate::new_game(config, seed).unwrap();
        let mut seen_region = false;
        for (player, action) in &game.replay.actions {
            crate::apply(&mut state, *player, action).unwrap();
            let view = crate::view(&state, P0);
            for p in &view.players {
                let regions = view.scoring_regions_of(p.id);
                assert_eq!(regions.len() as u32, p.regions, "seat {}", p.id);
                seen_region |= !regions.is_empty();
                assert!(regions.iter().all(|r| !rules().region(*r).unwrap().blight));
            }
        }
        assert!(seen_region || seed > 0, "nobody ever held a region");
    }
}

/// REQ-CLAN-01: an opponent's unseen tokens are their pool + hand + face-down board
/// tokens (less what I peeked); mine are my pool. Nothing hidden leaks: only counts and
/// faces the viewer could already infer.
#[test]
fn test_req_clan_01_unseen_tokens_count_pool_hand_and_face_down() {
    let config = config(&[Clan::Tortoise, Clan::Crow, Clan::Heron]);
    let game = crate::random_play::play_random_game(config.clone(), 3, 9, 5).unwrap();
    let mut state = crate::new_game(config, 3).unwrap();
    for (step, (player, action)) in game.replay.actions.iter().enumerate() {
        crate::apply(&mut state, *player, action).unwrap();
        if step % 7 != 0 {
            continue;
        }
        let view = crate::view(&state, P0);
        let total = |owner: PlayerId| -> usize {
            view.unseen_tokens(owner)
                .iter()
                .map(|(_, n)| usize::from(*n))
                .sum()
        };
        assert_eq!(total(P0), view.pool.len());
        for p in view.players.iter().filter(|p| p.id != P0) {
            let hidden_on_board = view
                .stacks
                .iter()
                .filter(|s| s.owner == p.id && s.base.is_none() && s.peeked.is_none())
                .count();
            assert_eq!(
                total(p.id),
                usize::from(p.pool_size) + usize::from(p.hand_size) + hidden_on_board,
                "step {step}, seat {}",
                p.id
            );
        }
    }
}

#[test]
fn test_req_clan_01_first_player_card_holder() {
    let three = crate::view(&three_players(), P0);
    let first = three.first_player;
    assert!(three.holds_first_player_card(first));
    assert_eq!(
        three
            .players
            .iter()
            .filter(|p| three.holds_first_player_card(p.id))
            .count(),
        1
    );
    let two = crate::view(&two_players(), P0);
    assert!(
        two.players
            .iter()
            .all(|p| !two.holds_first_player_card(p.id)),
        "no first-player card with 2 players"
    );
}

/// REQ-RAD-01 (UI support): a raid spot is backed by an adjacent province of mine (not
/// at peace) or by my shinobi inside; otherwise it needs a shinobi to trigger.
#[test]
fn test_req_rad_01_raid_support_matches_trigger_rule() {
    use crate::view::RaidSupport;
    let mut state = two_players();
    control(&mut state, P0, "greyfield", 0);
    let view = crate::view(&state, P0);
    assert_eq!(view.raid_support(px("cedar_road")), RaidSupport::Adjacent);
    assert_eq!(
        view.raid_support(px("kitewatch")),
        RaidSupport::NeedsShinobi
    );
    put(
        &mut state,
        P0,
        CombatTokenKind::Shinobi,
        1,
        inside("kitewatch"),
    );
    let view = crate::view(&state, P0);
    assert_eq!(view.raid_support(px("kitewatch")), RaidSupport::Shinobi);
    assert_eq!(
        crate::view(&state, P1).raid_support(px("kitewatch")),
        RaidSupport::NeedsShinobi,
        "another player's shinobi doesn't help"
    );
    special(&mut state, "greyfield", SpecialTokenKind::Peace);
    assert_eq!(
        crate::view(&state, P0).raid_support(px("cedar_road")),
        RaidSupport::NeedsShinobi,
        "peace gives no adjacency for raids (REQ-LEG-06)"
    );
}
