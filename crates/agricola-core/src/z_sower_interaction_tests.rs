use super::*;
use crate::farm::{CellId, Crop, FarmPlan, Planting};
use crate::rounds::LifecycleEffect;

fn cell(value: u8) -> CellId {
    CellId::try_from(value).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("sower-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..300 {
        if stop(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map(|choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: timing.player,
                })
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("Sower interaction did not reach its expected boundary");
}

fn fixture(active: &[CardId], field_cells: &[u8]) -> Game {
    let mut game = Game::new(118_331, 0).unwrap();
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty() && game.state.pending.is_none()
    });
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 { active.to_vec() } else { vec![] }
    }))
    .unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Food, 100),
        (Good::Wood, 100),
        (Good::Clay, 100),
        (Good::Reed, 100),
    ]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: field_cells.iter().map(|&value| cell(value)).collect(),
        })
        .unwrap()
        .0;
    for &card in active {
        let mut conditions = game.card_play_conditions(0, Some(0));
        if card == CardId::Manure {
            conditions.farm.total_animals = 2;
        }
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                conditions,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(
                prepared,
                activation,
                conditions.farm,
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
    }
    game
}

fn sower_choice(game: &Game) -> Option<Command> {
    let timing = game.timing_observation()?;
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Sower)?;
    Some(Command::ChooseEffect {
        player: timing.player,
        key: choice.key,
    })
}

fn choose_farm(plan: FarmPlan) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 0,
        plan,
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        decline_hedge_keeper: false,
    }
}

fn vegetable(value: u8) -> Planting {
    Planting {
        site: cell(value).into(),
        crop: Crop::Vegetable,
    }
}

#[test]
fn z_sower_interaction_manure_actual_vegetable_receipt_offers_sow_with_full_harvest_queued() {
    let mut game = fixture(
        &[
            CardId::Sower,
            CardId::Gardener,
            CardId::MarketWoman,
            CardId::Manure,
        ],
        &[2, 3],
    );
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Sow {
            plantings: vec![vegetable(2)],
        })
        .unwrap()
        .0;
    game.state.phase = Phase::RoundEnd;
    game.state.current_player = None;
    let round = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(LifecycleStep::new(
        Phase::RoundEnd,
        1,
        &round,
        Some(Boundary::End),
        None,
        LifecycleEffect::None,
    ));
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Manure)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Manure)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let queued_harvest = game.operation("harvest", None).unwrap();
    game.state.lifecycle.push_back(LifecycleStep::new(
        Phase::Harvest,
        1,
        &queued_harvest,
        Some(Boundary::Start),
        None,
        LifecycleEffect::None,
    ));
    drive(&mut game, |game| {
        sower_choice(game).is_some()
            || game
                .state
                .lifecycle_trace
                .iter()
                .any(|event| event.operation.event_id == queued_harvest.event_id)
    });
    assert!(
        sower_choice(&game).is_some(),
        "the actual standalone field receipt must offer Sower before the unrelated full harvest"
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(game.state.players[0].farm.field_stacks(cell(2))[0].count, 2);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    let choice = sower_choice(&game).unwrap();
    apply(&mut game, choice);
    apply(
        &mut game,
        choose_farm(FarmPlan::Sow {
            plantings: vec![vegetable(3)],
        }),
    );
    drive(&mut game, |game| {
        !game.state.players[0].farm.field_stacks(cell(3)).is_empty()
    });
    assert_eq!(game.state.players[0].farm.field_stacks(cell(3))[0].count, 2);
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
}

fn buy_vegetable(game: &mut Game) {
    let activation = game
        .state
        .card_table
        .activation(CardId::SeedTrader)
        .unwrap()
        .event_id;
    apply(
        game,
        Command::ChooseEffect {
            player: 0,
            key: BoundaryKey::Ability {
                instance_id: activation,
                ability_index: 1,
            },
        },
    );
}

#[test]
fn z_sower_interaction_seed_trader_receipt_limits_seeds_and_restores_foreign_farm_choice() {
    let mut game = fixture(
        &[
            CardId::Sower,
            CardId::Smallholder,
            CardId::Fieldsman,
            CardId::SeedTrader,
            CardId::Beanfield,
            CardId::PlanterBox,
            CardId::Scarecrow,
        ],
        &[2],
    );
    game.state.players[0].inventory.insert(Good::Vegetable, 3);
    game.state.players[0].inventory.insert(Good::Grain, 2);
    game.state.players[4].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
    game.state.current_player = Some(4);
    apply(
        &mut game,
        Command::Place {
            player: 4,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let parent = game.state.pending.clone().unwrap();
    buy_vegetable(&mut game);
    drive(&mut game, |game| sower_choice(game).is_some());
    let timing = game.timing_observation().unwrap();
    let receipt = timing.operation.event_id;
    let effect = &timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Sower)
        .unwrap()
        .effect;
    assert_eq!(
        effect,
        &TimingEffect::GrantAction {
            action: cards::GrantedAction::Sow {
                maximum_plantings: Some(1),
                crop: Some(Crop::Vegetable),
            },
        }
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&4)
    );
    let choice = sower_choice(&game).unwrap();
    apply(&mut game, choice);
    let card_site = SowSite::Card {
        card: CardId::Beanfield,
        slot: 0,
    };
    let granted_action = game.state.pending.as_ref().unwrap().action_operation();
    assert_eq!(granted_action.parent_event_id, Some(receipt));
    assert_ne!(granted_action.event_id, receipt);
    let two_seeds = FarmPlan::Sow {
        plantings: vec![
            vegetable(2),
            Planting {
                site: card_site,
                crop: Crop::Vegetable,
            },
        ],
    };
    let grain = Planting {
        site: cell(2).into(),
        crop: Crop::Grain,
    };
    for (index, plan) in [
        two_seeds,
        FarmPlan::Sow {
            plantings: vec![grain.clone()],
        },
        FarmPlan::SowWithScarecrow {
            plantings: vec![grain],
            cell: cell(2),
            smallholder: false,
        },
    ]
    .into_iter()
    .enumerate()
    {
        let before = game.clone();
        assert!(
            game.apply(&format!("invalid-sower-seeds-{index}"), choose_farm(plan))
                .is_err()
        );
        assert_eq!(game, before);
    }
    for (site, expected_count) in [(card_site, 5), (cell(2).into(), 6)] {
        let mut branch = game.clone();
        apply(
            &mut branch,
            choose_farm(FarmPlan::SowWithSmallholder {
                plantings: vec![Planting {
                    site,
                    crop: Crop::Vegetable,
                }],
            }),
        );
        drive(&mut branch, |game| {
            game.state.pending.as_ref() == Some(&parent)
                && game.state.lifecycle.is_empty()
                && game.state.timing_frames.is_empty()
        });
        let actor = &branch.state.players[0];
        let count = match site {
            SowSite::FarmCell { cell } => actor.farm.field_stacks(cell)[0].count,
            SowSite::FarmStack { cell, stack_index } => {
                actor.farm.field_stacks(cell)[stack_index].count
            }
            SowSite::Card { card, slot } => actor.card_crops.stacks()[&card][&slot].count,
        };
        assert_eq!(count, expected_count);
        assert_eq!(actor.inventory.get(&Good::Vegetable), Some(&3));
        assert_eq!(actor.inventory.get(&Good::Grain), Some(&2));
        assert_eq!(actor.inventory.get(&Good::Food), Some(&97));
        assert_eq!(branch.state.current_player, Some(4));
        assert!(branch.state.trace.iter().any(|event| {
            event.operation.as_ref().is_some_and(|operation| {
                operation.target == "crop-sow"
                    && operation.parent_event_id == Some(granted_action.event_id)
            })
        }));
    }
}

fn begin_full_harvest(game: &mut Game) {
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game.state.lifecycle.clear();
    for actor in &mut game.state.players {
        actor.workers.fill(Some("forest".into()));
    }
}

#[test]
fn z_sower_interaction_full_harvest_excludes_gardener_and_foreign_feeding_purchase() {
    let mut game = fixture(
        &[CardId::Sower, CardId::Gardener, CardId::SeedTrader],
        &[2, 3],
    );
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Sow {
            plantings: vec![vegetable(2)],
        })
        .unwrap()
        .0;
    begin_full_harvest(&mut game);
    drive(&mut game, |game| {
        sower_choice(game).is_some()
            || game
                .feeding_observation()
                .is_some_and(|feeding| feeding.player != 0)
    });
    assert!(sower_choice(&game).is_none());
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(game.state.players[0].farm.field_stacks(cell(2))[0].count, 2);
    let feeding = game.feeding_observation().unwrap();
    buy_vegetable(&mut game);
    drive(&mut game, |game| {
        game.state.lifecycle_trace.iter().any(|event| {
            matches!(
                &event.result,
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == CardId::SeedTrader
                        && goods.get(&Good::Vegetable) == Some(&1)
            )
        })
    });
    let purchase = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            matches!(
                &event.result,
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == CardId::SeedTrader
                        && goods.get(&Good::Vegetable) == Some(&1)
            )
        })
        .unwrap();
    assert!(game.full_harvest_ancestor(&purchase.operation).is_some());
    drive(&mut game, |game| {
        sower_choice(game).is_some() || game.feeding_observation() == Some(feeding.clone())
    });
    assert!(sower_choice(&game).is_none());
    assert_eq!(game.feeding_observation(), Some(feeding.clone()));
    assert_eq!(game.state.current_player, Some(feeding.player));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&2)
    );
    assert!(game.state.players[0].farm.field_stacks(cell(3)).is_empty());
}

#[test]
fn z_sower_interaction_winterer_harvest_end_receipt_keeps_full_harvest_scope() {
    let mut game = fixture(&[CardId::Sower, CardId::Winterer], &[2]);
    begin_full_harvest(&mut game);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Winterer)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "harvest");
    assert_eq!(timing.boundary, Boundary::End);
    let harvest = timing.operation.event_id;
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Winterer)
        .unwrap()
        .key;
    let food = game.state.players[0].inventory[&Good::Food];
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    drive(&mut game, |game| {
        sower_choice(game).is_some() || game.state.round == 5
    });
    assert!(sower_choice(&game).is_none());
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food - 2))
    );
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            matches!(
                &event.result,
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == CardId::Winterer
                        && goods.get(&Good::Vegetable) == Some(&1)
            )
        })
        .unwrap();
    assert_eq!(
        game.full_harvest_ancestor(&receipt.operation),
        Some(harvest)
    );
}

#[test]
fn z_sower_interaction_nested_purchase_keeps_suspended_breeding_harvest_scope() {
    let mut game = fixture(
        &[
            CardId::Sower,
            CardId::VillageBeauty,
            CardId::MotherOfTwins,
            CardId::SeedTrader,
        ],
        &[4],
    );
    let (farm, cost) = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![cell(2), cell(3)],
            stables: vec![],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
    begin_full_harvest(&mut game);
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "harvest-breeding"
                && step.event.boundary == Some(Boundary::Start)
        })
    });
    let breeding = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    let harvest = game.state.round_context.harvest_id.unwrap();
    assert_eq!(breeding.parent_event_id, Some(harvest));
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.operation == breeding)
            .map(|event| event.boundary)
            .collect::<Vec<_>>(),
        vec![Some(Boundary::Before)]
    );
    let (_, _, beauty) = game
        .during_ability_sources()
        .into_iter()
        .find(|&(_, card, _)| card == CardId::VillageBeauty)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: beauty,
        },
    );
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::MotherOfTwins)
        })
    });
    let family = game.timing_observation().unwrap().operation;
    assert_eq!(family.target, "family-growth");
    let granted_action = game.state.pending.as_ref().unwrap().action_operation();
    assert_eq!(family.parent_event_id, Some(granted_action.event_id));
    let game_trigger = granted_action.parent_event_id.unwrap();
    assert_ne!(granted_action.event_id, game_trigger);
    let snapshot = serde_json::to_value(&game).unwrap();
    let restored: Game = serde_json::from_value(snapshot.clone()).unwrap();
    assert!(
        restored.state == game.state,
        "a workerless family-growth decision preserves its state through save/load"
    );
    let parent_frame = snapshot["state"]["timing_frames"]
        .as_array()
        .unwrap()
        .iter()
        .find(|frame| frame["context"]["operation"]["event_id"] == game_trigger)
        .unwrap();
    let parent: OperationRef =
        serde_json::from_value(parent_frame["context"]["operation"].clone()).unwrap();
    assert_eq!(parent.target, "game");
    assert_eq!(parent.parent_event_id, Some(breeding.event_id));
    let suspended: Vec<LifecycleStep> =
        serde_json::from_value(parent_frame["suspended_lifecycle"].clone()).unwrap();
    assert!(
        suspended
            .iter()
            .any(|step| step.event.operation == breeding)
    );
    assert!(
        !game
            .state
            .lifecycle
            .iter()
            .any(|step| step.event.operation == breeding)
    );
    let trace_start = game.state.lifecycle_trace.len();
    buy_vegetable(&mut game);
    drive(&mut game, |game| {
        game.state.lifecycle_trace[trace_start..]
            .iter()
            .any(|event| {
                event.boundary == Some(Boundary::After)
                    && matches!(&event.result,
                    Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                        if source.card() == CardId::SeedTrader
                            && goods.get(&Good::Vegetable) == Some(&1))
            })
    });
    let receipt = game.state.lifecycle_trace[trace_start..]
        .iter()
        .find(|event| {
            event.boundary == Some(Boundary::After)
                && matches!(&event.result,
                Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == CardId::SeedTrader
                        && goods.get(&Good::Vegetable) == Some(&1))
        })
        .unwrap();
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert!(
        sower_choice(&game).is_none(),
        "a real nested purchase remains inside the suspended full-harvest breeding phase"
    );
    assert_eq!(
        game.full_harvest_ancestor(&receipt.operation),
        Some(harvest)
    );
    drive(&mut game, |game| {
        game.timing_observation()
            .is_some_and(|timing| timing.operation == family)
    });
    assert_eq!(game.timing_observation().unwrap().operation, family);
    assert!(game.state.players[0].farm.field_stacks(cell(4)).is_empty());
}
