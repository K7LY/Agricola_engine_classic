use super::*;
use abilities::BoundaryKey;
use cards::{CardId, CostChoice};
use farm::{CellId, Crop, FarmPlan};
use rounds::LifecycleResult;

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("z-joint-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn next_command(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    let actions = game.legal_actions();
    for predicate in [
        |command: &Command| {
            matches!(
                command,
                Command::FinishAction { .. } | Command::FinishBake { .. }
            )
        },
        |command: &Command| matches!(command, Command::Advance),
    ] {
        if let Some(command) = actions.iter().find(|command| predicate(command)) {
            return command.clone();
        }
    }
    for space in [
        "day_laborer",
        "fishing",
        "grain_seeds",
        "p5_clay_3",
        "clay_pit",
        "reed_bank",
        "p5_wood_4",
        "p5_reed_stone_wood",
        "forest",
        "starting_player",
        "p5_build_room_or_traveling_players",
        "plow_field",
    ] {
        if let Some(command) = actions.iter().find(
            |command| matches!(command, Command::Place { space: actual, .. } if actual == space),
        ) {
            return command.clone();
        }
    }
    game.recommend()
        .expect("joint acceptance flow has a continuation")
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("joint acceptance flow did not reach its expected boundary");
}

fn finish_action(game: &mut Game) {
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let conditions = game.card_play_conditions(player, fee);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            conditions,
            game.state.round,
        )
        .unwrap();
    farm_actions::pay_inventory(
        &mut game.state.players[player].inventory,
        &prepared.quote().pay,
    )
    .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            prepared,
            activation,
            conditions.farm,
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
}

fn sower_choice(game: &Game) -> Option<rule_actions::TimingChoice> {
    game.timing_observation()?
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Sower)
}

fn home_finished(game: &Game) -> bool {
    game.state.lifecycle_trace.iter().any(|event| {
        event.operation.target == "return-home-phase" && event.boundary == Some(Boundary::End)
    })
}

fn assert_operation_identities(game: &Game) {
    let mut operations = std::collections::BTreeMap::new();
    for operation in game
        .state
        .trace
        .iter()
        .filter_map(|event| event.operation.as_ref())
        .chain(
            game.state
                .lifecycle_trace
                .iter()
                .map(|event| &event.operation),
        )
    {
        assert_ne!(
            operation.parent_event_id,
            Some(operation.event_id),
            "operation cannot parent itself: {operation:?}"
        );
        if let Some(previous) = operations.insert(operation.event_id, operation) {
            assert_eq!(previous, operation, "one ID must identify one operation");
        }
    }
    for operation in operations.values() {
        let mut visited = std::collections::BTreeSet::new();
        let mut cursor = Some(operation.event_id);
        while let Some(event_id) = cursor {
            assert!(
                visited.insert(event_id),
                "operation ancestry must be acyclic"
            );
            cursor = operations
                .get(&event_id)
                .and_then(|parent| parent.parent_event_id);
        }
    }
}

fn vegetable_sow(game: &Game, player: usize) -> Command {
    let actions = game.legal_actions();
    for action in &actions {
        if let Command::ChooseFarm {
            plan: FarmPlan::Sow { plantings },
            ..
        } = action
        {
            assert_eq!(plantings.len(), 1, "one received vegetable funds one field");
            assert_eq!(plantings[0].crop, Crop::Vegetable);
        }
    }
    actions
        .into_iter()
        .find(|command| {
            matches!(command,
                Command::ChooseFarm { player: owner, plan: FarmPlan::Sow { plantings }, .. }
                    if *owner == player && plantings.len() == 1 && plantings[0].crop == Crop::Vegetable
            )
        })
        .expect("the actual vegetable receipt must permit one planting")
}

fn assert_sow_child(game: &Game, grant: &OperationRef, cause: Option<ActionUseCause>) {
    let sow = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::FarmBody
                && event.operation.as_ref().is_some_and(|operation| {
                    operation.target == "crop-sow"
                        && operation.parent_event_id == Some(grant.event_id)
                })
        })
        .expect("successful sow must be a child of its granted action");
    assert_ne!(sow.operation.as_ref().unwrap().event_id, grant.event_id);
    assert_eq!(sow.action_cause, cause);
    if let Some(cause) = cause {
        assert_eq!(sow.work_turn.event_id, cause.work_turn_event_id);
    }
    assert_operation_identities(game);
}

#[test]
fn z_joint_seed_trader_actual_card_stock_receipt_grants_only_received_vegetables() {
    let mut game = Game::new(7, 0).unwrap();
    finish_action(&mut game);
    game.state.card_table = card_table::CardTable::new([
        vec![],
        vec![CardId::SeedTrader, CardId::Sower],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 3)]));
    activate(&mut game, 1, CardId::SeedTrader);
    activate(&mut game, 1, CardId::Sower);
    let fields = [CellId::new(2, 0).unwrap(), CellId::new(3, 0).unwrap()];
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: fields.to_vec(),
        })
        .unwrap()
        .0;
    let checkpoint = game.state.clone();
    let purchase = game
        .during_ability_sources()
        .into_iter()
        .find(|&(owner, card, key)| {
            owner == 1
                && card == CardId::SeedTrader
                && matches!(
                    key,
                    BoundaryKey::Ability {
                        ability_index: 1,
                        ..
                    }
                )
        })
        .map(|(player, _, key)| Command::ChooseEffect { player, key })
        .unwrap();
    apply(&mut game, purchase);
    until(&mut game, |game| sower_choice(game).is_some());
    let timing = game.timing_observation().unwrap();
    let sow = sower_choice(&game).unwrap();
    assert_eq!(
        sow.effect,
        TimingEffect::GrantAction {
            action: cards::GrantedAction::Sow {
                maximum_plantings: Some(1),
                crop: Some(Crop::Vegetable)
            }
        }
    );
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && matches!(&event.result,
                    Some(LifecycleResult::AbilityReceipt { source, from: GoodsSource::CardStock { card, .. }, goods: received, .. })
                        if source.card() == CardId::SeedTrader && *card == CardId::SeedTrader
                            && received == &goods(&[(Good::Vegetable, 1)]))
        })
        .expect("purchase must receive exactly one crop from Seed Trader stock")
        .operation
        .clone();
    assert_eq!(timing.operation, receipt);
    let command = Command::ChooseEffect {
        player: 1,
        key: sow.key,
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("z-joint-sow", command.clone()).unwrap();
    restored.apply("z-joint-sow", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("z-joint-sow", command).unwrap(), accepted);
    assert!(game == once, "retry must not reopen or repeat the grant");
    let grant = game.state.pending.as_ref().unwrap().action_operation();
    assert_eq!(grant.target, "action-use");
    assert_ne!(grant.event_id, receipt.event_id);
    assert_eq!(grant.parent_event_id, Some(receipt.event_id));
    for candidate in [&mut game, &mut restored] {
        until(candidate, |game| {
            game.legal_actions()
                .iter()
                .any(|command| matches!(command, Command::ChooseFarm { .. }))
        });
        let plant = vegetable_sow(candidate, 1);
        apply(candidate, plant);
        finish_action(candidate);
        assert_sow_child(candidate, &grant, None);
    }
    assert!(
        game == restored,
        "restored continuation must resolve identically"
    );
    assert_eq!(game.state.current_player, checkpoint.current_player);
    assert_eq!(
        game.state.players[1].farm.crops(),
        goods(&[(Good::Vegetable, 2)])
    );
    assert_eq!(
        fields
            .iter()
            .filter(|&&field| !game.state.players[1].farm.field_stacks(field).is_empty())
            .count(),
        1
    );
    assert!(game.state.players[1].inventory.is_empty());
    let stock = game
        .card_stock_observations()
        .into_iter()
        .find(|stock| stock.card == CardId::SeedTrader)
        .unwrap();
    assert_eq!(stock.goods.len(), 3);
    assert_eq!(
        stock
            .goods
            .iter()
            .filter(|&&good| good == Good::Vegetable)
            .count(),
        1
    );
    apply(&mut restored, Command::Undo { player: 1 });
    assert!(
        restored.state == checkpoint,
        "Undo must restore payment, stock, fields, and causal IDs"
    );
}

#[test]
fn z_joint_fallen_maypole_keeps_ranch_full_farm_and_earned_points() {
    let mut game = Game::new(7, 0).unwrap();
    finish_action(&mut game);
    game.state.card_table = card_table::CardTable::new([
        vec![CardId::Maypole, CardId::Ranch],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    finish_action(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&3));
    activate(&mut game, 0, CardId::Maypole);
    let farm = game.state.players[0]
        .farm
        .place_maypole(CellId::new(2, 0).unwrap())
        .unwrap();
    let cells = farm.unused_cells().into_iter().collect();
    game.state.players[0].farm = farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells,
        })
        .unwrap()
        .0;
    assert!(game.state.players[0].farm.unused_cells().is_empty());
    assert_eq!(game.calculate_outcome().scores[0].cards, 2);
    until(&mut game, |game| {
        game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let action = game.state.pending.as_ref().unwrap().action_operation();
    let ranch = game
        .card_choices_for_card_at(0, "starting_player", CardId::Ranch)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, ranch);
    finish_action(&mut game);
    let ranch = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::CardBody
                && event
                    .card
                    .as_ref()
                    .is_some_and(|fact| fact.card == CardId::Ranch)
        })
        .expect("Ranch must earn its points through an actual card play");
    assert_eq!(
        ranch.operation.as_ref().unwrap().parent_event_id,
        Some(action.event_id)
    );
    let standing = game.calculate_outcome();
    assert_eq!(standing.scores[0].cards, 15);
    assert_eq!(standing.scores[0].farm.unused_cells, 0);
    game.state.players[0].farm = game.state.players[0].farm.tip_maypole().unwrap();
    let fallen = game.calculate_outcome();
    assert_eq!(fallen.scores[0].cards, 13);
    assert_eq!(fallen.scores[0].farm.unused_cells, 0);
    assert_eq!(game.state.players[0].farm.used_fence_pieces(), 1);
    assert_eq!(
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        13
    );
    assert_operation_identities(&game);
}

#[test]
fn z_joint_mail_actual_receipt_preserves_source_without_exposing_herald_future_cards() {
    let mut game = Game::new(7, 1).unwrap();
    finish_action(&mut game);
    game.state.card_table = card_table::CardTable::new([
        vec![CardId::Herald, CardId::MailCoachDriver],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::Herald);
    activate(&mut game, 0, CardId::MailCoachDriver);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    finish_action(&mut game);
    assert!(!game.state.players[1].inventory.contains_key(&Good::Wood));
    let held = game.deferred_action_receipts().remove(0);
    assert_eq!(held.player, 1);
    assert_eq!(held.driver.user(), 0);
    assert_eq!(
        held.bundles[0].from,
        GoodsSource::ActionSpace {
            space: "forest".into()
        }
    );
    assert_eq!(held.bundles[0].goods, goods(&[(Good::Wood, 3)]));
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    let future = game.private_round_observation(0).unwrap();
    let public_before = serde_json::to_string(&game.record()).unwrap();
    for entry in &future.schedule {
        assert!(!public_before.contains(&format!("\"{}\"", entry.space)));
    }
    until(&mut game, |game| game.state.phase == Phase::ReturnHome);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for candidate in [&mut game, &mut restored] {
        until(candidate, home_finished);
    }
    assert!(
        game == restored,
        "restored returning-home receipts must resolve identically"
    );
    assert!(game.deferred_action_receipts().is_empty());
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&3));
    let event = game.state.lifecycle_trace.iter().find(|event| {
        event.boundary.is_none()
            && matches!(&event.result, Some(LifecycleResult::DeferredActionReceipt { receipt, .. }) if *receipt == held)
    }).expect("original Forest holding must be delivered once at home");
    assert_eq!(event.operation.event_id, held.bundles[0].receive_event_id);
    assert_eq!(
        event.operation.parent_event_id,
        Some(held.cause.action_event_id)
    );
    assert_eq!(event.action_cause, Some(held.cause));
    assert_eq!(game.private_round_observation(0), Some(future.clone()));
    let public = serde_json::to_string(&game.record()).unwrap();
    let trace = serde_json::to_string(&(&game.state.trace, &game.state.lifecycle_trace)).unwrap();
    for viewer in 1..PLAYER_COUNT {
        assert!(game.observe(viewer).unwrap().private_rounds.is_none());
        assert!(game.observe_bot(viewer).unwrap().private_rounds.is_none());
    }
    for entry in &future.schedule {
        assert!(!public.contains(&format!("\"{}\"", entry.space)));
        assert!(!trace.contains(&format!("\"{}\"", entry.space)));
    }
    assert_operation_identities(&game);
}

#[test]
fn z_joint_mail_home_actual_vegetable_receipt_opens_bounded_sower() {
    let mut game = Game::new(7, 1).unwrap();
    finish_action(&mut game);
    game.state.round = 9;
    game.state.card_table = card_table::CardTable::new([
        vec![CardId::MailCoachDriver],
        vec![CardId::Sower],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::MailCoachDriver);
    activate(&mut game, 1, CardId::Sower);
    let fields = [CellId::new(2, 0).unwrap(), CellId::new(3, 0).unwrap()];
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: fields.to_vec(),
        })
        .unwrap()
        .0;
    game.state.spaces.push(round_space("vegetable"));
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "vegetable".into(),
        },
    );
    finish_action(&mut game);
    assert!(
        !game.state.players[1]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    let held = game.deferred_action_receipts().remove(0);
    assert_eq!(held.bundles[0].goods, goods(&[(Good::Vegetable, 1)]));
    assert_eq!(held.bundles[0].from, GoodsSource::GeneralStock);
    until(&mut game, |game| {
        sower_choice(game).is_some() || home_finished(game)
    });
    let choice = sower_choice(&game).expect("Sower must react to the actual home receipt");
    assert_eq!(game.state.phase, Phase::ReturnHome);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.event_id, held.bundles[0].receive_event_id);
    assert_eq!(game.full_harvest_ancestor(&timing.operation), None);
    assert_eq!(
        choice.effect,
        TimingEffect::GrantAction {
            action: cards::GrantedAction::Sow {
                maximum_plantings: Some(1),
                crop: Some(Crop::Vegetable),
            },
        }
    );
    let harvest = game
        .state
        .round_context
        .harvest_id
        .expect("round 9 queues its full harvest");
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 1,
            key: choice.key,
        },
    );
    let pending = game.state.pending.as_ref().unwrap();
    let grant = pending.action_operation();
    assert_ne!(grant.event_id, timing.operation.event_id);
    assert_ne!(grant.event_id, held.cause.action_event_id);
    assert_eq!(
        grant.parent_event_id,
        Some(held.bundles[0].receive_event_id)
    );
    assert_eq!(pending.action_cause, Some(held.cause));
    assert_eq!(pending.work_turn_event_id, held.cause.work_turn_event_id);
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. },
                    ..
                }
            )
        })
    });
    let sow = vegetable_sow(&game, 1);
    apply(&mut game, sow);
    until(&mut game, home_finished);
    assert_eq!(
        game.state.players[1].farm.crops(),
        goods(&[(Good::Vegetable, 2)])
    );
    assert!(
        !game.state.players[1]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert!(game.deferred_action_receipts().is_empty());
    assert_sow_child(&game, &grant, Some(held.cause));
    assert!(
        !game.state.lifecycle_trace.iter().any(|event| {
            event.operation.event_id == harvest && event.boundary == Some(Boundary::Start)
        }),
        "the next full harvest must not own the returning-home sow"
    );
}
