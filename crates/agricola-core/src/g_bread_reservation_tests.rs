//! A suspended grain sale remains funded through another player's nested baking.
use super::*;

fn apply(game: &mut Game, command: Command) {
    let summary = format!("{command:?}");
    game.apply(&format!("bread-reservation-{}", game.ledger.len()), command)
        .unwrap_or_else(|error| panic!("{summary}: {error}"));
}

fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if ready(game) {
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
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("nested baking did not reach the expected decision");
}

fn choose(game: &mut Game, card: CardId) {
    until(game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == card)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .unwrap()
        .key;
    apply(
        game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
}

fn fixture(surplus: bool) -> Game {
    let mut game = Game::new(0, 0).unwrap();
    let owned = [
        vec![
            CardId::CornProfiteer,
            CardId::MasterBaker,
            CardId::PumpkinPie,
            CardId::StoneOven,
        ],
        vec![CardId::CarrotCakeBaker, CardId::ClayOven],
        vec![],
        vec![],
        vec![],
    ];
    let hands = std::array::from_fn(|player| {
        owned[player]
            .iter()
            .copied()
            .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
            .collect()
    });
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 10),
            (Good::Clay, 10),
            (Good::Stone, 10),
            (Good::Wood, 10),
            (Good::Reed, 10),
            (Good::Vegetable, 10),
        ]);
    }
    for (owner, cards) in owned.into_iter().enumerate() {
        for card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    owner,
                    card,
                    &game.state.players[owner].inventory,
                    if card == CardId::PumpkinPie {
                        CostChoice::ResourceAlternative {
                            goods: goods(&[(Good::Vegetable, 1)]),
                        }
                    } else {
                        CostChoice::Resources
                    },
                    Some(0),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
    }
    game.state.players[0]
        .inventory
        .insert(Good::Grain, 2 + u32::from(surplus));
    game.state.players[0].inventory.insert(Good::Vegetable, 1);
    game.state.players[1].inventory.insert(Good::Grain, 1);
    game.state.players[1].inventory.insert(Good::Vegetable, 1);
    game
}

#[test]
fn corn_sale_reservation_excludes_pumpkin_pie_cost_during_nested_bake() {
    for surplus in [false, true] {
        let mut game = fixture(surplus);
        let claim = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::ChooseEffect { player: 0, .. }))
            .expect("Corn Profiteer is available during its owner’s game window");
        apply(&mut game, claim);
        until(&mut game, |game| game.grain_sale().is_some());
        let sale = game.grain_sale().unwrap().1;
        apply(
            &mut game,
            Command::ConvertCard {
                player: 1,
                card: CardId::CarrotCakeBaker,
                recipe_index: 0,
                units: 1,
            },
        );
        choose(&mut game, CardId::CarrotCakeBaker);
        until(&mut game, |game| {
            game.baking_observation().is_some_and(|bake| {
                bake.player == 1
                    && bake.source
                        == baking::BakingSource::Card {
                            card: CardId::CarrotCakeBaker,
                        }
            })
        });
        apply(
            &mut game,
            Command::BeginBake {
                player: 1,
                card: CardId::ClayOven,
                recipe_index: 0,
                units: 1,
            },
        );
        until(&mut game, |game| {
            game.baking_observation()
                .is_some_and(|bake| bake.player == 1 && bake.baked_grain == 1)
        });
        apply(&mut game, Command::FinishBake { player: 1 });
        choose(&mut game, CardId::MasterBaker);
        until(&mut game, |game| {
            game.baking_observation().is_some_and(|bake| {
                bake.player == 0
                    && bake.source
                        == baking::BakingSource::Card {
                            card: CardId::MasterBaker,
                        }
            })
        });
        apply(
            &mut game,
            Command::BeginBake {
                player: 0,
                card: CardId::StoneOven,
                recipe_index: 0,
                units: 1,
            },
        );
        until(&mut game, |game| {
            game.baking_observation()
                .is_some_and(|bake| bake.player == 0 && bake.baked_grain == 1)
        });
        apply(&mut game, Command::FinishBake { player: 0 });
        until(&mut game, |game| {
            game.grain_sale().is_some()
                || game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::PumpkinPie)
                })
        });
        let pie = game.timing_observation().and_then(|timing| {
            timing
                .choices
                .into_iter()
                .find(|choice| choice.source_card == CardId::PumpkinPie)
        });
        assert_eq!(
            pie.is_some(),
            surplus,
            "pie must only offer unreserved grain"
        );
        if let Some(choice) = pie {
            let payment = Command::ChooseEffectOption {
                player: 0,
                key: choice.key,
                option: EffectOption::PayThenReceive {
                    cost: goods(&[(Good::Grain, 1), (Good::Vegetable, 1)]),
                    goods: Inventory::new(),
                },
            };
            assert!(game.legal_actions().contains(&payment));
            apply(&mut game, payment);
            until(&mut game, |game| game.grain_sale().is_some());
        }
        assert_eq!(game.grain_sale().unwrap().1, sale);
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
        for player in 1..=4 {
            apply(
                &mut game,
                Command::OfferGrain {
                    player,
                    sale,
                    buy: player == 1,
                },
            );
        }
        apply(
            &mut game,
            Command::SelectGrainBuyer {
                player: 0,
                sale,
                buyer: Some(1),
            },
        );
        until(&mut game, |game| {
            game.grain_sale().is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&1));
    }
}
