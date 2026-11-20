use super::*;
#[test]
fn g_winter_garden_printed_contract() {
    let card = cards::card(CardId::try_from(108118).unwrap()).expect("Winter Garden executes");
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
}
use crop_fields::SowSite;
use farm::{Animal, AnimalPen, AnimalPlacement, Crop, FarmPlan, Planting};
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("winter-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::FinishTiming{..}|Command::FinishAction{..})).cloned().or_else(||actions.iter().find(|c|matches!(c,Command::Place{space,..} if ["clay_pit","fishing","traveling_players","day_laborer","p5_clay_3","forest","grain"].contains(&space.as_str()))).cloned()).or_else(||game.recommend()).expect("winter progresses");
        apply(game, command);
    }
    panic!("winter boundary absent");
}
fn activate(game: &mut Game, card: CardId) {
    let stock = goods(&[
        (Good::Food, 20),
        (Good::Wood, 20),
        (Good::Grain, 20),
        (Good::Stone, 20),
        (Good::Reed, 20),
    ]);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &stock,
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}
fn fixture() -> Game {
    let seed = (0..100)
        .find(|&seed| Game::new(seed, 0).unwrap().round_order[0] == "sow_and_bake")
        .unwrap();
    let mut game = Game::new(seed, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::WinterGarden,
            CardId::Serf,
            CardId::HouseGoat,
            CardId::Almanac,
            CardId::Sheepdog,
            CardId::Smallholder,
            CardId::Scarecrow,
            CardId::FishFarm,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, CardId::WinterGarden);
    game
}
fn sow(game: &mut Game, crop: Crop) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    let plan = FarmPlan::Sow {
        plantings: vec![Planting {
            site: SowSite::Card {
                card: CardId::WinterGarden,
                slot: 0,
            },
            crop,
        }],
    };
    let command = Command::ChooseFarm {
        player: 0,
        plan,
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(game, |g| g.legal_actions().contains(&command));
    apply(game, command);
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn g_winter_garden_sows_both_food_crops_but_never_counts_as_a_field() {
    for crop in [Crop::Grain, Crop::Vegetable] {
        let mut game = fixture();
        game.state.players[0].inventory = goods(&[(crop.good(), 1)]);
        sow(&mut game, crop);
        assert_eq!(
            game.state.players[0].card_crops.goods(),
            goods(&[(crop.good(), crop.initial_count())])
        );
        assert!(game.state.players[0].inventory.is_empty());
        assert_eq!(game.harvest_sources(0).len(), 1);
        let facts = game.card_farm_facts(0);
        assert_eq!(
            (
                facts.fields,
                facts.grain_fields,
                facts.grain_plantings,
                facts.vegetable_fields,
                facts.card_vegetable_fields,
                facts.empty_crop_fields
            ),
            (0, 0, 0, 0, 0, 0)
        );
        assert_eq!(
            crop_fields::card_crop_field_capacity([CardId::WinterGarden], None),
            0
        );
        assert_eq!(game.fish_farm_crop_sites(0).len(), 1);
        assert_eq!(game.calculate_outcome().scores[0].farm.fields, -1);
        assert!(
            game.legal_sow_plans(0, &goods(&[(crop.good(), 1)]), None)
                .is_empty()
        );
    }
}
#[test]
fn g_winter_garden_house_goat_or_real_house_animal_discards_after_seed_spend_and_serf_still_receives_grain()
 {
    for goat in [false, true] {
        let mut game = fixture();
        activate(&mut game, CardId::Serf);
        if goat {
            activate(&mut game, CardId::HouseGoat);
        } else {
            game.state.players[0].housing = vec![AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1,
            }];
            game.state.players[0].inventory.insert(Good::Sheep, 1);
        }
        game.state.players[0].inventory.insert(Good::Grain, 1);
        sow(&mut game, Crop::Grain);
        assert!(game.state.players[0].card_crops.goods().is_empty());
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            1
        );
        assert!(game.state.lifecycle_trace.iter().any(|e|matches!(&e.result,Some(LifecycleResult::AbilityReceipt{source,goods,..}) if source.card()==CardId::Serf && *goods==super::goods(&[(Good::Grain,1)]))));
        let discard = game
            .state
            .lifecycle_trace
            .iter()
            .find(|e| {
                e.boundary.is_none()
                    && matches!(e.result, Some(LifecycleResult::WinterRoomDiscard { .. }))
            })
            .unwrap();
        assert_eq!(discard.operation.target, "crop-discard");
        assert!(
            matches!(&discard.result,Some(LifecycleResult::WinterRoomDiscard{goods,to:GoodsSource::GeneralStock,..}) if *goods==super::goods(&[(Good::Grain,3)]))
        );
    }
}
#[test]
fn g_winter_garden_housing_commits_real_discard_and_sheepdog_does_not_count_as_house_animal() {
    let mut game = fixture();
    activate(&mut game, CardId::Serf);
    activate(&mut game, CardId::Sheepdog);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::WinterGarden)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, Crop::Vegetable, 0)
        .unwrap();
    game.queue_winter_room_discard(0, source.activation_event_id(), None)
        .unwrap();
    assert!(game.state.lifecycle.is_empty());
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    game.open_housing(
        0,
        OperationRef {
            target: "animal-receive".into(),
            event_id: source.activation_event_id(),
            parent_event_id: None,
        },
        0,
        None,
    );
    apply(
        &mut game,
        Command::ChooseHousing {
            player: 0,
            plan: livestock::HousingPlan {
                placements: vec![AnimalPlacement {
                    pen: AnimalPen::FarmCell {
                        cell: farm::CellId::new(2, 0).unwrap(),
                    },
                    animal: Animal::Sheep,
                    count: 1,
                }],
                released: Inventory::new(),
            },
        },
    );
    drive(&mut game, |g| {
        g.state.lifecycle.is_empty() && g.housing_observation().is_none()
    });
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Vegetable, 2)])
    );
    game.open_housing(
        0,
        OperationRef {
            target: "animal-receive".into(),
            event_id: source.activation_event_id(),
            parent_event_id: None,
        },
        0,
        None,
    );
    let command = Command::ChooseHousing {
        player: 0,
        plan: livestock::HousingPlan {
            placements: vec![AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Sheep,
                count: 1,
            }],
            released: Inventory::new(),
        },
    };
    let public = game.record_decision(&command).unwrap().unwrap();
    assert_eq!(public.resolve(&game).unwrap(), command);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let result = game.apply("winter-house", command.clone()).unwrap();
    assert_eq!(game.apply("winter-house", command.clone()).unwrap(), result);
    assert_eq!(saved.apply("winter-house", command).unwrap(), result);
    drive(&mut game, |g| g.state.lifecycle.is_empty());
    drive(&mut saved, |g| g.state.lifecycle.is_empty());
    assert!(game == saved);
    assert!(game.state.players[0].card_crops.goods().is_empty());
}
#[test]
fn g_winter_garden_extra_round_harvest_is_actual_crop_only_and_wrong_round_has_no_choice() {
    for round in [5, 6, 8, 10, 12] {
        let mut game = fixture();
        let source = game
            .state
            .card_table
            .rule_source(0, CardId::WinterGarden)
            .unwrap();
        game.state.players[0]
            .card_crops
            .sow(source, 0, Crop::Grain, 0)
            .unwrap();
        game.state.round = round;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        for p in &mut game.state.players {
            p.workers.fill(Some("forest".into()));
        }
        let baseline = game.state.lifecycle_trace.len();
        drive(&mut game, |g| {
            g.timing_observation().is_some_and(|t| {
                t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::WinterGarden)
            }) || g.state.round > round
        });
        if round == 5 {
            assert_eq!(game.state.players[0].card_crops.goods()[&Good::Grain], 3);
            continue;
        }
        let choice = game
            .timing_observation()
            .unwrap()
            .choices
            .into_iter()
            .find(|c| c.source_card == CardId::WinterGarden)
            .unwrap();
        assert_eq!(choice.effect, TimingEffect::HarvestWinterRoom);
        let received = game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0);
        let command = Command::ChooseEffect {
            player: 0,
            key: choice.key,
        };
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let response = game.apply("winter-extra-harvest", command.clone()).unwrap();
        assert_eq!(
            game.apply("winter-extra-harvest", command.clone()).unwrap(),
            response
        );
        assert_eq!(
            saved.apply("winter-extra-harvest", command).unwrap(),
            response
        );
        assert!(game == saved);
        drive(&mut game, |g| {
            g.state.players[0]
                .inventory
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0)
                > received
        });
        assert_eq!(game.state.players[0].card_crops.goods()[&Good::Grain], 2);
        let trace = &game.state.lifecycle_trace[baseline..];
        assert!(trace.iter().any(|e| matches!(
            e.result,
            Some(LifecycleResult::CropHarvest { .. })
        ) && e.boundary.is_none()));
        assert!(!trace.iter().any(|e| {
            ["harvest-field", "harvest-feeding", "harvest-breeding"]
                .contains(&e.operation.target.as_str())
        }));
    }
}
#[test]
fn g_winter_garden_house_goat_acquisition_discards_existing_room_crop() {
    let mut game = fixture();
    activate(&mut game, CardId::Serf);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::WinterGarden)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, Crop::Vegetable, 0)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card: CardId::HouseGoat,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |g| g.legal_actions().contains(&choose));
    apply(&mut game, choose);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].card_crops.goods().is_empty());
    let goat = game
        .state
        .card_table
        .rule_source(0, CardId::HouseGoat)
        .unwrap();
    assert!(game.state.lifecycle_trace.iter().any(|e|e.boundary.is_none()&&e.operation.parent_event_id==Some(goat.activation_event_id())&&matches!(&e.result,Some(LifecycleResult::WinterRoomDiscard{goods,..}) if *goods==super::goods(&[(Good::Vegetable,2)]))));
}
#[test]
fn g_winter_garden_normal_eg_hand_actual_play_and_sow_save_retry_undo_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..10000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::WinterGarden)
                && Game::with_decks(seed, 0, decks.clone())
                    .unwrap()
                    .round_order[0]
                    == "sow_and_bake"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card: CardId::WinterGarden,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |g| g.legal_actions().contains(&choose));
    apply(&mut game, choose);
    drive(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.round == 2
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let checkpoint = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    let command = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Sow {
            plantings: vec![Planting {
                site: SowSite::Card {
                    card: CardId::WinterGarden,
                    slot: 0,
                },
                crop: Crop::Grain,
            }],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| g.legal_actions().contains(&command));
    let public = game.record_decision(&command).unwrap().unwrap();
    let encoded = serde_json::to_string(&public).unwrap();
    assert_eq!(
        serde_json::from_str::<record::RecordDecision>(&encoded)
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let result = game.apply("normal-winter-sow", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-winter-sow", command.clone()).unwrap(),
        result
    );
    assert_eq!(saved.apply("normal-winter-sow", command).unwrap(), result);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == saved);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].card_crops.goods()[&Good::Grain], 3);
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert!(undo.state == checkpoint);
    assert!(game.record().replay().unwrap().game().state == game.state);
}

#[test]
fn g_winter_garden_smallholder_counts_the_room_and_scarecrow_requires_a_physical_field() {
    for physical_fields in [1, 2] {
        let mut game = fixture();
        let cells: Vec<_> = (0..physical_fields)
            .map(|i| farm::CellId::new(2 + i, 0).unwrap())
            .collect();
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                cells,
                source: ploughs::PlowSource::Ordinary,
            })
            .unwrap()
            .0;
        activate(&mut game, CardId::Smallholder);
        if physical_fields == 2 {
            activate(&mut game, CardId::Scarecrow);
        }
        let stock = goods(&[(Good::Grain, 2), (Good::Wood, 1)]);
        let plans = game.legal_sow_plans(0, &stock, None);
        let room_planting = Planting {
            site: SowSite::Card {
                card: CardId::WinterGarden,
                slot: 0,
            },
            crop: Crop::Grain,
        };
        assert!(plans.iter().any(|plan| matches!(plan, FarmPlan::Sow { plantings } if plantings == &vec![room_planting.clone()])));
        assert_eq!(plans.iter().any(|plan| matches!(plan, FarmPlan::SowWithSmallholder { plantings } if plantings == &vec![room_planting.clone()])), physical_fields == 1);
        if physical_fields == 2 {
            assert!(plans.iter().any(
                |plan| matches!(plan, FarmPlan::SowWithSmallholder { plantings }
                if plantings.len() == 1 && matches!(plantings[0].site, SowSite::FarmCell { .. }))
            ));
            let source = game
                .state
                .card_table
                .rule_source(0, CardId::WinterGarden)
                .unwrap();
            game.state.players[0]
                .card_crops
                .sow(source, 0, Crop::Vegetable, 0)
                .unwrap();
            assert!(
                game.legal_sow_plans(0, &stock, None)
                    .iter()
                    .all(|plan| !matches!(plan, FarmPlan::SowWithSmallholder { .. }))
            );
            assert!(
                plans
                    .iter()
                    .any(|plan| matches!(plan, FarmPlan::SowWithScarecrow { .. }))
            );
            assert!(plans.iter().all(|plan| !matches!(plan, FarmPlan::SowWithScarecrow { plantings, .. } if plantings == &vec![room_planting.clone()])));
        }
    }
}

#[test]
fn g_winter_garden_normal_and_almanac_field_phases_harvest_its_crop() {
    for partial in [false, true] {
        let mut game = fixture();
        let source = game
            .state
            .card_table
            .rule_source(0, CardId::WinterGarden)
            .unwrap();
        game.state.players[0]
            .card_crops
            .sow(source, 0, Crop::Grain, 0)
            .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Stone, 1)]);
        if partial {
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
                card: CardId::Almanac,
                cost: CostChoice::Resources,
            };
            drive(&mut game, |game| game.legal_actions().contains(&play));
            apply(&mut game, play);
            drive(&mut game, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
        } else {
            game.state.round = 4;
            game.state.phase = Phase::WorkPhaseComplete;
            game.state.current_player = None;
            for player in &mut game.state.players {
                player.workers.fill(Some("forest".into()));
            }
            drive(&mut game, |game| game.feeding_observation().is_some());
        }
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Grain),
            Some(&1),
            "partial={partial}"
        );
        assert_eq!(
            game.state.players[0].card_crops.goods(),
            goods(&[(Good::Grain, 2)]),
            "partial={partial}"
        );
    }
}

#[test]
fn g_winter_garden_fish_farm_withdraws_from_the_room_and_a_physical_field() {
    let mut game = fixture();
    activate(&mut game, CardId::Smallholder);
    let cell = farm::CellId::new(2, 0).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            cells: vec![cell],
            source: ploughs::PlowSource::Ordinary,
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell.into(),
                crop: Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::WinterGarden)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, Crop::Grain, 0)
        .unwrap();
    activate(&mut game, CardId::FishFarm);
    game.state.players[0].inventory.clear();
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "fishing".into(),
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::FishFarm)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FishFarm)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let mut room_seen = false;
    for _ in 0..2 {
        drive(&mut game, |game| {
            game.crop_withdrawal_observation().is_some()
        });
        let observation = game.crop_withdrawal_observation().unwrap();
        let source = observation.stacks[0].source;
        room_seen |= matches!(
            source,
            crop_fields::CropStackRef::Card {
                card: CardId::WinterGarden,
                ..
            }
        );
        apply(
            &mut game,
            Command::ChooseCropWithdrawal {
                player: 0,
                source_card: CardId::FishFarm,
                source: Some(source),
                amount: 1,
            },
        );
    }
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(room_seen);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&2));
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Grain, 2)])
    );
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 2)])
    );
}
