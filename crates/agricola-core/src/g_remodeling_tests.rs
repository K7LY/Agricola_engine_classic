use super::*;
#[test]
fn g_remodeling_printed_contract() {
    let card = cards::card(CardId::try_from(108101).unwrap()).expect("Remodeling executes");
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1), (Good::Reed, 1)])
        }
    );
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.play_disposition, cards::PlayDisposition::PassLeft);
}
use farm::{CellId, FarmPlan, HouseMaterial, RenovationRoute};
fn c(x: u8, y: u8) -> CellId {
    CellId::new(x, y).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("remodel-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::FinishTiming{..}|Command::FinishAction{..})).cloned().or_else(||actions.iter().find(|c|matches!(c, Command::Place { space, .. } if ["clay_pit","fishing","traveling_players","day_laborer","p5_clay_3","forest","grain"].contains(&space.as_str()))).cloned()).or_else(||game.recommend()).expect("remodeling progresses");
        apply(game, command);
    }
    panic!("remodel boundary absent");
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Remodeling, CardId::Architect],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![c(0, 1), c(4, 2)],
        })
        .unwrap()
        .0;
    let farm = game.card_farm_facts(0);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::Architect,
            &Inventory::new(),
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 1), (Good::Reed, 1)]);
    game
}
fn start(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::Remodeling,
        cost: CostChoice::Resources,
    };
    drive(game, |g| g.legal_actions().contains(&command));
    apply(game, command);
    drive(game, |g| g.immediate_remodel_observation().is_some());
}
#[test]
fn g_remodeling_returns_chosen_stable_builds_free_room_and_triggers_real_extension() {
    let mut game = fixture();
    let checkpoint = game.state.clone();
    start(&mut game);
    assert_eq!(game.state.players[0].inventory, Inventory::new());
    let observation = game.immediate_remodel_observation().unwrap();
    assert!(observation.choices.contains(&remodeling::RemodelChoice {
        stable: c(0, 1),
        room: c(0, 1)
    }));
    let command = Command::ChooseImmediateRemodel {
        player: 0,
        source_card: CardId::Remodeling,
        choice: remodeling::RemodelChoice {
            stable: c(4, 2),
            room: c(2, 0),
        },
    };
    let record = game.record_decision(&command).unwrap().unwrap();
    assert_eq!(record.resolve(&game).unwrap(), command);
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    game.apply("remodel-exchange", command.clone()).unwrap();
    restored.apply("remodel-exchange", command.clone()).unwrap();
    assert_eq!(game, restored);
    let retry = game.clone();
    game.apply("remodel-exchange", command.clone()).unwrap();
    assert_eq!(game, retry);
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(restored.state == checkpoint);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(
        game.state.players[0].farm.stables(),
        [c(0, 1)].into_iter().collect()
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Remodeling)
    );
    let body = game
        .state
        .lifecycle_trace
        .iter()
        .find(|e| {
            e.operation.target == "room-build"
                && e.boundary.is_none()
                && matches!(e.result, Some(LifecycleResult::Remodeling { .. }))
        })
        .unwrap();
    let extension = game
        .state
        .lifecycle_trace
        .iter()
        .find(|e| {
            e.operation.target == "house-extend"
                && e.operation.event_id == body.operation.parent_event_id.unwrap()
                && e.boundary == Some(Boundary::After)
        })
        .unwrap();
    assert_eq!(
        extension.operation.parent_event_id,
        Some(observation.source.event_id)
    );
    assert!(
        matches!(&extension.result,Some(LifecycleResult::Remodeling{before,after,..}) if before.room_count()==2 && after.room_count()==3 && before.stables().len()==2 && after.stables().len()==1)
    );
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(
                |e| e.operation.parent_event_id == Some(body.operation.event_id)
                    && e.operation.target == "goods-pay"
            )
    );
}
#[test]
fn g_remodeling_rejects_nonwood_emergency_stable_and_invalid_geometry_atomically() {
    let mut game = fixture();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .convert_stable_to_family_room(c(0, 1))
        .unwrap();
    start(&mut game);
    assert!(
        game.immediate_remodel_observation()
            .unwrap()
            .choices
            .iter()
            .all(|choice| choice.stable != c(0, 1))
    );
    for choice in [
        remodeling::RemodelChoice {
            stable: c(0, 1),
            room: c(2, 0),
        },
        remodeling::RemodelChoice {
            stable: c(4, 2),
            room: c(4, 2),
        },
    ] {
        let before = game.clone();
        assert!(
            game.apply(
                "invalid-remodel",
                Command::ChooseImmediateRemodel {
                    player: 0,
                    source_card: CardId::Remodeling,
                    choice
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    let farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Renovate {
            route: RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    assert_eq!(farm.material(), HouseMaterial::Clay);
    assert!(remodeling::remodel_choices(&farm).is_empty());
}
#[test]
fn g_remodeling_normal_eg_hand_two_work_rounds_build_and_exchange() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Remodeling)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_wood_4".into(),
        },
    );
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
            space: "reed_bank".into(),
        },
    );
    drive(&mut game, |g| {
        g.state.round == 2
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    let build = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![],
            stables: vec![c(0, 1)],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| g.legal_actions().contains(&build));
    apply(&mut game, build);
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
            space: "starting_player".into(),
        },
    );
    let choose = Command::ChooseCard {
        player: 0,
        card: CardId::Remodeling,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |g| g.legal_actions().contains(&choose));
    apply(&mut game, choose);
    drive(&mut game, |g| g.immediate_remodel_observation().is_some());
    let choice = game.immediate_remodel_observation().unwrap().choices[0];
    let command = Command::ChooseImmediateRemodel {
        player: 0,
        source_card: CardId::Remodeling,
        choice,
    };
    let encoded = serde_json::to_string(&game.record_decision(&command).unwrap().unwrap()).unwrap();
    assert_eq!(
        serde_json::from_str::<record::RecordDecision>(&encoded)
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let response = game.apply("normal-remodel", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-remodel", command.clone()).unwrap(),
        response
    );
    assert_eq!(saved.apply("normal-remodel", command).unwrap(), response);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == saved);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert!(game.state.players[0].farm.stables().is_empty());
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}
#[test]
fn g_remodeling_removed_stable_reopens_actual_animal_housing() {
    let mut game = fixture();
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    game.state.players[0].housing = vec![farm::AnimalPlacement {
        pen: farm::AnimalPen::UnfencedStable { cell: c(4, 2) },
        animal: farm::Animal::Sheep,
        count: 1,
    }];
    start(&mut game);
    apply(
        &mut game,
        Command::ChooseImmediateRemodel {
            player: 0,
            source_card: CardId::Remodeling,
            choice: remodeling::RemodelChoice {
                stable: c(4, 2),
                room: c(2, 0),
            },
        },
    );
    drive(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
    assert!(
        !game
            .effective_animal_capacities(0)
            .iter()
            .any(|capacity| capacity.pen == farm::AnimalPen::UnfencedStable { cell: c(4, 2) })
    );
    let plan = game.housing_observation().unwrap().recommended;
    apply(&mut game, Command::ChooseHousing { player: 0, plan });
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
    assert_eq!(
        game.state.players[0]
            .housing
            .iter()
            .map(|placement| placement.count)
            .sum::<u32>(),
        1
    );
}

#[test]
fn g_remodeling_free_room_allows_wet_nurse_family_growth() {
    let mut game = fixture();
    game.state.card_table = CardTable::new([
        vec![CardId::Remodeling, CardId::Architect, CardId::WetNurse],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in [CardId::Architect, CardId::WetNurse] {
        let farm = game.card_farm_facts(0);
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &Inventory::new(),
                CostChoice::Resources,
                game.card_play_conditions(0, Some(0)),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    start(&mut game);
    apply(
        &mut game,
        Command::ChooseImmediateRemodel {
            player: 0,
            source_card: CardId::Remodeling,
            choice: remodeling::RemodelChoice {
                stable: c(4, 2),
                room: c(2, 0),
            },
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WetNurse)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WetNurse)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::GrowFamily { count: 1 },
        },
    );
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
}

#[test]
fn g_remodeling_other_players_build_with_crane_and_tycoon_then_resume() {
    let mut game = fixture();
    game.state.card_table = CardTable::new([
        vec![CardId::Remodeling, CardId::Architect],
        vec![CardId::Academic, CardId::Woodcutter, CardId::StoneCrane],
        vec![CardId::BuildingTycoon],
        vec![],
        vec![],
    ])
    .unwrap();
    let ample = goods(&[
        (Good::Wood, 100),
        (Good::Reed, 100),
        (Good::Stone, 100),
        (Good::Food, 100),
    ]);
    for (owner, card) in [
        (0, CardId::Architect),
        (1, CardId::Academic),
        (1, CardId::Woodcutter),
        (1, CardId::StoneCrane),
        (2, CardId::BuildingTycoon),
    ] {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                owner,
                card,
                &ample,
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
    game.state.players[1].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
    game.state.players[2].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2), (Good::Food, 1)]);
    start(&mut game);
    apply(
        &mut game,
        Command::ChooseImmediateRemodel {
            player: 0,
            source_card: CardId::Remodeling,
            choice: remodeling::RemodelChoice {
                stable: c(4, 2),
                room: c(2, 0),
            },
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::StoneCrane)
        })
    });
    let timing = game.timing_observation().unwrap();
    let original_extension = timing.operation.event_id;
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StoneCrane)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 1, key });
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseFarm { player: 1, plan: FarmPlan::Build { rooms, stables }, .. } if rooms.len() == 1 && stables.is_empty()
    ))
    });
    let build = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseFarm { player: 1, plan: FarmPlan::Build { rooms, stables }, .. } if rooms.len() == 1 && stables.is_empty()
    )).unwrap();
    apply(&mut game, build);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.event_id == original_extension
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::BuildingTycoon)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::BuildingTycoon)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 2, key });
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseFarm { player: 2, plan: FarmPlan::Build { rooms, stables }, .. } if rooms.len() == 1 && stables.is_empty()
    ))
    });
    let build = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseFarm { player: 2, plan: FarmPlan::Build { rooms, stables }, .. } if rooms.len() == 1 && stables.is_empty()
    )).unwrap();
    apply(&mut game, build);
    drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    for player in 0..=2 {
        assert_eq!(game.state.players[player].farm.room_count(), 3);
    }
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Wood, 1)]));
    assert_eq!(game.state.players[2].inventory, Inventory::new());
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Remodeling)
    );
    assert_eq!(game.state.current_player, Some(1));
}
