use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("coffee-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        let legal = game.legal_actions();
        let next = if let Some(timing) = game.timing_observation() {
            assert!(
                timing
                    .choices
                    .iter()
                    .all(|choice| choice.source_card != CardId::Spices),
                "Coffee House food must not create a Spices cooking offer"
            );
            timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map(|choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: timing.player,
                })
        } else {
            [
                "day_laborer",
                "fishing",
                "reed_bank",
                "clay_pit",
                "p5_clay_3",
                "grain_seeds",
                "p5_wood_4",
                "forest",
                "p5_reed_stone_wood",
                "plow_field",
            ]
            .into_iter()
            .find_map(|reserved| {
                legal.iter().find(
                    |command| matches!(command, Command::Place { space, .. } if space == reserved),
                )
            })
            .cloned()
            .unwrap_or_else(|| game.recommend().expect("legal continuation"))
        };
        apply(game, next);
    }
    panic!("Coffee House interaction did not reach its boundary");
}

fn ready(game: &Game, round: u8, player: usize) -> bool {
    game.state.round == round
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(player)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}

fn finish(game: &mut Game) {
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &goods(&[
                (Good::Wood, 20),
                (Good::Clay, 20),
                (Good::Stone, 20),
                (Good::Food, 20),
            ]),
            CostChoice::Resources,
            Some(0),
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.create_card_action_space(player, card, activation)
        .unwrap();
}

fn fixture(owner_cards: &[CardId], other_hand: &[CardId]) -> Game {
    let mut game = Game::new(105_013, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => std::iter::once(CardId::CoffeeHouse)
            .chain(owner_cards.iter().copied())
            .collect(),
        1 => other_hand.to_vec(),
        _ => vec![],
    }))
    .unwrap();
    for card in std::iter::once(CardId::CoffeeHouse).chain(owner_cards.iter().copied()) {
        activate(&mut game, 0, card);
    }
    game
}

fn play(game: &mut Game, player: usize, space: &str, card: CardId) {
    let placement = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space: actual, .. }
                if *actor == player && actual == space)
        })
        .expect("card action is available");
    apply(game, placement);
    let choose = Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |game| game.legal_actions().contains(&choose));
    apply(game, choose);
    finish(game);
}

fn food(game: &Game, player: usize) -> u32 {
    game.state.players[player]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0)
}

#[test]
fn o_coffee_interaction_foreman_food_keeps_visitor_and_owner_receipts_distinct() {
    let mut prepared = fixture(&[CardId::Foreman, CardId::Spices], &[]);
    drive(&mut prepared, |game| {
        game.state.round == 2
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Foreman)
            })
    });
    let timing = prepared.timing_observation().unwrap();
    let foreman = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Foreman)
        .unwrap();
    let choose = Command::ChooseEffectOption {
        player: timing.player,
        key: foreman.key,
        option: EffectOption::ActionSpace {
            space: "coffee_house".into(),
        },
    };
    assert!(prepared.legal_actions().contains(&choose));
    apply(&mut prepared, choose);
    drive(&mut prepared, |game| ready(game, 2, 0));
    assert_eq!(
        prepared
            .state
            .spaces
            .iter()
            .find(|space| space.id == "coffee_house")
            .unwrap()
            .accumulation,
        goods(&[(Good::Food, 1)])
    );
    for visitor in [0, 1] {
        let mut game = prepared.clone();
        if visitor == 1 {
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "day_laborer".into(),
                },
            );
            finish(&mut game);
        }
        let before = game.state.clone();
        let before_food = [food(&game, 0), food(&game, 1)];
        let visit = Command::Place {
            player: visitor,
            worker: 0,
            space: "coffee_house".into(),
        };
        let receipt = game.apply("coffee-foreman-visit", visit.clone()).unwrap();
        assert_eq!(
            game.apply("coffee-foreman-visit", visit.clone()).unwrap(),
            receipt
        );
        if visitor != 0 {
            drive(&mut game, |game| {
                game.state.lifecycle.iter().any(|step| {
                    matches!(
                        step.event.subject,
                        Some(rounds::LifecycleSubject::ImmediateCardReceipt {
                            card: CardId::CoffeeHouse,
                            ..
                        })
                    )
                })
            });
            assert_eq!(food(&game, 1), before_food[1] + 2);
            assert_eq!(food(&game, 0), before_food[0]);
        }
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        finish(&mut game);
        finish(&mut restored);
        assert!(game == restored, "Coffee receipt save/load diverged");
        assert_eq!(
            food(&game, 0),
            before_food[0] + if visitor == 0 { 3 } else { 1 }
        );
        if visitor == 1 {
            assert_eq!(food(&game, 1), before_food[1] + 2);
        }
        let action = game
            .state
            .trace
            .iter()
            .rev()
            .find(|event| {
                event.actor == visitor
                    && event.space == "coffee_house"
                    && event.stage == Stage::ActionUseEnd
            })
            .unwrap();
        let action_id = action.operation.as_ref().unwrap().event_id;
        let source = action
            .action_use
            .as_ref()
            .unwrap()
            .card_space_visit
            .unwrap()
            .source;
        let owner_receipts: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && event.operation.parent_event_id == Some(action_id)
                    && matches!(
                        event.result,
                        Some(rounds::LifecycleResult::ImmediateCardReceipt {
                            card: CardId::CoffeeHouse,
                            ..
                        })
                    )
            })
            .collect();
        assert_eq!(owner_receipts.len(), usize::from(visitor != 0));
        if let Some(owner) = owner_receipts.first() {
            assert_eq!(owner.actor, Some(0));
            assert_eq!(owner.action_cause.unwrap().action_event_id, action_id);
            assert!(matches!(&owner.result,
                Some(rounds::LifecycleResult::ImmediateCardReceipt { card: CardId::CoffeeHouse, activation_event_id, goods: received, from: GoodsSource::GeneralStock, .. })
                    if *activation_event_id == source.activation_event_id && received == &goods(&[(Good::Food, 1)])));
        }
        let complete = game.clone();
        game.apply("coffee-foreman-visit", visit).unwrap();
        assert!(
            game == complete,
            "retry repeated a Coffee or Foreman receipt"
        );
        apply(&mut game, Command::Undo { player: visitor });
        assert!(game.state == before, "Undo lost Coffee or Foreman food");
    }
}

#[test]
fn o_coffee_interaction_actual_keg_guest_expires_without_granting_a_family_priority() {
    let mut game = fixture(&[], &[CardId::Keg]);
    game.state.players[1].inventory.insert(Good::Wood, 1);
    drive(&mut game, |game| ready(game, 1, 1));
    play(&mut game, 1, "starting_player", CardId::Keg);
    drive(&mut game, |game| game.delayed_guest_offer().is_some());
    assert_eq!(game.delayed_guest_offer(), Some((1, 0)));
    apply(
        &mut game,
        Command::ChooseDelayedGuest {
            player: 1,
            guest: 0,
            use_guest: true,
        },
    );
    let visit = Command::PlaceGuest {
        player: 1,
        guest: 0,
        space: "coffee_house".into(),
    };
    drive(&mut game, |game| game.legal_actions().contains(&visit));
    let owner_food = food(&game, 0);
    let guest_food = food(&game, 1);
    apply(&mut game, visit);
    finish(&mut game);
    assert_eq!(food(&game, 0), owner_food + 1);
    assert_eq!(food(&game, 1), guest_food + 1);
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::ActionUseEnd
            && event.space == "coffee_house"
            && event.action_use.as_ref().is_some_and(|action| {
                action
                    .placement
                    .is_some_and(|placement| placement.worker == WorkerRef::Guest { index: 0 })
            })
    }));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for continuation in [&mut game, &mut restored] {
        drive(continuation, |game| ready(game, 2, 1));
        assert!(continuation.state.players[1].guest_workers.is_empty());
        assert_eq!(continuation.early_work_turn_player(), None);
        assert_eq!(continuation.state.round_starting_player, 1);
        assert!(continuation.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::Place {
                    player: 1,
                    worker: 0,
                    ..
                }
            )
        }));
    }
    assert!(
        game == restored,
        "expired Keg visitor changed after save/load"
    );
}

#[test]
fn o_coffee_interaction_reed_hut_visitor_keeps_its_existing_placement_qualification() {
    let mut game = fixture(&[], &[CardId::ReedHut]);
    game.state.players[1].inventory = goods(&[(Good::Reed, 4), (Good::Wood, 1)]);
    drive(&mut game, |game| ready(game, 1, 1));
    play(&mut game, 1, "starting_player", CardId::ReedHut);
    let activation = game.state.players[1]
        .reed_hut_resident
        .as_ref()
        .unwrap()
        .activation_event_id;
    let visit = Command::PlaceReedHut {
        player: 1,
        space: "coffee_house".into(),
    };
    drive(&mut game, |game| game.legal_actions().contains(&visit));
    assert!(game.state.players[1].workers.iter().all(Option::is_some));
    let owner_food = food(&game, 0);
    let visitor_food = food(&game, 1);
    apply(&mut game, visit);
    finish(&mut game);
    assert_eq!(food(&game, 0), owner_food + 1);
    assert_eq!(food(&game, 1), visitor_food + 1);
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::ActionUseEnd
            && event.space == "coffee_house"
            && event.action_use.as_ref().is_some_and(|action| {
                action
                    .placement
                    .is_some_and(|placement| placement.worker == WorkerRef::ReedHut)
            })
    }));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for continuation in [&mut game, &mut restored] {
        drive(continuation, |game| ready(game, 2, 1));
        let resident = continuation.state.players[1]
            .reed_hut_resident
            .as_ref()
            .unwrap();
        assert_eq!(resident.activation_event_id, activation);
        assert_eq!(resident.space, None);
        assert_eq!(continuation.early_work_turn_player(), None);
        assert_eq!(
            continuation
                .person_availability(1, WorkerRef::ReedHut)
                .unwrap(),
            worker_availability::WorkerAvailability::WaitingForEarlierPeople
        );
        assert!(continuation.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::Place {
                    player: 1,
                    worker: 0,
                    ..
                }
            )
        }));
        assert!(
            !continuation
                .legal_actions()
                .iter()
                .any(|command| { matches!(command, Command::PlaceReedHut { .. }) })
        );
    }
    assert!(
        game == restored,
        "Reed Hut visitor qualification changed after save/load"
    );
}
