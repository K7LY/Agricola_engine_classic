use super::*;
use farm::{CellId, Crop, FarmPlan, Planting};
use irrigation::{IrrigationChoice, IrrigationSeed};
fn cell(n: u8) -> CellId {
    CellId::try_from(n).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("irrigation-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::FinishTiming{..}|Command::FinishAction{..})).cloned().or_else(||actions.iter().find(|c|matches!(c,Command::Place{space,..} if ["clay_pit","fishing","traveling_players","day_laborer","p5_clay_3","forest"].contains(&space.as_str()))).cloned()).or_else(||game.recommend()).expect("irrigation progresses");
        apply(game, command);
    }
    panic!("irrigation boundary absent");
}
fn activate(game: &mut Game, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &goods(&[(Good::Food, 100), (Good::Wood, 100), (Good::Stone, 100)]),
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}
fn fixture(crop: Crop, extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Academic, CardId::IrrigationCanal]
            .into_iter()
            .chain(extra.iter().copied())
            .collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, CardId::Academic);
    activate(&mut game, CardId::IrrigationCanal);
    game.state.players[0].farm = farm::Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        })
        .unwrap()
        .0
        .plan(FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell(2).into(),
                crop,
            }],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Sheep, 4)]);
    for &card in extra {
        activate(&mut game, card);
    }
    game.state.players[0].inventory.clear();
    game
}
fn plow(game: &mut Game, cells: Vec<CellId>, source: PlowSource) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    let command = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Plow { source, cells },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(game, |g| g.legal_actions().contains(&command));
    apply(game, command);
    drive(game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| matches!(c.effect, TimingEffect::Irrigate { .. }))
        })
    });
}
fn irrigate(game: &Game, seeds: Vec<IrrigationSeed>, smallholder: bool) -> Command {
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| matches!(c.effect, TimingEffect::Irrigate { .. }))
        .unwrap()
        .key;
    Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::Irrigate {
            choice: IrrigationChoice { seeds, smallholder },
        },
    }
}
#[test]
fn g_irrigation_sow_requires_an_empty_destination_even_with_scythe() {
    let mut game = fixture(Crop::Grain, &[CardId::Scythe]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(3)],
        })
        .unwrap()
        .0;
    let farm = &game.state.players[0].farm;
    let sow = |cell: CellId| FarmPlan::Sow {
        plantings: vec![Planting {
            site: cell.into(),
            crop: Crop::Grain,
        }],
    };
    assert!(game.plan_irrigated_sow_body(0, farm, &sow(cell(3))).is_ok());
    assert!(
        game.plan_farm_crop_body(0, farm, &sow(cell(2)), None)
            .is_ok()
    );
    assert!(
        game.plan_irrigated_sow_body(0, farm, &sow(cell(2)))
            .is_err()
    );
}

#[test]
fn g_irrigation_actual_grain_and_vegetable_transfer_are_not_harvest_or_personal_receipt() {
    for crop in [Crop::Grain, Crop::Vegetable] {
        let mut game = fixture(crop, &[]);
        let old = game.state.players[0].farm.field_stacks(cell(2))[0].id;
        let stock = game.state.players[0].inventory.clone();
        plow(&mut game, vec![cell(3)], PlowSource::Ordinary);
        let start = game.state.lifecycle_trace.len();
        let command = irrigate(
            &game,
            vec![IrrigationSeed {
                from: cell(2),
                stack_index: 0,
                to: cell(3),
            }],
            false,
        );
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        drive(&mut game, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
        let farm = &game.state.players[0].farm;
        assert_eq!(farm.field_stacks(cell(2))[0].id, old);
        assert_eq!(
            farm.field_stacks(cell(2))[0].count,
            crop.initial_count() - 1
        );
        assert_eq!(
            farm.field_stacks(cell(3))[0].count,
            crop.initial_count() - 1
        );
        assert_eq!(game.state.players[0].inventory, stock);
        let events = &game.state.lifecycle_trace[start..];
        assert_eq!(
            events
                .iter()
                .filter(|e| e.boundary.is_none() && e.operation.target == "crop-sow")
                .count(),
            1
        );
        assert!(events.iter().any(|e| matches!(
            e.result,
            Some(LifecycleResult::IrrigationSeedTransfer { .. })
        )));
        assert!(!events.iter().any(|e| matches!(
            e.operation.target.as_str(),
            "crop-harvest" | "goods-receive" | "harvest-field"
        )));
    }
}
#[test]
fn g_irrigation_one_combined_sow_uses_only_preplow_donors_and_real_crop_budget() {
    let mut game = fixture(Crop::Grain, &[CardId::MoldboardPlough]);
    plow(
        &mut game,
        vec![cell(3), cell(7)],
        PlowSource::Card {
            card: CardId::MoldboardPlough,
        },
    );
    let operation = game.timing_observation().unwrap().operation;
    let choices = game.irrigation_choices(0, &operation);
    assert!(
        choices
            .iter()
            .all(|c| c.seeds.iter().all(|s| s.from == cell(2)))
    );
    let seeds = vec![
        IrrigationSeed {
            from: cell(2),
            stack_index: 0,
            to: cell(3),
        },
        IrrigationSeed {
            from: cell(2),
            stack_index: 0,
            to: cell(7),
        },
    ];
    let command = irrigate(&game, seeds.clone(), false);
    assert!(game.legal_actions().contains(&command));
    let bad = irrigate(&game, vec![seeds[0].clone(), seeds[0].clone()], false);
    let before = game.clone();
    assert!(game.apply("irrigation-duplicate", bad).is_err());
    assert!(game == before);

    let listed = choices
        .iter()
        .find(|choice| {
            !choice.smallholder
                && choice.seeds.len() == 2
                && seeds.iter().all(|seed| choice.seeds.contains(seed))
        })
        .expect("one ordering of the two transfers is listed");
    let mut reversed_seeds = listed.seeds.clone();
    reversed_seeds.reverse();
    assert!(
        !choices
            .iter()
            .any(|choice| { !choice.smallholder && choice.seeds == reversed_seeds })
    );
    let mut reversed = game.clone();
    let reversed_command = irrigate(&reversed, reversed_seeds, false);
    assert!(!reversed.legal_actions().contains(&reversed_command));
    apply(&mut reversed, reversed_command);
    drive(&mut reversed, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        reversed.state.players[0].farm.field_stacks(cell(2))[0].count,
        1
    );
    assert_eq!(
        reversed.state.players[0].farm.field_stacks(cell(3))[0].count,
        2
    );
    assert_eq!(
        reversed.state.players[0].farm.field_stacks(cell(7))[0].count,
        2
    );

    apply(&mut game, command);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.field_stacks(cell(2))[0].count, 1);
    assert_eq!(game.state.players[0].farm.field_stacks(cell(3))[0].count, 2);
    assert_eq!(game.state.players[0].farm.field_stacks(cell(7))[0].count, 2);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|e| e.boundary.is_none()
                && matches!(e.result, Some(LifecycleResult::IrrigationSow { .. })))
            .count(),
        1
    );
    let mut exhausted = fixture(Crop::Vegetable, &[CardId::MoldboardPlough]);
    let stack = exhausted.state.players[0].farm.field_stacks(cell(2))[0].id;
    exhausted.state.players[0]
        .farm
        .withdraw_crop_stack(stack, 1)
        .unwrap();
    plow(
        &mut exhausted,
        vec![cell(3), cell(7)],
        PlowSource::Card {
            card: CardId::MoldboardPlough,
        },
    );
    let operation = exhausted.timing_observation().unwrap().operation;
    assert!(
        exhausted
            .irrigation_choices(0, &operation)
            .iter()
            .all(|c| c.seeds.len() == 1)
    );
}
#[test]
fn g_irrigation_sow_bonuses_use_reduced_base_and_live_lifecycle_stacks() {
    let mut game = fixture(
        Crop::Grain,
        &[CardId::Smallholder, CardId::LiquidManure, CardId::Fieldsman],
    );
    plow(&mut game, vec![cell(3)], PlowSource::Ordinary);
    let command = irrigate(
        &game,
        vec![IrrigationSeed {
            from: cell(2),
            stack_index: 0,
            to: cell(3),
        }],
        true,
    );
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.field_stacks(cell(3))[0].count, 6);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| e.operation.target == "crop-place")
    );
}
#[test]
fn g_irrigation_save_retry_undo_and_public_choice_preserve_direct_transfer() {
    let mut game = fixture(Crop::Vegetable, &[]);
    let checkpoint = game.state.clone();
    plow(&mut game, vec![cell(3)], PlowSource::Ordinary);
    let command = irrigate(
        &game,
        vec![IrrigationSeed {
            from: cell(2),
            stack_index: 0,
            to: cell(3),
        }],
        false,
    );
    let public = game.record_decision(&command).unwrap().unwrap();
    let encoded = serde_json::to_string(&public).unwrap();
    assert!(encoded.contains("stack_index"));
    assert_eq!(
        serde_json::from_str::<record::RecordDecision>(&encoded)
            .unwrap()
            .resolve(&game)
            .unwrap(),
        command
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let result = game.apply("irrigation-choice", command.clone()).unwrap();
    assert_eq!(
        game.apply("irrigation-choice", command.clone()).unwrap(),
        result
    );
    assert_eq!(saved.apply("irrigation-choice", command).unwrap(), result);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == saved);
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert!(undo.state == checkpoint);
}
#[test]
fn g_irrigation_normal_eg_hand_actual_card_payment_and_replay() {
    let decks = vec![Deck::E, Deck::G];
    let seed = (0..1000)
        .find(|&s| {
            setup::deal_cards_from_pool(s, &decks, None).unwrap().hands[0]
                .contains(&CardId::IrrigationCanal)
                && Game::with_decks(s, 0, decks.clone()).unwrap().round_order[0] == "sow_and_bake"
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
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::IrrigationCanal,
        cost: CostChoice::Resources,
    };
    drive(&mut game, |g| g.legal_actions().contains(&command));
    apply(&mut game, command);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(
        game.state
            .card_table
            .rule_source(0, CardId::IrrigationCanal)
            .is_some()
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Stone)
            .copied()
            .unwrap_or(0),
        0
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
            space: "grain_seeds".into(),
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
            space: "plow_field".into(),
        },
    );
    let plow = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(2)],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| g.legal_actions().contains(&plow));
    apply(&mut game, plow);
    drive(&mut game, |g| {
        g.state.round == 3
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sow_and_bake".into(),
        },
    );
    let sow = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell(2).into(),
                crop: Crop::Grain,
            }],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| g.legal_actions().contains(&sow));
    apply(&mut game, sow);
    drive(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    let checkpoint = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "plow_field".into(),
        },
    );
    let plow = Command::ChooseFarm {
        player: 0,
        plan: FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell(3)],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        construction_payment: None,
        decline_hedge_keeper: false,
    };
    drive(&mut game, |g| g.legal_actions().contains(&plow));
    apply(&mut game, plow);
    drive(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| matches!(c.effect, TimingEffect::Irrigate { .. }))
        })
    });
    let command = irrigate(
        &game,
        vec![IrrigationSeed {
            from: cell(2),
            stack_index: 0,
            to: cell(3),
        }],
        false,
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let result = game.apply("normal-irrigation", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-irrigation", command.clone()).unwrap(),
        result
    );
    assert_eq!(saved.apply("normal-irrigation", command).unwrap(), result);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut saved, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game == saved);
    assert_eq!(game.state.players[0].farm.field_stacks(cell(2))[0].count, 2);
    assert_eq!(game.state.players[0].farm.field_stacks(cell(3))[0].count, 2);
    game.validate().unwrap();
    assert!(game.record().replay().unwrap().game().state == game.state);
    apply(&mut saved, Command::Undo { player: 0 });
    assert!(saved.state == checkpoint);
}
