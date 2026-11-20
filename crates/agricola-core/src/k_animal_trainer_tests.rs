//! Classic K Animal Trainer's physical-food budget and ordinary receipt.
use super::*;

#[test]
fn k_animal_trainer_printed_contract() {
    let id = CardId::try_from(101342).unwrap();
    let d = cards::card(id).expect("Animal Trainer must be executable");
    assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(d.prerequisite, cards::Prerequisite::None);
    assert_eq!(d.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(4));
}

fn fixture(hands: [Vec<CardId>; PLAYER_COUNT], food: u32, space: &str) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new(hands.clone()).unwrap();
    for (owner, cards) in hands.iter().enumerate() {
        for &card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    owner,
                    card,
                    &goods(&[(Good::Food, 100), (Good::Wood, 100), (Good::Clay, 100)]),
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
            game.create_card_action_space(owner, card, event).unwrap();
        }
    }
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    if !game.state.spaces.iter().any(|s| s.id == space) {
        game.state.spaces.push(crate::space(
            space,
            "Gather food",
            &[(Good::Food, 1)],
            &[],
            ImplementationStatus::Supported,
        ));
    }
    if space != "clay_digger" {
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == space)
            .unwrap()
            .accumulation = goods(&[(Good::Food, food)]);
    }
    game
}
fn step(game: &mut Game, command: Command) {
    let id = format!("take-test-{}", game.ledger.len());
    game.apply(&id, command).unwrap();
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..250 {
        if stop(game) {
            return;
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|c| matches!(c, Command::FinishTiming { .. }))
            .or_else(|| game.recommend())
            .expect("action continues");
        step(game, command);
    }
    panic!("action did not reach boundary");
}
fn begin(game: &mut Game, space: &str) {
    step(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    );
    if space == "p5_build_room_or_traveling_players" {
        drive(game, |g| {
            g.state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        });
        step(game, Command::ChooseTravelingPlayers { player: 0 });
    }
}
fn choose(game: &mut Game, card: CardId) {
    drive(game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == card))
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == card)
        .unwrap()
        .key;
    step(
        game,
        Command::ChooseEffect {
            player: timing.player,
            key,
        },
    );
}
fn finish(game: &mut Game) {
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}

#[test]
fn k_animal_trainer_physical_budget_excludes_juggler_bonus_and_pays_before_receipt() {
    let trainer = CardId::try_from(101342).unwrap();
    for space in ["traveling_players", "p5_build_room_or_traveling_players"] {
        let mut game = fixture(
            [
                vec![trainer, CardId::Juggler],
                vec![],
                vec![],
                vec![],
                vec![],
            ],
            7,
            space,
        );
        begin(&mut game, space);
        choose(&mut game, CardId::Juggler);
        drive(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == trainer))
        });
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&14));
        let timing = game.timing_observation().unwrap();
        let choice = timing
            .choices
            .iter()
            .find(|c| c.source_card == trainer)
            .unwrap();
        assert_eq!(choice.effect, TimingEffect::BuyActionAnimals { budget: 7 });
        let key = choice.key;
        let invalid = Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Sheep, 4)]),
            },
        };
        let before = game.clone();
        assert!(game.apply("over-budget", invalid).is_err());
        assert_eq!(game, before);
        let command = Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]),
            },
        };
        let recorded = game.record_decision(&command).unwrap().unwrap();
        assert_eq!(recorded.resolve(&game).unwrap(), command);
        step(&mut game, command);
        drive(&mut game, |g| {
            matches!(
                g.state.lifecycle.front().map(|s| &s.effect),
                Some(rounds::LifecycleEffect::PayAbility { .. })
            )
        });
        assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let accepted = game.apply("trainer-payment", Command::Advance).unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("trainer-payment", Command::Advance).unwrap(),
            accepted
        );
        assert_eq!(game, once);
        assert_eq!(
            saved.apply("trainer-payment", Command::Advance).unwrap(),
            accepted
        );
        assert_eq!(game, saved);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&7));
        assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
        drive(&mut game, |g| g.housing_observation().is_some());
        for animal in [Good::Sheep, Good::Boar, Good::Cattle] {
            assert_eq!(game.state.players[0].inventory.get(&animal), Some(&1));
        }
        let housing = game.housing_observation().unwrap();
        step(
            &mut game,
            Command::ChooseHousing {
                player: 0,
                plan: housing.recommended,
            },
        );
        finish(&mut game);
        assert!(game.timing_observation().is_none());
        step(&mut game, Command::Undo { player: 0 });
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(
            game.state
                .spaces
                .iter()
                .find(|s| s.id == space)
                .unwrap()
                .accumulation
                .get(&Good::Food),
            Some(&7)
        );
    }
}

fn trainer_key(game: &mut Game) -> abilities::BoundaryKey {
    drive(game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::AnimalTrainer)
        })
    });
    game.timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::AnimalTrainer)
        .unwrap()
        .key
}
#[test]
fn k_animal_trainer_dancer_shortfall_and_retention_do_not_increase_budget() {
    let mut game = fixture(
        [
            vec![CardId::AnimalTrainer, CardId::Dancer],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        3,
        "traveling_players",
    );
    begin(&mut game, "traveling_players");
    let key = trainer_key(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    assert_eq!(
        game.timing_observation().unwrap().choices[0].effect,
        TimingEffect::BuyActionAnimals { budget: 3 }
    );
    step(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Cattle, 1)]),
            },
        },
    );
    drive(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
    let mut game = fixture(
        [
            vec![CardId::AnimalTrainer, CardId::Storyteller],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        3,
        "traveling_players",
    );
    begin(&mut game, "traveling_players");
    choose(&mut game, CardId::Storyteller);
    let _ = trainer_key(&mut game);
    assert_eq!(
        game.timing_observation().unwrap().choices[0].effect,
        TimingEffect::BuyActionAnimals { budget: 2 }
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
}
#[test]
fn k_animal_trainer_cooking_cannot_buy_again_and_small_capacity_releases() {
    let mut game = fixture(
        [vec![CardId::AnimalTrainer], vec![], vec![], vec![], vec![]],
        4,
        "traveling_players",
    );
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Fireplace2,
            &goods(&[(Good::Clay, 100)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    begin(&mut game, "traveling_players");
    let key = trainer_key(&mut game);
    step(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Sheep, 2)]),
            },
        },
    );
    drive(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|r| r.input_per_unit.contains_key(&Good::Sheep))
        .unwrap();
    step(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 2,
        },
    );
    drive(&mut game, |g| {
        g.housing_observation().is_some() || g.state.pending.is_none()
    });
    if let Some(housing) = game.housing_observation() {
        step(
            &mut game,
            Command::ChooseHousing {
                player: 0,
                plan: housing.recommended,
            },
        );
    }
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
    assert!(game.timing_observation().is_none());
    let mut game = fixture(
        [vec![CardId::AnimalTrainer], vec![], vec![], vec![], vec![]],
        4,
        "traveling_players",
    );
    begin(&mut game, "traveling_players");
    let key = trainer_key(&mut game);
    step(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Sheep, 2)]),
            },
        },
    );
    drive(&mut game, |g| g.housing_observation().is_some());
    let housing = game.housing_observation().unwrap();
    step(
        &mut game,
        Command::ChooseHousing {
            player: 0,
            plan: housing.recommended,
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
}
#[test]
fn k_animal_trainer_other_player_juggler_pays_normal_food_fee_before_purchase() {
    let mut game = fixture(
        [
            vec![CardId::Juggler],
            vec![CardId::AnimalTrainer],
            vec![],
            vec![],
            vec![],
        ],
        3,
        "traveling_players",
    );
    begin(&mut game, "traveling_players");
    choose(&mut game, CardId::Juggler);
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&5));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
    assert!(game.timing_observation().is_none());
}
#[test]
fn k_animal_trainer_purchase_validator_has_no_stock_cap_and_rejects_nonanimals() {
    use crate::animal_purchases::{candidates, price};
    for animals in [
        Inventory::new(),
        goods(&[(Good::Sheep, 0)]),
        goods(&[(Good::Food, 1)]),
        goods(&[(Good::Wood, 1)]),
    ] {
        assert!(price(&animals, 10).is_err());
    }
    assert_eq!(
        price(&goods(&[(Good::Sheep, 1_000_000)]), 2_000_000).unwrap(),
        2_000_000
    );
    assert!(price(&goods(&[(Good::Cattle, u32::MAX)]), u32::MAX).is_err());
    assert!(candidates(u32::MAX).len() < 100);
    assert!(candidates(7).contains(&goods(&[
        (Good::Sheep, 1),
        (Good::Boar, 1),
        (Good::Cattle, 1)
    ])));
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("k-animal-trainer-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..100 {
        if stop(game) {
            return;
        }
        apply(game, Command::Advance);
    }
    panic!("AnimalTrainer action did not reach its boundary");
}
#[test]
fn k_animal_trainer_requires_owner_physical_action_and_food_not_old_inventory() {
    let mut game = fixture(
        [vec![CardId::AnimalTrainer], vec![], vec![], vec![], vec![]],
        1,
        "traveling_players",
    );
    game.state.players[0].inventory = goods(&[(Good::Food, 100)]);
    begin(&mut game, "traveling_players");
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&101));
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
    let mut game = fixture(
        [vec![CardId::AnimalTrainer], vec![], vec![], vec![], vec![]],
        6,
        "fishing",
    );
    begin(&mut game, "fishing");
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&6));
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
}

#[test]
fn k_animal_trainer_old_food_cannot_increase_physical_purchase_budget() {
    let mut game = fixture(
        [vec![CardId::AnimalTrainer], vec![], vec![], vec![], vec![]],
        2,
        "p5_build_room_or_traveling_players",
    );
    game.state.players[0].inventory.insert(Good::Food, 100);
    begin(&mut game, "p5_build_room_or_traveling_players");
    let key = trainer_key(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&102));
    assert_eq!(
        game.timing_observation().unwrap().choices[0].effect,
        TimingEffect::BuyActionAnimals { budget: 2 }
    );
    let before = game.clone();
    assert!(
        game.apply(
            "old-food-over-budget",
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::BuyAnimals {
                    animals: goods(&[(Good::Cattle, 1)])
                }
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    step(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Sheep, 1)]),
            },
        },
    );
    drive(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&100));
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
}
#[test]
fn k_animal_trainer_room_branch_keeps_theater_food_and_does_not_trigger() {
    use crate::farm::{CellId, FarmPlan};
    let space = "p5_build_room_or_traveling_players";
    let mut game = fixture(
        [vec![CardId::AnimalTrainer], vec![], vec![], vec![], vec![]],
        7,
        space,
    );
    game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
    step(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    step(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            renovation_cost: None,
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            plan: FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            },
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|candidate| candidate.id == space)
            .unwrap()
            .accumulation
            .get(&Good::Food),
        Some(&7)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
        Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::AnimalTrainer)));
}
#[test]
fn k_animal_trainer_storyteller_retention_and_occupation_vegetable_do_not_expand_budget() {
    let space = "p5_build_room_or_traveling_players";
    let mut game = fixture(
        [
            vec![
                CardId::AnimalTrainer,
                CardId::Storyteller,
                CardId::MarketWoman,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        3,
        space,
    );
    begin(&mut game, space);
    choose(&mut game, CardId::Storyteller);
    let key = trainer_key(&mut game);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(
        game.timing_observation().unwrap().choices[0].effect,
        TimingEffect::BuyActionAnimals { budget: 2 }
    );
    step(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Vegetable,
            amount: 1,
        },
    );
    drive(&mut game, |g| g.timing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
    assert_eq!(
        game.timing_observation().unwrap().choices[0].effect,
        TimingEffect::BuyActionAnimals { budget: 2 }
    );
    let before = game.clone();
    assert!(
        game.apply(
            "retention-over-budget",
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::BuyAnimals {
                    animals: goods(&[(Good::Cattle, 1)])
                }
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
        Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::MarketWoman)));
}
#[test]
fn k_animal_trainer_normal_deal_purchase_save_retry_undo_replay_and_schema() {
    let seed = (0..200)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::AnimalTrainer)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    begin(&mut game, "occupation");
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::AnimalTrainer,
                    ..
                }
            )
        })
    });
    step(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::AnimalTrainer,
            cost: CostChoice::Resources,
        },
    );
    finish(&mut game);
    for _ in 0..500 {
        if game.state.round == 2
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "forest",
                "p5_wood_4",
                "p5_clay_3",
                "clay_pit",
                "reed_bank",
                "fishing",
                "day_laborer",
                "grain_seeds",
                "p5_reed_stone_wood",
                "plow_field",
            ]
            .iter()
            .find_map(|space| {
                actions.iter().find(|command| {
                    matches!(command, Command::Place { space: candidate, .. }
                    if candidate == space)
                })
            })
            .cloned()
            .expect("resource action leaves theater unused")
        } else {
            game.recommend().unwrap()
        };
        step(&mut game, command);
    }
    assert_eq!(game.state.round, 2);
    assert_eq!(game.state.current_player, Some(0));
    let before = game.state.clone();
    begin(&mut game, "p5_build_room_or_traveling_players");
    let key = trainer_key(&mut game);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::BuyAnimals {
            animals: goods(&[(Good::Sheep, 1)]),
        },
    };
    assert_eq!(
        game.record_decision(&command)
            .unwrap()
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    let accepted = game
        .apply("normal-trainer-purchase", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-trainer-purchase", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        restored.apply("normal-trainer-purchase", command).unwrap(),
        accepted
    );
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    step(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
#[test]
fn k_animal_trainer_pay_and_receipt_require_current_source_terms_and_single_payment() {
    use rounds::{LifecycleEffect, LifecycleSubject};
    let mut game = fixture(
        [vec![CardId::AnimalTrainer], vec![], vec![], vec![], vec![]],
        7,
        "p5_build_room_or_traveling_players",
    );
    begin(&mut game, "p5_build_room_or_traveling_players");
    let key = trainer_key(&mut game);
    step(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]),
            },
        },
    );
    drive(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|step| &step.effect),
            Some(LifecycleEffect::PayAbility { .. })
        )
    });
    for receipt_body in [false, true] {
        let mut checkpoint = game.clone();
        if receipt_body {
            drive(&mut checkpoint, |g| {
                matches!(
                    g.state.lifecycle.front().map(|step| &step.effect),
                    Some(LifecycleEffect::ReceiveAbility { .. })
                )
            });
        }
        for fault in 0..10 {
            let mut stale = checkpoint.clone();
            match fault {
                0 | 1 => {
                    stale.state.card_table = CardTable::new(std::array::from_fn(|owner| {
                        if owner == 0 && fault == 1 {
                            vec![CardId::AnimalTrainer]
                        } else {
                            vec![]
                        }
                    }))
                    .unwrap();
                    if fault == 1 {
                        let prepared = stale
                            .state
                            .card_table
                            .prepare_play(
                                0,
                                CardId::AnimalTrainer,
                                &stale.state.players[0].inventory,
                                CostChoice::Resources,
                                Some(0),
                                1,
                            )
                            .unwrap();
                        let event = stale.allocate_id().unwrap();
                        stale.state.card_table.commit_play(prepared, event).unwrap();
                    }
                }
                2..=4 => match &mut stale.state.lifecycle.front_mut().unwrap().effect {
                    LifecycleEffect::PayAbility {
                        player,
                        source,
                        goods,
                    }
                    | LifecycleEffect::ReceiveAbility {
                        player,
                        source,
                        goods,
                        ..
                    } => match fault {
                        2 => {
                            *goods = if receipt_body {
                                crate::goods(&[(Good::Sheep, 4)])
                            } else {
                                crate::goods(&[(Good::Food, 6)])
                            }
                        }
                        3 => source.trigger_event_id += 1,
                        4 => *player = 1,
                        _ => unreachable!(),
                    },
                    _ => unreachable!(),
                },
                5..=7 => {
                    let physical = stale
                        .state
                        .trace
                        .iter()
                        .position(|entry| {
                            entry.stage == Stage::GoodsTakeAfter
                                && entry.goods.iter().any(|bundle| {
                                    bundle.base && bundle.goods.contains_key(&Good::Food)
                                })
                        })
                        .unwrap();
                    match fault {
                        5 => {
                            stale.state.trace.remove(physical);
                        }
                        6 => stale.state.trace[physical].actor = 1,
                        7 => {
                            let bundle = stale.state.trace[physical]
                                .goods
                                .iter_mut()
                                .find(|bundle| bundle.base)
                                .unwrap();
                            bundle.goods.insert(Good::Food, 6);
                        }
                        _ => unreachable!(),
                    }
                }
                8 | 9 => {
                    let receipt = stale
                        .state
                        .lifecycle
                        .iter_mut()
                        .find(|step| matches!(step.effect, LifecycleEffect::ReceiveAbility { .. }))
                        .unwrap();
                    let changed = goods(&[(Good::Sheep, 2), (Good::Cattle, 1)]);
                    let LifecycleEffect::ReceiveAbility { goods, .. } = &mut receipt.effect else {
                        unreachable!()
                    };
                    *goods = changed.clone();
                    if fault == 9 {
                        let Some(LifecycleSubject::AbilityReceipt { goods, .. }) =
                            &mut receipt.event.subject
                        else {
                            unreachable!()
                        };
                        *goods = changed;
                    }
                }
                _ => unreachable!(),
            }
            let before = stale.clone();
            assert!(
                stale
                    .apply("invalid-trainer-body", Command::Advance)
                    .is_err(),
                "receipt={receipt_body}, fault={fault}"
            );
            assert_eq!(stale, before, "receipt={receipt_body}, fault={fault}");
        }
    }
    drive(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|step| &step.effect),
            Some(LifecycleEffect::ReceiveAbility { .. })
        )
    });
    let payment = game.state.lifecycle_trace.iter().rposition(|event| event.boundary.is_none()
        && matches!(&event.subject, Some(LifecycleSubject::AbilityPayment { source, .. }) if source.card() == CardId::AnimalTrainer)
        && matches!(event.result, Some(LifecycleResult::Payment { .. }))).unwrap();
    for fault in 0..7 {
        let mut stale = game.clone();
        match fault {
            0 => {
                stale.state.lifecycle_trace.remove(payment);
            }
            1 => stale.state.lifecycle_trace[payment].boundary = Some(Boundary::After),
            2 => stale.state.lifecycle_trace[payment].actor = Some(1),
            3 => {
                let Some(LifecycleSubject::AbilityPayment { source, .. }) =
                    &mut stale.state.lifecycle_trace[payment].subject
                else {
                    unreachable!()
                };
                source.trigger_event_id += 1;
            }
            4 => {
                stale.state.lifecycle_trace[payment].result = Some(LifecycleResult::Payment {
                    goods: goods(&[(Good::Food, 6)]),
                })
            }
            5 => stale.state.lifecycle_trace[payment].operation.target = "goods-convert".into(),
            6 => {
                stale.state.lifecycle_trace[payment]
                    .operation
                    .parent_event_id = None
            }
            _ => unreachable!(),
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("unpaid-trainer-receipt", Command::Advance)
                .is_err(),
            "payment fault={fault}"
        );
        assert_eq!(stale, before, "payment fault={fault}");
    }
    let mut receipt = game.state.lifecycle.front().unwrap().clone();
    step(&mut game, Command::Advance);
    receipt.event.operation.event_id = game.allocate_id().unwrap();
    let new_bundle = game.allocate_id().unwrap();
    let LifecycleEffect::ReceiveAbility { bundle_id, .. } = &mut receipt.effect else {
        unreachable!()
    };
    *bundle_id = new_bundle;
    let Some(LifecycleSubject::AbilityReceipt { bundle_id, .. }) = &mut receipt.event.subject
    else {
        unreachable!()
    };
    *bundle_id = new_bundle;
    let mut repeated_before = receipt.event.clone();
    repeated_before.boundary = Some(Boundary::Before);
    game.state.lifecycle_trace.push(repeated_before);
    game.state.lifecycle.push_front(receipt);
    let before = game.clone();
    assert!(
        game.apply("reused-trainer-payment", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn k_animal_trainer_fee_exhausted_window_allows_conversion_or_explicit_decline() {
    let space = "p5_build_room_or_traveling_players";
    let mut game = fixture(
        [
            vec![CardId::AnimalTrainer, CardId::Juggler],
            vec![CardId::Conjurer],
            vec![CardId::StreetMusician],
            vec![CardId::Puppeteer],
            vec![CardId::Storyteller],
        ],
        2,
        space,
    );
    game.state.players[0].inventory.insert(Good::Grain, 2);
    begin(&mut game, space);
    choose(&mut game, CardId::Juggler);
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing.operation.target == "action-use"
                && timing.boundary == Boundary::End
                && timing.player == 0
                && timing.choices.is_empty()
        })
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none()
        && matches!(&event.result, Some(LifecycleResult::ActionFoodTransfers { payments })
            if payments.len() == 4 && payments.iter().all(|payment| payment.goods == goods(&[(Good::Food, 1)])))));
    assert!(
        game.legal_actions()
            .contains(&Command::FinishTiming { player: 0 })
    );
    for convertible in [true, false] {
        let mut declined = game.clone();
        if !convertible {
            declined.state.players[0].inventory.remove(&Good::Grain);
            assert_eq!(
                declined.legal_actions(),
                vec![Command::FinishTiming { player: 0 }]
            );
        }
        step(&mut declined, Command::FinishTiming { player: 0 });
        finish(&mut declined);
        assert!(declined.timing_observation().is_none());
        assert_eq!(declined.state.players[0].inventory.get(&Good::Sheep), None);
        assert_eq!(declined.state.players[0].inventory.get(&Good::Food), None);
        assert_eq!(
            declined.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied(),
            convertible.then_some(2)
        );
    }
    let conversion = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 2,
    };
    assert!(game.legal_actions().contains(&conversion));
    step(&mut game, conversion);
    let key = trainer_key(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(
        game.timing_observation().unwrap().choices[0].effect,
        TimingEffect::BuyActionAnimals { budget: 2 }
    );
    step(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyAnimals {
                animals: goods(&[(Good::Sheep, 1)]),
            },
        },
    );
    drive(&mut game, |g| g.housing_observation().is_some());
    let plan = game.housing_observation().unwrap().recommended;
    step(&mut game, Command::ChooseHousing { player: 0, plan });
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.timing_observation().is_none());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
}
