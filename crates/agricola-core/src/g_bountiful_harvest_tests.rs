use super::*;
#[test]
fn g_bountiful_harvest_printed_contract() {
    let card = cards::card(CardId::try_from(108067).unwrap()).expect("Bountiful Harvest executes");
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(
        card.prerequisite,
        cards::Prerequisite::Occupations { minimum: 2 }
    );
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.play_disposition, cards::PlayDisposition::Keep);
}
use farm::{CellId, Crop, Farm, FarmPlan, Planting};
fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("bounty-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..260 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::FinishTiming{..}|Command::FinishAction{..}|Command::FinishBake{..})).cloned()
            .or_else(||actions.iter().find(|c|matches!(c,Command::Place{space,..} if ["forest","clay_pit","reed_bank","fishing","traveling_players","day_laborer","p5_wood_4","p5_clay_3","p5_animals","p5_build_room_or_traveling_players"].contains(&space.as_str()))).cloned()).or_else(||game.recommend()).expect("Bounty progresses");
        apply(game, command);
    }
    panic!("Bounty boundary absent");
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            owner,
            card,
            &goods(&[
                (Good::Food, 100),
                (Good::Wood, 100),
                (Good::Clay, 100),
                (Good::Reed, 100),
                (Good::Stone, 100),
            ]),
            CostChoice::Resources,
            game.card_play_conditions(owner, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(owner);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}
fn fixture(fields: u8, animals: u32) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Academic,
            CardId::BountifulHarvest,
            CardId::Almanac,
            CardId::AnimalYard,
            CardId::HarvestHelper,
            CardId::EarlyRiser,
            CardId::HarvestFeast,
            CardId::BakingField,
            CardId::Pilgrim,
        ],
        vec![CardId::Auctioneer],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [
        CardId::Academic,
        CardId::AnimalYard,
        CardId::BountifulHarvest,
    ] {
        activate(&mut game, 0, card);
    }
    let cells = (2..2 + fields).map(cell).collect::<Vec<_>>();
    if fields > 0 {
        game.state.players[0].farm = Farm::new()
            .plan(FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: cells.clone(),
            })
            .unwrap()
            .0
            .plan(FarmPlan::Sow {
                plantings: cells
                    .iter()
                    .map(|&cell| Planting {
                        site: cell.into(),
                        crop: if cell == crate::g_bountiful_harvest_tests::cell(2) {
                            Crop::Grain
                        } else {
                            Crop::Vegetable
                        },
                    })
                    .collect(),
            })
            .unwrap()
            .0;
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Stone, 1)]);
    if animals > 0 {
        game.state.players[0].inventory.insert(Good::Sheep, animals);
        game.state.players[0].housing = livestock::recommend_housing(
            &game.effective_animal_capacities(0),
            &game.state.players[0].inventory,
        )
        .unwrap()
        .placements;
    }
    game
}
fn start_card(game: &mut Game, card: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |g| g.legal_actions().contains(&choose));
    apply(game, choose);
}
fn start_almanac(game: &mut Game) {
    start_card(game, CardId::Almanac);
}
fn settle(game: &mut Game) {
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_bountiful_harvest_almanac_requires_two_actual_crops_and_birth_in_same_scope() {
    for (fields, animals, expected) in [(2, 2, 1), (1, 2, 0), (2, 1, 0), (0, 2, 0)] {
        let mut game = fixture(fields, animals);
        start_almanac(&mut game);
        settle(&mut game);
        let source = game
            .stored_good_source(0, CardId::BountifulHarvest)
            .unwrap();
        assert_eq!(
            game.stored_good_remaining(source, Good::Food),
            expected,
            "{fields} crops / {animals} sheep"
        );
        assert_eq!(game.personal_supply_card_food(0), expected);
        assert_eq!(game.bountiful_harvest_points(0), expected as i32);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
        if expected == 1 {
            let deposits = game
                .state
                .lifecycle_trace
                .iter()
                .filter(|e| {
                    e.boundary.is_none()
                        && matches!(
                            e.result,
                            Some(LifecycleResult::StoredGoodChange {
                                change: stored_goods::StoredGoodChange::HarvestDeposit { .. },
                                ..
                            })
                        )
                })
                .collect::<Vec<_>>();
            assert_eq!(deposits.len(), 1);
            let Some(LifecycleResult::StoredGoodChange {
                change:
                    stored_goods::StoredGoodChange::HarvestDeposit {
                        harvest: bountiful_harvest::HarvestScope::Almanac { source: play },
                        ..
                    },
                ..
            }) = deposits[0].result
            else {
                panic!("actual Almanac source")
            };
            assert_eq!(play.card, CardId::Almanac);
            assert!(
                game.state
                    .card_table
                    .successful_plays()
                    .any(|actual| actual == play)
            );
        }
    }
}
#[test]
fn g_bountiful_harvest_early_breeding_then_field_awards_once_per_scope() {
    for almanac in [true, false] {
        let mut game = fixture(2, 2);
        activate(&mut game, 0, CardId::EarlyRiser);
        game.state.players[0].inventory.insert(Good::Food, 10);
        if almanac {
            start_almanac(&mut game);
        } else {
            game.state.round = 4;
            game.state.phase = Phase::WorkPhaseComplete;
            game.state.current_player = None;
            for player in &mut game.state.players {
                player.workers.fill(Some("forest".into()));
            }
        }
        drive(&mut game, |g| {
            g.breeding_observation().is_some_and(|b| b.player == 0)
        });
        assert!(
            !game
                .state
                .lifecycle_trace
                .iter()
                .any(|event| event.actor == Some(0)
                    && event.operation.target == "harvest-field"
                    && event.boundary == Some(Boundary::Start))
        );
        apply(
            &mut game,
            Command::ChooseEarlyBreeding {
                player: 0,
                offspring: goods(&[(Good::Sheep, 1)]),
            },
        );
        drive(&mut game, |g| g.personal_supply_card_food(0) == 1);
        if almanac {
            settle(&mut game);
        } else {
            drive(&mut game, |g| g.state.round == 5);
        }
        let trace = &game.state.lifecycle_trace;
        let birth = trace
            .iter()
            .position(|event| {
                event.actor == Some(0)
                    && event.boundary.is_none()
                    && matches!(
                        &event.result,
                        Some(LifecycleResult::Breeding { offspring: 1, .. })
                    )
            })
            .unwrap();
        let field = trace
            .iter()
            .position(|event| {
                (!almanac || event.actor == Some(0))
                    && event.operation.target == "harvest-field"
                    && event.boundary == Some(Boundary::Start)
            })
            .unwrap();
        assert!(birth < field);
        assert_eq!(
            trace
                .iter()
                .filter(|event| event.boundary.is_none()
                    && matches!(&event.result, Some(LifecycleResult::StoredGoodChange {
                source, change: stored_goods::StoredGoodChange::HarvestDeposit { .. }, ..
            }) if source.owner == 0 && source.card == CardId::BountifulHarvest))
                .count(),
            1
        );
        assert_eq!(game.personal_supply_card_food(0), 1);
        assert_eq!(game.bountiful_harvest_points(0), 1);
    }
}

#[test]
fn g_bountiful_harvest_crop_transfer_is_not_a_harvest_and_does_not_help_a_later_scope() {
    let mut game = fixture(2, 2);
    activate(&mut game, 0, CardId::HarvestHelper);
    start_card(&mut game, CardId::HarvestFeast);
    drive(&mut game, |g| g.crop_withdrawal_observation().is_some());
    for index in 0..2 {
        let choice = game.crop_withdrawal_observation().unwrap();
        let source = choice.stacks[0].source;
        let amount = if game.crop_good(0, source).unwrap() == Good::Grain {
            3
        } else {
            0
        };
        apply(
            &mut game,
            Command::ChooseCropWithdrawal {
                player: 0,
                source_card: CardId::HarvestFeast,
                source: (amount > 0).then_some(source),
                amount,
            },
        );
        if index == 0 {
            drive(&mut game, |g| g.crop_withdrawal_observation().is_some());
        }
    }
    settle(&mut game);
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result, Some(LifecycleResult::CropHarvest { .. })))
    );
    assert_eq!(game.personal_supply_card_food(0), 0);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    drive(&mut game, |g| g.state.round == 5);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.actor == Some(0)
                && event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::Breeding { offspring: 1, .. })
                ))
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.actor == Some(0)
                && event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::CropHarvest { .. })))
            .count(),
        1
    );
    assert_eq!(game.personal_supply_card_food(0), 0);
}

#[test]
fn g_bountiful_harvest_counts_baking_field_grain_even_when_immediately_baked() {
    let mut game = fixture(1, 2);
    activate(&mut game, 0, CardId::ClayOven);
    activate(&mut game, 0, CardId::BakingField);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::BakingField)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, Crop::Grain, 0)
        .unwrap();
    start_almanac(&mut game);
    drive(&mut game, |g| g.baking_observation().is_some());
    apply(
        &mut game,
        Command::ConvertCard {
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
    settle(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&5));
    assert_eq!(game.personal_supply_card_food(0), 1);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.actor == Some(0)
                && event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::CropHarvest { .. })))
            .count(),
        2
    );
}

#[test]
fn g_bountiful_harvest_stored_food_blocks_pilgrim_food_but_not_building_reward() {
    let mut game = fixture(2, 2);
    activate(&mut game, 0, CardId::Pilgrim);
    start_almanac(&mut game);
    settle(&mut game);
    assert_eq!(game.personal_supply_card_food(0), 1);
    game.state.players[0].inventory.remove(&Good::Wood);
    game.state.players[0].inventory.remove(&Good::Stone);
    game.state.phase = Phase::RoundStart;
    game.state.round = 2;
    game.state.current_player = None;
    let round = game.operation("round", None).unwrap();
    game.state.round_context.round_id = round.event_id;
    game.state.lifecycle = std::collections::VecDeque::from([LifecycleStep::new(
        Phase::RoundStart,
        2,
        &round,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    )]);
    game.refresh_lifecycle_state();
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Pilgrim)
        })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Pilgrim)
        .unwrap();
    let TimingEffect::ChooseReceive { options } = &choice.effect else {
        panic!("Pilgrim reward required")
    };
    assert_eq!(options.len(), 4);
    assert!(options.iter().all(|goods| !goods.contains_key(&Good::Food)));
    assert!(options.contains(&goods(&[(Good::Wood, 1)])));
}

#[test]
fn g_bountiful_harvest_secret_auction_funds_only_winning_bid_and_keeps_bids_private() {
    let mut game = fixture(2, 2);
    activate(&mut game, 1, CardId::Auctioneer);
    start_almanac(&mut game);
    settle(&mut game);
    let source = game
        .stored_good_source(0, CardId::BountifulHarvest)
        .unwrap();
    assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
    for player in &mut game.state.players {
        player.inventory.remove(&Good::Food);
    }
    game.state.players[0].inventory.insert(Good::Food, 2);
    game.state.players[2].inventory.insert(Good::Food, 2);
    game.state.round = 7;
    game.state.phase = Phase::RoundStart;
    game.state.current_player = None;
    let operation = game.operation("round", None).unwrap();
    game.state.round_context.round_id = operation.event_id;
    let event = LifecycleStep::new(
        Phase::RoundStart,
        7,
        &operation,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    )
    .event;
    game.enter_timing(rule_actions::TimingContext::from_lifecycle(&event).unwrap())
        .unwrap();
    for _ in 0..150 {
        if game.active_auction().is_some() {
            break;
        }
        let command = game.recommend().expect("auction continuation");
        apply(&mut game, command);
    }
    let auction = game.observe(0).unwrap().auction.unwrap();
    assert_eq!(auction.maximum_bid, 3);
    let reference = auction.auction;
    assert!(game.legal_actions().contains(&Command::BidAuction {
        player: 0,
        auction: reference,
        food: 3
    }));
    let mut loser = game.clone();
    let command = Command::BidAuction {
        player: 0,
        auction: reference,
        food: 3,
    };
    let accepted = game.apply("bounty-secret-bid", command.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.apply("bounty-secret-bid", command).unwrap(),
        accepted
    );
    apply(
        &mut loser,
        Command::BidAuction {
            player: 0,
            auction: reference,
            food: 1,
        },
    );
    assert_eq!(game.observe(2).unwrap(), loser.observe(2).unwrap());
    assert_eq!(
        game.observe_state_only(2).unwrap(),
        loser.observe_state_only(2).unwrap()
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
    assert!(
        game.record()
            .commands
            .iter()
            .all(|d| !matches!(d.command, RecordDecision::BidAuction { .. }))
    );
    for player in 1..PLAYER_COUNT {
        let command = Command::BidAuction {
            player,
            auction: reference,
            food: if player == 2 { 2 } else { 0 },
        };
        let public = game.record_decision(&command).unwrap().unwrap();
        assert_eq!(public.resolve(&game).unwrap(), command);
        for state in [&mut game, &mut restored, &mut loser] {
            apply(state, command.clone());
        }
    }
    assert_eq!(game.stored_good_remaining(source, Good::Food), 1);
    for state in [&mut game, &mut restored, &mut loser] {
        settle(state);
    }
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.stored_good_remaining(source, Good::Food), 0);
    assert_eq!(game.bountiful_harvest_points(0), 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), Some(&2));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&3));
    assert_eq!(loser.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(loser.stored_good_remaining(source, Good::Food), 1);
    assert_eq!(loser.bountiful_harvest_points(0), 1);
    assert_eq!(
        loser.state.players[2]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(loser.state.players[2].inventory.get(&Good::Reed), Some(&2));
    assert_eq!(loser.state.players[1].inventory.get(&Good::Food), Some(&2));
    assert_eq!(
        game.record()
            .commands
            .iter()
            .filter(|d| matches!(d.command, RecordDecision::BidAuction { .. }))
            .count(),
        PLAYER_COUNT
    );
}

#[test]
fn g_bountiful_harvest_actual_food_withdrawal_debits_scored_store_save_retry_undo_and_public_decision_roundtrip()
 {
    let mut game = fixture(2, 2);
    start_almanac(&mut game);
    settle(&mut game);
    drive(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let source = game
        .stored_good_source(0, CardId::BountifulHarvest)
        .unwrap();
    let command = Command::UseStoredGood {
        player: 0,
        source,
        action: stored_goods::StoredGoodAction::Withdraw { amount: 1 },
    };
    assert!(game.legal_actions().contains(&command));
    let public = game.record_decision(&command).unwrap();
    let encoded = serde_json::to_string(&public).unwrap();
    assert_eq!(
        serde_json::from_str::<RecordDecision>(&encoded)
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    let bad = game.clone();
    assert!(
        game.apply(
            "withdraw-too-much",
            Command::UseStoredGood {
                player: 0,
                source,
                action: stored_goods::StoredGoodAction::Withdraw { amount: 2 }
            }
        )
        .is_err()
    );
    assert_eq!(game, bad);
    let before = game.state.clone();
    let response = game.apply("withdraw-bounty", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("withdraw-bounty", command.clone()).unwrap(),
        response
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(
        restored.apply("withdraw-bounty", command).unwrap(),
        response
    );
    settle(&mut game);
    settle(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.personal_supply_card_food(0), 0);
    assert_eq!(game.bountiful_harvest_points(0), 0);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    assert_eq!(game.stored_card_resource_points(0), 0);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| e.boundary.is_none()
                && matches!(
                    e.result,
                    Some(LifecycleResult::ImmediateCardReceipt {
                        card: CardId::BountifulHarvest,
                        from: GoodsSource::CardStock { .. },
                        ..
                    })
                ))
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.personal_supply_card_food(0), 1);
    assert_eq!(game.stored_card_resource_points(0), 1);
}
#[test]
fn g_bountiful_harvest_early_breeding_then_harvest_helper_foreign_crop_awards_once() {
    let mut game = fixture(1, 2);
    activate(&mut game, 0, CardId::HarvestHelper);
    activate(&mut game, 0, CardId::EarlyRiser);
    game.state.players[0].inventory.insert(Good::Food, 10);
    game.state.players[1].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    drive(&mut game, |g| {
        g.breeding_observation()
            .is_some_and(|breeding| breeding.player == 0)
    });
    apply(
        &mut game,
        Command::ChooseEarlyBreeding {
            player: 0,
            offspring: goods(&[(Good::Sheep, 1)]),
        },
    );
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::HarvestHelper)
        })
    });
    assert_eq!(game.personal_supply_card_food(0), 0);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.target == "harvest-breeding"
                && event.boundary == Some(Boundary::End))
    );
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::End))
    );
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::HarvestHelper)
        .unwrap();
    let TimingEffect::HarvestOtherGrainField { fields } = &choice.effect else {
        panic!("helper fields")
    };
    let (owner, source) = fields[0];
    assert_eq!(owner, 1);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: choice.key,
            option: EffectOption::HarvestOtherGrainField {
                player: owner,
                source,
            },
        },
    );
    drive(&mut game, |g| g.personal_supply_card_food(0) == 1);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.actor == Some(0) && e.boundary.is_none())
            .filter_map(|e| match &e.result {
                Some(LifecycleResult::CropHarvest { goods, .. }) =>
                    Some(goods.values().sum::<u32>()),
                _ => None,
            })
            .sum::<u32>(),
        2
    );
    assert!(game.state.lifecycle_trace.iter().any(|e| e.actor == Some(0)
        && e.boundary.is_none()
        && matches!(
            e.result,
            Some(LifecycleResult::CropHarvest {
                source_player: 1,
                ..
            })
        )));
    let deposit=game.state.lifecycle_trace.iter().find(|e|e.boundary.is_none()&&matches!(e.result,Some(LifecycleResult::StoredGoodChange{source,change:stored_goods::StoredGoodChange::HarvestDeposit{harvest:bountiful_harvest::HarvestScope::Full{..},..},..}) if source.owner==0)).unwrap();
    assert_eq!(deposit.operation.target, "card-stock");
    assert!(matches!(
        deposit.subject,
        Some(rounds::LifecycleSubject::StoredGoodDeposit {
            from: GoodsSource::GeneralStock,
            ..
        })
    ));
    let before = game.clone();
    let effect = match deposit.result {
        Some(LifecycleResult::StoredGoodChange {
            source,
            good,
            amount,
            change,
        }) => Some((source, good, amount, change)),
        _ => None,
    }
    .unwrap();
    assert!(
        game.change_stored_good(effect.0, effect.1, effect.2, effect.3, 0)
            .is_err()
    );
    assert_eq!(game, before);
    drive(&mut game, |g| g.state.round == 5);
    assert_eq!(game.personal_supply_card_food(0), 1);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::StoredGoodChange {
            source, change: stored_goods::StoredGoodChange::HarvestDeposit { .. }, ..
        }) if source.owner == 0 && source.card == CardId::BountifulHarvest))
            .count(),
        1
    );
}
#[test]
fn g_bountiful_harvest_previous_almanac_birth_does_not_qualify_next_full_harvest() {
    let mut game = fixture(2, 2);
    start_almanac(&mut game);
    settle(&mut game);
    assert_eq!(game.personal_supply_card_food(0), 1);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 3);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    drive(&mut game, |g| {
        g.state.lifecycle_trace.iter().any(|e| {
            e.round == 4
                && e.operation.target == "harvest-breeding"
                && e.boundary == Some(Boundary::End)
        })
    });
    let operation = game
        .state
        .lifecycle_trace
        .iter()
        .find(|e| {
            e.round == 4
                && e.operation.target == "harvest-breeding"
                && e.boundary == Some(Boundary::End)
        })
        .unwrap()
        .operation
        .clone();
    let facts = game.bountiful_harvest_facts(0, &operation).unwrap();
    assert_eq!(facts.resources, 2);
    assert_eq!(facts.births, 0);
    assert!(!facts.qualifies());
    assert_eq!(game.personal_supply_card_food(0), 1);
}
