use super::*;

fn apply(game: &mut Game, command: Command) {
    let description = format!("{command:?}");
    game.apply(
        &format!("glutton-interaction-{}", game.ledger.len()),
        command,
    )
    .unwrap_or_else(|error| panic!("{description}: {error}"));
}

fn until(game: &mut Game, predicate: impl Fn(&Game) -> bool) {
    for _ in 0..700 {
        if predicate(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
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
        } else {
            game.recommend().expect("the harvest can continue")
        };
        apply(game, command);
    }
    panic!("the expected harvest boundary did not appear");
}

fn glutton_choice(game: &Game) -> Option<abilities::BoundaryKey> {
    glutton_choice_for(game, 0)
}

fn glutton_choice_for(game: &Game, player: usize) -> Option<abilities::BoundaryKey> {
    game.timing_observation().and_then(|timing| {
        (timing.player == player)
            .then(|| {
                timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == CardId::Glutton)
                    .map(|choice| choice.key)
            })
            .flatten()
    })
}

fn spend(game: &mut Game, food: u32) {
    spend_for(game, 0, food);
}

fn spend_for(game: &mut Game, player: usize, food: u32) {
    let command = Command::ChooseEffectOption {
        player,
        key: glutton_choice_for(game, player).expect("Glutton's exchange is available"),
        option: rule_actions::EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, food)]),
            goods: Inventory::new(),
        },
    };
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
}

#[test]
fn glutton_reuses_late_slaughter_income_without_exceeding_six_points() {
    let mut game = Game::new(781, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Glutton, CardId::Slaughterman],
        vec![CardId::Slaughterhouse],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 8),
            (Good::Wood, 10),
            (Good::Clay, 10),
            (Good::Reed, 10),
            (Good::Stone, 10),
        ]);
    }
    for (owner, card) in [
        (0, CardId::Glutton),
        (0, CardId::Slaughterman),
        (1, CardId::Slaughterhouse),
        (1, CardId::Fireplace2),
    ] {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                owner,
                card,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                game.card_play_conditions(owner, Some(0)),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Food, 19)]);
    let pasture = [1, 2, 3].map(|x| farm::CellId::new(x, 1).unwrap());
    let mut fences = BTreeMap::new();
    for cell in pasture {
        for edge in cell.edges() {
            *fences.entry(edge).or_insert(0) += 1;
        }
    }
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(farm::FarmPlan::Fence {
            edges: fences
                .into_iter()
                .filter_map(|(edge, count)| (count == 1).then_some(edge))
                .collect(),
        })
        .unwrap()
        .0;
    game.state.players[1].inventory.insert(Good::Sheep, 6);
    game.state.players[1].housing = vec![farm::AnimalPlacement {
        pen: farm::AnimalPen::Pasture { anchor: pasture[0] },
        animal: farm::Animal::Sheep,
        count: 6,
    }];
    game.state.round = 14;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;

    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feed| feed.player == 0)
    });
    let feed = game.feeding_observation().unwrap();
    assert_eq!(feed.required, 4);
    apply(&mut game, Command::Feed { player: 0, food: 4 });
    until(&mut game, |game| glutton_choice(game).is_some());
    spend(&mut game, 15);

    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feed| feed.player == 1)
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    for _ in 0..6 {
        let command = Command::ConvertCard {
            player: 1,
            card: CardId::Fireplace2,
            recipe_index: 1,
            units: 1,
        };
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        until(&mut game, |game| {
            game.feeding_observation()
                .is_some_and(|feed| feed.player == 1)
        });
    }
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&6));
    apply(&mut game, Command::Feed { player: 1, food: 4 });
    until(&mut game, |game| glutton_choice(game).is_some());

    let key = glutton_choice(&game).unwrap();
    let over_limit = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 6)]),
            goods: Inventory::new(),
        },
    };
    assert!(!game.legal_actions().contains(&over_limit));
    assert!(game.apply("glutton-over-limit", over_limit).is_err());
    spend(&mut game, 3);
    until(&mut game, |game| {
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
            == 6
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
}

#[test]
fn borrowed_glutton_shares_its_two_windows_but_not_the_owners_limit() {
    let mut game = Game::new(781, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![CardId::Glutton],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 30)]);
        player.workers.fill(Some("forest".into()));
    }
    for (owner, card) in [(0, CardId::JackOfAllTrades), (1, CardId::Glutton)] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                Some(0),
                14,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game.state.round = 14;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;

    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 0
                && timing.operation.target == "harvest-feeding"
                && timing.boundary == Boundary::Before
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let timing = game.timing_observation().unwrap();
    let feeding_event = timing.operation.event_id;
    let jack_key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: jack_key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 1,
                card: CardId::Glutton,
            },
        },
    );
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_some()
    });
    let lease = game.state.card_table.occupation_lease().unwrap();
    assert_eq!(lease.source.copied.card, CardId::Glutton);
    assert_eq!(
        lease.expiry,
        crate::occupation_sources::LeaseExpiry::HarvestPhaseEnd {
            event_id: feeding_event,
        }
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&29));

    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feed| feed.player == 0)
    });
    assert_eq!(game.feeding_observation().unwrap().required, 4);
    apply(&mut game, Command::Feed { player: 0, food: 4 });
    until(&mut game, |game| glutton_choice_for(game, 0).is_some());
    assert!(matches!(
        glutton_choice_for(&game, 0),
        Some(abilities::BoundaryKey::BorrowedAbility { .. })
    ));
    spend_for(&mut game, 0, 15);

    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feed| feed.player == 1)
    });
    apply(&mut game, Command::Feed { player: 1, food: 4 });
    until(&mut game, |game| glutton_choice_for(game, 1).is_some());
    spend_for(&mut game, 1, 18);
    until(&mut game, |game| {
        glutton_choice_for(game, 0).is_some_and(|_| {
            game.timing_observation().is_some_and(|timing| {
                timing.operation.target == "harvest-feeding" && timing.boundary == Boundary::End
            })
        })
    });
    assert_eq!(game.state.card_table.occupation_lease(), Some(lease));
    let key = glutton_choice_for(&game, 0).unwrap();
    let over_limit = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 6)]),
            goods: Inventory::new(),
        },
    };
    assert!(!game.legal_actions().contains(&over_limit));
    assert!(
        game.apply("borrowed-glutton-over-limit", over_limit)
            .is_err()
    );
    spend_for(&mut game, 0, 3);
    until(&mut game, |game| {
        game.state.card_table.occupation_lease().is_none()
    });
    for player in [0, 1] {
        assert_eq!(
            crate::earned_points::earned_card_points(
                &game.state.trace,
                &game.state.lifecycle_trace,
                player
            ),
            6
        );
    }
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&7));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&8));
    let borrowed_uses = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    &event.result,
                    Some(rounds::LifecycleResult::AbilityConversion { source, .. })
                        if source.source == lease.rule_source()
                )
        })
        .count();
    assert_eq!(borrowed_uses, 2);
}
