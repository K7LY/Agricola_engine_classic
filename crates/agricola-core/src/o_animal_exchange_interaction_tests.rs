use super::*;
use crate::card_animals::CardAnimalHolding;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("o-exchange-interaction-{}", game.ledger.len()),
        command,
    )
    .unwrap();
}

fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if ready(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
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
        } else if let Some(housing) = game.housing_observation() {
            Command::ChooseHousing {
                player: housing.player,
                plan: housing.recommended,
            }
        } else {
            game.recommend().expect("short interaction continues")
        };
        apply(game, command);
    }
    panic!("short exchange interaction did not reach its boundary");
}

fn settle(game: &mut Game) {
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

fn fixture(starting_player: usize, buyer: &[CardId], seller: &[CardId]) -> Game {
    let mut game = Game::new(105_001, starting_player).unwrap();
    let prerequisites = [CardId::Woodcutter, CardId::WellBuilder, CardId::ClayMixer];
    let owned = [
        prerequisites
            .into_iter()
            .chain(buyer.iter().copied())
            .collect::<Vec<_>>(),
        seller.to_vec(),
    ];
    let mut hands = std::array::from_fn(|_| vec![]);
    for (player, cards) in owned.iter().enumerate() {
        hands[player] = cards
            .iter()
            .copied()
            .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
            .collect();
    }
    game.state.card_table = CardTable::new(hands).unwrap();
    for (player, cards) in owned.iter().enumerate() {
        game.state.players[player].inventory = goods(&[
            (Good::Food, 30),
            (Good::Wood, 30),
            (Good::Clay, 30),
            (Good::Reed, 30),
            (Good::Stone, 30),
        ]);
        for &card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    player,
                    card,
                    &game.state.players[player].inventory,
                    CostChoice::Resources,
                    (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                    1,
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
                .commit_play(prepared, activation)
                .unwrap();
        }
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game
}

fn begin_traveling_players(game: &mut Game, player: usize) {
    apply(
        game,
        Command::Place {
            player,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(game, Command::ChooseTravelingPlayers { player });
}

fn key(game: &mut Game, card: CardId) -> BoundaryKey {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == card)
        })
    });
    game.timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .unwrap()
        .key
}

fn body_results(game: &Game) -> impl Iterator<Item = &LifecycleResult> {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|event| event.boundary.is_none())
        .filter_map(|event| event.result.as_ref())
}

#[test]
fn o_exchange_interaction_artist_nonpan_conversion_stores_sheep_without_mallet_or_spices() {
    for animal in [Good::Sheep, Good::Cattle] {
        let mut game = fixture(
            0,
            &[
                CardId::ActionArtist,
                CardId::Lederhosen,
                CardId::SchnitzelMallet,
                CardId::Spices,
            ],
            &[],
        );
        game.state.players[0].inventory = goods(&[(animal, 1)]);
        game.state.players[0].housing = vec![farm::AnimalPlacement {
            pen: farm::AnimalPen::House {},
            animal: if animal == Good::Sheep {
                farm::Animal::Sheep
            } else {
                farm::Animal::Cattle
            },
            count: 1,
        }];
        let before = game.state.clone();
        begin_traveling_players(&mut game, 0);
        let key = key(&mut game, CardId::ActionArtist);
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        settle(&mut game);

        assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 5)]));
        assert!(game.state.players[0].housing.is_empty());
        assert_eq!(
            body_results(&game)
                .filter(|result| matches!(result,
                    LifecycleResult::AbilityConversion { source, input, output, .. }
                    if source.card() == CardId::ActionArtist
                        && input == &goods(&[(animal, 1)])
                        && output == &goods(&[(Good::Food, 4)])))
                .count(),
            1
        );
        assert!(!body_results(&game).any(|result| matches!(result,
            LifecycleResult::AbilityConversion { source, .. }
                | LifecycleResult::AbilityReceipt { source, .. }
            if [CardId::SchnitzelMallet, CardId::Spices].contains(&source.card()))));
        assert_eq!(
            earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
            0
        );
        let stored = game
            .card_observation(0)
            .animal_states
            .into_iter()
            .find(|state| state.source.card() == CardId::Lederhosen)
            .and_then(|state| match state.holding {
                CardAnimalHolding::StoredGoods { goods } => goods.get(&Good::Food).copied(),
                _ => None,
            })
            .unwrap_or(0);
        assert_eq!(stored, u32::from(animal == Good::Sheep));

        apply(&mut game, Command::Undo { player: 0 });
        assert!(
            game.state == before,
            "Undo restores animals and marker storage"
        );
    }
}

#[test]
fn o_exchange_interaction_trainer_receipt_can_be_bought_and_cooked_with_full_housing() {
    let mut game = fixture(
        1,
        &[
            CardId::BigBacker,
            CardId::CookingHearth4,
            CardId::SchnitzelMallet,
        ],
        &[CardId::AnimalTrainer],
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 4), (Good::Sheep, 1)]);
    game.state.players[0].housing = vec![farm::AnimalPlacement {
        pen: farm::AnimalPen::House {},
        animal: farm::Animal::Sheep,
        count: 1,
    }];
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "p5_build_room_or_traveling_players")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 6)]);
    begin_traveling_players(&mut game, 1);
    let trainer = key(&mut game, CardId::AnimalTrainer);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key: trainer,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Cattle, 2)]),
            },
        },
    );
    let backer = key(&mut game, CardId::BigBacker);
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Cattle, 2)]));
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: backer,
            option: EffectOption::BuyReceivedAnimal {
                animal: Good::Cattle,
            },
        },
    );
    until(&mut game, |game| {
        game.housing_observation()
            .is_some_and(|housing| housing.player == 0)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
    let recipe_index = cards::card(CardId::CookingHearth4)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Cattle))
        .unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::CookingHearth4,
            recipe_index,
            units: 1,
        },
    );
    settle(&mut game);

    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Sheep, 1), (Good::Food, 5)])
    );
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Cattle, 1), (Good::Food, 4)])
    );
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        1
    );
    assert_eq!(
        body_results(&game)
            .filter(|result| matches!(result,
                LifecycleResult::AbilityReceipt { source, from: GoodsSource::GeneralStock, goods: received, .. }
                if source.card() == CardId::AnimalTrainer && received == &goods(&[(Good::Cattle, 2)])))
            .count(),
        1
    );
    assert_eq!(
        body_results(&game)
            .filter(|result| matches!(result,
                LifecycleResult::AbilityReceipt { source, from: GoodsSource::PlayerStock { player: 1 }, goods: received, .. }
                if source.card() == CardId::BigBacker && received == &goods(&[(Good::Cattle, 1)])))
            .count(),
        1
    );
    assert_eq!(
        body_results(&game)
            .filter(|result| matches!(result, LifecycleResult::AnimalReceiptPurchase { .. }))
            .count(),
        1
    );
    let completed = game.clone();
    assert_eq!(
        game.apply("trainer-seller-undo", Command::Undo { player: 1 }),
        Err(RuleError::UndoUnavailable)
    );
    assert!(
        game == completed,
        "foreign purchase closes the seller's Undo frontier"
    );
}

#[test]
fn o_exchange_interaction_shepherd_pair_is_purchased_after_joint_birth_housing() {
    let mut game = fixture(
        0,
        &[CardId::BigBacker],
        &[CardId::Shepherd, CardId::Fireplace2],
    );
    let cells = [1, 2, 3].map(|x| farm::CellId::new(x, 1).unwrap());
    let mut edge_counts = BTreeMap::new();
    for cell in cells {
        for edge in cell.edges() {
            *edge_counts.entry(edge).or_insert(0) += 1;
        }
    }
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(farm::FarmPlan::Fence {
            edges: edge_counts
                .into_iter()
                .filter_map(|(edge, count)| (count == 1).then_some(edge))
                .collect(),
        })
        .unwrap()
        .0;
    let pasture = farm::AnimalPen::Pasture { anchor: cells[0] };
    game.state.players[1].housing = vec![farm::AnimalPlacement {
        pen: pasture,
        animal: farm::Animal::Sheep,
        count: 4,
    }];
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 4)]);
        player.workers.fill(Some("forest".into()));
    }
    game.state.players[0].inventory.insert(Good::Food, 6);
    game.state.players[1].inventory.insert(Good::Sheep, 4);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.breeding_observation()
            .is_some_and(|breeding| breeding.player == 1)
    });
    let births = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
            Command::ChooseBreeding { player: 1, offspring, .. }
            if offspring == &goods(&[(Good::Sheep, 2)]))
        })
        .expect("Shepherd's two lambs fit with all four parents");
    apply(&mut game, births);
    until(&mut game, |game| {
        game.state.players[1].inventory.get(&Good::Sheep) == Some(&6)
    });
    assert_eq!(
        game.state.players[1]
            .housing
            .iter()
            .map(|placement| placement.count)
            .sum::<u32>(),
        4
    );
    assert!(!game.legal_actions().iter().any(|command| matches!(
        command,
        Command::ConvertCard { player: 1, .. }
            | Command::ChooseEffectOption {
                player: 0,
                option: EffectOption::BuyReceivedAnimal { .. },
                ..
            }
    )));
    let birth_receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && matches!(&event.result,
            Some(LifecycleResult::AnimalReceipt { goods: received, .. })
            if received == &goods(&[(Good::Sheep, 2)]))
        })
        .unwrap()
        .clone();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let purchase_or_next_round = |game: &Game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::BigBacker)
        }) || (game.state.round > 4
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty())
    };
    until(&mut game, purchase_or_next_round);
    until(&mut restored, purchase_or_next_round);
    assert!(
        game == restored,
        "saved birth purchase resumes deterministically"
    );
    let timing = game
        .timing_observation()
        .expect("the actual two-lamb receipt must offer its purchase after birth housing");
    let backer = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::BigBacker)
        .expect("the completed birth receipt supplies the purchase")
        .key;
    assert_eq!(
        game.state.players[1].housing,
        vec![farm::AnimalPlacement {
            pen: pasture,
            animal: farm::Animal::Sheep,
            count: 6,
        }]
    );
    restored = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let purchase = Command::ChooseEffectOption {
        player: 0,
        key: backer,
        option: EffectOption::BuyReceivedAnimal {
            animal: Good::Sheep,
        },
    };
    let accepted = game
        .apply("shepherd-birth-purchase", purchase.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("shepherd-birth-purchase", purchase.clone())
            .unwrap(),
        accepted
    );
    assert!(game == once, "retry does not duplicate the birth purchase");
    assert_eq!(
        restored.apply("shepherd-birth-purchase", purchase).unwrap(),
        accepted
    );
    settle(&mut game);
    settle(&mut restored);
    assert!(game == restored, "saved birth purchase settles identically");

    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Sheep, 1)]));
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Sheep, 5), (Good::Food, 2)])
    );
    assert_eq!(
        game.state.players[1]
            .housing
            .iter()
            .map(|placement| placement.count)
            .sum::<u32>(),
        5
    );
    assert!(!game.state.players[0].housing_pending && !game.state.players[1].housing_pending);
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.boundary.is_none()
            && event.operation == birth_receipt.operation
            && event.result == birth_receipt.result
    }));
    assert_eq!(
        body_results(&game)
            .filter(|result| matches!(result,
                LifecycleResult::AnimalReceipt { goods: received, .. }
                if received == &goods(&[(Good::Sheep, 2)])))
            .count(),
        1
    );
    assert_eq!(
        body_results(&game)
            .filter(|result| matches!(
                result,
                LifecycleResult::Breeding {
                    parents: 4,
                    offspring: 2,
                    ..
                }
            ))
            .count(),
        1
    );
    assert_eq!(
        body_results(&game)
            .filter(|result| matches!(result, LifecycleResult::AnimalReceiptPurchase { .. }))
            .count(),
        1
    );
    let transfer = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && matches!(&event.result,
            Some(LifecycleResult::AnimalReceiptPurchase { source, .. })
            if source.trigger_event_id == birth_receipt.operation.event_id)
        })
        .expect("the transfer retains its actual birth receipt identity");
    assert_eq!(
        transfer.operation.parent_event_id,
        Some(birth_receipt.operation.event_id)
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.boundary.is_none()
            && event.operation.parent_event_id == Some(birth_receipt.operation.event_id)
            && matches!(&event.result,
                Some(LifecycleResult::AbilityReceipt {
                    source,
                    from: GoodsSource::PlayerStock { player: 1 },
                    goods: received,
                    ..
                }) if source.card() == CardId::BigBacker && received == &goods(&[(Good::Sheep, 1)]))
    }));
    let completed = game.clone();
    assert_eq!(
        game.apply("shepherd-seller-undo", Command::Undo { player: 1 }),
        Err(RuleError::UndoUnavailable)
    );
    assert!(
        game == completed,
        "foreign birth purchase closes the seller's Undo frontier"
    );
}
