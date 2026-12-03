use super::*;

fn id(raw: u32) -> CardId {
    CardId::try_from(raw).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-conversion-{}", game.ledger.len()), command)
        .unwrap();
}

fn settle(game: &mut Game) {
    for _ in 0..160 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map_or(
                    Command::FinishTiming {
                        player: timing.player,
                    },
                    |c| Command::ChooseEffect {
                        player: timing.player,
                        key: c.key,
                    },
                )
        } else {
            game.recommend().unwrap()
        };
        apply(game, command);
    }
    panic!("short G conversion did not settle");
}

fn fixture(card: CardId) -> Game {
    fixture_cards(&[card])
}

fn fixture_cards(cards: &[CardId]) -> Game {
    fixture_owned([cards.to_vec(), vec![], vec![], vec![], vec![]])
}

fn fixture_owned(cards_by_owner: [Vec<CardId>; PLAYER_COUNT]) -> Game {
    fixture_with_hands(cards_by_owner, std::array::from_fn(|_| vec![]))
}

fn fixture_with_hands(
    cards_by_owner: [Vec<CardId>; PLAYER_COUNT],
    unplayed: [Vec<CardId>; PLAYER_COUNT],
) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let hands = std::array::from_fn(|owner| {
        cards_by_owner[owner]
            .iter()
            .copied()
            .filter(|&c| {
                crate::cards::card(c).unwrap().kind != crate::cards::CardKind::MajorImprovement
            })
            .chain(unplayed[owner].iter().copied())
            .collect()
    });
    game.state.card_table = CardTable::new(hands).unwrap();
    for (player, cards) in cards_by_owner.into_iter().enumerate() {
        game.state.players[player].inventory = goods(&[
            (Good::Wood, 10),
            (Good::Clay, 10),
            (Good::Reed, 10),
            (Good::Stone, 10),
            (Good::Food, 8),
        ]);
        for card in cards {
            let plan = game
                .state
                .card_table
                .prepare_play(
                    player,
                    card,
                    &game.state.players[player].inventory,
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(plan, event).unwrap();
        }
    }
    game
}

fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if condition(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map_or(
                    Command::FinishTiming {
                        player: timing.player,
                    },
                    |c| Command::ChooseEffect {
                        player: timing.player,
                        key: c.key,
                    },
                )
        } else {
            game.recommend().unwrap()
        };
        apply(game, command);
    }
    panic!("short G fixture did not reach its boundary");
}

fn amount(game: &Game, player: usize, good: Good) -> u32 {
    game.state.players[player]
        .inventory
        .get(&good)
        .copied()
        .unwrap_or(0)
}

fn key(game: &Game, card: CardId, index: u16) -> abilities::BoundaryKey {
    game.state
        .card_table
        .rule_source(0, card)
        .unwrap()
        .boundary_key(index)
}

fn reject(game: &mut Game, request: &str, command: Command) {
    let before = game.clone();
    assert!(game.apply(request, command).is_err());
    assert!(*game == before, "rejected command mutated the game");
}

fn snapshot(game: &Game) -> Game {
    let value = serde_json::to_value(game).unwrap();
    let restored: Game = serde_json::from_value(value).unwrap();
    assert!(restored == *game, "snapshot changed the live game");
    restored
}

fn start_harvest(game: &mut Game) {
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    apply(game, Command::Advance);
}

fn field_cell(index: usize) -> farm::CellId {
    let cells = [(2, 0), (3, 0), (4, 0), (4, 1), (3, 1), (2, 1)];
    farm::CellId::new(cells[index].0, cells[index].1).unwrap()
}

fn ploughed_farm(count: usize) -> Farm {
    Farm::new()
        .plan(farm::FarmPlan::Plow {
            cells: (0..count).map(field_cell).collect(),
            source: PlowSource::Ordinary,
        })
        .unwrap()
        .0
}

#[test]
fn g_conversion_score_sheep_market_exchanges_before_field_phase_once_and_can_cook() {
    let mut game = fixture_cards(&[
        CardId::Stablemaster,
        CardId::SheepMarket,
        CardId::Fireplace2,
    ]);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    start_harvest(&mut game);
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::SheepMarket)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "harvest");
    assert_eq!(timing.boundary, Boundary::Start);
    let choice = timing
        .choices
        .iter()
        .find(|c| {
            c.source_card == CardId::SheepMarket
                && c.key
                    == game
                        .state
                        .card_table
                        .rule_source(0, CardId::SheepMarket)
                        .unwrap()
                        .boundary_key(0)
        })
        .unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let receipt = game.apply("sheep-market", command.clone()).unwrap();
    assert_eq!(game.apply("sheep-market", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Sheep) == Some(&1)
    });
    until(&mut restored, |g| {
        g.state.players[0].inventory.get(&Good::Sheep) == Some(&1)
    });
    assert!(game == restored, "saved Sheep Market exchange diverged");
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation.target == "harvest-field")
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ConvertCard {
                    card: CardId::Fireplace2,
                    recipe_index: 1,
                    ..
                }
            )
        })
    });
    let cooking = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::ConvertCard {
                    card: CardId::Fireplace2,
                    recipe_index: 1,
                    ..
                }
            )
        })
        .expect("received sheep can cook before housing");
    apply(&mut game, cooking);
    until(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Food) == Some(&10)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
    until(&mut game, |g| g.feeding_observation().is_some());
    assert!(!game.legal_actions().iter().any(|c| matches!(c, Command::ChooseEffect { key, .. } if *key == game.state.card_table.rule_source(0, CardId::SheepMarket).unwrap().boundary_key(3))));
    assert!(game.state.lifecycle_trace.iter().any(|e| matches!(&e.result, Some(LifecycleResult::AbilityConversion { input, output, .. }) if input == &goods(&[(Good::Grain,1)]) && output == &goods(&[(Good::Sheep,1)]))));
}

#[test]
fn g_conversion_score_sheep_market_crop_exchange_does_not_reward_foreign_slaughter_cards() {
    for (ability_index, received_crop) in [(2, Good::Grain), (3, Good::Vegetable)] {
        let mut game = Game::new(7, 0).unwrap();
        let cards_by_owner = [
            vec![CardId::Stablemaster, CardId::SheepMarket],
            vec![CardId::Slaughterhouse],
            vec![CardId::Slaughterman],
            vec![],
            vec![],
        ];
        game.state.card_table = CardTable::new(cards_by_owner.clone()).unwrap();
        for (player, cards) in cards_by_owner.into_iter().enumerate() {
            game.state.players[player].inventory = goods(&[
                (Good::Wood, 10),
                (Good::Clay, 10),
                (Good::Stone, 10),
                (Good::Food, 8),
            ]);
            for card in cards {
                let plan = game
                    .state
                    .card_table
                    .prepare_play(
                        player,
                        card,
                        &game.state.players[player].inventory,
                        CostChoice::Resources,
                        Some(0),
                        1,
                    )
                    .unwrap();
                let event = game.allocate_id().unwrap();
                game.state.card_table.commit_play(plan, event).unwrap();
            }
        }
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        let food_before = [
            game.state.players[1].inventory[&Good::Food],
            game.state.players[2].inventory[&Good::Food],
        ];
        start_harvest(&mut game);
        let key = game
            .state
            .card_table
            .rule_source(0, CardId::SheepMarket)
            .unwrap()
            .boundary_key(ability_index);
        until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.player == 0 && t.choices.iter().any(|c| c.key == key))
        });
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        until(&mut game, |g| {
            g.feeding_observation().is_some_and(|f| f.player == 0)
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
        assert_eq!(
            game.state.players[0].inventory.get(&received_crop),
            Some(&1)
        );
        assert!(game.state.lifecycle_trace.iter().any(|entry| matches!(
            &entry.result,
            Some(LifecycleResult::AbilityConversion { input, output, .. })
                if input == &goods(&[(Good::Sheep, 1)])
                    && output == &goods(&[(received_crop, 1)])
        )));
        for (player, food) in [(1, food_before[0]), (2, food_before[1])] {
            assert_eq!(
                game.state.players[player].inventory.get(&Good::Food),
                Some(&food),
                "a Sheep-to-{received_crop:?} exchange produces no Food for foreign slaughter rewards"
            );
        }
    }
}

#[test]
fn g_conversion_score_slaughter_rewards_actual_foreign_cooking_once_and_excludes_own_cooking() {
    for (equipment, recipe_index) in [(CardId::Fireplace2, 1), (CardId::Butcher, 0)] {
        for foreign in [true, false] {
            let mut active = [vec![equipment], vec![], vec![], vec![], vec![]];
            let recipient = usize::from(foreign);
            active[recipient].extend([CardId::Slaughterhouse, CardId::Slaughterman]);
            let mut game = fixture_owned(active);
            game.state.players[0].inventory.insert(Good::Sheep, 2);
            let actor_food = amount(&game, 0, Good::Food);
            let recipient_food = amount(&game, recipient, Good::Food);
            let command = Command::ConvertCard {
                player: 0,
                card: equipment,
                recipe_index,
                units: 2,
            };
            assert!(game.legal_actions().contains(&command));
            let receipt = game.apply("actual-cooking", command.clone()).unwrap();
            assert_eq!(game.apply("actual-cooking", command).unwrap(), receipt);
            let mut restored = snapshot(&game);
            settle(&mut game);
            settle(&mut restored);
            assert!(game == restored, "saved cooking diverged");
            let cooked_food = if equipment == CardId::Fireplace2 {
                4
            } else {
                2
            };
            assert_eq!(amount(&game, 0, Good::Food), actor_food + cooked_food);
            if foreign {
                assert_eq!(amount(&game, recipient, Good::Food), recipient_food + 2);
            }
            for card in [CardId::Slaughterhouse, CardId::Slaughterman] {
                let receipts: Vec<_> = game.state.lifecycle_trace.iter().filter(|entry|
                    entry.boundary.is_none()
                        && entry.operation.target == "goods-receive"
                        && entry.actor == Some(recipient)
                        && matches!(
                            &entry.result,
                            Some(LifecycleResult::AbilityReceipt { source, goods: received, .. })
                                if source.source.card() == card && received == &goods(&[(Good::Food, 1)])
                        )
                ).collect();
                assert_eq!(
                    receipts.len(),
                    usize::from(foreign),
                    "{card:?} cooking receipt Bodies"
                );
                for body in receipts {
                    assert!(
                        game.state
                            .lifecycle_trace
                            .iter()
                            .any(|after| after.operation.event_id == body.operation.event_id
                                && after.boundary == Some(Boundary::After)
                                && after.result == body.result),
                        "the receipt After carries its successful Body's result"
                    );
                }
            }
        }
    }
}

#[test]
fn g_conversion_score_slaughter_mixed_contributions_require_animal_food_provenance() {
    use cards::{
        FamilyCountFacts, FarmChangeFacts, FarmFacts, Target, TriggerContext, TriggerFacts,
    };

    let empty = Inventory::new();
    let input = goods(&[(Good::Sheep, 1), (Good::Grain, 1)]);
    let conversion_source = |card| mooch::ConversionSource::Owned {
        source: occupation_sources::RuleSource::Physical {
            source: occupation_sources::PhysicalRuleSource {
                card,
                owner: 0,
                activation_event_id: 1,
            },
        },
    };
    let mut contributions = vec![
        ConversionContribution {
            source: conversion_source(CardId::SheepMarket),
            deferred_output: Inventory::new(),
            bonus_points: 0,
            card: CardId::SheepMarket,
            recipe_index: 3,
            units: 1,
            opportunity_id: None,
            input: goods(&[(Good::Sheep, 1)]),
            output: goods(&[(Good::Vegetable, 1)]),
        },
        ConversionContribution {
            source: conversion_source(CardId::Windmill),
            deferred_output: Inventory::new(),
            bonus_points: 0,
            card: CardId::Windmill,
            recipe_index: 0,
            units: 1,
            opportunity_id: None,
            input: goods(&[(Good::Grain, 1)]),
            output: goods(&[(Good::Food, 2)]),
        },
    ];
    // Ability exchanges cannot be submitted as CardConversionBatch selections.
    // This typed classifier fixture isolates attribution within aggregate goods.
    for actual_cooking in [false, true] {
        if actual_cooking {
            contributions[0].card = CardId::Fireplace2;
            contributions[0].source = conversion_source(CardId::Fireplace2);
            contributions[0].recipe_index = 1;
            contributions[0].output = goods(&[(Good::Food, 2)]);
        }
        let output = if actual_cooking {
            goods(&[(Good::Food, 4)])
        } else {
            goods(&[(Good::Vegetable, 1), (Good::Food, 2)])
        };
        let context = TriggerContext {
            target: Target::GoodsConvert,
            boundary: Boundary::After,
            actor_is_owner: false,
            owner_inventory: &empty,
            owner_farm: FarmFacts::default(),
            action_space: None,
            current_round_action_space: None,
            card_facts: TriggerFacts {
                conversion_contributions: &contributions,
                ..Default::default()
            },
            played_card: None,
            conversion_source_card: None,
            cause_is_action: false,
            taken: &empty,
            taken_from_action_space: &empty,
            retained_from_action_space: None,
            actual_conversion_input: &input,
            actual_conversion_output: &output,
            farm_change: FarmChangeFacts::default(),
            family_counts: FamilyCountFacts::default(),
            completed_action_branches: &[],
            take_requested_goods: &[],
            round: 4,
        };
        for card in [CardId::Slaughterhouse, CardId::Slaughterman] {
            assert_eq!(
                cards::trigger_effect(card, 0, &context).unwrap().is_some(),
                actual_cooking
            );
            let mut own = context.clone();
            own.actor_is_owner = true;
            assert!(cards::trigger_effect(card, 0, &own).unwrap().is_none());
        }
    }

    let mut game = fixture_owned([
        vec![CardId::Fireplace2, CardId::Windmill],
        vec![CardId::Slaughterhouse, CardId::Slaughterman],
        vec![],
        vec![],
        vec![],
    ]);
    game.state.players[0].inventory.insert(Good::Sheep, 2);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    let foreign_food = amount(&game, 1, Good::Food);
    apply(
        &mut game,
        Command::ConvertCardBatch {
            player: 0,
            selections: vec![
                CardConversionSelection {
                    card: CardId::Fireplace2,
                    recipe_index: 1,
                    units: 2,
                },
                CardConversionSelection {
                    card: CardId::Windmill,
                    recipe_index: 0,
                    units: 1,
                },
            ],
        },
    );
    settle(&mut game);
    assert_eq!(amount(&game, 0, Good::Food), 14);
    assert_eq!(amount(&game, 1, Good::Food), foreign_food + 2);
    assert!(game.state.lifecycle_trace.iter().any(|entry| matches!(
        &entry.result, Some(LifecycleResult::CardConversionBatch { input, output, contributions, .. })
            if input == &goods(&[(Good::Sheep, 2), (Good::Grain, 1)])
                && output == &goods(&[(Good::Food, 6)]) && contributions.len() == 2
    )));
}

#[test]
fn g_conversion_score_private_market_all_choices_share_one_use_and_reset_next_round() {
    for (index, resource) in [Good::Wood, Good::Clay, Good::Reed, Good::Stone]
        .into_iter()
        .enumerate()
    {
        let mut game = fixture(CardId::PrivateMarket);
        let before = game.state.clone();
        let resource_before = amount(&game, 0, resource);
        let command = Command::ChooseEffect {
            player: 0,
            key: key(&game, CardId::PrivateMarket, index as u16),
        };
        let receipt = game.apply("market-choice", command.clone()).unwrap();
        assert_eq!(game.apply("market-choice", command).unwrap(), receipt);
        assert!(
            game.source_used_in_round(
                game.state
                    .card_table
                    .rule_source(0, CardId::PrivateMarket)
                    .unwrap()
                    .use_key()
            )
        );
        let mut restored = snapshot(&game);
        settle(&mut game);
        settle(&mut restored);
        assert!(game == restored, "saved Private Market conversion diverged");
        assert_eq!(amount(&game, 0, Good::Food), 6);
        assert_eq!(amount(&game, 0, resource), resource_before + 1);
        for sibling in 0..4 {
            let second = Command::ChooseEffect {
                player: 0,
                key: key(&game, CardId::PrivateMarket, sibling),
            };
            assert!(!game.legal_actions().contains(&second));
            reject(&mut game, &format!("market-sibling-{sibling}"), second);
        }
        apply(&mut game, Command::Undo { player: 0 });
        assert!(
            game.state == before,
            "Undo did not restore market stock and shared quota"
        );
        let command = Command::ChooseEffect {
            player: 0,
            key: key(&game, CardId::PrivateMarket, index as u16),
        };
        apply(&mut game, command);
        settle(&mut game);
        until(&mut game, |g| {
            g.state.round == 2
                && g.legal_actions().contains(&Command::ChooseEffect {
                    player: 0,
                    key: key(g, CardId::PrivateMarket, 0),
                })
        });
        assert!(
            game.legal_actions().iter().any(|command| matches!(
                command, Command::ChooseEffect { key: candidate, .. }
                    if *candidate == key(&game, CardId::PrivateMarket, 0)
            )),
            "the next real round restores the source-wide opportunity"
        );
    }
    let mut poor = fixture_cards(&[CardId::PrivateMarket, CardId::Windmill]);
    poor.state.players[0].inventory.insert(Good::Food, 1);
    poor.state.players[0].inventory.insert(Good::Grain, 1);
    for index in 0..4 {
        let command = Command::ChooseEffect {
            player: 0,
            key: key(&poor, CardId::PrivateMarket, index),
        };
        assert!(!poor.legal_actions().contains(&command));
        reject(&mut poor, &format!("poor-market-{index}"), command);
    }
    apply(
        &mut poor,
        Command::ConvertCard {
            player: 0,
            card: CardId::Windmill,
            recipe_index: 0,
            units: 1,
        },
    );
    settle(&mut poor);
    let funded = Command::ChooseEffect {
        player: 0,
        key: key(&poor, CardId::PrivateMarket, 0),
    };
    assert!(
        poor.legal_actions().contains(&funded),
        "failed unfunded attempts did not consume the round use"
    );
    apply(&mut poor, funded);
    settle(&mut poor);
    assert_eq!(amount(&poor, 0, Good::Food), 1);
}

#[test]
fn g_conversion_score_sheep_market_all_directions_share_quota_and_require_held_inputs() {
    for (index, input, output) in [
        (0, Good::Grain, Good::Sheep),
        (1, Good::Vegetable, Good::Sheep),
        (2, Good::Sheep, Good::Grain),
        (3, Good::Sheep, Good::Vegetable),
    ] {
        let mut game = fixture_cards(&[
            CardId::Stablemaster,
            CardId::PrivateMarket,
            CardId::SheepMarket,
        ]);
        game.state.players[0].inventory.insert(input, 1);
        let market = Command::ChooseEffect {
            player: 0,
            key: key(&game, CardId::PrivateMarket, 0),
        };
        apply(&mut game, market);
        settle(&mut game);
        start_harvest(&mut game);
        let choice = Command::ChooseEffect {
            player: 0,
            key: key(&game, CardId::SheepMarket, index),
        };
        until(&mut game, |g| g.legal_actions().contains(&choice));
        assert_eq!(game.timing_observation().unwrap().boundary, Boundary::Start);
        let receipt = game
            .apply("sheep-market-direction", choice.clone())
            .unwrap();
        assert_eq!(
            game.apply("sheep-market-direction", choice).unwrap(),
            receipt
        );
        let mut restored = snapshot(&game);
        until(&mut game, |g| amount(g, 0, output) == 1);
        until(&mut restored, |g| amount(g, 0, output) == 1);
        assert!(game == restored, "saved Sheep Market direction diverged");
        assert_eq!(amount(&game, 0, input), 0);
        assert!(
            !game
                .state
                .lifecycle_trace
                .iter()
                .any(|entry| entry.operation.target == "harvest-field")
        );
        until(&mut game, |g| {
            g.feeding_observation().is_some_and(|f| f.player == 0)
        });
        for sibling in 0..4 {
            let command = Command::ChooseEffect {
                player: 0,
                key: key(&game, CardId::SheepMarket, sibling),
            };
            assert!(!game.legal_actions().contains(&command));
            reject(
                &mut game,
                &format!("sheep-market-sibling-{sibling}"),
                command,
            );
        }
    }

    let mut empty = fixture_cards(&[CardId::Stablemaster, CardId::SheepMarket]);
    empty.state.players[0].farm = ploughed_farm(1)
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: field_cell(0).into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    start_harvest(&mut empty);
    until(&mut empty, |g| {
        g.state.lifecycle_trace.iter().any(|entry| {
            entry.operation.target == "harvest" && entry.boundary == Some(Boundary::Start)
        })
    });
    for index in 0..4 {
        let command = Command::ChooseEffect {
            player: 0,
            key: key(&empty, CardId::SheepMarket, index),
        };
        assert!(!empty.legal_actions().contains(&command));
        reject(&mut empty, &format!("unharvested-market-{index}"), command);
    }
    until(&mut empty, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 0)
    });
    assert_eq!(amount(&empty, 0, Good::Grain), 1);
    assert!(!empty.legal_actions().contains(&Command::ChooseEffect {
        player: 0,
        key: key(&empty, CardId::SheepMarket, 0)
    }));
}

#[test]
fn g_conversion_score_potters_wheel_rewards_actual_clay_and_preserves_major_identity() {
    for equipment in [CardId::Pottery, CardId::Potter] {
        let mut game = fixture_cards(&[CardId::PottersWheel, equipment]);
        start_harvest(&mut game);
        until(&mut game, |g| {
            g.feeding_observation().is_some_and(|f| f.player == 0)
        });
        let food = game.state.players[0].inventory[&Good::Food];
        let clay = game.state.players[0].inventory[&Good::Clay];
        let conversion = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::ConvertCard { card, .. } if *card == equipment))
            .expect("crafting equipment converts during feeding");
        apply(&mut game, conversion);
        until(&mut game, |g| {
            g.feeding_observation().is_some_and(|f| f.player == 0)
        });
        assert_eq!(game.state.players[0].inventory[&Good::Clay], clay - 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], food + 3);
        assert!(game.state.lifecycle_trace.iter().any(|e| matches!(&e.result, Some(LifecycleResult::AbilityReceipt { goods: received, .. }) if received == &goods(&[(Good::Food,1)]))));
    }
    let mut game = fixture(CardId::PottersWheel);
    let command = Command::Place {
        player: 0,
        worker: 0,
        space: "starting_player".into(),
    };
    apply(&mut game, command);
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Pottery,
                    ..
                }
            )
        })
    });
    assert!(
        !game.legal_actions().iter().any(|command| matches!(
            command,
            Command::ChooseCard {
                card: CardId::Fireplace2,
                ..
            }
        )),
        "Wheel's minor permission is specific to Pottery"
    );
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Pottery,
            cost: CostChoice::Resources,
        },
    );
    settle(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 8);
    assert_eq!(game.state.players[0].inventory[&Good::Stone], 8);
    assert_eq!(
        cards::card(CardId::Pottery).unwrap().kind,
        cards::CardKind::MajorImprovement
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Pottery)
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 8);
}

#[test]
fn g_conversion_score_wheel_scopes_simultaneous_equipment_and_ignores_unrelated_inputs() {
    let mut game = fixture_cards(&[
        CardId::PottersWheel,
        CardId::Potter,
        CardId::Pottery,
        CardId::PotteryMaker,
        CardId::Joinery,
    ]);
    start_harvest(&mut game);
    until(&mut game, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 0)
    });
    let food = amount(&game, 0, Good::Food);
    let clay = amount(&game, 0, Good::Clay);
    let wood = amount(&game, 0, Good::Wood);
    let batch = Command::ConvertCardBatch {
        player: 0,
        selections: [
            CardId::Potter,
            CardId::Pottery,
            CardId::PotteryMaker,
            CardId::Joinery,
        ]
        .into_iter()
        .map(|card| CardConversionSelection {
            card,
            recipe_index: 0,
            units: 1,
        })
        .collect(),
    };
    let receipt = game.apply("wheel-batch", batch.clone()).unwrap();
    assert_eq!(game.apply("wheel-batch", batch).unwrap(), receipt);
    let mut restored = snapshot(&game);
    until(&mut game, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 0)
    });
    until(&mut restored, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 0)
    });
    assert!(
        game == restored,
        "saved simultaneous Wheel conversion diverged"
    );
    assert_eq!(amount(&game, 0, Good::Clay), clay - 3);
    assert_eq!(amount(&game, 0, Good::Wood), wood - 1);
    assert_eq!(amount(&game, 0, Good::Food), food + 9);
    assert!(game.state.lifecycle_trace.iter().any(|entry| matches!(
        &entry.result, Some(LifecycleResult::CardConversionBatch { input, output, contributions, .. })
            if input == &goods(&[(Good::Clay, 3), (Good::Wood, 1)])
                && output == &goods(&[(Good::Food, 7)]) && contributions.len() == 4
    )));
    let wheel_receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|entry| {
            entry.boundary.is_none()
                && entry.operation.target == "goods-receive"
                && entry.actor == Some(0)
        })
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::AbilityReceipt {
                source,
                goods: received,
                ..
            }) if source.source.card() == CardId::PottersWheel => Some((entry, source, received)),
            _ => None,
        })
        .collect();
    assert_eq!(wheel_receipts.len(), 1);
    let (body, source, received) = wheel_receipts[0];
    assert_eq!(received, &goods(&[(Good::Food, 2)]));
    assert_eq!(
        body.operation.parent_event_id,
        Some(source.trigger_event_id)
    );
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|after| after.operation.event_id == body.operation.event_id
                && after.boundary == Some(Boundary::After)
                && after.result == body.result)
    );
    for equipment in [CardId::Potter, CardId::Pottery] {
        reject(
            &mut game,
            &format!("wheel-second-{equipment:?}"),
            Command::ConvertCard {
                player: 0,
                card: equipment,
                recipe_index: 0,
                units: 1,
            },
        );
    }

    let mut foreign = fixture_owned([
        vec![CardId::Potter],
        vec![CardId::PottersWheel],
        vec![],
        vec![],
        vec![],
    ]);
    start_harvest(&mut foreign);
    until(&mut foreign, |g| {
        g.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    apply(
        &mut foreign,
        Command::ConvertCard {
            player: 0,
            card: CardId::Potter,
            recipe_index: 0,
            units: 1,
        },
    );
    until(&mut foreign, |g| {
        g.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(amount(&foreign, 1, Good::Food), 8);
}

#[test]
fn g_conversion_score_wheel_rewards_real_borrowed_potter_and_preserves_lease_identity() {
    let mut game = fixture_owned([
        vec![CardId::JackOfAllTrades, CardId::PottersWheel],
        vec![CardId::Potter],
        vec![],
        vec![],
        vec![],
    ]);
    start_harvest(&mut game);
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-feeding"
                && timing.boundary == Boundary::Before
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let borrowing = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: borrowing,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 1,
                card: CardId::Potter,
            },
        },
    );
    until(&mut game, |g| {
        g.state.card_table.occupation_lease().is_some()
    });
    let lease = game.state.card_table.occupation_lease().unwrap();
    assert_eq!(lease.source.copied.owner, 1);
    assert_eq!(lease.source.copied.card, CardId::Potter);
    assert_eq!(
        lease.source.copied.activation_event_id,
        game.state
            .card_table
            .activation(CardId::Potter)
            .unwrap()
            .event_id
    );
    assert_eq!(amount(&game, 0, Good::Food), 7);
    until(&mut game, |g| {
        g.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    let conversion = Command::ConvertCard {
        player: 0,
        card: CardId::Potter,
        recipe_index: 0,
        units: 1,
    };
    assert!(game.legal_actions().contains(&conversion));
    apply(&mut game, conversion.clone());
    assert!(game.state.lifecycle.iter().any(|step| matches!(
        &step.effect, rounds::LifecycleEffect::ConvertCard { source, .. } if *source == (crate::mooch::ConversionSource::Owned { source: lease.rule_source() })
    )));
    let mut restored = snapshot(&game);
    until(&mut game, |g| {
        g.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    until(&mut restored, |g| {
        g.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert!(
        game == restored,
        "saved borrowed Potter conversion diverged"
    );
    assert_eq!(amount(&game, 0, Good::Food), 10);
    assert_eq!(amount(&game, 0, Good::Clay), 9);
    assert_eq!(amount(&game, 1, Good::Food), 8);
    assert_eq!(amount(&game, 1, Good::Clay), 10);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Potter)
    );
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Potter)
    );
    until(&mut game, |g| {
        g.state.card_table.occupation_lease().is_none()
    });
    assert!(!game.state.card_table.rule_source_live(lease.rule_source()));
    assert!(!game.legal_actions().contains(&conversion));
    reject(&mut game, "expired-borrowed-potter", conversion);
}

#[test]
fn g_conversion_score_market_alternatives_share_one_round_use_and_real_conversion() {
    let mut game = fixture(id(108095));
    let source = game.state.card_table.rule_source(0, id(108095)).unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: source.boundary_key(0),
    };
    assert!(game.legal_actions().contains(&command));
    let before = game.clone();
    let accepted = game.apply("market-first", command.clone()).unwrap();
    assert_eq!(game.apply("market-first", command).unwrap(), accepted);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    settle(&mut game);
    settle(&mut restored);
    assert!(game == restored, "saved Private Market conversion diverged");
    assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 11);
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result,
        Some(LifecycleResult::AbilityConversion { input,output,.. }) if input == &goods(&[(Good::Food,2)]) && output == &goods(&[(Good::Wood,1)]))));
    let second = Command::ChooseEffect {
        player: 0,
        key: source.boundary_key(3),
    };
    assert!(!game.legal_actions().contains(&second));
    let unchanged = game.clone();
    assert!(game.apply("market-second", second).is_err());
    assert!(game == unchanged, "second market use changed the game");
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before.state,
        "market Undo changed the original State"
    );
}

fn score(farm: &Farm, stock: &Inventory, external: Inventory, owned: &[CardId]) -> i32 {
    let players = [cards::ScorePlayerContext {
        hand_size: 0,
        family_members: 2,
        external_crops: external,
        worked_people_in_round14: 0,
        goods_harvested_in_round14: 0,
        mastermind_bonus_icon_plays: 0,
        farm,
        inventory: stock,
        housing: &[],
        owned_cards: owned,
        played_cards: &[],
    }];
    cards::evaluate_end_score(
        &cards::ScoreContext {
            players: &players,
            card_animal_states: &[],
        },
        0,
        cards::BaseScore {
            farm: farm.score(stock),
            family: 6,
            begging: 0,
            animals: 0,
        },
    )
    .unwrap()
    .cards
}

#[test]
fn g_conversion_score_rug_awards_two_once_for_fireplaces_and_excludes_hearths() {
    let farm = Farm::new();
    let stock = Inventory::new();
    for (others, bonus) in [
        (vec![], 0),
        (vec![CardId::SimpleFireplace], 2),
        (vec![CardId::Fireplace2, CardId::Fireplace3], 2),
        (vec![CardId::CookingHearth4], 0),
    ] {
        let baseline = score(&farm, &stock, Inventory::new(), &others);
        let mut owned = others;
        owned.push(id(108109));
        assert_eq!(
            score(&farm, &stock, Inventory::new(), &owned) - baseline,
            bonus
        );
    }
}

#[test]
fn g_conversion_score_rug_sheep_payment_is_not_cooking_and_returned_fireplace_stops_scoring() {
    let mut game = fixture_with_hands(
        [
            vec![CardId::Fireplace2],
            vec![CardId::Slaughterhouse, CardId::Slaughterman],
            vec![],
            vec![],
            vec![],
        ],
        [vec![CardId::SheepskinRug], vec![], vec![], vec![], vec![]],
    );
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    let foreign_food = amount(&game, 1, Good::Food);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let rug = Command::ChooseCard {
        player: 0,
        card: CardId::SheepskinRug,
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&rug));
    apply(&mut game, rug);
    let mut restored = snapshot(&game);
    settle(&mut game);
    settle(&mut restored);
    assert!(game == restored, "saved paid Rug play diverged");
    assert_eq!(amount(&game, 0, Good::Sheep), 0);
    assert_eq!(amount(&game, 1, Good::Food), foreign_food);
    assert!(!game.state.lifecycle_trace.iter().any(|entry| matches!(&entry.result,
        Some(LifecycleResult::AbilityConversion { input, .. } | LifecycleResult::CardConversion { input, .. })
            if input.contains_key(&Good::Sheep)
    )));
    assert_eq!(
        game.calculate_outcome().scores[0].cards,
        i64::from(cards::card(CardId::Fireplace2).unwrap().printed_points) + 2
    );

    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command, Command::Place { player: 0, space, .. } if space == "major_or_minor"
            )
        })
    });
    let place = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command, Command::Place { player: 0, space, .. } if space == "major_or_minor"
            )
        })
        .unwrap();
    let stock = game.state.players[0].inventory.clone();
    apply(&mut game, place);
    let exchange = Command::ChooseCard {
        player: 0,
        card: CardId::CookingHearth4,
        cost: CostChoice::ReturnImprovement {
            card: CardId::Fireplace2,
        },
    };
    until(&mut game, |g| g.legal_actions().contains(&exchange));
    apply(&mut game, exchange);
    settle(&mut game);
    assert_eq!(game.state.players[0].inventory, stock);
    let owned = game.state.card_table.owned(0).unwrap();
    assert!(!owned.contains(&CardId::Fireplace2));
    assert!(owned.contains(&CardId::CookingHearth4));
    assert!(owned.contains(&CardId::SheepskinRug));
    assert_eq!(
        cards::card(CardId::CookingHearth4).unwrap().kind,
        cards::CardKind::MajorImprovement
    );
    assert_eq!(
        game.calculate_outcome().scores[0].cards,
        i64::from(cards::card(CardId::CookingHearth4).unwrap().printed_points)
    );
}

#[test]
fn g_conversion_score_sickle_requires_all_three_thresholds_and_includes_card_crops() {
    let mut farm = Farm::new();
    for (x, y) in [(2, 0), (3, 0), (4, 0), (4, 1), (3, 1)] {
        farm = farm
            .plan(farm::FarmPlan::Plow {
                cells: vec![farm::CellId::new(x, y).unwrap()],
                source: PlowSource::Ordinary,
            })
            .unwrap()
            .0;
    }
    for (grain, vegetable, bonus) in [(8, 4, 3), (7, 4, 0), (8, 3, 0)] {
        assert_eq!(
            score(
                &farm,
                &goods(&[(Good::Grain, grain), (Good::Vegetable, vegetable)]),
                Inventory::new(),
                &[id(108111)]
            ),
            bonus
        );
    }
    assert_eq!(
        score(
            &farm,
            &goods(&[(Good::Grain, 6), (Good::Vegetable, 3)]),
            goods(&[(Good::Grain, 2), (Good::Vegetable, 1)]),
            &[id(108111)]
        ),
        3
    );
    assert_eq!(
        score(
            &Farm::new(),
            &goods(&[(Good::Grain, 8), (Good::Vegetable, 4)]),
            Inventory::new(),
            &[id(108111)]
        ),
        0
    );
    let claimed = farm.claim_field(farm::CellId::new(3, 1).unwrap()).unwrap();
    assert_eq!(
        score(
            &claimed,
            &goods(&[(Good::Grain, 8), (Good::Vegetable, 4)]),
            Inventory::new(),
            &[CardId::Sickle]
        ),
        0
    );
}

#[test]
fn g_conversion_score_sickle_outcome_counts_personal_farm_card_and_stored_crops_once() {
    let mut game = fixture_with_hands(
        [
            vec![
                CardId::Stablemaster,
                CardId::Woodcutter,
                CardId::Sickle,
                CardId::Beanfield,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        [vec![CardId::GiantPumpkin], vec![], vec![], vec![], vec![]],
    );
    game.state.players[0].farm = ploughed_farm(5)
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: field_cell(0).into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Grain, 5);
    game.state.players[0].inventory.insert(Good::Vegetable, 2);
    let beanfield = game
        .state
        .card_table
        .rule_source(0, CardId::Beanfield)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(beanfield, 0, farm::Crop::Vegetable, 0)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let pumpkin = Command::ChooseCard {
        player: 0,
        card: CardId::GiantPumpkin,
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&pumpkin));
    apply(&mut game, pumpkin);
    settle(&mut game);
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 3)])
    );
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Vegetable, 2)])
    );
    assert_eq!(game.stored_crop_goods(0), goods(&[(Good::Vegetable, 1)]));
    assert_eq!(amount(&game, 0, Good::Grain), 5);
    assert_eq!(amount(&game, 0, Good::Vegetable), 1);
    let baseline = game.calculate_outcome().scores[0].clone();
    assert_eq!(
        baseline.cards,
        i64::from(cards::card(CardId::Beanfield).unwrap().printed_points) + 2 + 3
    );
    assert_eq!(baseline.farm.grain, 4);
    assert_eq!(baseline.farm.vegetables, 4);
    for missing in [Good::Grain, Good::Vegetable] {
        let mut short = game.clone();
        *short.state.players[0].inventory.get_mut(&missing).unwrap() -= 1;
        let after = short.calculate_outcome().scores[0].clone();
        assert_eq!(
            baseline.cards - after.cards,
            3,
            "one missing {missing:?} fails Sickle without double-counting external crops"
        );
    }
    let mut four_fields = game.clone();
    four_fields.state.players[0].farm = ploughed_farm(4)
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: field_cell(0).into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    assert_eq!(
        baseline.cards - four_fields.calculate_outcome().scores[0].cards,
        3,
        "Beanfield is a crop site but cannot supply the fifth physical field"
    );
    snapshot(&game);
}

#[test]
fn g_conversion_score_sickle_actual_five_year_plan_claim_removes_one_scoring_field() {
    for (physical_fields, expected_bonus) in [(5, 0), (6, 3)] {
        let mut game = fixture_with_hands(
            [
                vec![CardId::Stablemaster, CardId::Woodcutter, CardId::Sickle],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            [vec![CardId::FiveYearPlan], vec![], vec![], vec![], vec![]],
        );
        game.state.players[0].farm = ploughed_farm(physical_fields);
        game.state.players[0].inventory.insert(Good::Grain, 8);
        game.state.players[0].inventory.insert(Good::Vegetable, 4);
        assert_eq!(game.calculate_outcome().scores[0].cards, 3);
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
            card: CardId::FiveYearPlan,
            cost: CostChoice::Resources,
        };
        until(&mut game, |g| g.legal_actions().contains(&play));
        apply(&mut game, play);
        until(&mut game, |g| {
            g.timing_observation().is_some_and(|timing| {
                timing.choices.iter().any(|choice| {
                    choice.source_card == CardId::FiveYearPlan
                        && choice.execution == abilities::Execution::Mandatory
                })
            })
        });
        let claim_key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| {
                choice.source_card == CardId::FiveYearPlan
                    && choice.execution == abilities::Execution::Mandatory
            })
            .unwrap()
            .key;
        let claim = Command::ChooseEffectOption {
            player: 0,
            key: claim_key,
            option: rule_actions::EffectOption::FarmCardMovement {
                movement: FarmCardMovement::ClaimField {
                    cell: field_cell(0),
                },
            },
        };
        let receipt = game.apply("sickle-five-year-claim", claim.clone()).unwrap();
        assert_eq!(
            game.apply("sickle-five-year-claim", claim).unwrap(),
            receipt
        );
        let mut restored = snapshot(&game);
        settle(&mut game);
        settle(&mut restored);
        assert!(game == restored, "saved real Five Year Plan claim diverged");
        assert_eq!(
            game.state.players[0].farm.claimed_field(),
            Some(field_cell(0))
        );
        assert_eq!(game.state.players[0].farm.fields().len(), physical_fields);
        assert_eq!(
            game.state.players[0].farm.scoring_field_count(),
            physical_fields - 1
        );
        assert_eq!(game.calculate_outcome().scores[0].cards, expected_bonus);
        assert_eq!(amount(&game, 0, Good::Grain), 8);
        assert_eq!(amount(&game, 0, Good::Vegetable), 4);
    }
}

#[test]
fn g_conversion_score_printed_costs_and_prerequisites_match_final_cards() {
    for (raw, cost, occupations, points) in [
        (108094, goods(&[(Good::Wood, 1)]), 0, 0),
        (108095, goods(&[(Good::Wood, 1), (Good::Clay, 1)]), 0, 1),
        (108107, goods(&[(Good::Wood, 1)]), 1, 0),
        (108109, goods(&[(Good::Sheep, 1)]), 0, 0),
        (108111, goods(&[(Good::Wood, 1)]), 0, 0),
    ] {
        let card = cards::card(id(raw)).expect("classic G card executes");
        assert_eq!(card.kind, cards::CardKind::MinorImprovement);
        assert_eq!(card.cost, cards::CardCost::Resources { goods: cost });
        assert_eq!(card.printed_points, points);
        assert_eq!(
            card.prerequisite,
            if occupations == 0 {
                cards::Prerequisite::None
            } else {
                cards::Prerequisite::Occupations {
                    minimum: occupations,
                }
            }
        );
    }
}
