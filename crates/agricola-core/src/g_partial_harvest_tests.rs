use super::*;
use farm::{CellId, Crop, Farm, FarmPlan, Planting};
fn cell(id: u8) -> CellId {
    CellId::try_from(id).unwrap()
}
#[test]
fn g_almanac_executes_printed_cost_and_passing_immediate_effect() {
    let card = CardId::try_from(108061).unwrap();
    let d = cards::card(card).expect("Almanac executes");
    assert_eq!(
        d.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)])
        }
    );
    assert_eq!(d.prerequisite, cards::Prerequisite::None);
    assert_eq!(d.printed_points, 0);
    assert_eq!(
        serde_json::to_value(d.play_disposition).unwrap(),
        "pass_left"
    );
    assert!(!cards::on_play(card, 2).unwrap().is_empty());
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("g-partial-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..260 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| matches!(game.state.lifecycle.front().map(|step| &step.effect), Some(rounds::LifecycleEffect::AwaitPartialHarvestConversion { .. })).then_some(Command::Advance))
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["forest", "clay_pit", "reed_bank", "fishing", "traveling_players", "day_laborer", "p5_wood_4", "p5_clay_3"].contains(&space.as_str()))).cloned())
            .or_else(|| game.recommend()).expect("partial harvest continues");
        apply(game, command);
    }
    panic!("partial harvest boundary did not appear");
}
fn ready(game: &Game) -> bool {
    game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
fn farm() -> Farm {
    Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2), cell(3)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: cell(2).into(),
                    crop: Crop::Grain,
                },
                Planting {
                    site: cell(3).into(),
                    crop: Crop::Vegetable,
                },
            ],
        })
        .unwrap()
        .0
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Almanac,
            CardId::Academic,
            CardId::AnimalYard,
            CardId::Dunghill,
            CardId::Layabout,
        ],
        vec![CardId::WaterMill],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [
        (0, CardId::Academic),
        (0, CardId::AnimalYard),
        (0, CardId::Dunghill),
        (0, CardId::Layabout),
        (1, CardId::WaterMill),
    ] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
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
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].farm = farm()
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(6)],
        })
        .unwrap()
        .0;
    game.state.players[1].farm = farm();
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 1),
        (Good::Stone, 1),
        (Good::Sheep, 2),
        (Good::Cattle, 1),
    ]);
    let best = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap();
    assert!(best.released.is_empty());
    game.state.players[0].housing = best.placements;
    game.state.players[1].inventory.clear();
    game
}
#[test]
fn g_almanac_real_owner_field_and_breeding_phases_allow_card_effects_and_shared_mill() {
    let mut game = fixture();
    let other_farm = game.state.players[1].farm.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Almanac,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-field" && timing.boundary == Boundary::Start
        })
    });
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseEffectOption { option: EffectOption::PlaceCrops { stacks }, .. } if stacks.len() == 1)).expect("Dunghill sees partial field start");
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-field" && timing.boundary == Boundary::End
        })
    });
    let timing = game.timing_observation().unwrap();
    let mill = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WaterMill)
        .expect("opponent mill is usable by harvesting owner");
    assert_eq!(timing.player, 0);
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: mill.key,
        },
    );
    drive(&mut game, |game| {
        game.legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ChooseBreeding { player: 0, .. }))
    });
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseBreeding { player: 0, offspring, .. } if offspring == &goods(&[(Good::Sheep, 1)]))).unwrap_or_else(|| panic!("unexpected breeding: {:?} {:?}", game.breeding_observation(), game.legal_actions()));
    apply(&mut game, command);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[1].farm, other_farm);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Almanac)
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result, Some(LifecycleResult::CropHarvest { source_player: 0, goods: harvested, .. }) if harvested == &goods(&[(Good::Grain, 1)]))));
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.operation.target == "harvest-feeding"
                || matches!(&event.result, Some(LifecycleResult::Feeding { .. })))
    );
    for target in ["harvest-field", "harvest-breeding"] {
        let events: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.operation.target == target && event.boundary.is_some())
            .collect();
        assert_eq!(
            events
                .iter()
                .map(|event| event.boundary.unwrap())
                .collect::<Vec<_>>(),
            vec![
                Boundary::Before,
                Boundary::Start,
                Boundary::During,
                Boundary::End
            ]
        );
        assert!(events.iter().all(|event| event.actor == Some(0)));
        let parent = events[0].operation.parent_event_id.unwrap();
        assert!(
            game.state
                .card_table
                .successful_plays()
                .any(|play| play.card == CardId::Almanac
                    && play.owner == 0
                    && play.event_id == parent)
        );
    }
}

#[test]
fn almanac_conversion_window_is_owner_only_resumable_and_skippable() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Almanac, CardId::BrewingKiln],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [
        (0, CardId::Joinery),
        (0, CardId::BrewingKiln),
        (1, CardId::Pottery),
    ] {
        let prepared = game
            .state
            .card_table
            .plan_play(owner, card, CostChoice::Resources, Some(0), 1)
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Stone, 1), (Good::Grain, 1)]);
    game.state.players[1].inventory = goods(&[(Good::Clay, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Almanac,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |game| {
        matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::AwaitPartialHarvestConversion { player: 0 })
        )
    });
    let observation = game.lifecycle_observation().unwrap();
    assert_eq!(observation.operation.target, "harvest-field");
    assert!(observation.requires_choice);
    let joinery = Command::ConvertCard {
        player: 0,
        card: CardId::Joinery,
        recipe_index: 0,
        units: 1,
    };
    assert!(game.legal_actions().contains(&joinery));
    assert_eq!(game.recommend(), Some(Command::Advance));
    assert!(!game.legal_actions().iter().any(|command| matches!(
        command,
        Command::ConvertCard { player: 1, .. }
            | Command::ConvertCard {
                card: CardId::BrewingKiln,
                ..
            }
    )));
    let before = game.clone();
    assert!(
        game.apply(
            "other-player-conversion",
            Command::ConvertCard {
                player: 1,
                card: CardId::Pottery,
                recipe_index: 0,
                units: 1,
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("almanac-joinery", joinery.clone()).unwrap();
    assert_eq!(
        game.apply("almanac-joinery", joinery.clone()).unwrap(),
        accepted
    );
    assert_eq!(
        restored.apply("almanac-joinery", joinery).unwrap(),
        accepted
    );
    for current in [&mut game, &mut restored] {
        drive(current, |game| {
            matches!(
                game.state.lifecycle.front().map(|step| &step.effect),
                Some(rounds::LifecycleEffect::AwaitPartialHarvestConversion { player: 0 })
            )
        });
        assert_eq!(current.state.players[0].inventory[&Good::Food], 2);
        apply(current, Command::Advance);
        drive(current, |game| {
            matches!(game.state.lifecycle.front(), Some(step)
            if step.event.operation.target == "harvest-breeding"
                && matches!(step.effect, rounds::LifecycleEffect::AwaitPartialHarvestConversion { player: 0 }))
        });
        assert!(current.legal_actions().contains(&Command::Advance));
        apply(current, Command::Advance);
        drive(current, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    assert_eq!(game, restored);
}

#[test]
fn almanac_empty_conversion_window_needs_no_choice() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![CardId::Almanac], vec![], vec![], vec![], vec![]]).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Stone, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Almanac,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |game| {
        matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::AwaitPartialHarvestConversion { player: 0 })
        )
    });
    assert!(!game.lifecycle_observation().unwrap().requires_choice);
    assert_eq!(game.legal_actions(), vec![Command::Advance]);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}

#[test]
fn almanac_harvest_conversions_and_artisan_reset_for_the_next_full_harvest() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Almanac, CardId::Artisan, CardId::GlassBlower],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [
        CardId::Artisan,
        CardId::GlassBlower,
        CardId::Joinery,
        CardId::ClayOven,
    ] {
        let prepared = game
            .state
            .card_table
            .plan_play(0, card, CostChoice::Resources, Some(0), 1)
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].farm = farm();
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Clay, 6), (Good::Stone, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Almanac,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        },
    );
    let joinery = Command::ConvertCard {
        player: 0,
        card: CardId::Joinery,
        recipe_index: 0,
        units: 1,
    };
    let glass = Command::ConvertCard {
        player: 0,
        card: CardId::GlassBlower,
        recipe_index: 0,
        units: 1,
    };
    for (harvest, expected_food) in [("partial", 4), ("full", 11)] {
        drive(&mut game, |game| game.legal_actions().contains(&joinery));
        let operation = game
            .lifecycle_observation()
            .expect("harvest conversion window")
            .operation;
        assert_eq!(
            operation.target,
            if harvest == "partial" {
                "harvest-field"
            } else {
                "harvest-feeding"
            },
            "{harvest}"
        );
        apply(&mut game, joinery.clone());
        drive(&mut game, |game| {
            if harvest == "partial" {
                matches!(game.state.lifecycle.front(), Some(step)
                    if step.event.operation == operation
                        && matches!(step.effect, rounds::LifecycleEffect::AwaitPartialHarvestConversion { player: 0 }))
            } else {
                game.feeding_observation()
                    .is_some_and(|feeding| feeding.player == 0)
            }
        });
        assert!(
            game.legal_actions().contains(&glass),
            "{harvest}: Glass Blower is available"
        );
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            expected_food,
            "{harvest}"
        );
        assert!(
            !game.legal_actions().contains(&joinery),
            "{harvest}: Joinery limit"
        );
        apply(&mut game, glass.clone());
        drive(&mut game, |game| {
            if harvest == "partial" {
                matches!(
                    game.state.lifecycle.front().map(|step| &step.effect),
                    Some(rounds::LifecycleEffect::AwaitPartialHarvestConversion { player: 0 })
                )
            } else {
                game.feeding_observation()
                    .is_some_and(|feeding| feeding.player == 0)
            }
        });
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            expected_food + 3,
            "{harvest}"
        );
        assert!(
            !game.legal_actions().contains(&glass),
            "{harvest}: Glass Blower limit"
        );
        assert!(
            !game.legal_actions().iter().any(|command| matches!(
                command,
                Command::ConvertCard {
                    card: CardId::GlassBlower,
                    ..
                }
            )),
            "{harvest}: alternatives share the same limit"
        );
        if harvest == "partial" {
            drive(&mut game, |game| {
                game.state.pending.is_none() && game.state.lifecycle.is_empty()
            });
            game.state.round = 4;
            game.state.phase = Phase::WorkPhaseComplete;
            game.state.current_player = None;
        }
    }
}

#[test]
fn almanac_cube_cutter_can_pay_with_food_from_its_own_field_harvest() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Almanac, CardId::CubeCutter],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let prepared = game
        .state
        .card_table
        .plan_play(0, CardId::CubeCutter, CostChoice::Resources, Some(0), 1)
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.state.players[0].farm = farm();
    game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Stone, 1)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Almanac,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        },
    );
    let conversion = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    drive(&mut game, |game| {
        game.legal_actions().contains(&conversion)
            && game.timing_observation().is_some_and(|timing| {
                timing.operation.target == "harvest-field" && timing.boundary == Boundary::During
            })
    });
    let timing = game
        .timing_observation()
        .expect("field-phase conversion window");
    assert_eq!(timing.operation.target, "harvest-field");
    assert_eq!(timing.boundary, Boundary::During);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    apply(&mut game, conversion);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::CubeCutter)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::CubeCutter)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |game| {
        crate::earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
            == 1
    });
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
}

#[test]
fn almanac_jack_borrows_before_each_partial_phase_and_expires_at_its_end() {
    use crate::occupation_sources::LeaseExpiry;

    for (target, copied) in [
        ("harvest-field", CardId::GrainFarmer),
        ("harvest-breeding", CardId::Grafter),
    ] {
        let mut game = Game::new(7, 0).unwrap();
        game.state.card_table = CardTable::new([
            vec![CardId::Almanac, CardId::JackOfAllTrades],
            vec![copied],
            vec![],
            vec![],
            vec![],
        ])
        .unwrap();
        for (owner, card) in [(0, CardId::JackOfAllTrades), (1, copied)] {
            let prepared = game
                .state
                .card_table
                .plan_play(owner, card, CostChoice::Resources, Some(0), 1)
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        game.state.players[0].farm = farm();
        game.state.players[0].inventory = goods(&[
            (Good::Wood, 1),
            (Good::Stone, 1),
            (Good::Food, 3),
            (Good::Grain, 2),
        ]);
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        drive(&mut game, |game| {
            game.legal_actions().iter().any(|command| {
                matches!(
                    command,
                    Command::ChooseCard {
                        card: CardId::Almanac,
                        ..
                    }
                )
            })
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::Almanac,
                cost: CostChoice::Resources,
            },
        );
        drive(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing.operation.target == target
                    && timing.boundary == Boundary::Before
                    && timing.player == 0
                    && timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::JackOfAllTrades)
            })
        });
        let timing = game.timing_observation().unwrap();
        let operation = timing.operation.clone();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::JackOfAllTrades)
            .unwrap()
            .key;
        let before = game.state.players[0].inventory[&Good::Food];
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key,
                option: EffectOption::BorrowOccupation {
                    owner: 1,
                    card: copied,
                },
            },
        );
        drive(&mut game, |game| {
            game.state.card_table.occupation_lease().is_some()
        });
        let lease = game.state.card_table.occupation_lease().unwrap();
        assert_eq!(
            lease.expiry,
            LeaseExpiry::HarvestPhaseEnd {
                event_id: operation.event_id
            }
        );
        assert_eq!(game.state.players[0].inventory[&Good::Food], before - 1);
        assert!(
            !game.state.lifecycle_trace.iter().any(
                |event| event.operation == operation && event.boundary == Some(Boundary::Start)
            )
        );
        drive(&mut game, |game| {
            game.state.card_table.occupation_lease().is_none()
        });
        assert!(
            game.state.lifecycle_trace.iter().any(
                |event| event.operation == operation && event.boundary == Some(Boundary::Start)
            )
        );
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|event| event.operation == operation && event.boundary == Some(Boundary::End))
        );
    }
}

#[test]
fn g_almanac_normal_hand_partial_harvest_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..3000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Almanac)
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
            space: "grain_seeds".into(),
        },
    );
    drive(&mut game, ready);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "plow_field".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell(2)],
            },
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
        },
    );
    drive(&mut game, |game| game.state.round == 2 && ready(game));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            player: 0,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell(2).into(),
                    crop: Crop::Grain,
                }],
            },
            room_costs: vec![],
            renovation_cost: None,
            wood_carver: None,
        },
    );
    drive(&mut game, ready);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_reed_stone_wood".into(),
        },
    );
    drive(&mut game, |game| game.state.round == 3 && ready(game));
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Almanac,
                    ..
                }
            )
        })
    });
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Almanac,
        cost: CostChoice::Resources,
    };
    let receipt = game.apply("normal-almanac", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-almanac", command.clone()).unwrap(),
        receipt
    );
    assert_eq!(saved.apply("normal-almanac", command).unwrap(), receipt);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    drive(&mut saved, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&2)
    );
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Almanac)
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}
