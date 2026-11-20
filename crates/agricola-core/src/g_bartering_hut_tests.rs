use super::*;
#[test]
fn g_bartering_hut_printed_contract() {
    let id = CardId::try_from(108064).unwrap();
    let card = cards::card(id).expect("Bartering Hut executes");
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.play_disposition, cards::PlayDisposition::PassLeft);
}
use immediate_animal_purchase::ImmediateAnimalPurchase;
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("barter-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..220 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let next = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["clay_pit", "fishing", "traveling_players", "day_laborer", "reed_bank", "grain_seeds", "plow_field", "p5_reed_stone_wood", "p5_wood_4", "p5_animals", "p5_build_room_or_traveling_players"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("purchase game progresses");
        apply(game, next);
    }
    panic!("purchase boundary did not appear");
}
fn ready(game: &Game, player: usize) -> bool {
    game.state.current_player == Some(player)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn begin(game: &mut Game, worker: usize) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: "starting_player".into(),
        },
    );
    let card = Command::ChooseCard {
        player: 0,
        card: CardId::BarteringHut,
        cost: CostChoice::Resources,
    };
    drive(game, |game| game.legal_actions().contains(&card));
    apply(game, card);
    drive(game, |game| {
        game.immediate_animal_purchase_observation().is_some()
    });
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![CardId::BarteringHut], vec![], vec![], vec![], vec![]]).unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 2),
        (Good::Clay, 1),
        (Good::Reed, 1),
        (Good::Stone, 1),
        (Good::Food, 2),
    ]);
    begin(&mut game, 0);
    game
}
fn purchase(animals: &[(Good, u32)], payment: &[(Good, u32)]) -> Command {
    Command::ChooseImmediateAnimalPurchase {
        player: 0,
        source_card: CardId::BarteringHut,
        purchase: ImmediateAnimalPurchase {
            animals: goods(animals),
            payment: goods(payment),
        },
    }
}
#[test]
fn g_bartering_hut_prices_limits_and_building_payments_are_exact() {
    for (animal, price) in [(Good::Sheep, 2), (Good::Boar, 3), (Good::Cattle, 4)] {
        for heads in 1..=2 {
            assert_eq!(
                ImmediateAnimalPurchase {
                    animals: goods(&[(animal, heads)]),
                    payment: goods(&[(Good::Stone, price * heads)])
                }
                .price()
                .unwrap(),
                price * heads
            );
        }
    }
    let mut game = fixture();
    for command in [
        purchase(&[(Good::Sheep, 3)], &[(Good::Wood, 6)]),
        purchase(&[(Good::Sheep, 1)], &[(Good::Food, 2)]),
        purchase(&[(Good::Boar, 1)], &[(Good::Wood, 2)]),
        purchase(&[(Good::Cattle, 1)], &[(Good::Stone, 4)]),
        purchase(&[], &[(Good::Wood, 1)]),
        purchase(&[(Good::Grain, 1)], &[(Good::Wood, 2)]),
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-purchase", command).is_err());
        assert_eq!(game, before);
    }
    let decline = purchase(&[], &[]);
    assert!(game.legal_actions().contains(&decline));
    apply(&mut game, decline);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::BarteringHut)
    );
    assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(
        event.subject,
        Some(LifecycleSubject::ImmediateAnimalPurchase { .. })
    )));
}
#[test]
fn g_bartering_hut_mixed_animals_pay_real_building_goods_then_receive_and_house() {
    let mut game = fixture();
    game.state.players[0].farm = farm::Farm::new()
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![
                farm::CellId::try_from(6).unwrap(),
                farm::CellId::try_from(7).unwrap(),
            ],
        })
        .unwrap()
        .0;
    let animals = goods(&[(Good::Sheep, 1), (Good::Boar, 1)]);
    let paid = goods(&[
        (Good::Wood, 2),
        (Good::Clay, 1),
        (Good::Reed, 1),
        (Good::Stone, 1),
    ]);
    let command = purchase(
        &[(Good::Sheep, 1), (Good::Boar, 1)],
        &[
            (Good::Wood, 2),
            (Good::Clay, 1),
            (Good::Reed, 1),
            (Good::Stone, 1),
        ],
    );
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |game| game.housing_observation().is_some());
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 2), (Good::Sheep, 1), (Good::Boar, 1)])
    );
    let pay = game.state.lifecycle_trace.iter().find(|event| event.boundary.is_none() && matches!(&event.subject,Some(LifecycleSubject::ImmediateAnimalPurchase { purchase, .. }) if purchase.payment==paid)).unwrap();
    assert_eq!(pay.operation.target, "goods-pay");
    assert_eq!(pay.result, Some(LifecycleResult::Payment { goods: paid }));
    let receipt = game.state.lifecycle_trace.iter().find(|event| event.boundary.is_none() && matches!(&event.result,Some(LifecycleResult::ImmediateCardReceipt { card: CardId::BarteringHut, from:GoodsSource::GeneralStock,goods,.. }) if goods==&animals)).unwrap();
    assert_eq!(
        receipt.operation.parent_event_id,
        Some(pay.operation.event_id)
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::BarteringHut)
    );
}
#[test]
fn g_bartering_hut_received_animals_can_be_cooked_before_housing() {
    let mut game = fixture();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Fireplace2,
            &goods(&[(Good::Clay, 2)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    apply(
        &mut game,
        purchase(
            &[(Good::Sheep, 2)],
            &[(Good::Wood, 2), (Good::Clay, 1), (Good::Reed, 1)],
        ),
    );
    drive(&mut game, |game| game.housing_observation().is_some());
    let cook = Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 1,
        units: 2,
    };
    assert!(game.legal_actions().contains(&cook));
    apply(&mut game, cook);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&6));
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result,Some(LifecycleResult::CardConversion{ input,.. }) if input==&goods(&[(Good::Sheep,2)]))));
}

#[test]
fn g_bartering_hut_backer_and_animal_farm_resolve_before_housing_and_pass() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::BarteringHut, CardId::AnimalFarm],
        vec![CardId::BigBacker],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let stable = game.state.players[0].farm.legal_stable_cells()[0];
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![stable],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 2),
        (Good::Clay, 1),
        (Good::Reed, 1),
        (Good::Food, 2),
        (Good::Sheep, 1),
        (Good::Boar, 1),
    ]);
    game.state.players[0].housing = vec![
        farm::AnimalPlacement {
            pen: farm::AnimalPen::House {},
            animal: farm::Animal::Sheep,
            count: 1,
        },
        farm::AnimalPlacement {
            pen: farm::AnimalPen::UnfencedStable { cell: stable },
            animal: farm::Animal::Boar,
            count: 1,
        },
    ];
    game.state.players[1].inventory = goods(&[(Good::Food, 4)]);
    for (player, card) in [(0, CardId::AnimalFarm), (1, CardId::BigBacker)] {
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
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        let farm = game.card_farm_facts(player);
        game.state
            .card_table
            .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    begin(&mut game, 0);
    apply(
        &mut game,
        purchase(
            &[(Good::Sheep, 2)],
            &[(Good::Wood, 2), (Good::Clay, 1), (Good::Reed, 1)],
        ),
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 1
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::BigBacker)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::BigBacker)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key,
            option: EffectOption::BuyReceivedAnimal {
                animal: Good::Sheep,
            },
        },
    );
    drive(&mut game, |game| {
        game.housing_observation()
            .is_some_and(|housing| housing.player == 0)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&2));
    let exchange = Command::ActivateTemporaryGuest {
        player: 0,
        card: CardId::AnimalFarm,
        animal: Some(Good::Sheep),
    };
    assert!(game.legal_actions().contains(&exchange));
    apply(&mut game, exchange);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&1));
    assert!(!game.state.players[0].housing_pending && !game.state.players[1].housing_pending);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::BarteringHut)
    );
}

#[test]
fn g_bartering_hut_payment_and_receipt_require_live_actual_source() {
    let mut game = fixture();
    apply(&mut game, purchase(&[(Good::Sheep, 1)], &[(Good::Wood, 2)]));
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::PayImmediateAnimalPurchase { .. }
            ) && step.event.boundary.is_none()
        })
    });
    let mut lost = game.clone();
    lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = lost.clone();
    assert!(
        lost.apply("lost-purchase-source", Command::Advance)
            .is_err()
    );
    assert_eq!(lost, before);
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::ReceiveImmediateCard {
                    card: CardId::BarteringHut,
                    ..
                }
            ) && step.event.boundary.is_none()
        })
    });
    let mut lost = game.clone();
    lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = lost.clone();
    assert!(lost.apply("lost-receipt-source", Command::Advance).is_err());
    assert_eq!(lost, before);
}
#[test]
fn g_bartering_hut_normal_hand_purchase_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::BarteringHut)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, |game| ready(game, 0));
    let before = game.state.clone();
    begin(&mut game, 1);
    let command = purchase(&[(Good::Sheep, 1)], &[(Good::Wood, 2)]);
    assert!(game.legal_actions().contains(&command));
    assert!(game.legal_actions_for(1).unwrap().is_empty());
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let response = game.apply("normal-purchase", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-purchase", command.clone()).unwrap(),
        response
    );
    assert_eq!(game, once);
    assert_eq!(saved.apply("normal-purchase", command).unwrap(), response);
    assert_eq!(saved, game);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(saved, game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
