use super::*;
use crate::rounds::LifecycleEffect;
fn id(raw: u32) -> CardId {
    CardId::try_from(raw).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("o-exchange-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..160 {
        if ready(game) {
            return;
        }
        let command = game.recommend().unwrap();
        apply(game, command);
    }
    panic!("short exchange boundary was not reached");
}
fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &game.state.players[player].inventory,
            cards::CostChoice::Resources,
            Some(0),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
}
fn fixture(card: CardId) -> Game {
    let mut game = Game::new(734, 0).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    activate(&mut game, 0, card);
    game
}
fn received(game: &mut Game, seller: usize, received: Inventory) {
    let operation = game.operation("goods-receive", None).unwrap();
    let bundle = game.allocate_id().unwrap();
    Game::queue_operation(
        &mut game.state.lifecycle,
        Phase::Work,
        1,
        &operation,
        Some(seller),
        LifecycleEffect::ReceiveAbility {
            player: seller,
            source: AbilityReceiptSource {
                source: crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::TenantFarmer,
                        owner: seller,
                        activation_event_id: 991,
                    },
                },
                trigger_event_id: 992,
                key: BoundaryKey::Ability {
                    instance_id: 991,
                    ability_index: 0,
                },
            },
            from: GoodsSource::GeneralStock,
            bundle_id: bundle,
            goods: received,
        },
    );
}
#[test]
fn delta_hunter_converts_only_animals_from_the_current_receipt_before_housing() {
    let mut game = fixture(CardId::Hunter);
    game.state.players[0].inventory = goods(&[(Good::Sheep, 1), (Good::Cattle, 1)]);
    received(&mut game, 0, goods(&[(Good::Sheep, 2)]));
    until(&mut game, |game| game.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices.len(), 1);
    assert!(matches!(
        timing.choices[0].effect,
        TimingEffect::HuntReceivedAnimals {
            animal: Good::Sheep,
            maximum: 2,
            food: 2
        }
    ));
    let hunt = |amount| Command::ChooseEffectOption {
        player: 0,
        key: timing.choices[0].key,
        option: crate::rule_actions::EffectOption::HuntReceivedAnimals { amount },
    };
    assert!(game.apply("over-claim", hunt(3)).is_err());
    apply(&mut game, hunt(2));
    until(&mut game, |game| {
        game.state.players[0].inventory.get(&Good::Food) == Some(&4)
    });
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Sheep, 1), (Good::Cattle, 1), (Good::Food, 4)])
    );
    assert!(game.state.lifecycle_trace.iter().any(|entry| entry.boundary.is_none()
        && matches!(&entry.result, Some(rounds::LifecycleResult::AbilityConversion { source, input, .. })
            if source.card() == CardId::Hunter && source.trigger_event_id == timing.operation.event_id
                && *input == goods(&[(Good::Sheep, 2)]))));
}

#[test]
fn o_exchange_two_occupation_printed_contracts() {
    for (raw, players) in [(105001, 3), (105002, 4)] {
        let d = cards::card(id(raw)).expect("Ö occupation executes");
        assert_eq!(d.kind, cards::CardKind::Occupation);
        assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(d.prerequisite, cards::Prerequisite::None);
        assert_eq!(d.printed_points, 0);
        assert_eq!(cards::metadata(id(raw)).min_players, Some(players));
    }
}
#[test]
fn o_exchange_artist_after_theater_converts_only_one_animal_without_pan() {
    let artist = id(105002);
    let mut game = fixture(artist);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![farm::CellId::new(2, 0).unwrap()],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory =
        goods(&[(Good::Sheep, 1), (Good::Boar, 1), (Good::Cattle, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == artist))
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing.choices.iter().find(|c| matches!(&c.effect, TimingEffect::Convert { input, .. } if input == &goods(&[(Good::Cattle, 1)]))).unwrap();
    assert_eq!(
        timing
            .choices
            .iter()
            .filter(|c| c.source_card == artist)
            .count(),
        3
    );
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
    assert_eq!(game.state.lifecycle_trace.iter().filter(|e| e.boundary.is_none() && matches!(&e.result, Some(LifecycleResult::AbilityConversion {source, ..}) if source.card() == artist)).count(), 1);
}
#[test]
fn o_exchange_backer_actual_card_receipt_two_same_species_price_and_housing() {
    let backer = id(105001);
    for (animal, food) in [(Good::Sheep, 2), (Good::Boar, 3), (Good::Cattle, 4)] {
        let mut game = fixture(backer);
        game.state.players[0].inventory = goods(&[(Good::Food, food)]);
        game.state.players[1].inventory.clear();
        received(&mut game, 1, goods(&[(animal, 2)]));
        until(&mut game, |g| {
            g.timing_observation()
                .is_some_and(|t| t.choices.iter().any(|c| c.source_card == backer))
        });
        assert_eq!(game.state.players[1].inventory.get(&animal), Some(&2));
        let key = game.timing_observation().unwrap().choices[0].key;
        let command = Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyReceivedAnimal { animal },
        };
        let before = game.clone();
        let accepted = game.apply("o-buy", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply("o-buy", command).unwrap(), accepted);
        assert!(game == once);
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        until(&mut game, |g| g.state.lifecycle.is_empty());
        until(&mut saved, |g| g.state.lifecycle.is_empty());
        assert!(game == saved);
        assert_eq!(game.state.players[0].inventory, goods(&[(animal, 1)]));
        assert_eq!(
            game.state.players[1].inventory,
            goods(&[(animal, 1), (Good::Food, food)])
        );
        assert!(!game.state.players[0].housing_pending && !game.state.players[1].housing_pending);
        assert!(game.state.lifecycle_trace.iter().any(|e| e.boundary.is_none() && matches!(&e.result, Some(LifecycleResult::AbilityReceipt { source, from: GoodsSource::PlayerStock {player: 1}, goods: actual, ..}) if source.card() == backer && actual == &goods(&[(animal,1)]))));
        assert!(before.state.players[0].inventory.contains_key(&Good::Food));
    }
}
#[test]
fn o_exchange_backer_does_not_join_single_species_receipts_or_buy_two_mixed_animals() {
    let backer = id(105001);
    let mut game = fixture(backer);
    received(&mut game, 1, goods(&[(Good::Sheep, 1), (Good::Boar, 1)]));
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .all(|e| e.operation.target != "goods-transfer")
    );
    received(&mut game, 1, goods(&[(Good::Sheep, 1)]));
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
}

#[test]
fn o_exchange_backer_one_purchase_per_actual_mixed_bundle_and_capacity_release() {
    let backer = id(105001);
    let mut game = fixture(backer);
    game.state.players[0].inventory = goods(&[(Good::Food, 10)]);
    game.state.players[1].inventory.clear();
    received(&mut game, 1, goods(&[(Good::Sheep, 2), (Good::Boar, 2)]));
    until(&mut game, |g| g.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices.len(), 1);
    assert!(
        matches!(&timing.choices[0].effect, TimingEffect::BuyReceivedAnimal { seller: 1, animals } if animals == &vec![Good::Sheep, Good::Boar])
    );
    let before = game.clone();
    assert!(
        game.apply(
            "wrong-kind",
            Command::ChooseEffectOption {
                player: 0,
                key: timing.choices[0].key,
                option: EffectOption::BuyReceivedAnimal { animal: Good::Wood }
            }
        )
        .is_err()
    );
    assert!(game == before);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: timing.choices[0].key,
            option: EffectOption::BuyReceivedAnimal {
                animal: Good::Sheep,
            },
        },
    );
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Food, 8), (Good::Sheep, 1)])
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.boundary.is_none()
                && matches!(
                    e.result,
                    Some(LifecycleResult::AnimalReceiptPurchase { .. })
                ))
            .count(),
        1
    );
    assert!(game.state.lifecycle_trace.iter().any(|e| matches!(&e.result, Some(LifecycleResult::Housing {released, ..}) if !released.is_empty())));
}

#[test]
fn o_exchange_normal_e_o_hand_backer_save_retry_undo_public_record() {
    let backer = id(105001);
    let decks = vec![cards::Deck::E, cards::Deck::O];
    let seed = (0..300)
        .find(|&seed| {
            shuffled_round_order(seed)[0] == "sheep"
                && setup::deal_cards_from_pool(seed, &decks, None)
                    .unwrap()
                    .hands[0]
                    .contains(&backer)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: backer,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    for _ in 0..220 {
        if game.state.round == 2
            && game.state.current_player == Some(1)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        let commands = game.legal_actions();
        let command = commands.iter().find(|c| matches!(c, Command::Place {space, ..} if space != "sheep" && space != "occupation" && space != "starting_player" && space != "p5_build_room_or_traveling_players" && space != "plow" && space != "fences" && space != "build_rooms_stables")).cloned().or_else(|| game.recommend()).unwrap();
        apply(&mut game, command);
    }
    assert_eq!(game.state.round, 2);
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "sheep".into(),
        },
    );
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == backer))
    });
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 1 });
    assert!(undone.state == before);
    let key = game.timing_observation().unwrap().choices[0].key;
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::BuyReceivedAnimal {
            animal: Good::Sheep,
        },
    };
    let receipt = game.apply("o-back-normal", command.clone()).unwrap();
    assert_eq!(
        game.apply("o-back-normal", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(restored.apply("o-back-normal", command).unwrap(), receipt);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == restored);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&1));
    assert!(game.record().replay().unwrap().game().state == game.state);
    let completed = game.clone();
    assert_eq!(
        game.apply("o-opponent-undo", Command::Undo { player: 1 }),
        Err(RuleError::UndoUnavailable)
    );
    assert!(game == completed);
}

#[test]
fn o_exchange_artist_room_branch_does_not_offer_conversion() {
    let artist = id(105002);
    let mut game = fixture(artist);
    game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2), (Good::Cattle, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            player: 0,
            plan: farm::FarmPlan::Build {
                rooms: vec![farm::CellId::new(2, 0).unwrap()],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            decline_hedge_keeper: false,
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
    assert!(game.state.lifecycle_trace.iter().all(|e| !matches!(&e.result, Some(LifecycleResult::AbilityConversion {source, ..}) if source.card() == artist)));
}

#[test]
fn o_exchange_backer_payment_body_rejects_changed_funding_atomically() {
    let backer = id(105001);
    let mut game = fixture(backer);
    received(&mut game, 1, goods(&[(Good::Sheep, 2)]));
    until(&mut game, |g| g.timing_observation().is_some());
    let key = game.timing_observation().unwrap().choices[0].key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyReceivedAnimal {
                animal: Good::Sheep,
            },
        },
    );
    until(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|s| &s.effect),
            Some(LifecycleEffect::PayAnimalReceiptPurchase { .. })
        )
    });
    game.state.players[0].inventory.clear();
    let before = game.clone();
    assert!(game.apply("o-changed-payment", Command::Advance).is_err());
    assert!(game == before);
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&2));
}

#[test]
fn o_exchange_backer_crook_sale_preserves_old_sheep_and_reduces_new_pasture_duty() {
    let backer = id(105001);
    let seed = (0..30)
        .find(|&seed| shuffled_round_order(seed)[0] == "fences")
        .unwrap();
    let mut game = Game::new(seed, 1).unwrap();
    game.state.card_table = CardTable::new([
        vec![backer],
        vec![CardId::ShepherdsCrook],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 2)]);
    game.state.players[1].inventory = goods(&[(Good::Wood, 20), (Good::Sheep, 1)]);
    game.state.players[1].housing = vec![farm::AnimalPlacement {
        pen: farm::AnimalPen::House {},
        animal: farm::Animal::Sheep,
        count: 1,
    }];
    activate(&mut game, 0, backer);
    activate(&mut game, 1, CardId::ShepherdsCrook);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "fences".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let cells = [1, 2, 3, 4].map(|x| farm::CellId::new(x, 1).unwrap());
    let mut counts = BTreeMap::new();
    for cell in cells {
        for edge in cell.edges() {
            *counts.entry(edge).or_insert(0) += 1;
        }
    }
    let edges = counts
        .into_iter()
        .filter_map(|(edge, count)| (count == 1).then_some(edge))
        .collect::<Vec<_>>();
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            player: 1,
            plan: farm::FarmPlan::Fence {
                edges: edges.clone(),
            },
            room_costs: vec![],
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            decline_hedge_keeper: false,
        },
    );
    until(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == backer))
    });
    let key = game.timing_observation().unwrap().choices[0].key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::BuyReceivedAnimal {
                animal: Good::Sheep,
            },
        },
    );
    until(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|s| &s.effect),
            Some(LifecycleEffect::AwaitHousing { player: 1, .. })
        )
    });
    apply(
        &mut game,
        Command::ChooseHousing {
            player: 1,
            plan: livestock::HousingPlan {
                placements: vec![
                    farm::AnimalPlacement {
                        pen: farm::AnimalPen::House {},
                        animal: farm::Animal::Sheep,
                        count: 1,
                    },
                    farm::AnimalPlacement {
                        pen: farm::AnimalPen::Pasture {
                            anchor: farm::CellId::new(1, 1).unwrap(),
                        },
                        animal: farm::Animal::Sheep,
                        count: 1,
                    },
                ],
                released: Inventory::new(),
            },
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&2));
    assert_eq!(
        game.state.players[1].farm.fences(),
        &edges.into_iter().collect()
    );
    assert_eq!(
        game.state.players[1]
            .housing
            .iter()
            .filter(|p| matches!(p.pen, farm::AnimalPen::Pasture { .. })
                && p.animal == farm::Animal::Sheep)
            .map(|p| p.count)
            .sum::<u32>(),
        1
    );
    assert_eq!(
        game.state.players[1]
            .housing
            .iter()
            .filter(|p| matches!(p.pen, farm::AnimalPen::House {}))
            .map(|p| p.count)
            .sum::<u32>(),
        1
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
}
