use super::*;
fn pond() -> CardId {
    CardId::try_from(108046).unwrap()
}
#[test]
fn g_pond_watchman_definition_is_a_four_player_ordinary_occupation() {
    let definition = cards::card(pond()).expect("Pond Watchman executes");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(pond()).min_players, Some(4));
    assert!(work_movements::movement_rule(pond()).is_some());
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("pond-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}; pending {:?}", game.state.pending));
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..400 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = if let Some(t) = game.timing_observation() {
            Command::FinishTiming { player: t.player }
        } else if let Some(h) = game.housing_observation() {
            Command::ChooseHousing {
                player: h.player,
                plan: h.recommended,
            }
        } else if let Some(pending) = game
            .state
            .pending
            .as_ref()
            .filter(|p| p.stage == Stage::ActionChoice && game.state.lifecycle.is_empty())
        {
            if pending.space == "p5_build_room_or_traveling_players" {
                Command::ChooseTravelingPlayers {
                    player: pending.player,
                }
            } else {
                Command::FinishAction {
                    player: pending.player,
                }
            }
        } else if let Some(c) = [
            "grain_seeds",
            "reed_bank",
            "clay_pit",
            "p5_clay_3",
            "p5_reed_stone_wood",
            "day_laborer",
            "p5_build_room_or_traveling_players",
            "starting_player",
            "major_or_minor",
        ]
        .iter()
        .find_map(|id| {
            actions.iter().find(
                |c| matches!(c,Command::Place { player,space,.. } if *player != 0 && space == id),
            )
        })
        .cloned()
        {
            c
        } else if let Some(c) = actions
            .iter()
            .find(|c| matches!(c, Command::FinishWorkMovements { .. }))
            .cloned()
        {
            c
        } else {
            Command::Advance
        };
        apply(game, command);
    }
    panic!("Pond boundary not reached, round {}", game.state.round);
}
fn activate(game: &mut Game, owner: usize, card: CardId) -> u64 {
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
    event
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![pond()],
        vec![CardId::MasterForester],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, pond());
    for player in &mut game.state.players {
        player.workers.fill(Some(format!("fixture-{}", player.id)));
    }
    game.state.players[0].workers[0] = None;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.active_work_movement_window().is_some());
    game
}
fn movement(game: &Game, space: &str) -> Option<Command> {
    game.legal_actions().into_iter().find(|c|matches!(c,Command::MoveFamily { source,space:actual,.. } if *source == pond() && actual == space))
}
#[test]
fn g_pond_watchman_pays_one_food_before_actual_move_and_actual_wood_action() {
    let mut game = fixture();
    let food = game.state.players[0].inventory[&Good::Food];
    let wood = game
        .state
        .spaces
        .iter()
        .find(|s| s.id == "forest")
        .unwrap()
        .accumulation[&Good::Wood];
    let command = movement(&game, "forest").unwrap();
    apply(&mut game, command);
    let action_id = game.state.pending.as_ref().unwrap().action_event_id;
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
    assert_eq!(game.state.players[0].workers[0].as_deref(), Some("fishing"));
    assert!(game.state.lifecycle_trace.iter().any(|e|e.boundary.is_none() && e.operation.parent_event_id == Some(action_id) && matches!(&e.result,Some(rounds::LifecycleResult::Payment {goods:payment}) if payment == &goods(&[(Good::Food,1)]))));
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers[0].as_deref(), Some("forest"));
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood);
    let moved = game
        .state
        .trace
        .iter()
        .find(|e| {
            e.stage == Stage::WorkerMoveBody
                && e.action_cause
                    .as_ref()
                    .is_some_and(|cause| cause.action_event_id == action_id)
        })
        .unwrap();
    assert!(moved.action_use.as_ref().unwrap().placement.is_none());
    assert!(moved.action_use.as_ref().unwrap().movement.is_some());
    assert!(!game.state.trace.iter().any(|e| {
        e.stage == Stage::WorkerPlaceBody
            && e.action_cause
                .as_ref()
                .is_some_and(|cause| cause.action_event_id == action_id)
    }));
    assert!(movement(&game, "p5_wood_4").is_none());
}
#[test]
fn g_pond_watchman_destination_requires_printed_wood_accumulation_and_live_vacancy() {
    let mut game = fixture();
    assert!(movement(&game, "forest").is_some());
    assert!(movement(&game, "p5_reed_stone_wood").is_none());
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "clay_pit")
        .unwrap()
        .accumulation
        .insert(Good::Wood, 2);
    assert!(movement(&game, "clay_pit").is_none());
    game.state.players[1].workers[0] = Some("forest".into());
    assert!(movement(&game, "forest").is_none());
    game.state.players[1].workers[0] = Some("vacated-fixture".into());
    assert!(movement(&game, "forest").is_some());
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "forest")
        .unwrap()
        .accumulation
        .clear();
    assert!(movement(&game, "forest").is_none());
}
#[test]
fn g_pond_watchman_food_and_added_space_fee_are_affordable_together() {
    let mut game = fixture();
    let event = activate(&mut game, 1, CardId::MasterForester);
    game.create_card_action_space(1, CardId::MasterForester, event)
        .unwrap();
    let destination = action_spaces::MASTER_FORESTER_SPACE;
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == destination)
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 2)]);
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    assert!(movement(&game, destination).is_none());
    game.state.players[0].inventory = goods(&[(Good::Food, 3)]);
    let recipient_food = game.state.players[1].inventory[&Good::Food];
    let command = movement(&game, destination).unwrap();
    apply(&mut game, command);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        recipient_food + 2
    );
}
#[test]
fn g_pond_watchman_fishing_before_play_qualifies_but_guests_do_not() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([vec![pond()], vec![], vec![], vec![], vec![]]).unwrap();
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let choice = game
        .card_choices_for_card_at(0, "occupation", pond())
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, choice);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(movement(&game, "forest").is_some());
    let mut guest = fixture();
    let snapshot = guest
        .active_work_movement_window()
        .unwrap()
        .last_placement
        .clone();
    guest.state.round_context.work_movements = work_movements::WorkMovementPhase::Awaiting {
        last_placement: Some(snapshot),
    };
    guest.state.players[0].workers[0] = Some("old-fixture".into());
    guest.state.players[0].guest_workers.push(GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        round: 1,
        space: None,
    });
    guest.state.current_player = Some(0);
    apply(
        &mut guest,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "fishing".into(),
        },
    );
    until(&mut guest, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(movement(&guest, "forest").is_none());
}
#[test]
fn g_pond_watchman_payment_rechecks_source_and_food_without_partial_move() {
    let mut game = fixture();
    let command = movement(&game, "forest").unwrap();
    apply(&mut game, command);
    until(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|s| &s.effect),
            Some(rounds::LifecycleEffect::PayWorkMovement { .. })
        )
    });
    game.state.players[0].inventory.remove(&Good::Food);
    let before = game.clone();
    assert!(game.apply("pond-no-food-body", Command::Advance).is_err());
    assert_eq!(game, before);
    assert_eq!(game.state.players[0].workers[0].as_deref(), Some("fishing"));
}
#[test]
fn g_pond_watchman_normal_deal_payment_move_save_retry_undo_public_record() {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&pond())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let choice = game
        .card_choices_for_card_at(0, "occupation", pond())
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, choice);
    until(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "fishing".into(),
        },
    );
    until(&mut game, |g| {
        g.active_work_movement_window().is_some()
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.round, 1);
    let before = game.state.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    let command = movement(&game, "forest").unwrap();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("normal-pond-move", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-pond-move", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    saved.apply("normal-pond-move", command).unwrap();
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before);
    until(&mut game, |g| {
        g.state.round == 2
            && g.state.phase == Phase::Work
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    until(&mut saved, |g| {
        g.state.round == 2
            && g.state.phase == Phase::Work
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
    assert!(game.state.trace.iter().any(|e| {
        e.stage == Stage::WorkerMoveBody
            && e.action_use.as_ref().is_some_and(|a| {
                a.movement.as_ref().is_some_and(|m| {
                    m.to == "forest" && m.worker.identity() == WorkerIdentity::Family { index: 1 }
                })
            })
    }));
    game.validate().unwrap();
    assert!(game.record().replay().unwrap().game().state == game.state);
}
#[test]
fn g_pond_watchman_borrowed_source_pays_borrower_and_stale_lease_rejects_before_payment() {
    let mut game = fixture();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![pond()],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 1, pond());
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
                .physical_rule_source(1, pond())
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
    let snapshot = game
        .active_work_movement_window()
        .unwrap()
        .last_placement
        .clone();
    game.state.round_context.work_movements = work_movements::WorkMovementPhase::Awaiting {
        last_placement: Some(snapshot),
    };
    game.open_work_movements();
    let recipient = game.state.players[1].inventory.clone();
    let command = movement(&game, "forest").unwrap();
    apply(&mut game, command);
    until(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|s| &s.effect),
            Some(rounds::LifecycleEffect::PayWorkMovement { .. })
        )
    });
    let mut stale = game.clone();
    assert_eq!(
        stale.state.card_table.expire_occupation_lease(lease.expiry),
        Some(lease)
    );
    let before = stale.clone();
    assert!(stale.apply("expired-pond-pay", Command::Advance).is_err());
    assert_eq!(stale, before);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory, recipient);
    assert!(game.state.lifecycle_trace.iter().any(|e|matches!(&e.subject,Some(rounds::LifecycleSubject::WorkMovementPayment {source,..}) if *source==lease.rule_source())));
    assert_eq!(game.state.players[0].workers[0].as_deref(), Some("forest"));
}
#[test]
fn g_pond_watchman_and_acrobat_move_in_starting_player_order() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![pond()], vec![CardId::Acrobat], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, 0, pond());
    for player in &mut game.state.players {
        player.workers.fill(Some(format!("fixture-{}", player.id)));
    }
    game.state.players[0].workers[0] = None;
    game.state.players[1].workers[0] = None;
    game.state.players[1].workers[1] = None;
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let choice = game
        .card_choices_for_card_at(1, "occupation", CardId::Acrobat)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, choice);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 1,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.active_work_movement_window().unwrap().owner_order,
        vec![0, 1, 2, 3, 4]
    );
    let later = Command::MoveFamily {
        player: 1,
        worker: 1,
        source: CardId::Acrobat,
        space: "grain_seeds".into(),
    };
    assert!(!game.legal_actions().contains(&later));
    let command = movement(&game, "forest").unwrap();
    apply(&mut game, command);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.space_occupants("fishing").is_empty());
    assert!(game.legal_actions().contains(&later));
    apply(&mut game, later);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[1].workers[1].as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|e| e.stage == Stage::WorkerMoveBody)
            .count(),
        2
    );
}

#[test]
fn delta_forest_farmer_spends_wood_on_an_originally_empty_action() {
    forest_farmer_movement(false);
}

#[test]
fn beta_village_school_funds_forest_farmer_before_family_movement() {
    forest_farmer_movement(true);
}

fn forest_farmer_movement(village_school: bool) {
    let card = CardId::ForestFarmer;
    let mut game = Game::new(7, 0).unwrap();
    let mut hand = vec![card];
    if village_school {
        hand.extend([CardId::VillageSchool, CardId::Spices]);
    }
    game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, 0, card);
    if village_school {
        let plan = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::VillageSchool,
                &goods(&[(Good::Stone, 1), (Good::Reed, 1)]),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state.card_table.commit_play(plan, activation).unwrap();
    }
    for player in &mut game.state.players {
        player.workers.fill(Some(format!("fixture-{}", player.id)));
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, u32::from(!village_school))]);
    game.state.players[0].workers[0] = None;
    game.state.players[1].workers[0] = Some("forest".into());
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions()
            .iter()
            .any(|action| matches!(action, Command::ChooseFarm { .. }))
    });
    let plow = game
        .legal_actions()
        .into_iter()
        .find(|action| matches!(action, Command::ChooseFarm { .. }))
        .unwrap();
    apply(&mut game, plow);
    until(&mut game, |game| {
        game.active_work_movement_window().is_some()
    });
    assert_eq!(
        game.active_work_movement_window().unwrap().owner_order,
        vec![1, 2, 3, 4, 0]
    );
    game.state.players[1].workers[0] = Some("vacated-fixture".into());
    let move_to = |game: &Game, space: &str| {
        game.legal_actions().into_iter().find(|action| {
        matches!(action, Command::MoveFamily { source, space: actual, .. } if *source == card && actual == space)
    })
    };
    assert!(move_to(&game, "forest").is_none());
    let mut unfunded = game.clone();
    unfunded.state.players[0].inventory = goods(&[(Good::Food, 3)]);
    assert_eq!(move_to(&unfunded, "day_laborer").is_some(), village_school);

    let move_worker = move_to(&game, "day_laborer").unwrap();
    apply(&mut game, move_worker);
    if village_school {
        until(&mut game, |g| g.timing_observation().is_some());
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.choices[0].source_card, CardId::VillageSchool);
        assert_eq!(timing.choices[0].execution, abilities::Execution::Mandatory);
        assert_eq!(
            game.state.players[0].workers[0].as_deref(),
            Some("plow_field")
        );
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: timing.choices[0].key,
                option: EffectOption::VillageSchoolDiscount {
                    position: 0,
                    resource: Good::Wood,
                },
            },
        );
    }
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].workers[0].as_deref(),
        Some("day_laborer")
    );
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|action| matches!(action, Command::MoveFamily { source, .. } if *source == card))
    );
}
