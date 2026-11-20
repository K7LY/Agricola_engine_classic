use super::*;
fn bloomer() -> CardId {
    CardId::try_from(108036).unwrap()
}
#[test]
fn g_late_bloomer_definition_is_an_ordinary_four_player_occupation() {
    let definition = cards::card(bloomer()).expect("Late Bloomer executes");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(bloomer()).min_players, Some(4));
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("bloomer-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            owner,
            card,
            &goods(&[(Good::Food, 20)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn rooms(game: &mut Game, player: usize, count: usize) {
    if count == 2 {
        game.state.players[player].farm = Farm::new();
        return;
    }
    let cells = [
        farm::CellId::new(0, 1).unwrap(),
        farm::CellId::new(1, 1).unwrap(),
        farm::CellId::new(2, 1).unwrap(),
    ];
    game.state.players[player].farm = game.state.players[player]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: cells[..count - 2].to_vec(),
            stables: vec![],
        })
        .unwrap()
        .0;
}
fn fixture(other_count: usize, room_count: usize) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![bloomer(), CardId::AdoptiveParents],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, bloomer());
    for player in 1..PLAYER_COUNT {
        game.state.players[player].workers.resize(other_count, None);
        rooms(&mut game, player, other_count);
    }
    rooms(&mut game, 0, room_count);
    game.state.phase = Phase::Work;
    game.state.current_player = Some(1);
    game
}
fn choice(game: &Game) -> Option<Command> {
    game.legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::GrowAdultFamily { player: 0, .. }))
}
fn settle(game: &mut Game) {
    for _ in 0..200 {
        if game.state.lifecycle.is_empty() {
            return;
        }
        let command =
            game.timing_observation()
                .map_or(Command::Advance, |t| Command::FinishTiming {
                    player: t.player,
                });
        apply(game, command);
    }
    panic!("adult growth did not settle");
}
#[test]
fn g_late_bloomer_real_adult_growth_uses_no_worker_and_feeds_as_an_adult() {
    let mut game = fixture(3, 3);
    activate(&mut game, 0, CardId::AdoptiveParents);
    let food = game.state.players[0].inventory.clone();
    let before = game.state.players[0].workers.clone();
    let command = choice(&game).unwrap();
    apply(&mut game, command);
    settle(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(&game.state.players[0].workers[..2], before.as_slice());
    assert_eq!(game.state.players[0].workers[2], None);
    assert!(!game.state.players[0].newborns.contains(&2));
    assert_eq!(game.feeding_required(0), 6);
    assert_eq!(game.state.players[0].inventory, food);
    let (player, fact) = game.completed_family_growths().last().unwrap();
    assert_eq!(player, 0);
    assert_eq!((fact.before_count, fact.after_count), (2, 3));
    assert!(fact.newborn_workers.is_empty());
    assert_eq!(fact.offspring_count(), 1);
    assert!(game.has_unplaced_worker(0));
    assert!(choice(&game).is_none());
    assert!(
        game.state
            .trace
            .iter()
            .all(|event| event.stage != Stage::WorkerPlaceBody)
    );
}
#[test]
fn g_late_bloomer_uses_strict_real_family_sizes_and_actual_home_room() {
    let mut game = fixture(3, 3);
    game.state.players[1].workers.truncate(2);
    game.state.players[1].guest_workers.push(GuestWorker {
        round: 1,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        use_decision: worker_availability::GuestUseDecision::Accepted,
        space: None,
    });
    game.state.players[1].reed_hut_resident = Some(ReedHutResident {
        activation_event_id: 1,
        space: None,
    });
    assert!(choice(&game).is_none());
    game.state.players[1].workers.push(None);
    assert!(choice(&game).is_some());
    rooms(&mut game, 0, 2);
    assert!(choice(&game).is_none());

    let mut full = fixture(5, 5);
    full.state.players[0].workers.resize(4, None);
    full.state.players[0].reed_hut_resident = Some(ReedHutResident {
        activation_event_id: 1,
        space: None,
    });
    assert!(choice(&full).is_none());
    full.state.players[0].reed_hut_resident = None;
    assert!(choice(&full).is_some());
}
#[test]
fn g_late_bloomer_can_grow_twice_when_everyone_else_still_has_more_family() {
    let mut game = fixture(4, 4);
    for expected in [3, 4] {
        let command = choice(&game).unwrap();
        apply(&mut game, command);
        settle(&mut game);
        assert_eq!(game.state.players[0].workers.len(), expected);
    }
    assert!(choice(&game).is_none());
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [2, 0, 0, 0, 0]
    );
}
#[test]
fn g_late_bloomer_save_retry_undo_preserves_actual_source_and_foreign_decision() {
    let mut game = fixture(3, 3);
    let before = game.state.clone();
    let command = choice(&game).unwrap();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("adult-grow", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("adult-grow", command.clone()).unwrap(), accepted);
    assert_eq!(game, once);
    saved.apply("adult-grow", command).unwrap();
    settle(&mut game);
    settle(&mut saved);
    assert_eq!(game, saved);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn g_late_bloomer_undo_restores_an_interrupted_foreign_action_choice() {
    let mut game = fixture(3, 3);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
        {
            break;
        }
        let command =
            game.timing_observation()
                .map_or(Command::Advance, |t| Command::FinishTiming {
                    player: t.player,
                });
        apply(&mut game, command);
    }
    assert_eq!(
        game.state.pending.as_ref().unwrap().stage,
        Stage::ActionChoice
    );
    let before = game.state.clone();
    let command = choice(&game).unwrap();
    apply(&mut game, command);
    settle(&mut game);
    assert_eq!(game.state.players[0].workers.len(), 3);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn g_late_bloomer_rechecks_room_and_family_at_actual_body_atomically() {
    let mut game = fixture(3, 3);
    let command = choice(&game).unwrap();
    apply(&mut game, command);
    while !matches!(
        game.state.lifecycle.front().map(|s| &s.effect),
        Some(rounds::LifecycleEffect::GrowAdultFamily { .. })
    ) {
        apply(&mut game, Command::Advance);
    }
    game.state.players[1].workers.truncate(2);
    let before = game.clone();
    assert!(
        game.apply("ineligible-adult-body", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}
#[test]
fn g_late_bloomer_restarts_regular_work_before_remaining_movement() {
    let mut game = fixture(3, 3);
    for p in &mut game.state.players {
        p.workers.fill(Some(format!("done-{}", p.id)));
    }
    game.state.round_context.work_movements = work_movements::WorkMovementPhase::Complete {};
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    assert!(!game.automatic_advance_available());
    assert_eq!(game.optional_continuation_player(), Some(0));
    let command = choice(&game).unwrap();
    apply(&mut game, command);
    settle(&mut game);
    assert_eq!(game.state.phase, Phase::Work);
    assert_eq!(game.state.current_player, Some(0));
    let place = Command::Place {
        player: 0,
        worker: 2,
        space: "grain_seeds".into(),
    };
    assert!(game.legal_actions().contains(&place));
    apply(&mut game, place);
    for _ in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command =
            game.timing_observation()
                .map_or(Command::Advance, |t| Command::FinishTiming {
                    player: t.player,
                });
        apply(&mut game, command);
    }
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
}
#[test]
fn g_late_bloomer_borrower_receives_adult_and_source_expiry_rejects_before_body() {
    let mut game = fixture(3, 3);
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![bloomer()],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 1, bloomer());
    let event_id = game.allocate_id().unwrap();
    let lease = occupation_sources::OccupationLease {
        source: occupation_sources::BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(1, bloomer())
                .unwrap(),
            event_id,
        },
        expiry: occupation_sources::LeaseExpiry::WorkPhaseEnd {
            event_id: game.state.round_context.work_id,
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    let command = choice(&game).unwrap();
    apply(&mut game, command);
    while !matches!(
        game.state.lifecycle.front().map(|s| &s.effect),
        Some(rounds::LifecycleEffect::GrowAdultFamily { .. })
    ) {
        apply(&mut game, Command::Advance);
    }
    let mut stale = game.clone();
    stale.state.card_table.expire_occupation_lease(lease.expiry);
    let before = stale.clone();
    assert!(stale.apply("stale-adult-body", Command::Advance).is_err());
    assert_eq!(stale, before);
    settle(&mut game);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[1].workers.len(), 3);
    game.state.card_table.expire_occupation_lease(lease.expiry);
    assert_eq!(game.state.players[0].workers.len(), 3);
}
#[test]
fn g_late_bloomer_new_regular_person_precedes_an_existing_pond_movement_window() {
    let mut game = fixture(3, 3);
    game.state.card_table = CardTable::new([
        vec![bloomer(), CardId::PondWatchman],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, bloomer());
    activate(&mut game, 0, CardId::PondWatchman);
    for p in &mut game.state.players {
        p.workers.fill(Some(format!("done-{}", p.id)));
    }
    game.state.players[0].workers[0] = None;
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    for _ in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let c = game
            .timing_observation()
            .map_or(Command::Advance, |t| Command::FinishTiming {
                player: t.player,
            });
        apply(&mut game, c);
    }
    assert!(game.active_work_movement_window().is_some());
    let grow = choice(&game).unwrap();
    apply(&mut game, grow);
    settle(&mut game);
    let movement = Command::MoveFamily {
        player: 0,
        worker: 0,
        source: CardId::PondWatchman,
        space: "forest".into(),
    };
    assert!(!game.legal_actions().contains(&movement));
    let before = game.clone();
    assert!(game.apply("premature-pond-move", movement.clone()).is_err());
    assert_eq!(game, before);
    assert!(
        game.apply(
            "premature-pond-finish",
            Command::FinishWorkMovements { player: 0 }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let placement = Command::Place {
        player: 0,
        worker: 2,
        space: "grain_seeds".into(),
    };
    assert!(game.legal_actions().contains(&placement));
    apply(&mut game, placement);
    for _ in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let c = game
            .timing_observation()
            .map_or(Command::Advance, |t| Command::FinishTiming {
                player: t.player,
            });
        apply(&mut game, c);
    }
    assert!(game.legal_actions().contains(&movement));
    apply(&mut game, movement);
    for _ in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let c = game
            .timing_observation()
            .map_or(Command::Advance, |t| Command::FinishTiming {
                player: t.player,
            });
        apply(&mut game, c);
    }
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(game.state.players[0].workers[0].as_deref(), Some("forest"));
}
#[test]
fn g_late_bloomer_public_reference_rebinds_canonical_live_source() {
    let game = fixture(3, 3);
    let command = choice(&game).unwrap();
    let decision = game.record_decision(&command).unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&decision).unwrap(),
        serde_json::json!({"type":"grow_adult_family","player":0,"source_card":"108036"})
    );
    assert_eq!(decision.resolve(&game).unwrap(), command);
}

#[test]
fn g_late_bloomer_adult_growth_counts_for_birthstone_and_nicholas() {
    let mut game = fixture(3, 3);
    game.state.card_table = CardTable::new([
        vec![bloomer(), CardId::Birthstone, CardId::Nicholas],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, bloomer());
    activate(&mut game, 0, CardId::Birthstone);
    game.state.players[0].inventory.insert(Good::Stone, 1);
    game.state.current_player = Some(0);
    let grow = choice(&game).unwrap();
    apply(&mut game, grow);
    for _ in 0..200 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Birthstone)
        }) {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| Command::FinishTiming {
                player: timing.player,
            });
        apply(&mut game, command);
    }
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Birthstone)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::PayThenReceive {
                cost: goods(&[(Good::Stone, 1)]),
                goods: Inventory::new(),
            },
        },
    );
    settle(&mut game);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
    let before_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: CardId::Nicholas,
        cost: CostChoice::Resources,
    };
    for _ in 0..200 {
        if game.legal_actions().contains(&play) {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| Command::FinishTiming {
                player: timing.player,
            });
        apply(&mut game, command);
    }
    apply(&mut game, play);
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| Command::FinishTiming {
                player: timing.player,
            });
        apply(&mut game, command);
    }
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&before_food)
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.boundary.is_none()
            && event.actor == Some(0)
            && matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt {
                card: CardId::Nicholas,
                goods: received,
                ..
            }) if *received == goods(&[(Good::Food, 1)]))
    }));
    for player in 1..PLAYER_COUNT {
        assert_eq!(
            game.state.players[player].inventory.get(&Good::Vegetable),
            Some(&1)
        );
    }
}

#[test]
fn g_late_bloomer_adult_growth_triggers_prodigy_and_ski_instructor() {
    let mut game = fixture(3, 3);
    game.state.card_table = CardTable::new([
        vec![bloomer(), CardId::ChildProdigy],
        vec![CardId::SkiInstructor],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, bloomer());
    activate(&mut game, 0, CardId::ChildProdigy);
    activate(&mut game, 1, CardId::SkiInstructor);
    game.state.players[0].inventory = goods(&[(Good::Food, 2), (Good::Wood, 2)]);
    game.state.players[1].inventory.clear();
    let grow = choice(&game).unwrap();
    apply(&mut game, grow);
    for _ in 0..200 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::ChildProdigy)
        }) {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| {
                timing
                    .choices
                    .iter()
                    .find(|choice| choice.execution == abilities::Execution::Mandatory)
                    .map_or(
                        Command::FinishTiming {
                            player: timing.player,
                        },
                        |choice| Command::ChooseEffect {
                            player: timing.player,
                            key: choice.key,
                        },
                    )
            });
        apply(&mut game, command);
    }
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::ChildProdigy)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::PayThenReceive {
                cost: goods(&[(Good::Wood, 2)]),
                goods: Inventory::new(),
            },
        },
    );
    for _ in 0..200 {
        if game.state.lifecycle.is_empty() {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| {
                timing
                    .choices
                    .iter()
                    .find(|choice| choice.execution == abilities::Execution::Mandatory)
                    .map_or(
                        Command::FinishTiming {
                            player: timing.player,
                        },
                        |choice| Command::ChooseEffect {
                            player: timing.player,
                            key: choice.key,
                        },
                    )
            });
        apply(&mut game, command);
    }
    assert!(game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        2
    );

    let mut own = fixture(3, 3);
    own.state.card_table = CardTable::new([
        vec![bloomer(), CardId::SkiInstructor],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut own, 0, bloomer());
    activate(&mut own, 0, CardId::SkiInstructor);
    let activation = own
        .state
        .card_table
        .activation(CardId::SkiInstructor)
        .unwrap()
        .event_id;
    let grow = choice(&own).unwrap();
    apply(&mut own, grow);
    settle(&mut own);
    assert_eq!(
        own.source_uses(occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert!(
        own.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::SkiInstructor)
    );
}

#[test]
fn g_late_bloomer_birthstone_on_play_counts_only_adult_growth_this_round() {
    let mut base = fixture(3, 3);
    base.state.card_table = CardTable::new([
        vec![bloomer(), CardId::Birthstone],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut base, 0, bloomer());
    base.state.players[0].inventory.insert(Good::Stone, 1);
    base.state.current_player = Some(0);
    let grow = choice(&base).unwrap();
    apply(&mut base, grow);
    settle(&mut base);
    assert_eq!(base.state.players[0].workers.len(), 3);
    for same_round in [true, false] {
        let mut game = base.clone();
        if !same_round {
            game.state.round += 1;
            game.state.round_context.round_trace_start = game.state.trace.len();
            game.state.round_context.work_trace_start = game.state.trace.len();
            let round = game.operation("round", None).unwrap();
            let work = game.operation("work-phase", Some(round.event_id)).unwrap();
            game.state.round_context.round_id = round.event_id;
            game.state.round_context.work_id = work.event_id;
        }
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: 0,
            card: CardId::Birthstone,
            cost: CostChoice::Resources,
        };
        for _ in 0..200 {
            if game.legal_actions().contains(&play) {
                break;
            }
            let command = game
                .timing_observation()
                .map_or(Command::Advance, |timing| Command::FinishTiming {
                    player: timing.player,
                });
            apply(&mut game, command);
        }
        apply(&mut game, play);
        for _ in 0..200 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Birthstone)
            }) || game.state.pending.is_none() && game.state.lifecycle.is_empty()
            {
                break;
            }
            let command = game
                .timing_observation()
                .map_or(Command::Advance, |timing| Command::FinishTiming {
                    player: timing.player,
                });
            apply(&mut game, command);
        }
        let key = game
            .timing_observation()
            .and_then(|timing| {
                timing
                    .choices
                    .into_iter()
                    .find(|choice| choice.source_card == CardId::Birthstone)
            })
            .map(|choice| choice.key);
        assert_eq!(key.is_some(), same_round, "same_round={same_round}");
        if let Some(key) = key {
            apply(
                &mut game,
                Command::ChooseEffectOption {
                    player: 0,
                    key,
                    option: rule_actions::EffectOption::PayThenReceive {
                        cost: goods(&[(Good::Stone, 1)]),
                        goods: Inventory::new(),
                    },
                },
            );
            settle(&mut game);
        }
        assert_eq!(
            earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
            i64::from(same_round)
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Stone)
                .copied()
                .unwrap_or(0),
            u32::from(!same_round)
        );
    }
}

#[test]
fn g_late_bloomer_cannot_interrupt_committed_family_growth_or_twins_before() {
    let mut game = fixture(3, 3);
    game.state.card_table = CardTable::new([
        vec![bloomer(), CardId::ReedHut, CardId::MotherOfTwins],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, bloomer());
    activate(&mut game, 0, CardId::MotherOfTwins);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::ReedHut,
            &goods(&[(Good::Reed, 4), (Good::Wood, 1)]),
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.state.players[0].reed_hut_resident = Some(ReedHutResident {
        activation_event_id: event,
        space: None,
    });
    game.state.players[0].inventory = goods(&[(Good::Food, 3)]);
    game.state.round = 6;
    game.state.current_player = Some(0);
    let adult =
        choice(&game).expect("adult growth is available before the other growth is committed");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_occupation_or_family_growth".into(),
        },
    );
    for _ in 0..200 {
        if game
            .legal_actions()
            .contains(&Command::ChooseFamilyGrowth { player: 0 })
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    apply(&mut game, Command::ChooseFamilyGrowth { player: 0 });
    let destinations = game.pending_growth_destinations(game.state.pending.as_ref().unwrap());
    assert!(destinations.contains(&FamilyGrowthDestination::Supply));
    assert!(destinations.contains(&FamilyGrowthDestination::ReedHutResident));
    assert!(choice(&game).is_none());
    let before = game.clone();
    assert!(game.apply("adult-at-growth-choice", adult.clone()).is_err());
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::Supply,
        },
    );
    for _ in 0..200 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::MotherOfTwins)
        }) {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| Command::FinishTiming {
                player: timing.player,
            });
        apply(&mut game, command);
    }
    let timing = game
        .timing_observation()
        .expect("twins decision opens before the committed growth");
    assert!(
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == CardId::MotherOfTwins)
    );
    assert!(choice(&game).is_none());
    let before = game.clone();
    assert!(game.apply("adult-at-twins-before", adult).is_err());
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::FinishTiming {
            player: timing.player,
        },
    );
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| Command::FinishTiming {
                player: timing.player,
            });
        apply(&mut game, command);
    }
    assert!(game.state.pending.is_none());
    assert!(game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(game.state.players[0].newborns.contains(&2));
    assert_eq!(game.state.current_player, Some(1));
}
