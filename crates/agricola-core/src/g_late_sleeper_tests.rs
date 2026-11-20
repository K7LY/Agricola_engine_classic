use super::*;
fn sleeper() -> CardId {
    CardId::try_from(108037).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("late-sleep-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn activate(game: &mut Game, player: usize, card: CardId) {
    let stock = goods(&[
        (Good::Food, 20),
        (Good::Wood, 20),
        (Good::Clay, 20),
        (Good::Reed, 20),
        (Good::Stone, 20),
    ]);
    let prepared = game
        .state
        .card_table
        .prepare_play(player, card, &stock, CostChoice::Resources, Some(0), 1)
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture(extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hand = vec![sleeper()];
    hand.extend(extra);
    game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, 0, sleeper());
    game
}
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..400 {
        if stop(game) {
            return;
        }
        let c = game.timing_observation().map_or_else(
            || game.recommend().unwrap(),
            |t| Command::FinishTiming { player: t.player },
        );
        apply(game, c);
    }
    panic!("bounded late sleep resolution {:?}", game.state.pending);
}
fn next_round(game: &mut Game) {
    for player in &mut game.state.players {
        for worker in &mut player.workers {
            *worker = Some("occupation".into());
        }
    }
    game.state.current_player = None;
    game.state.phase = Phase::WorkPhaseComplete;
    until(game, |g| g.late_sleep_observation().is_some());
}
fn decide(game: &mut Game, sleep: bool) {
    let o = game.late_sleep_observation().unwrap();
    apply(
        game,
        Command::ChooseLateSleep {
            player: o.player,
            source: o.source,
            sleep,
        },
    );
}
fn work(game: &mut Game) {
    until(game, |g| {
        g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
    });
}
fn others_finished(game: &mut Game) {
    for player in 1..PLAYER_COUNT {
        for worker in &mut game.state.players[player].workers {
            *worker = Some("occupation".into());
        }
    }
    game.start_work_turn_order();
}
fn finish_action(game: &mut Game) {
    until(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_late_sleeper_round_choice_is_required_before_work_and_false_has_no_guest() {
    let mut game = fixture(&[]);
    assert!(game.late_sleep_observation().is_none());
    next_round(&mut game);
    let before = game.clone();
    assert_eq!(
        game.apply("no-announcement", Command::Advance),
        Err(RuleError::DecisionRequired)
    );
    assert_eq!(game, before);
    decide(&mut game, false);
    work(&mut game);
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.state.players[0].guest_workers.is_empty());
    assert!(!game.sleeps_late(0));
}
#[test]
fn g_late_sleeper_creates_one_real_unfed_guest_and_waits_for_other_people() {
    let mut game = fixture(&[]);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(game.feeding_required(0), 4);
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert!(game.has_qualified_person(0));
    assert!(!game.has_unplaced_worker(0));
    assert_eq!(
        game.person_availability(0, WorkerRef::Family { index: 0 })
            .unwrap(),
        worker_availability::WorkerAvailability::WaitingForEarlierPeople
    );
    others_finished(&mut game);
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.has_unplaced_worker(0));
    assert_eq!(game.state.lifecycle_trace.iter().filter(|e|matches!(e.result,Some(LifecycleResult::TemporaryGuestCreated{source,..}) if source.card()==sleeper())).count(),1);
}
#[test]
fn g_late_sleeper_waits_for_another_players_keg_guest() {
    let mut game = fixture(&[]);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    others_finished(&mut game);
    game.state.players[1]
        .guest_workers
        .push(worker_availability::GuestWorker {
            timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: 2,
            space: None,
        });
    game.start_work_turn_order();
    assert_eq!(game.state.current_player, Some(1));
    assert!(!game.has_unplaced_worker(0));
    assert!(
        game.person_availability(1, WorkerRef::Guest { index: 0 })
            .unwrap()
            .is_available()
    );
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 1,
            guest: 0,
            space: "day_laborer".into(),
        },
    );
    finish_action(&mut game);
    assert_eq!(game.state.current_player, Some(0));
}
#[test]
fn g_late_sleeper_can_decline_its_last_optional_guest_with_save_retry_and_undo() {
    let mut game = fixture(&[]);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    others_finished(&mut game);
    game.state.players[0]
        .workers
        .fill(Some("occupation".into()));
    game.start_work_turn_order();
    let c = Command::PassOptionalGuestTurn { player: 0 };
    assert!(game.legal_actions().contains(&c));
    let before = game.clone();
    game.apply("late-pass", c.clone()).unwrap();
    let after = game.clone();
    assert_eq!(
        game.apply("late-pass", c.clone()).unwrap(),
        after.ledger.last().unwrap().transition
    );
    assert_eq!(game, after);
    let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(saved, game);
    assert!(!game.has_unplaced_worker(0));
    assert_eq!(
        game.person_availability(0, WorkerRef::Guest { index: 0 })
            .unwrap(),
        worker_availability::WorkerAvailability::DeclinedGuestTurn
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before.state);
}
#[test]
fn g_late_sleeper_round_announcement_retry_undo_and_public_reference_are_canonical() {
    let mut game = fixture(&[]);
    next_round(&mut game);
    let o = game.late_sleep_observation().unwrap();
    let c = Command::ChooseLateSleep {
        player: 0,
        source: o.source,
        sleep: true,
    };
    let record = game.record_decision(&c).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&record).unwrap(),
        serde_json::json!({"type":"choose_late_sleep","player":0,"source_card":"108037","sleep":true})
    );
    assert_eq!(record.resolve(&game).unwrap(), c);
    let before = game.clone();
    game.apply("announce", c.clone()).unwrap();
    let after = game.clone();
    game.apply("announce", c).unwrap();
    assert_eq!(game, after);
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    let mut loaded: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    apply(&mut loaded, Command::Undo { player: 0 });
    assert_eq!(loaded.state, before.state);
}
#[test]
fn g_late_sleeper_late_policy_filters_actual_taster_payment() {
    let mut game = fixture(&[CardId::Taster]);
    activate(&mut game, 0, CardId::Taster);
    game.state.starting_player = 1;
    game.state.players[0].inventory.insert(Good::Food, 20);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    assert!(game.state.round_context.early_work_turns.is_empty());
    assert_eq!(game.state.current_player, Some(1));
    assert!(game.state.lifecycle_trace.iter().all(|e| !matches!(
        &e.result,
        Some(LifecycleResult::PlayerTransfer { recipient: 1, .. })
    )));
}
fn neutrality_fixture(owner: usize) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![sleeper()];
    hands[owner].push(CardId::Helper);
    hands[owner].extend([CardId::Neutrality, CardId::Understudy]);
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, sleeper());
    activate(&mut game, owner, CardId::Understudy);
    if owner != 0 {
        activate(&mut game, owner, CardId::Helper);
    }
    game.state.current_player = Some(owner);
    apply(
        &mut game,
        Command::Place {
            player: owner,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: owner,
            card: CardId::Neutrality,
            cost: CostChoice::Resources,
        },
    );
    finish_action(&mut game);
    game.state.starting_player = 0;
    game
}
#[test]
fn g_late_sleeper_own_prior_neutrality_has_no_bonus_when_sleeping() {
    let mut game = neutrality_fixture(0);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    assert!(game.state.lifecycle_trace.iter().all(|e|!matches!(&e.result,Some(LifecycleResult::CardPoints{source,..}) if source.card==CardId::Neutrality&&e.round==2)));
    let mut normal = neutrality_fixture(0);
    next_round(&mut normal);
    decide(&mut normal, false);
    work(&mut normal);
    assert!(normal.state.lifecycle_trace.iter().any(|e|matches!(&e.result,Some(LifecycleResult::CardPoints{source,bonus_points:2}) if source.card==CardId::Neutrality&&e.round==2)));
}
#[test]
fn g_late_sleeper_and_other_neutrality_alternate_from_round_starting_player() {
    let mut game = neutrality_fixture(3);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    for p in [1, 4] {
        game.state.players[p]
            .workers
            .fill(Some("occupation".into()));
    }
    game.state.players[2].workers[1] = Some("occupation".into());
    game.state.current_player = Some(2);
    assert!(!game.has_unplaced_worker(0));
    assert!(!game.has_unplaced_worker(3));
    apply(
        &mut game,
        Command::Place {
            player: 2,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    finish_action(&mut game);
    assert_eq!(game.state.current_player, Some(0));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "grain_seeds".into(),
        },
    );
    finish_action(&mut game);
    assert_eq!(game.state.current_player, Some(3));
    apply(
        &mut game,
        Command::Place {
            player: 3,
            worker: 0,
            space: "forest".into(),
        },
    );
    finish_action(&mut game);
    assert_eq!(game.state.current_player, Some(0));
}
#[test]
fn g_late_sleeper_cancels_an_actual_previous_coffee_visit_priority() {
    let mut game = fixture(&[CardId::CoffeeHouse]);
    activate(&mut game, 0, CardId::CoffeeHouse);
    let event = game
        .state
        .card_table
        .physical_rule_source(0, CardId::CoffeeHouse)
        .unwrap()
        .activation_event_id;
    game.create_card_action_space(0, CardId::CoffeeHouse, event)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "coffee_house".into(),
        },
    );
    finish_action(&mut game);
    assert!(game.coffee_next_round_turn().is_some());
    game.state.starting_player = 1;
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    assert!(game.state.round_context.early_work_turns.is_empty());
    assert_eq!(game.state.current_player, Some(1));
}
#[test]
fn g_late_sleeper_actual_round_before_borrow_grants_one_guest_after_lease_expiry() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![sleeper()],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 1, sleeper());
    game.state.players[0].inventory.insert(Good::Food, 10);
    for p in &mut game.state.players {
        p.workers.fill(Some("occupation".into()));
    }
    game.state.current_player = None;
    game.state.phase = Phase::WorkPhaseComplete;
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.operation.target == "round"
                && t.boundary == Boundary::Before
                && t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::JackOfAllTrades)
        })
    });
    let t = game.timing_observation().unwrap();
    let key = t
        .choices
        .iter()
        .find(|c| c.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BorrowOccupation {
                owner: 1,
                card: sleeper(),
            },
        },
    );
    until(&mut game, |g| g.late_sleep_observation().is_some());
    assert!(matches!(
        game.late_sleep_observation().unwrap().source,
        occupation_sources::RuleSource::Borrowed { .. }
    ));
    decide(&mut game, true);
    until(&mut game, |g| g.late_sleep_observation().is_some());
    decide(&mut game, false);
    work(&mut game);
    assert!(game.state.card_table.occupation_lease().is_none());
    assert!(game.sleeps_late(0));
    assert!(!game.sleeps_late(1));
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert!(game.state.players[1].guest_workers.is_empty());
    others_finished(&mut game);
    assert!(
        game.person_availability(0, WorkerRef::Guest { index: 0 })
            .unwrap()
            .is_available()
    );
}
#[test]
fn g_late_sleeper_actual_guest_precedes_pond_end_work_movement() {
    let mut game = fixture(&[CardId::PondWatchman]);
    activate(&mut game, 0, CardId::PondWatchman);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    others_finished(&mut game);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    finish_action(&mut game);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "grain_seeds".into(),
        },
    );
    finish_action(&mut game);
    assert!(game.active_work_movement_window().is_none());
    assert!(
        game.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::PlaceGuest { player: 0, .. }))
    );
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "day_laborer".into(),
        },
    );
    finish_action(&mut game);
    assert!(game.active_work_movement_window().is_some());
    assert!(
        game.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::MoveFamily { player: 0, .. }))
    );
}
fn normal_step(game: &mut Game) {
    let legal = game.legal_actions();
    let command = if let Some(t) = game.timing_observation() {
        Command::FinishTiming { player: t.player }
    } else if game.state.pending.as_ref().is_some_and(|p| {
        p.stage == Stage::ActionChoice
            && p.space == "occupation"
            && p.player == 0
            && game.state.card_table.active_owned(0).unwrap().is_empty()
    }) {
        Command::ChooseCard {
            player: 0,
            card: sleeper(),
            cost: CostChoice::Resources,
        }
    } else if game.state.round == 1
        && game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.card_table.active_owned(0).unwrap().is_empty()
    {
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        }
    } else {
        legal.iter().find(|c|matches!(c,Command::FinishAction{..})).cloned().or_else(||legal.iter().find(|c|matches!(c,Command::Place{space,..}|Command::PlaceGuest{space,..} if !["occupation","p5_occupation_or_family_growth","build_rooms_or_stables","plow_field","sow_and_bake","major_or_minor","family_growth_then_minor","family_growth_without_room"].contains(&space.as_str()))).cloned()).unwrap_or_else(||game.recommend().unwrap())
    };
    apply(game, command);
}
#[test]
fn g_late_sleeper_short_normal_g_deal_actual_guest_save_retry_undo_and_public_replay() {
    let seed = (0..3000)
        .find(|&s| {
            setup::deal_cards_from_pool(s, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&sleeper())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    for _ in 0..1000 {
        if game.late_sleep_observation().is_some() {
            break;
        }
        assert!(game.state.round <= 2);
        normal_step(&mut game);
    }
    assert_eq!(game.state.round, 2);
    let o = game.late_sleep_observation().unwrap();
    let c = Command::ChooseLateSleep {
        player: 0,
        source: o.source,
        sleep: true,
    };
    let before = game.clone();
    game.apply("normal-announcement", c.clone()).unwrap();
    let after = game.clone();
    game.apply("normal-announcement", c.clone()).unwrap();
    assert_eq!(game, after);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before.state);
    for _ in 0..1000 {
        if game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        assert_eq!(game.state.round, 2);
        normal_step(&mut game);
    }
    assert_eq!(game.state.current_player, Some(0));
    assert!((1..PLAYER_COUNT).all(|p| !game.has_qualified_person(p)));
    let guest = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::PlaceGuest { player: 0, .. }))
        .unwrap();
    apply(&mut game, guest);
    finish_action(&mut game);
    assert!(game.state.players[0].guest_workers[0].space.is_some());
    assert_eq!(game.feeding_required(0), 4);
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
}

#[test]
fn g_late_sleeper_last_guest_can_coexist_with_hired_helpers() {
    let mut game = fixture(&[CardId::HiredHelpers]);
    activate(&mut game, 0, CardId::HiredHelpers);
    next_round(&mut game);
    decide(&mut game, true);
    work(&mut game);
    others_finished(&mut game);
    for (worker, space) in [(0, "forest"), (1, "day_laborer")] {
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker,
                space: space.into(),
            },
        );
        finish_action(&mut game);
    }
    assert_eq!(game.state.current_player, Some(0));
    let hired = Command::ActivateTemporaryGuest {
        player: 0,
        card: CardId::HiredHelpers,
        animal: None,
    };
    assert!(game.legal_actions().contains(&hired));
    assert!(
        game.legal_actions()
            .contains(&Command::PassOptionalGuestTurn { player: 0 })
    );
    apply(&mut game, hired);
    assert_eq!(game.state.players[0].guest_workers.len(), 2);
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 1,
            space: "grain_seeds".into(),
        },
    );
    finish_action(&mut game);
    assert_eq!(game.state.current_player, Some(0));
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "fishing".into(),
        },
    );
    finish_action(&mut game);
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("fishing")
    );
    assert_eq!(
        game.state.players[0].guest_workers[1].space.as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(game.feeding_required(0), 4);
}
