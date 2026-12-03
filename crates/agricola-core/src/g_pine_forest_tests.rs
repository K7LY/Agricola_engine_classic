use super::*;
#[test]
fn g_pine_forest_printed_contract_and_live_optional_round_start() {
    let id = CardId::try_from(108092).unwrap();
    let definition = cards::card(id).expect("Pine Forest executes");
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(
        serde_json::to_value(definition.play_disposition).unwrap(),
        "keep"
    );
    assert_eq!(definition.abilities.len(), 1);
    let ability = &definition.abilities[0];
    assert_eq!(ability.trigger.target, cards::Target::Round);
    assert_eq!(ability.trigger.boundary, Boundary::Start);
    assert_eq!(ability.execution, abilities::Execution::Optional);
    assert_eq!(ability.limit, cards::Limit::OncePerRound);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("pine-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..500 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let next = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["clay_pit", "p5_clay_3", "fishing", "traveling_players", "day_laborer", "reed_bank", "grain_seeds", "plow_field", "p5_reed_stone_wood"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("Pine Forest game progresses");
        apply(game, next);
    }
    panic!("Pine Forest boundary did not appear");
}
fn play(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::PineForest,
                    ..
                }
            )
        })
    });
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: CardId::PineForest,
            cost: CostChoice::Resources,
        },
    );
    drive(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
fn choice(game: &Game) -> Option<abilities::BoundaryKey> {
    game.timing_observation()?
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::PineForest)
        .map(|choice| choice.key)
}
fn to_round(game: &mut Game, round: u8) {
    drive(game, |game| {
        game.state.round == round && choice(game).is_some()
    });
}
fn settle(game: &mut Game) {
    drive(game, |game| {
        game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![CardId::PineForest], vec![], vec![], vec![], vec![]]).unwrap();
    play(&mut game);
    game
}
#[test]
fn g_pine_forest_five_actual_round_deposits_release_one_real_stock_receipt() {
    let mut game = fixture();
    let source = game.stored_good_source(0, CardId::PineForest).unwrap();
    for round in 2..=6 {
        to_round(&mut game, round);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
        let key = choice(&game).unwrap();
        let before = game.state.clone();
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        if round == 6 {
            drive(&mut game, |game| {
                game.stored_good_remaining(source, Good::Wood) == 5
            });
            assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
            let mut saved: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            let mut undone = game.clone();
            apply(&mut undone, Command::Undo { player: 0 });
            assert_eq!(undone.state, before);
            settle(&mut saved);
            settle(&mut game);
            assert_eq!(game, saved);
        }
        settle(&mut game);
        assert_eq!(
            game.stored_good_remaining(source, Good::Wood),
            if round == 6 { 0 } else { u32::from(round - 1) }
        );
        let observed = game
            .card_stock_observations()
            .into_iter()
            .find(|stock| stock.card == CardId::PineForest)
            .unwrap();
        assert_eq!(
            observed.goods.len(),
            if round == 6 {
                0
            } else {
                usize::from(round - 1)
            }
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Wood)
                .copied()
                .unwrap_or(0),
            if round == 6 { 5 } else { 0 }
        );
    }
    let deposits: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(event.result, Some(LifecycleResult::StoredGoodChange { source: actual, good: Good::Wood, amount: 1, change: stored_goods::StoredGoodChange::SupplyDeposit { .. } }) if actual == source)).collect();
    assert_eq!(deposits.len(), 5);
    for deposit in deposits {
        assert_eq!(deposit.operation.target, "card-stock");
        assert!(
            matches!(deposit.subject, Some(LifecycleSubject::StoredGoodDeposit { source: actual, good: Good::Wood, amount: 1, from: GoodsSource::GeneralStock }) if actual == source)
        );
    }
    let receipts: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt { card: CardId::PineForest, activation_event_id, from: GoodsSource::CardStock { card: CardId::PineForest, .. }, goods: received, .. }) if *activation_event_id == source.event_id && received == &goods(&[(Good::Wood, 5)]))).collect();
    assert_eq!(receipts.len(), 1);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.event_id
                == receipts[0].operation.parent_event_id.unwrap()
                && event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::StoredGoodChange {
                        change: stored_goods::StoredGoodChange::SupplyDeposit { .. },
                        ..
                    })
                ))
    );
}

#[test]
fn g_pine_forest_and_private_forest_resolve_in_the_owners_chosen_order() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::PineForest, CardId::PrivateForest],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    play(&mut game);
    to_round(&mut game, 2);
    apply(&mut game, Command::FinishTiming { player: 0 });
    settle(&mut game);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let private = Command::ChooseCard {
        player: 0,
        card: CardId::PrivateForest,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |game| game.legal_actions().contains(&private));
    apply(&mut game, private);
    settle(&mut game);
    to_round(&mut game, 4);
    let pine = choice(&game).unwrap();
    let private = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|entry| entry.source_card == CardId::PrivateForest)
        .unwrap()
        .key;
    let source = game.stored_good_source(0, CardId::PineForest).unwrap();

    let mut private_first = game.clone();
    apply(
        &mut private_first,
        Command::ChooseEffect {
            player: 0,
            key: private,
        },
    );
    drive(&mut private_first, |game| {
        game.state.players[0].inventory.get(&Good::Wood) == Some(&1)
    });
    assert!(choice(&private_first).is_none());
    settle(&mut private_first);
    assert_eq!(private_first.stored_good_remaining(source, Good::Wood), 0);

    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: pine,
        },
    );
    drive(&mut game, |game| {
        game.stored_good_remaining(source, Good::Wood) == 1
    });
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|entry| entry.source_card == CardId::PrivateForest)
        })
    });
    let private = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|entry| entry.source_card == CardId::PrivateForest)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: private,
        },
    );
    settle(&mut game);
    assert_eq!(game.stored_good_remaining(source, Good::Wood), 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
}
#[test]
fn g_pine_forest_zero_wood_live_source_decline_and_round_use_are_enforced() {
    let mut game = fixture();
    to_round(&mut game, 2);
    let key = choice(&game).unwrap();
    let mut has_wood = game.clone();
    has_wood.state.players[0].inventory.insert(Good::Wood, 1);
    assert!(choice(&has_wood).is_none());
    let before = has_wood.clone();
    assert!(
        has_wood
            .apply("pine-with-wood", Command::ChooseEffect { player: 0, key })
            .is_err()
    );
    assert_eq!(has_wood, before);
    let mut declined = game.clone();
    apply(&mut declined, Command::FinishTiming { player: 0 });
    settle(&mut declined);
    let source = declined.stored_good_source(0, CardId::PineForest).unwrap();
    assert_eq!(declined.stored_good_remaining(source, Good::Wood), 0);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let mut lost = game.clone();
    lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    drive(&mut lost, |game| {
        matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::ChangeStoredGood { .. })
        )
    });
    let before = lost.clone();
    assert!(lost.apply("pine-lost-source", Command::Advance).is_err());
    assert_eq!(lost, before);
    settle(&mut game);
    assert_eq!(game.stored_good_remaining(source, Good::Wood), 1);
    assert!(choice(&game).is_none());
    assert!(
        game.change_stored_good(
            source,
            Good::Wood,
            1,
            stored_goods::StoredGoodChange::SupplyDeposit {
                round_event_id: game.state.round_context.round_id
            },
            0
        )
        .is_err()
    );
}
#[test]
fn g_pine_forest_normal_hand_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::PineForest)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    play(&mut game);
    to_round(&mut game, 2);
    let before = game.state.clone();
    let key = choice(&game).unwrap();
    let command = Command::ChooseEffect { player: 0, key };
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let response = game.apply("pine-round-deposit", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("pine-round-deposit", command.clone()).unwrap(),
        response
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("pine-round-deposit", command).unwrap(),
        response
    );
    assert_eq!(game, saved);
    let source = game.stored_good_source(0, CardId::PineForest).unwrap();
    drive(&mut game, |game| {
        game.stored_good_remaining(source, Good::Wood) == 1
    });
    drive(&mut saved, |game| {
        game.stored_good_remaining(source, Good::Wood) == 1
    });
    assert_eq!(game, saved);
    game.validate().unwrap();
    assert_eq!(game.stored_good_remaining(source, Good::Wood), 1);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before);
    settle(&mut game);
    settle(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}
