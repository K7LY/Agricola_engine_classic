use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("z-score-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if condition(game) {
            return;
        }
        apply(
            game,
            game.recommend().expect("short game has a continuation"),
        );
    }
    panic!("short score fixture did not reach its boundary");
}

#[test]
fn z_earned_portrait_normal_z_deal_save_retry_undo_and_public_record() {
    let seed = (0..300)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[cards::Deck::E, cards::Deck::Z], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Portrait)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![cards::Deck::E, cards::Deck::Z]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(0)
    });
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Portrait,
                    ..
                }
            )
        })
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Portrait,
        cost: cards::CostChoice::Resources,
    };
    let receipt = game.apply("z-normal-portrait", command.clone()).unwrap();
    assert_eq!(
        game.apply("z-normal-portrait", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("z-normal-portrait", command).unwrap(),
        receipt
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    until(&mut restored, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        4
    );
    assert_eq!(game.calculate_outcome().scores[0].cards, 4);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        0
    );
}

#[test]
fn z_earned_ranch_requires_a_full_farm_and_excludes_the_current_round() {
    let definition = cards::card(CardId::Ranch).unwrap();
    assert_eq!(
        definition.prerequisite,
        cards::Prerequisite::UnusedFarmCells { maximum: 0 }
    );
    for (round, future) in [(1, 13), (6, 8), (14, 0)] {
        let mut farm = cards::FarmFacts {
            unused_cells: 1,
            ..Default::default()
        };
        let context = |farm| cards::PlayPlanContext {
            owned_cards: &[],
            occupations: 0,
            other_player_occupations: &[],
            farm,
            occupation_food_cost: None,
            round,
        };
        assert_eq!(
            cards::plan_play(CardId::Ranch, &context(farm), cards::CostChoice::Resources),
            Err(cards::CardError::PrerequisiteNotMet)
        );
        farm.unused_cells = 0;
        assert!(
            cards::plan_play(CardId::Ranch, &context(farm), cards::CostChoice::Resources)
                .unwrap()
                .pay
                .is_empty()
        );
        assert_eq!(
            cards::play_bonus_points(CardId::Ranch, round).unwrap(),
            future
        );
        let effects = cards::on_play(CardId::Ranch, round).unwrap();
        assert_eq!(
            effects,
            if future == 0 {
                vec![]
            } else {
                vec![cards::Effect::Receive {
                    source: CardId::Ranch,
                    goods: goods(&[(Good::Food, future * 2)]),
                }]
            }
        );
    }
}

#[test]
fn z_seed_trader_normal_deal_purchase_save_retry_undo_and_public_record() {
    let decks = vec![cards::Deck::E, cards::Deck::Z];
    let seed = (0..300)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::SeedTrader)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "occupation".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::SeedTrader,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::SeedTrader,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let before = game.state.clone();
    let command = game
        .during_ability_choices()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffect {
                    player: 0,
                    key: BoundaryKey::Ability {
                        ability_index: 1,
                        ..
                    }
                }
            )
        })
        .unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("normal-seed-purchase", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-seed-purchase", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(
        restored.apply("normal-seed-purchase", command).unwrap(),
        receipt
    );
    until(&mut game, |game| game.state.lifecycle.is_empty());
    until(&mut restored, |game| game.state.lifecycle.is_empty());
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before.players[0].inventory[&Good::Food] - 3
    );
    assert_eq!(
        game.card_stock_observations()[0].selection,
        CardStockSelection::Any
    );
    assert_eq!(
        game.card_stock_observations()[0]
            .goods
            .iter()
            .filter(|&&good| good == Good::Grain)
            .count(),
        2,
        "buying a vegetable does not consume either grain marker"
    );
    assert_eq!(
        game.card_stock_observations()[0]
            .goods
            .iter()
            .filter(|&&good| good == Good::Vegetable)
            .count(),
        1
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
