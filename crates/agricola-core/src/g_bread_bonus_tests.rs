use super::*;
#[test]
fn g_bread_cards_have_printed_costs_points_and_immediate_baking() {
    for numeric in [108065, 108088, 108098] {
        let card = CardId::try_from(numeric).unwrap();
        let d = cards::card(card).expect("G bread card executes");
        assert_eq!(d.printed_points, 1);
        assert_eq!(
            cards::on_play(card, 2).unwrap(),
            vec![cards::Effect::BakeOpportunity { source: card }]
        );
        assert_eq!(cards::has_bread_icon(card), numeric == 108065);
    }
    let oven = cards::card(CardId::try_from(108065).unwrap()).unwrap();
    assert_eq!(
        oven.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Stone, 2)])
        }
    );
    assert_eq!(
        oven.conversions[0].input_per_unit,
        goods(&[(Good::Grain, 1)])
    );
    assert_eq!(
        oven.conversions[0].output_per_unit,
        goods(&[(Good::Food, 4)])
    );
    assert_eq!(
        oven.conversions[0].limit,
        cards::Limit::InputPerOpportunity { maximum: 1 }
    );
    let meat = cards::card(CardId::try_from(108088).unwrap()).unwrap();
    assert_eq!(
        meat.cost,
        cards::CardCost::ResourceAlternatives {
            options: vec![
                goods(&[(Good::Grain, 2)]),
                goods(&[(Good::Sheep, 1)]),
                goods(&[(Good::Boar, 1)]),
                goods(&[(Good::Cattle, 1)])
            ]
        }
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-bread-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let command=game.legal_actions().into_iter().find(|c|matches!(c,Command::FinishTiming {..}|Command::FinishAction {..}|Command::FinishBake {..}))
            .or_else(||game.legal_actions().into_iter().find(|c|matches!(c,Command::Place {space,..} if !["starting_player","grain_seeds","p5_reed_stone_wood"].contains(&space.as_str()))))
            .or_else(||game.recommend()).expect("bounded bread operation continues");
        apply(game, command);
    }
    panic!("bread mechanism did not settle");
}
fn ready(game: &Game) -> bool {
    game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn fixture(cards: &[CardId], grain: u32) -> Game {
    fixture_with_foreign(cards, grain, &[])
}
fn fixture_with_foreign(cards: &[CardId], grain: u32, foreign: &[CardId]) -> Game {
    let seed = (0..100)
        .find(|&seed| Game::new(seed, 0).unwrap().round_order[0] == "sow_and_bake")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = cards
        .iter()
        .copied()
        .filter(|card| cards::metadata(*card).kind != cards::CardKind::MajorImprovement)
        .collect();
    hands[1] = foreign.to_vec();
    game.state.card_table = CardTable::new(hands).unwrap();
    let stock = goods(&[
        (Good::Grain, 100),
        (Good::Food, 100),
        (Good::Clay, 100),
        (Good::Stone, 100),
        (Good::Wood, 100),
        (Good::Reed, 100),
    ]);
    for (player, card) in cards
        .iter()
        .map(|&card| (0, card))
        .chain(foreign.iter().map(|&card| (1, card)))
    {
        let cost = match cards::card(card).unwrap().cost {
            cards::CardCost::ResourceAlternatives { options } => CostChoice::ResourceAlternative {
                goods: options[0].clone(),
            },
            _ => CostChoice::Resources,
        };
        let prepared = game
            .state
            .card_table
            .prepare_play(
                player,
                card,
                &stock,
                cost,
                (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory =
        goods(&[(Good::Grain, grain), (Good::Vegetable, 1), (Good::Sheep, 1)]);
    game.state.players[0].housing = vec![farm::AnimalPlacement {
        pen: farm::AnimalPen::House {},
        animal: farm::Animal::Sheep,
        count: 1,
    }];
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    drive(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::BeginBake { .. } | Command::BeginBakeBatch { .. }
            )
        })
    });
    game
}
#[test]
fn g_pies_pay_actual_compound_goods_once_after_mixed_baking() {
    let oven = CardId::try_from(108065).unwrap();
    let meat = CardId::try_from(108088).unwrap();
    let pumpkin = CardId::try_from(108098).unwrap();
    let mut game = fixture_with_foreign(
        &[CardId::Academic, oven, CardId::ClayOven, meat, pumpkin],
        5,
        &[CardId::Slaughterman, CardId::Slaughterhouse],
    );
    let foreign_food = game.state.players[1].inventory.get(&Good::Food).copied();
    apply(
        &mut game,
        Command::BeginBakeBatch {
            player: 0,
            selections: vec![
                CardConversionSelection {
                    card: oven,
                    recipe_index: 0,
                    units: 1,
                },
                CardConversionSelection {
                    card: CardId::ClayOven,
                    recipe_index: 0,
                    units: 1,
                },
            ],
        },
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 2)
    });
    let before_bad = game.clone();
    assert!(
        game.apply(
            "beehive-over-limit",
            Command::ConvertCard {
                player: 0,
                card: oven,
                recipe_index: 0,
                units: 1
            }
        )
        .is_err()
    );
    assert_eq!(game, before_bad);
    apply(&mut game, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == meat))
    });
    assert!(
        !game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .any(|c| c.source_card == oven)
    );
    let meat_key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == meat)
        .unwrap()
        .key;
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(restored, game);
    game = restored;
    let command = Command::ChooseEffectOption {
        player: 0,
        key: meat_key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Grain, 1), (Good::Sheep, 1)]),
            goods: Inventory::new(),
        },
    };
    let receipt = game.apply("meat-payment", command.clone()).unwrap();
    assert_eq!(game.apply("meat-payment", command).unwrap(), receipt);
    drive(&mut game, |g| {
        if let Some(timing) = g.timing_observation() {
            assert!(!timing.choices.iter().any(|choice| matches!(
                choice.source_card,
                CardId::Slaughterman | CardId::Slaughterhouse
            )));
        }
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == pumpkin))
    });
    assert!(
        !game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .any(|c| c.source_card == meat)
    );
    let pumpkin_key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == pumpkin)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: pumpkin_key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Grain, 1), (Good::Vegetable, 1)]),
                goods: Inventory::new(),
            },
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Grain, 1), (Good::Food, 9)])
    );
    assert!(game.state.players[0].housing.is_empty());
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food).copied(),
        foreign_food
    );
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        6
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.boundary.is_none()
                && matches!(
                    e.result,
                    Some(rounds::LifecycleResult::AbilityConversion {
                        bonus_points: 3,
                        ..
                    })
                ))
            .count(),
        2
    );
}

#[test]
fn g_pies_recheck_the_last_grain_after_one_pie_is_paid() {
    let meat = CardId::MeatPie;
    let pumpkin = CardId::PumpkinPie;
    let mut game = fixture(&[CardId::Academic, CardId::ClayOven, meat, pumpkin], 2);
    apply(
        &mut game,
        Command::BeginBake {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 1,
        },
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == meat))
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == meat)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Grain, 1), (Good::Sheep, 1)]),
                goods: Inventory::new(),
            },
        },
    );
    drive(&mut game, |g| {
        if let Some(timing) = g.timing_observation() {
            assert!(
                !timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == pumpkin)
            );
        }
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        3
    );
}

#[test]
fn g_beehive_oven_unused_equipment_receives_one_separate_food() {
    let oven = CardId::try_from(108065).unwrap();
    let mut game = fixture(&[oven, CardId::ClayOven], 1);
    apply(
        &mut game,
        Command::BeginBake {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 1,
        },
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == oven))
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == oven)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
}
#[test]
fn g_beehive_normal_hand_paid_oven_save_retry_undo_and_public_record() {
    let oven = CardId::try_from(108065).unwrap();
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..500)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&oven)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    drive(&mut game, ready);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |g| g.state.round == 2 && ready(g));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    drive(&mut game, ready);
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c,Command::ChooseCard {card,..} if *card==oven))
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: oven,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |g| g.baking_observation().is_some());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::BeginBake {
        player: 0,
        card: oven,
        recipe_index: 0,
        units: 1,
    };
    let receipt = game.apply("normal-beehive-bake", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-beehive-bake", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-beehive-bake", command).unwrap(),
        receipt
    );
    drive(&mut game, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    drive(&mut restored, |g| {
        g.baking_observation().is_some_and(|b| b.baked_grain == 1)
    });
    apply(&mut game, Command::FinishBake { player: 0 });
    apply(&mut restored, Command::FinishBake { player: 0 });
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
