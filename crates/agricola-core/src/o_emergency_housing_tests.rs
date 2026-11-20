use super::*;

#[test]
fn o_emergency_housing_printed_definition_executes() {
    let card =
        cards::card(CardId::try_from(105020).unwrap()).expect("classic Emergency Housing executes");
    assert_eq!(card.kind, cards::CardKind::MinorImprovement);
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1), (Good::Reed, 1)])
        }
    );
    assert_eq!(card.printed_points, 0);
    assert_eq!(
        card.prerequisite,
        cards::Prerequisite::BuiltStables { minimum: 1 }
    );
    let inventory = goods(&[(Good::Wood, 1), (Good::Reed, 1)]);
    for built_stables in 0..=1 {
        let quote = cards::quote_play(
            CardId::EmergencyHousing,
            &cards::PlayContext {
                inventory: &inventory,
                owned_cards: &[],
                occupations: 0,
                other_player_occupations: &[],
                farm: cards::FarmFacts {
                    built_stables,
                    ..cards::FarmFacts::default()
                },
                occupation_food_cost: None,
                round: 1,
            },
            cards::CostChoice::Resources,
        );
        if built_stables == 0 {
            assert_eq!(quote, Err(cards::CardError::PrerequisiteNotMet));
        } else {
            assert_eq!(quote.unwrap().pay, inventory);
        }
    }
}

fn cell(index: u8) -> farm::CellId {
    farm::CellId::try_from(index).unwrap()
}
fn stable_farm(fenced: bool) -> farm::Farm {
    let farm = farm::Farm::new()
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell(14)],
        })
        .unwrap()
        .0;
    if fenced {
        farm.plan(farm::FarmPlan::Fence {
            edges: cell(14).edges().into(),
        })
        .unwrap()
        .0
    } else {
        farm
    }
}
#[test]
fn o_emergency_housing_keeps_physical_stable_and_only_adds_family_capacity() {
    let before = stable_farm(false);
    let after = before.convert_stable_to_family_room(cell(14)).unwrap();
    assert_eq!(after.stables(), before.stables());
    assert_eq!(after.room_count(), 2);
    assert_eq!(after.family_room_count(), 3);
    assert_eq!(after.stable_family_room(), Some(cell(14)));
    assert_eq!(after.unused_cells(), before.unused_cells());
    assert!(
        !after
            .animal_capacities()
            .iter()
            .any(|p| matches!(p.pen,farm::AnimalPen::UnfencedStable{cell:c} if c==cell(14)))
    );
    assert!(after.convert_stable_to_family_room(cell(14)).is_err());
    assert!(
        after
            .plan(farm::FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell(14)]
            })
            .is_err()
    );
    assert!(
        after
            .plan(farm::FarmPlan::Build {
                rooms: vec![cell(14)],
                stables: vec![]
            })
            .is_err()
    );
    let cost = after
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .1;
    assert_eq!(cost, goods(&[(Good::Clay, 2), (Good::Reed, 1)]));
    let mut wire = serde_json::to_value(&after).unwrap();
    wire["stable_family_room"] = serde_json::json!(12);
    assert!(serde_json::from_value::<farm::Farm>(wire).is_err());
}
#[test]
fn o_emergency_housing_fenced_stable_point_remains_without_animal_multiplier() {
    let before = stable_farm(true);
    assert_eq!(before.pastures()[0].capacity, 4);
    let after = before.convert_stable_to_family_room(cell(14)).unwrap();
    assert_eq!(after.pastures()[0].capacity, 2);
    assert_eq!(after.pastures()[0].stables, 1);
    assert_eq!(after.score(&Inventory::new()).fenced_stables, 1);
    let caps =
        cards::animal_capacities(&after, &[CardId::DrinkingTrough, CardId::ShepherdsPipe]).unwrap();
    let pen = caps
        .iter()
        .find(|p| matches!(p.pen, farm::AnimalPen::Pasture { .. }))
        .unwrap();
    assert_eq!(pen.capacities, [6, 4, 4]);
    let rearranged = after.rearrange_fences(&cell(13).edges()).unwrap();
    assert_eq!(rearranged.stable_family_room(), Some(cell(14)));
    assert_eq!(rearranged.pastures()[0].capacity, 2);
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("housing-{}", game.ledger.len()), command)
        .unwrap();
}
fn step(game: &Game) -> Command {
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map(|c| Command::ChooseEffect {
                player: timing.player,
                key: c.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    let legal = game.legal_actions();
    legal.iter().find(|c|matches!(c,Command::FinishAction{..})).or_else(||legal.iter().find(|c| {
        matches!(c,Command::Place{space,..} if !["starting_player","reed_bank","forest","build_rooms_or_stables"].contains(&space.as_str()) && game.state.spaces.iter().any(|s|s.id==*space&&(!s.refill.is_empty()||!s.immediate.is_empty())))
    })).cloned().unwrap_or_else(||game.recommend().unwrap_or(Command::Advance))
}
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if stop(game) {
            return;
        }
        let command = step(game);
        apply(game, command);
    }
    panic!(
        "bounded housing continuation: phase {:?}, round {}, pending {:?}, timing {:?}",
        game.state.phase,
        game.round(),
        game.state.pending.as_ref().map(|p| p.stage),
        game.timing_observation()
    );
}
#[test]
fn o_emergency_housing_real_play_designates_stable_and_rehouses_existing_animals() {
    let mut game = Game::new(9137, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::EmergencyHousing],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].farm = stable_farm(false);
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Reed, 1), (Good::Sheep, 2)]);
    game.state.players[0].housing = vec![
        farm::AnimalPlacement {
            pen: farm::AnimalPen::House {},
            animal: farm::Animal::Sheep,
            count: 1,
        },
        farm::AnimalPlacement {
            pen: farm::AnimalPen::UnfencedStable { cell: cell(14) },
            animal: farm::Animal::Sheep,
            count: 1,
        },
    ];
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::EmergencyHousing,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::EmergencyHousing,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::EmergencyHousing)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::EmergencyHousing)
        .unwrap()
        .key;
    let bad = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::FarmCardMovement {
            movement: z_animal_fences::FarmCardMovement::ConvertStableToFamilyRoom {
                cell: cell(12),
            },
        },
    };
    let before = game.clone();
    assert!(game.apply("invalid-stable", bad).is_err());
    assert_eq!(game, before);
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::FarmCardMovement {
            movement: z_animal_fences::FarmCardMovement::ConvertStableToFamilyRoom {
                cell: cell(14),
            },
        },
    };
    let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(saved, game);
    let result = game.apply("convert-room", command.clone()).unwrap();
    assert_eq!(game.apply("convert-room", command).unwrap(), result);
    until(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(
        game.housing_observation().unwrap().recommended.released,
        goods(&[(Good::Sheep, 1)])
    );
    let command = step(&game);
    apply(&mut game, command);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Sheep, 1)]));
    assert_eq!(game.family_growth_capacity(0, true), 1);
    assert_eq!(game.card_farm_facts(0).rooms, 2);
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|e| matches!(e.operation.target.as_str(), "room-build" | "house-extend"))
    );
    assert!(game.state.lifecycle_trace.iter().any(|e| matches!(
        &e.result,
        Some(LifecycleResult::CardFarmMovement {
            movement: z_animal_fences::FarmCardMovement::ConvertStableToFamilyRoom { .. },
            ..
        })
    )));
}

#[track_caller]
fn turn(game: &mut Game, round: u8) {
    until(game, |g| {
        g.round() == round
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
}
fn place(game: &mut Game, space: &str) {
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
#[test]
fn o_emergency_housing_normal_k_o_build_play_growth_save_retry_undo_record() {
    let mut game = Game::with_decks(1, 0, vec![Deck::K, Deck::O]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::EmergencyHousing)
    );
    place(&mut game, "forest");
    turn(&mut game, 1);
    place(&mut game, "reed_bank");
    turn(&mut game, 2);
    place(&mut game, "build_rooms_or_stables");
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    let command=game.legal_actions().into_iter().find(|c|matches!(c,Command::ChooseFarm{plan:farm::FarmPlan::Build{rooms,stables},..}if rooms.is_empty()&&stables==&vec![cell(2)])).unwrap();
    apply(&mut game, command);
    turn(&mut game, 2);
    let checkpoint = game.clone();
    place(&mut game, "starting_player");
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::EmergencyHousing,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::EmergencyHousing,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::EmergencyHousing)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::EmergencyHousing)
        .unwrap()
        .key;
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::FarmCardMovement {
            movement: z_animal_fences::FarmCardMovement::ConvertStableToFamilyRoom {
                cell: cell(2),
            },
        },
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let result = game
        .apply("normal-housing-convert", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("normal-housing-convert", command.clone())
            .unwrap(),
        result
    );
    restored.apply("normal-housing-convert", command).unwrap();
    for candidate in [&mut game, &mut restored] {
        until(candidate, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
    }
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].farm.stable_family_room(),
        Some(cell(2))
    );
    assert_eq!(game.family_growth_capacity(0, true), 1);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, checkpoint.state);
    assert_eq!(restored.record(), checkpoint.record());
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    let growth_round = game
        .round_order
        .iter()
        .position(|id| id == "family_growth_then_minor")
        .unwrap() as u8
        + 1;
    for round in 3..=growth_round {
        turn(&mut game, round);
    }
    place(&mut game, "family_growth_then_minor");
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    assert_eq!(game.state.players[0].farm.family_room_count(), 3);
    assert_eq!(game.family_growth_capacity(0, true), 0);
    game.validate().unwrap();
    let grown: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    grown.validate().unwrap();
    assert_eq!(grown, game);
    let record = grown.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, grown.state);
    assert_eq!(replay.record(), record);
}
