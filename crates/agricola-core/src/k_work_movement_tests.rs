//! Classic Acrobat/Countryman and their shared end-work movement opportunity.
use super::*;
#[test]
fn k_work_movement_classic_definitions_are_normal_four_player_occupations() {
    for id in [101269, 101289] {
        let card = CardId::try_from(id).unwrap();
        let definition = cards::card(card).expect("classic movement occupation must execute");
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.prerequisite, cards::Prerequisite::None);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(cards::metadata(card).min_players, Some(4));
    }
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("movement-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| {
            panic!(
                "{command:?}: {error}; round {} phase {:?} pending {:?}",
                game.state.round, game.state.phase, game.state.pending
            )
        });
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if stop(game) {
            return;
        }
        let command = if let Some(choice) = game.legal_actions().into_iter().find(|command| {
            matches!(
                command,
                Command::ChooseDelayedGuest {
                    use_guest: true,
                    ..
                }
            )
        }) {
            choice
        } else if let Some(timing) = game.timing_observation() {
            if let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
            {
                Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                }
            } else {
                Command::FinishTiming {
                    player: timing.player,
                }
            }
        } else if game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        {
            let pending = game.state.pending.as_ref().unwrap();
            if pending.space == "p5_build_room_or_traveling_players" {
                Command::ChooseTravelingPlayers {
                    player: pending.player,
                }
            } else {
                Command::FinishAction {
                    player: pending.player,
                }
            }
        } else {
            Command::Advance
        };
        apply(game, command);
    }
    panic!("movement boundary did not resolve");
}
fn gentleman_receipts(game: &Game) -> Vec<Inventory> {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|entry| entry.boundary.is_none())
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                if source.card() == CardId::Gentleman =>
            {
                Some(goods.clone())
            }
            _ => None,
        })
        .collect()
}
fn acrobat_fixture() -> Game {
    acrobat_fixture_with(&[])
}
fn acrobat_fixture_with(extra_owned: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = std::iter::once(CardId::Acrobat)
        .chain(extra_owned.iter().copied())
        .collect();
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    for &card in extra_owned {
        activate_fixture_card(&mut game, 0, card);
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let command = game
        .card_choices_for_card_at(0, "occupation", CardId::Acrobat)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    game.state.current_player = Some(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    game
}
#[test]
fn k_work_movement_acrobat_offers_a_second_action_after_regular_people_finish() {
    let game = acrobat_fixture();
    assert!(
        game.legal_actions()
            .iter()
            .any(|command| serde_json::to_value(command).unwrap()["type"] == "move_family"),
        "Acrobat must offer its action after the final handoff"
    );
}
#[test]
fn k_work_movement_acrobat_moves_the_same_family_then_runs_a_real_action() {
    let mut game = acrobat_fixture_with(&[CardId::Gentleman]);
    assert_eq!(gentleman_receipts(&game), vec![goods(&[(Good::Food, 1)])]);
    let before = game.clone();
    let bad = Command::MoveFamily {
        player: 0,
        worker: 1,
        source: CardId::Countryman,
        space: "grain_seeds".into(),
    };
    assert!(game.apply("bad-move", bad).is_err());
    assert_eq!(game, before);
    let command = Command::MoveFamily {
        player: 0,
        worker: 1,
        source: CardId::Acrobat,
        space: "grain_seeds".into(),
    };
    let accepted = game.apply("acrobat-move", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("acrobat-move", command).unwrap(), accepted);
    assert_eq!(game, once);
    assert_eq!(
        game.state.players[0].workers[1].as_deref(),
        Some("p5_build_room_or_traveling_players")
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].workers[1].as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(
        gentleman_receipts(&game),
        vec![goods(&[(Good::Food, 1)])],
        "Acrobat's movement is another action of the same placed person"
    );
    let movement = game
        .state
        .trace
        .iter()
        .find(|entry| entry.stage == Stage::WorkerMoveBody)
        .unwrap();
    let fact = movement.action_use.as_ref().unwrap();
    assert!(fact.placement.is_none());
    assert_eq!(
        fact.movement.as_ref().unwrap().source.card(),
        CardId::Acrobat
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody && entry.actor == 0)
            .count(),
        2
    );
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert!(game.active_work_movement_window().is_none());
}
#[test]
fn k_work_movement_frozen_qualification_does_not_freeze_destination_vacancy() {
    let mut game = acrobat_fixture();
    game.state.players[1].workers[0] = Some("grain_seeds".into());
    assert!(!game.legal_actions().iter().any(
        |command| matches!(command, Command::MoveFamily { space, .. } if space == "grain_seeds")
    ));
    game.state.players[1].workers[0] = Some("vacated-fixture".into());
    assert!(game.space_occupants("grain_seeds").is_empty());
    assert!(
        game.legal_actions()
            .iter()
            .any(|command| matches!(command,Command::MoveFamily{space,..} if space=="grain_seeds"))
    );
    assert!(
        game.legal_actions()
            .iter()
            .any(|command| matches!(command,Command::MoveFamily{space,..} if space=="plow_field"))
    );
}
#[test]
fn k_work_movement_decline_is_explicit_and_can_be_undone() {
    let mut game = acrobat_fixture();
    let before = game.state.clone();
    apply(&mut game, Command::FinishWorkMovements { player: 0 });
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1500 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "p5_wood_4",
                "p5_clay_3",
                "reed_bank",
                "clay_pit",
                "fishing",
                "day_laborer",
                "p5_reed_stone_wood",
                "forest",
            ]
            .iter()
            .find_map(|id| {
                actions
                    .iter()
                    .find(|command| matches!(command,Command::Place{space,..} if space==id))
            })
            .cloned()
        } else {
            actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::FinishTiming { .. }
                            | Command::FinishAction { .. }
                            | Command::Advance
                    )
                })
                .cloned()
        }
        .unwrap_or_else(|| {
            panic!(
                "unexpected normal continuation {:?} {actions:?}",
                game.state.pending
            )
        });
        apply(game, command);
    }
    panic!("normal movement path did not reach boundary");
}
fn normal_place(game: &mut Game, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
    drive(game, |game| {
        game.state.lifecycle.is_empty()
            && (game.state.pending.is_none()
                || game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::ActionChoice))
    });
}
fn normal_play(game: &mut Game, worker: usize, card: CardId) {
    normal_place(game, worker, "occupation");
    let command = game
        .card_choices_for_card_at(0, "occupation", card)
        .into_iter()
        .next()
        .unwrap();
    apply(game, command);
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
fn normal_turn(game: &Game, round: u8) -> bool {
    game.state.round == round
        && game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
#[test]
fn k_work_movement_normal_k_deal_both_cards_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(42, 0, vec![Deck::K]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Acrobat)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Countryman)
    );
    normal_play(&mut game, 0, CardId::Acrobat);
    normal_until(&mut game, |game| normal_turn(game, 1));
    normal_place(&mut game, 1, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    normal_until(&mut game, |game| {
        game.active_work_movement_window().is_some() && normal_turn(game, 1)
    });
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 1,
            source: CardId::Acrobat,
            space: "plow_field".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: farm::FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![farm::CellId::try_from(2).unwrap()],
            },
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
    normal_until(&mut game, |game| normal_turn(game, 2));
    normal_play(&mut game, 0, CardId::Countryman);
    normal_until(&mut game, |game| normal_turn(game, 2));
    normal_place(&mut game, 1, "grain_seeds");
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    normal_until(&mut game, |game| {
        game.active_work_movement_window().is_some() && normal_turn(game, 2)
    });
    let before = game.clone();
    let command = Command::MoveFamily {
        player: 0,
        worker: 1,
        source: CardId::Countryman,
        space: "sow_and_bake".into(),
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game.apply("countryman-movement", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("countryman-movement", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        drive(current, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                && game.state.lifecycle.is_empty()
        });
        apply(
            current,
            Command::ChooseFarm {
                construction_payment: None,
                decline_hedge_keeper: false,
                wood_substitution: None,
                wood_carver: None,
                player: 0,
                room_costs: vec![],
                renovation_cost: None,
                plan: farm::FarmPlan::Sow {
                    plantings: vec![farm::Planting {
                        site: farm::CellId::try_from(2).unwrap().into(),
                        crop: farm::Crop::Grain,
                    }],
                },
            },
        );
        drive(current, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&3)
    );
    assert_eq!(
        game.state.players[0].workers[1].as_deref(),
        Some("sow_and_bake")
    );
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    game.validate().unwrap();
    normal_until(&mut game, |game| normal_turn(game, 3));
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public replay reaches the next ordinary decision"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before.state);
    assert_eq!(restored.record(), before.record());
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

fn countryman_fixture_with(extra_owned: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    // These isolated claims use the public late-round Vegetable action.
    game.state.round = 14;
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = std::iter::once(CardId::Countryman)
        .chain(extra_owned.iter().copied())
        .collect();
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    for &card in extra_owned {
        activate_fixture_card(&mut game, 0, card);
    }
    game.state.players[0].workers.push(None);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![farm::CellId::try_from(2).unwrap()],
        })
        .unwrap()
        .0;
    reveal_round_spaces(&mut game);
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    normal_place(&mut game, 0, "grain_seeds");
    normal_play(&mut game, 1, CardId::Countryman);
    normal_place(&mut game, 2, "vegetable");
    game
}
#[test]
fn k_work_movement_countryman_accepts_preplay_grain_but_only_one_of_two_people() {
    let mut game = countryman_fixture_with(&[CardId::Gentleman]);
    assert_eq!(gentleman_receipts(&game), vec![goods(&[(Good::Food, 1)])]);
    for worker in [0, 2] {
        assert!(game.legal_actions().contains(&Command::MoveFamily {
            player: 0,
            worker,
            source: CardId::Countryman,
            space: "sow_and_bake".into()
        }));
    }
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 0,
            source: CardId::Countryman,
            space: "sow_and_bake".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: farm::FarmPlan::Sow {
                plantings: vec![farm::Planting {
                    site: farm::CellId::try_from(2).unwrap().into(),
                    crop: farm::Crop::Grain,
                }],
            },
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert_eq!(
        gentleman_receipts(&game),
        vec![goods(&[(Good::Food, 1)])],
        "Countryman's movement does not place a new final person"
    );
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("vegetable")
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerMoveBody)
            .count(),
        1
    );
}
#[test]
fn k_work_movement_acrobat_rejects_a_traveling_players_person_placed_before_activation() {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::Acrobat];
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    normal_place(&mut game, 0, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    normal_play(&mut game, 1, CardId::Acrobat);
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::MoveFamily { .. }))
    );
}
#[test]
fn k_work_movement_guest_is_not_family_and_round_starting_player_anchors_owner_order() {
    let mut game = acrobat_fixture();
    let snapshot = game
        .active_work_movement_window()
        .unwrap()
        .last_placement
        .clone();
    game.state.round_context.work_movements = work_movements::WorkMovementPhase::Awaiting {
        last_placement: Some(snapshot),
    };
    game.state.players[1].guest_workers.push(GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: crate::worker_availability::GuestPlacementTiming::Ordinary,
        round: 1,
        space: None,
    });
    game.state.current_player = Some(1);
    game.state.phase = Phase::Work;
    game.state.spaces.push(space(
        "traveling_players",
        "Traveling Players",
        &[],
        &[(Good::Food, 1)],
        ImplementationStatus::Supported,
    ));
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 1,
            guest: 0,
            space: "traveling_players".into(),
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let window = game.active_work_movement_window().unwrap();
    assert_eq!(window.owner_order, vec![0, 1, 2, 3, 4]);
    assert!(
        window.claims.iter().all(|claim| claim.player == 0
            && claim.worker.identity() == WorkerIdentity::Family { index: 1 })
    );
}

fn reopen_for_one_more_person(game: &mut Game) {
    let snapshot = game
        .active_work_movement_window()
        .unwrap()
        .last_placement
        .clone();
    game.state.round_context.work_movements = work_movements::WorkMovementPhase::Awaiting {
        last_placement: Some(snapshot),
    };
    game.state.current_player = Some(0);
    game.state.phase = Phase::Work;
}
#[test]
fn k_work_movement_acrobat_moves_two_people_consecutively_to_distinct_actions() {
    let mut game = acrobat_fixture();
    reopen_for_one_more_person(&mut game);
    game.state.players[0].workers.push(None);
    game.state.spaces.push(space(
        "traveling_players",
        "Traveling Players",
        &[],
        &[(Good::Food, 1)],
        ImplementationStatus::Supported,
    ));
    normal_place(&mut game, 2, "traveling_players");
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 1,
            source: CardId::Acrobat,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.legal_actions().iter().any(
        |command| matches!(command,Command::MoveFamily{worker:2,space,..} if space=="plow_field")
    ));
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::MoveFamily { worker: 1, .. }))
    );
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 2,
            source: CardId::Acrobat,
            space: "plow_field".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: farm::FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![farm::CellId::try_from(2).unwrap()],
            },
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerMoveBody)
            .count(),
        2
    );
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
}
#[test]
fn k_work_movement_owned_acrobat_never_moves_its_temporary_guest() {
    let mut game = acrobat_fixture();
    reopen_for_one_more_person(&mut game);
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: crate::worker_availability::GuestPlacementTiming::Ordinary,
        round: 1,
        space: None,
    });
    game.state.spaces.push(space(
        "traveling_players",
        "Traveling Players",
        &[],
        &[(Good::Food, 1)],
        ImplementationStatus::Supported,
    ));
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "traveling_players".into(),
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let claims = &game.active_work_movement_window().unwrap().claims;
    assert_eq!(claims.len(), 1);
    assert_eq!(
        claims[0].worker.identity(),
        WorkerIdentity::Family { index: 1 }
    );
}
fn countryman_with_occupied_plow_and_sow(extra_owned: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = [CardId::Countryman, CardId::FieldWarden]
        .into_iter()
        .chain(extra_owned.iter().copied())
        .collect();
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    game.state.players[0].workers.extend([None, None]);
    reveal_round_spaces(&mut game);
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    game.state.players[1].workers[0] = Some("plow_and_sow".into());
    normal_place(&mut game, 0, "grain_seeds");
    normal_play(&mut game, 1, CardId::Countryman);
    normal_place(&mut game, 2, "p5_occupation_or_family_growth");
    let card = game
        .card_choices_for_card_at(0, "p5_occupation_or_family_growth", CardId::FieldWarden)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    normal_place(&mut game, 3, "day_laborer");
    for &card in extra_owned {
        activate_fixture_card(&mut game, 0, card);
    }
    game
}

#[test]
fn k_work_movement_countryman_uses_field_warden_for_initial_other_occupancy() {
    let mut game = countryman_with_occupied_plow_and_sow(&[]);
    let command = Command::MoveFamily {
        player: 0,
        worker: 0,
        source: CardId::Countryman,
        space: "plow_and_sow".into(),
    };
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.space_occupants("plow_and_sow").len(), 2);
    assert_eq!(
        match game
            .state
            .pending
            .as_ref()
            .unwrap()
            .placement_permission
            .unwrap()
        {
            stored_goods::PlacementPermission::SourceAccess(source) => source.card(),
            _ => panic!("expected passive source access"),
        },
        CardId::FieldWarden
    );
}

#[test]
fn k_work_movement_opinion_leader_preserves_field_warden_countryman_permission() {
    let mut game = countryman_with_occupied_plow_and_sow(&[CardId::OpinionLeader]);
    let activation = game
        .state
        .card_table
        .activation(CardId::OpinionLeader)
        .unwrap()
        .event_id;
    game.claim_action_space(
        0,
        AbilityReceiptSource {
            key: abilities::BoundaryKey::Ability {
                instance_id: activation,
                ability_index: 0,
            },
            source: game
                .state
                .card_table
                .rule_source(0, CardId::OpinionLeader)
                .unwrap(),
            trigger_event_id: activation,
        },
        "plow_and_sow".into(),
    )
    .unwrap();
    assert!(!game.claimed_space_used(0, "plow_and_sow"));
    assert_eq!(game.space_occupants("plow_and_sow")[0].player, 1);
    assert_eq!(
        match game
            .placement_permission(2, crate::WorkerRef::Family { index: 0 }, "plow_and_sow")
            .unwrap()
            .unwrap()
        {
            stored_goods::PlacementPermission::SourceAccess(source) => source.card(),
            _ => panic!("expected passive source access"),
        },
        CardId::OpinionLeader
    );
    let command = Command::MoveFamily {
        player: 0,
        worker: 0,
        source: CardId::Countryman,
        space: "plow_and_sow".into(),
    };
    assert!(
        game.legal_actions().contains(&command),
        "a shared claim must preserve the Field Warden-assisted Countryman move"
    );
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let permission = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .placement_permission
        .unwrap();
    let stored_goods::PlacementPermission::SourceAccess(permission) = permission else {
        panic!("expected passive source access");
    };
    assert_eq!(permission.card(), CardId::FieldWarden);
    assert_eq!(permission.user(), 0);
    assert_eq!(
        permission.activation_event_id(),
        game.state
            .card_table
            .activation(CardId::FieldWarden)
            .unwrap()
            .event_id
    );
    assert_eq!(game.space_occupants("plow_and_sow").len(), 2);
    assert!(game.claimed_space_used(0, "plow_and_sow"));
    game.state.players[0].workers[0] = Some("grain_seeds".into());
    assert!(
        game.placement_permission(0, crate::WorkerRef::Family { index: 0 }, "plow_and_sow")
            .is_err(),
        "vacating a claimed destination must not restore its owner's used permission"
    );
}

fn reveal_round_spaces(game: &mut Game) {
    game.state.round = 14;
    for id in game.round_order.clone() {
        if !game.state.spaces.iter().any(|space| space.id == id) {
            game.state.spaces.push(round_space(&id));
        }
    }
}
fn activate_fixture_card(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(player, fee),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(player);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}

#[test]
fn k_work_movement_source_owner_and_activation_rechecked_at_body_atomically() {
    let mut selected = acrobat_fixture();
    apply(
        &mut selected,
        Command::MoveFamily {
            player: 0,
            worker: 1,
            source: CardId::Acrobat,
            space: "grain_seeds".into(),
        },
    );
    assert_eq!(
        selected.state.pending.as_ref().unwrap().stage,
        Stage::WorkerMoveBody
    );
    for lost_owner in [true, false] {
        let mut game = selected.clone();
        let mut wire = serde_json::to_value(&game.state.card_table).unwrap();
        let card = serde_json::to_value(CardId::Acrobat).unwrap();
        if lost_owner {
            wire["owned"][0]
                .as_array_mut()
                .unwrap()
                .retain(|id| id != &card);
            wire["hands"][0].as_array_mut().unwrap().push(card.clone());
            wire["activations"]
                .as_array_mut()
                .unwrap()
                .retain(|played| played["card"] != card);
        } else {
            let event = game.allocate_id().unwrap();
            let old = game
                .state
                .card_table
                .activation(CardId::Acrobat)
                .unwrap()
                .event_id;
            wire["activations"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|played| played["card"] == card)
                .unwrap()["activation"]["event_id"] = event.into();
            wire["play_history"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|played| played["event_id"] == old)
                .unwrap()["event_id"] = event.into();
        }
        game.state.card_table = serde_json::from_value(wire).unwrap();
        let before = game.clone();
        assert!(
            game.apply("changed-movement-source", Command::Advance)
                .is_err()
        );
        assert_eq!(game, before);
        assert_eq!(
            game.state.players[0].workers[1].as_deref(),
            Some("p5_build_room_or_traveling_players")
        );
        assert!(
            !game
                .state
                .trace
                .iter()
                .any(|entry| entry.stage == Stage::WorkerMoveBody)
        );
    }
}

#[test]
fn k_work_movement_pieceworker_buys_extra_grain_from_the_moved_action() {
    let mut game = acrobat_fixture_with(&[CardId::Pieceworker]);
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 1,
            source: CardId::Acrobat,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Pieceworker)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Pieceworker)
        .unwrap()
        .key;
    let buy = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 1)]),
            goods: goods(&[(Good::Grain, 1)]),
        },
    };
    assert!(game.legal_actions().contains(&buy));
    apply(&mut game, buy);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Grain),
        Some(&(grain + 2))
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food - 1
    );
    let uses: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::ActionUseAfter && event.space == "grain_seeds")
        .collect();
    assert_eq!(uses.len(), 1);
    let fact = uses[0].action_use.as_ref().unwrap();
    assert!(fact.placement.is_none());
    assert_eq!(
        fact.movement.as_ref().unwrap().source.card(),
        CardId::Acrobat
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerPlaceBody && event.actor == 0)
            .count(),
        2
    );
}

#[test]
fn k_work_movement_actual_reed_hut_final_actor_does_not_change_starting_player_order() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Acrobat],
        vec![CardId::ReedHut, CardId::Countryman],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[1].inventory = goods(&[(Good::Wood, 1), (Good::Reed, 4), (Good::Food, 10)]);
    activate_fixture_card(&mut game, 1, CardId::Countryman);
    normal_play(&mut game, 0, CardId::Acrobat);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::ReedHut,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[1].reed_hut_resident.is_some());
    game.state.players[1].workers[1] = Some("fixture-1".into());
    for player in 2..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    game.state.current_player = Some(0);
    normal_place(&mut game, 1, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::PlaceReedHut {
            player: 1,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let window = game.active_work_movement_window().unwrap();
    assert_eq!(window.last_placement.player, 1);
    assert_eq!(window.owner_order, vec![0, 1, 2, 3, 4]);
    assert_eq!(window.claims.len(), 1);
    assert_eq!(
        (
            window.claims[0].player,
            window.claims[0].worker.identity(),
            window.claims[0].source
        ),
        (
            0,
            WorkerIdentity::Family { index: 1 },
            game.state
                .card_table
                .rule_source(0, CardId::Acrobat)
                .unwrap()
        )
    );
    assert!(
        game.state
            .trace
            .iter()
            .any(|event| event.stage == Stage::ActionUseAfter
                && event.actor == 1
                && event.action_use.as_ref().is_some_and(|fact| fact
                    .placement
                    .is_some_and(|placement| placement.worker == WorkerRef::ReedHut)))
    );
}

#[test]
fn k_work_movement_actual_adoption_allows_the_childs_countryman_action() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Countryman,
            CardId::AdoptiveParents,
            CardId::Gentleman,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 5)]);
    activate_fixture_card(&mut game, 0, CardId::AdoptiveParents);
    activate_fixture_card(&mut game, 0, CardId::Gentleman);
    reveal_round_spaces(&mut game);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![farm::CellId::try_from(2).unwrap()],
        })
        .unwrap()
        .0;
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    normal_play(&mut game, 0, CardId::Countryman);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "family_growth_without_room".into(),
        },
    );
    for _ in 0..200 {
        if game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::AdoptNewborns { .. },
                    ..
                }
            )
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.state.players[0].newborns.contains(&2));
    let adoption=game.legal_actions().into_iter().find(|command|matches!(command,Command::ChooseEffectOption {option:EffectOption::AdoptNewborns {workers},..} if workers==&vec![2])).unwrap();
    apply(&mut game, adoption);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(!game.state.players[0].newborns.contains(&2));
    assert!(game.state.trace.iter().any(|entry| {
        entry.stage == Stage::ActionUseBefore
            && entry.action_use.as_ref().is_some_and(|fact| {
                fact.placement.is_some_and(|placement| {
                    placement.worker == WorkerRef::Family { index: 1 } && placement.last_person
                })
            })
    }));
    assert!(
        gentleman_receipts(&game).is_empty(),
        "the adopted child is still unplaced when the growth action ends"
    );
    normal_place(&mut game, 2, "grain_seeds");
    assert_eq!(gentleman_receipts(&game), vec![goods(&[(Good::Food, 1)])]);
    let movement = Command::MoveFamily {
        player: 0,
        worker: 2,
        source: CardId::Countryman,
        space: "sow_and_bake".into(),
    };
    assert!(game.legal_actions().contains(&movement));
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::FamilyGrowBody
            && event
                .family
                .as_ref()
                .is_some_and(|fact| fact.newborn_workers == vec![2])
    }));
    assert!(
        game.state
            .trace
            .iter()
            .any(|event| event.stage == Stage::ActionUseAfter
                && event.action_use.as_ref().is_some_and(|fact| fact
                    .placement
                    .is_some_and(|placement| placement.worker == WorkerRef::Family { index: 2 })))
    );
    apply(&mut game, movement);
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: farm::FarmPlan::Sow {
                plantings: vec![farm::Planting {
                    site: farm::CellId::try_from(2).unwrap().into(),
                    crop: farm::Crop::Grain,
                }],
            },
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("sow_and_bake")
    );
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&3)
    );
    assert_eq!(gentleman_receipts(&game), vec![goods(&[(Good::Food, 1)])]);
}

#[test]
fn k_work_movement_adoption_during_movement_preserves_the_new_persons_ordinary_turn() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Acrobat,
            CardId::MasterBuilder,
            CardId::WetNurse,
            CardId::AdoptiveParents,
            CardId::Gentleman,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 20)]);
    game.state.players[0].workers.resize(4, None);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: [2, 3, 4]
                .map(|cell| farm::CellId::try_from(cell).unwrap())
                .to_vec(),
            stables: vec![],
        })
        .unwrap()
        .0;
    for card in [
        CardId::MasterBuilder,
        CardId::WetNurse,
        CardId::AdoptiveParents,
        CardId::Gentleman,
    ] {
        activate_fixture_card(&mut game, 0, card);
    }
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    normal_play(&mut game, 0, CardId::Acrobat);
    normal_place(&mut game, 1, "grain_seeds");
    normal_place(&mut game, 2, "day_laborer");
    normal_place(&mut game, 3, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.active_work_movement_window().is_some());
    assert_eq!(gentleman_receipts(&game), vec![goods(&[(Good::Food, 1)])]);
    master_builder_grow_and_adopt(&mut game);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert!(game.state.players[0].newborns.is_empty());
    assert!(game.state.players[0].workers[4].is_none());
    assert_eq!(
        gentleman_receipts(&game),
        vec![goods(&[(Good::Food, 1)])],
        "Master Builder's room and the adopted child do not undo the completed reward"
    );
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::FamilyGrowBody
            && event
                .family
                .as_ref()
                .is_some_and(|fact| fact.newborn_workers == vec![4])
    }));
    if game.active_work_movement_window().is_some() {
        apply(&mut game, Command::FinishWorkMovements { player: 0 });
    }
    let ordinary = Command::Place {
        player: 0,
        worker: 4,
        space: "fishing".into(),
    };
    assert!(
        game.legal_actions().contains(&ordinary),
        "the adopted person must still get this round's ordinary placement: phase={:?}, current={:?}, movement={:?}",
        game.state.phase,
        game.state.current_player,
        game.state.round_context.work_movements
    );
    apply(&mut game, ordinary);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers[4].as_deref(), Some("fishing"));
    assert_eq!(
        gentleman_receipts(&game),
        vec![goods(&[(Good::Food, 1)]), goods(&[(Good::Food, 1)])],
        "the child's new ordinary final placement has its own reward"
    );
}

fn master_builder_grow_and_adopt(game: &mut Game) {
    let key = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::MasterBuilder)
        .unwrap()
        .2;
    apply(game, Command::ChooseEffect { player: 0, key });
    let build = game.legal_actions().into_iter().find(|command| {
        matches!(command, Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, stables }, .. } if rooms.len() == 1 && stables.is_empty())
    }).unwrap();
    apply(game, build);
    drive(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WetNurse)
        })
    });
    assert_eq!(game.state.players[0].farm.room_count(), 6);
    let growth = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::GrowFamily { count: 1 },
                    ..
                }
            )
        })
        .unwrap();
    apply(game, growth);
    drive(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::AdoptiveParents)
        })
    });
    let adoption = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseEffectOption { option: EffectOption::AdoptNewborns { workers }, .. } if workers == &vec![4])).unwrap();
    apply(game, adoption);
}

#[test]
fn k_work_movement_adoption_interrupting_accepted_keg_resumes_family_before_guest() {
    for only_one_space in [false, true] {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![
                CardId::MasterBuilder,
                CardId::WetNurse,
                CardId::AdoptiveParents,
                CardId::Gentleman,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Food, 20)]);
        game.state.players[0].workers.resize(4, None);
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: [2, 3, 4]
                    .map(|cell| farm::CellId::try_from(cell).unwrap())
                    .to_vec(),
                stables: vec![],
            })
            .unwrap()
            .0;
        for card in [
            CardId::MasterBuilder,
            CardId::WetNurse,
            CardId::AdoptiveParents,
            CardId::Gentleman,
        ] {
            activate_fixture_card(&mut game, 0, card);
        }
        for player in &mut game.state.players {
            player.workers.fill(Some("fixture-finished".into()));
        }
        game.state.players[1].guest_workers.push(GuestWorker {
            timing: worker_availability::GuestPlacementTiming::AfterOrdinaryPeople,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: game.state.round,
            space: None,
        });
        game.state.current_player = Some(1);
        if only_one_space {
            game.state.spaces.retain(|space| space.id == "forest");
        }
        assert!(game.guest_availability(1, 0).unwrap().is_available());
        master_builder_grow_and_adopt(&mut game);
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].workers.len(), 5);
        assert!(game.state.players[0].newborns.is_empty());
        assert!(game.worker_availability(0, 4).unwrap().is_available());
        assert_eq!(
            game.guest_availability(1, 0).unwrap(),
            worker_availability::WorkerAvailability::AwaitingGuestDecision
        );
        assert_eq!(
            game.state.players[1].guest_workers[0].use_decision,
            worker_availability::GuestUseDecision::Undecided
        );
        assert_eq!(
            game.state.current_player,
            Some(0),
            "adoption must resume the new ordinary person before the waiting Keg guest"
        );
        let ordinary = Command::Place {
            player: 0,
            worker: 4,
            space: "forest".into(),
        };
        assert!(game.legal_actions().contains(&ordinary));
        apply(&mut game, ordinary);
        drive(&mut game, |game| game.delayed_guest_offer().is_some());
        assert_eq!(game.delayed_guest_offer(), Some((1, 0)));
        assert!(gentleman_receipts(&game).is_empty());
        let snapshot = game.state.round_context.work_movements.clone();
        let work_movements::WorkMovementPhase::Awaiting {
            last_placement: Some(last),
        } = &snapshot
        else {
            panic!("the adopted person's actual placement must remain frozen");
        };
        assert_eq!(last.player, 0);
        assert!(last.occupants["forest"].contains(&WorkerPlacement {
            player: 0,
            worker: WorkerRef::Family { index: 4 },
        }));
        let decision = Command::ChooseDelayedGuest {
            player: 1,
            guest: 0,
            use_guest: !only_one_space,
        };
        if only_one_space {
            assert_eq!(game.legal_actions(), vec![decision.clone()]);
        } else {
            assert!(game.legal_actions().contains(&decision));
        }
        apply(&mut game, decision);
        assert_eq!(game.state.round_context.work_movements, snapshot);
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        if only_one_space {
            assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
            assert_eq!(game.state.players[1].guest_workers.len(), 1);
            assert_eq!(
                game.state.players[1].guest_workers[0].use_decision,
                worker_availability::GuestUseDecision::Declined
            );
            assert!(game.state.players[1].guest_workers[0].space.is_none());
            assert_eq!(gentleman_receipts(&game), vec![goods(&[(Good::Food, 1)])]);
            assert!(
                !game
                    .state
                    .trace
                    .iter()
                    .any(|event| { event.actor == 1 && event.stage == Stage::WorkerPlaceBody })
            );
            continue;
        }
        assert_eq!(game.state.current_player, Some(1));
        assert!(game.guest_availability(1, 0).unwrap().is_available());
        let guest = Command::PlaceGuest {
            player: 1,
            guest: 0,
            space: "grain_seeds".into(),
        };
        assert!(game.legal_actions().contains(&guest));
        apply(&mut game, guest);
        drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].workers[4].as_deref(), Some("forest"));
        assert_eq!(
            game.state.players[1].guest_workers[0].space.as_deref(),
            Some("grain_seeds")
        );
        assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
        assert!(gentleman_receipts(&game).is_empty());
    }
}

#[test]
fn k_work_movement_reopened_after_adoption_keeps_prior_movement_consumed() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Acrobat,
            CardId::MasterBuilder,
            CardId::WetNurse,
            CardId::AdoptiveParents,
            CardId::Countryman,
            CardId::GrainCart,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 20), (Good::Wood, 5)]);
    game.state.players[0].workers.resize(4, None);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: [2, 3, 4]
                .map(|cell| farm::CellId::try_from(cell).unwrap())
                .to_vec(),
            stables: vec![],
        })
        .unwrap()
        .0;
    reveal_round_spaces(&mut game);
    for card in [
        CardId::MasterBuilder,
        CardId::WetNurse,
        CardId::AdoptiveParents,
    ] {
        activate_fixture_card(&mut game, 0, card);
    }
    activate_fixture_card(&mut game, 0, CardId::Countryman);
    activate_fixture_card(&mut game, 0, CardId::GrainCart);
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    normal_play(&mut game, 0, CardId::Acrobat);
    normal_place(&mut game, 1, "p5_reed_stone_wood");
    normal_place(&mut game, 2, "day_laborer");
    normal_place(&mut game, 3, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.active_work_movement_window().is_some());

    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 3,
            source: CardId::Acrobat,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::GrainCart)
        })
    });
    assert_eq!(
        game.state.players[0].workers[3].as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerMoveBody)
            .count(),
        1
    );
    master_builder_grow_and_adopt(&mut game);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::GrainCart)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::GrainCart)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let ordinary = Command::Place {
        player: 0,
        worker: 4,
        space: "vegetable".into(),
    };
    assert!(game.legal_actions().contains(&ordinary));
    apply(&mut game, ordinary);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.active_work_movement_window().is_some());
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::MoveFamily { worker: 3, .. })),
        "a completed movement cannot become a second normal placement claim"
    );
    let repeated = Command::MoveFamily {
        player: 0,
        worker: 3,
        source: CardId::Countryman,
        space: "plow_and_sow".into(),
    };
    let before = game.clone();
    assert!(
        game.apply("cannot-move-prior-person-again", repeated)
            .is_err()
    );
    assert_eq!(game, before);
    let child = Command::MoveFamily {
        player: 0,
        worker: 4,
        source: CardId::Countryman,
        space: "plow_and_sow".into(),
    };
    assert!(game.legal_actions().contains(&child));
    apply(&mut game, child);
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    let plow = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: farm::FarmPlan::Plow { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, plow);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let moved: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::WorkerMoveBody)
        .map(|event| {
            event
                .action_use
                .as_ref()
                .unwrap()
                .movement
                .as_ref()
                .unwrap()
                .worker
        })
        .collect();
    assert_eq!(
        moved,
        vec![
            work_movements::MovementPerson::Family(3),
            work_movements::MovementPerson::Family(4)
        ]
    );
}

#[test]
fn k_work_movement_countryman_one_person_limit_survives_adoption_and_reopening() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Acrobat,
            CardId::Countryman,
            CardId::MasterBuilder,
            CardId::WetNurse,
            CardId::AdoptiveParents,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 20)]);
    game.state.players[0].workers.resize(4, None);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: [2, 3, 4]
                .map(|cell| farm::CellId::try_from(cell).unwrap())
                .to_vec(),
            stables: vec![],
        })
        .unwrap()
        .0;
    reveal_round_spaces(&mut game);
    for card in [
        CardId::Countryman,
        CardId::MasterBuilder,
        CardId::WetNurse,
        CardId::AdoptiveParents,
    ] {
        activate_fixture_card(&mut game, 0, card);
    }
    for player in 1..PLAYER_COUNT {
        game.state.players[player]
            .workers
            .fill(Some(format!("fixture-{player}")));
    }
    normal_play(&mut game, 0, CardId::Acrobat);
    normal_place(&mut game, 1, "grain_seeds");
    normal_place(&mut game, 2, "vegetable");
    normal_place(&mut game, 3, "p5_build_room_or_traveling_players");
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let first = Command::MoveFamily {
        player: 0,
        worker: 1,
        source: CardId::Countryman,
        space: "plow_and_sow".into(),
    };
    assert!(game.legal_actions().contains(&first));
    apply(&mut game, first);
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    assert_eq!(
        game.state.players[0].workers[1].as_deref(),
        Some("plow_and_sow")
    );
    master_builder_grow_and_adopt(&mut game);
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game.state.pending.as_ref().is_some_and(|pending| {
                pending.stage == Stage::ActionChoice
                    && matches!(pending.completion, PendingCompletion::WorkMovement { .. })
            })
    });
    let plow = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: farm::FarmPlan::Plow { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, plow);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let ordinary = Command::Place {
        player: 0,
        worker: 4,
        space: "fishing".into(),
    };
    assert!(game.legal_actions().contains(&ordinary));
    apply(&mut game, ordinary);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.active_work_movement_window().is_some());
    assert!(
        game.legal_actions().iter().any(|command| matches!(
            command,
            Command::MoveFamily {
                worker: 3,
                source: CardId::Acrobat,
                ..
            }
        )),
        "the reopened window still has a valid movement choice"
    );
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("vegetable")
    );
    assert!(game.has_legal_sow_plan(0, &game.state.players[0].inventory, None));
    assert!(game.space_occupants("sow_and_bake").is_empty());
    let second = Command::MoveFamily {
        player: 0,
        worker: 2,
        source: CardId::Countryman,
        space: "sow_and_bake".into(),
    };
    assert!(
        !game.legal_actions().contains(&second),
        "Countryman's one-person allowance must not regenerate with the new final-placement snapshot"
    );
    let before = game.clone();
    assert!(
        game.apply("countryman-cannot-regenerate-after-adoption", second)
            .is_err()
    );
    assert_eq!(game, before);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerMoveBody
                && event
                    .action_use
                    .as_ref()
                    .and_then(|fact| fact.movement.as_ref())
                    .is_some_and(|fact| fact.source.card() == CardId::Countryman))
            .count(),
        1
    );
}

#[test]
fn archway_moves_the_foreign_guest_to_a_vacant_action_before_return_home() {
    let mut game = Game::new(7, 0).unwrap();
    let card = CardId::Archway;
    let space = action_spaces::ARCHWAY_SPACE;
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![card];
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    activate_fixture_card(&mut game, 0, card);
    let source = game.state.card_table.rule_source(0, card).unwrap();
    game.create_card_action_space(0, card, source.physical().activation_event_id)
        .unwrap();
    assert_eq!(cards::card(card).unwrap().printed_points, 4);
    assert_eq!(
        cards::card(card).unwrap().prerequisite,
        cards::Prerequisite::NoOccupations
    );
    for player in &mut game.state.players {
        player.workers.fill(Some(format!("fixture-{}", player.id)));
    }
    game.state.players[0].workers[0] = Some("forest".to_owned());
    game.state.players[1]
        .guest_workers
        .push(worker_availability::GuestWorker {
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            use_decision: worker_availability::GuestUseDecision::Accepted,
            round: game.state.round,
            space: None,
        });
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 1,
            guest: 0,
            space: space.into(),
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory[&Good::Food], 4);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
    assert_eq!(game.state.current_player, Some(1));
    let command = |space: &str| Command::MovePerson {
        player: 1,
        worker: WorkerRef::Guest { index: 0 },
        source: card,
        space: space.into(),
    };
    assert!(!game.legal_actions().contains(&command("forest")));
    let before = game.clone();
    assert!(
        game.apply("archway-occupied-destination", command("forest"))
            .is_err()
    );
    assert_eq!(game, before);
    assert!(game.legal_actions().contains(&command("grain_seeds")));
    let mut resumed: Game = serde_json::from_value(serde_json::to_value(game).unwrap()).unwrap();
    apply(&mut resumed, command("grain_seeds"));
    drive(&mut resumed, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(resumed.state.players[1].inventory[&Good::Grain], 1);
    assert!(resumed.space_occupants(space).is_empty());
    assert_eq!(
        resumed.state.players[1].guest_workers[0].space.as_deref(),
        Some("grain_seeds")
    );
    assert_eq!(resumed.state.phase, Phase::WorkPhaseComplete);
}
