//! Focused classic card-crop integration boundaries.
use super::*;
use crate::farm::{CellId, Crop, FarmPlan, Planting};

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("crop-{}", game.ledger.len()), command)
        .unwrap();
}
pub(super) fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1500 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "p5_wood_4",
                "p5_clay_3",
                "reed_bank",
                "clay_pit",
                "fishing",
                "day_laborer",
                "grain_seeds",
                "p5_reed_stone_wood",
                "p5_build_room_or_traveling_players",
                "starting_player",
            ]
            .iter()
            .find_map(|space| {
                actions
                    .iter()
                    .find(|a| matches!(a, Command::Place { space: s, .. } if s == space))
            })
            .cloned()
            .unwrap()
        } else {
            game.recommend()
                .unwrap_or_else(|| panic!("no progress: {actions:?}"))
        };
        apply(game, command);
    }
    panic!("crop operation did not reach its boundary");
}
fn fixture(extra_cards: &[CardId], stock: Inventory) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let owned = [
        CardId::Academic,
        CardId::Woodcutter,
        CardId::Beanfield,
        CardId::LettucePatch,
        CardId::PotatoDibber,
    ];
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = owned
        .into_iter()
        .chain(extra_cards.iter().copied())
        .collect();
    game.state.card_table = CardTable::new(hands).unwrap();
    for card in owned {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Food, 100), (Good::Wood, 100)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, id).unwrap();
    }
    game.state.players[0].inventory = stock;
    crate::schedule_round_space_for_test(&mut game, "sow_and_bake");
    if !game
        .state
        .spaces
        .iter()
        .any(|space| space.id == "sow_and_bake")
    {
        game.state.spaces.push(round_space("sow_and_bake"));
    }
    game
}
fn start(game: &mut Game, space: &str) {
    crate::schedule_round_space_for_test(game, space);
    let player = game.state.current_player.unwrap();
    let worker = game.state.players[player]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
    drive(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
}
fn card_plan(card: CardId) -> FarmPlan {
    FarmPlan::Sow {
        plantings: vec![Planting {
            site: SowSite::Card { card, slot: 0 },
            crop: Crop::Vegetable,
        }],
    }
}
fn choose(game: &mut Game, plan: FarmPlan) {
    apply(
        game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan,
            room_costs: vec![],
        },
    );
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}

#[test]
fn permaculturist_sows_and_disposes_of_temporary_physical_grain() {
    use crate::z_animal_fences::FarmCardMovement;
    let card = CardId::Permaculturist;
    let mut game = fixture(
        &[card, CardId::PlanterBox, CardId::GrainMarket],
        goods(&[(Good::Grain, 3)]),
    );
    for active in [card, CardId::PlanterBox] {
        let plan = game
            .state
            .card_table
            .prepare_play(
                0,
                active,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state.card_table.commit_play(plan, activation).unwrap();
    }
    let permanent = CellId::new(4, 2).unwrap();
    let remote = CellId::new(0, 1).unwrap();
    let remote_top = CellId::new(4, 0).unwrap();
    let beside_permanent = CellId::new(3, 2).unwrap();
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![permanent],
        })
        .unwrap()
        .0;
    let sow = FarmPlan::Sow {
        plantings: [remote_top, remote, beside_permanent]
            .into_iter()
            .map(|cell| Planting {
                site: cell.into(),
                crop: Crop::Grain,
            })
            .collect(),
    };
    start(&mut game, "sow_and_bake");
    assert!(
        game.farm_choices(0, "sow_and_bake")
            .iter()
            .any(|choice| choice.plan == sow)
    );
    choose(&mut game, sow);
    let farm = &game.state.players[0].farm;
    let source = game.state.card_table.rule_source(0, card).unwrap();
    assert_eq!(
        farm.temporary_grain_fields().collect::<Vec<_>>(),
        vec![
            (remote_top, source),
            (remote, source),
            (beside_permanent, source)
        ]
    );
    assert_eq!(
        farm.field_stacks(remote)[0].count,
        3,
        "Planter Box cannot boost the temporary field next to a room"
    );
    assert!(!farm.unused_cells().contains(&remote));
    assert!(game.state.players[0].inventory.is_empty());
    assert!(
        game.state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::GrainMarket,
                &goods(&[(Good::Wood, 1), (Good::Food, 1)]),
                CostChoice::Resources,
                game.card_play_conditions(0, Some(0)),
                1,
            )
            .is_err()
    );

    let mut harvest = farm.clone();
    for _ in 0..3 {
        assert_eq!(harvest.harvest_fields(), goods(&[(Good::Grain, 3)]));
    }
    assert_eq!(harvest.fields(), vec![permanent]);
    assert!(harvest.unused_cells().contains(&remote));

    let mut scoring = game.clone();
    let operation = scoring.operation("final-scoring", None).unwrap();
    Game::queue_boundary(
        &mut scoring.state.lifecycle,
        Phase::RoundEnd,
        scoring.state.round,
        &operation,
        Boundary::Before,
    );
    apply(&mut scoring, Command::Advance);
    assert_eq!(scoring.state.players[0].farm.fields(), vec![permanent]);
    assert!(scoring.state.players[0].inventory.is_empty());

    let mut disabled = game.clone();
    let cause = disabled.allocate_id().unwrap();
    disabled
        .state
        .card_table
        .deactivate_occupation(0, card, source.activation_event_id(), cause)
        .unwrap();
    let placement = disabled
        .legal_actions()
        .into_iter()
        .find(|action| matches!(action, Command::Place { .. }))
        .unwrap();
    apply(&mut disabled, placement);
    assert_eq!(disabled.state.players[0].farm.fields(), vec![permanent]);

    game.state.current_player = Some(0);
    start(&mut game, "plow_field");
    for amount in [1, 2] {
        let command = Command::ChooseEffectOption {
            player: 0,
            key: source.boundary_key(0),
            option: rule_actions::EffectOption::FarmCardMovement {
                movement: FarmCardMovement::DiscardTemporaryGrain {
                    cell: beside_permanent,
                    amount,
                },
            },
        };
        assert!(game.legal_actions().contains(&command));
        apply(&mut game, command);
        drive(&mut game, |game| game.state.lifecycle.is_empty());
        assert!(
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        );
        assert!(game.state.players[0].inventory.is_empty());
    }
    choose(
        &mut game,
        FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![beside_permanent],
        },
    );
    assert_eq!(
        game.state.players[0].farm.empty_fields(),
        vec![beside_permanent, permanent]
    );
    assert_eq!(
        game.state.players[0].farm.temporary_grain_source(remote),
        Some(source)
    );
}

#[test]
fn e_card_crop_fields_mixed_sow_potato_counts_and_invalid_plans_are_atomic() {
    let mut game = fixture(&[], goods(&[(Good::Vegetable, 3), (Good::Grain, 1)]));
    let cell = CellId::try_from(2).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            source: crate::PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap()
        .0;
    start(&mut game, "sow_and_bake");
    let plan = FarmPlan::Sow {
        plantings: vec![
            Planting {
                site: cell.into(),
                crop: Crop::Vegetable,
            },
            Planting {
                site: SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            },
            Planting {
                site: SowSite::Card {
                    card: CardId::LettucePatch,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            },
        ],
    };
    let before = game.clone();
    for invalid in [
        FarmPlan::Sow { plantings: vec![] },
        FarmPlan::Sow {
            plantings: vec![Planting {
                site: SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: Crop::Grain,
            }],
        },
        FarmPlan::Sow {
            plantings: vec![Planting {
                site: SowSite::Card {
                    card: CardId::PotatoDibber,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            }],
        },
        FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0
                    },
                    crop: Crop::Vegetable
                };
                2
            ],
        },
    ] {
        assert!(
            game.apply(
                "invalid",
                Command::ChooseFarm {
                    construction_payment: None,
                    decline_hedge_keeper: false,
                    wood_substitution: None,
                    wood_carver: None,
                    renovation_cost: None,
                    player: 0,
                    plan: invalid,
                    room_costs: vec![]
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    assert!(game.legal_actions().contains(&Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        renovation_cost: None,
        player: 0,
        plan: plan.clone(),
        room_costs: vec![]
    }));
    choose(&mut game, plan);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Grain, 1)]));
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Vegetable, 3)])
    );
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 6);
    let fact = game
        .state
        .trace
        .iter()
        .find(|event| event.stage == Stage::FarmBody)
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert_eq!(
        fact.result
            .as_ref()
            .unwrap()
            .sow
            .as_ref()
            .unwrap()
            .stacks
            .len(),
        3
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event
                .operation
                .as_ref()
                .is_some_and(|op| op.target == "goods-pay" || op.target == "goods-receive"))
            .count(),
        0
    );
    let facts = game.card_farm_facts(0);
    assert_eq!(
        (
            facts.fields,
            facts.planted_fields,
            facts.vegetable_fields,
            facts.card_vegetable_fields
        ),
        (1, 1, 1, 2)
    );
}

#[test]
fn e_card_crop_fields_seed_shortage_and_stale_prepared_activation_are_atomic() {
    let mut game = fixture(&[], goods(&[(Good::Vegetable, 1)]));
    start(&mut game, "sow_and_bake");
    let before = game.clone();
    let mixed = FarmPlan::Sow {
        plantings: vec![
            Planting {
                site: SowSite::Card {
                    card: CardId::Beanfield,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            },
            Planting {
                site: SowSite::Card {
                    card: CardId::LettucePatch,
                    slot: 0,
                },
                crop: Crop::Vegetable,
            },
        ],
    };
    assert!(
        game.apply(
            "missing-seed",
            Command::ChooseFarm {
                construction_payment: None,
                decline_hedge_keeper: false,
                wood_substitution: None,
                wood_carver: None,
                renovation_cost: None,
                player: 0,
                plan: mixed,
                room_costs: vec![]
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: card_plan(CardId::Beanfield),
            room_costs: vec![],
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::FarmBody)
    });
    let pending = game.state.pending.as_mut().unwrap();
    let FarmStep::Operation { fact, .. } = &mut pending.farm_steps[pending.farm_step_index] else {
        panic!("sow operation")
    };
    fact.sow_sources[0].source = crate::occupation_sources::RuleSource::Physical {
        source: crate::occupation_sources::PhysicalRuleSource {
            activation_event_id: fact.sow_sources[0].source.activation_event_id() + 1,
            ..fact.sow_sources[0].source.physical()
        },
    };
    let before = game.clone();
    assert!(game.apply("stale-activation", Command::Advance).is_err());
    assert_eq!(game, before);
}

#[test]
fn e_card_crop_fields_mixed_sow_is_one_reaction_for_another_field_worker() {
    let mut game = fixture(&[], goods(&[(Good::Vegetable, 2)]));
    let owned = vec![
        CardId::Academic,
        CardId::Woodcutter,
        CardId::Beanfield,
        CardId::LettucePatch,
        CardId::PotatoDibber,
    ];
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = owned.clone();
    hands[1] = vec![CardId::FieldWorker];
    game.state.card_table = CardTable::new(hands).unwrap();
    for (owner, card) in owned
        .into_iter()
        .map(|card| (0, card))
        .chain([(1, CardId::FieldWorker)])
    {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &goods(&[(Good::Food, 100), (Good::Wood, 100)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, id).unwrap();
    }
    let before_food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    start(&mut game, "sow_and_bake");
    choose(
        &mut game,
        FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
                Planting {
                    site: SowSite::Card {
                        card: CardId::LettucePatch,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
            ],
        },
    );
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(before_food + 1))
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::FarmAfter
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.target == "crop-sow"))
            .count(),
        1
    );
}

#[test]
fn e_card_crop_fields_card_only_and_hobby_crop_maximum_resume_parent() {
    let mut game = fixture(
        &[CardId::HobbyFarmer],
        goods(&[(Good::Food, 10), (Good::Grain, 1)]),
    );
    let action = cards::GrantedAction::Sow {
        maximum_plantings: Some(1),
        crop: Some(Crop::Vegetable),
    };
    assert!(
        !game
            .granted_farm_choices_for_stock(
                0,
                &action,
                &goods(&[(Good::Vegetable, 3), (Good::Grain, 3)])
            )
            .is_empty()
    );
    assert!(game.granted_farm_choices_for_stock(0, &action, &goods(&[(Good::Vegetable, 3), (Good::Grain, 3)])).iter().all(|choice| matches!(&choice.plan, FarmPlan::Sow { plantings } if plantings.len()==1 && plantings.iter().all(|p| p.crop == Crop::Vegetable))));
    start(&mut game, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::HobbyFarmer,
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.space == "farm_grant" && p.stage == Stage::ActionChoice)
    });
    choose(&mut game, card_plan(CardId::Beanfield));
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 3);
    assert_eq!(game.state.players[0].farm.fields().len(), 0);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::HobbyFarmer)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Vegetable), None);
    assert!(game.state.lifecycle.is_empty());
}

#[test]
fn e_card_crop_fields_harvest_lists_stored_conversions_and_keeps_fresh_receipt() {
    let mut game = fixture(&[CardId::Windmill], goods(&[(Good::Vegetable, 1)]));
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Windmill,
            &goods(&[(Good::Wood, 3), (Good::Stone, 1)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    start(&mut game, "sow_and_bake");
    choose(&mut game, card_plan(CardId::LettucePatch));
    game.state.players[0].inventory = goods(&[(Good::Vegetable, 5), (Good::Grain, 2)]);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    drive(&mut game, |g| g.harvest_observation().is_some());
    let receipt = game.harvest_observation().unwrap();
    let conversions = game
        .raw_conversion_candidates(0)
        .into_iter()
        .chain(game.card_conversion_candidates(0))
        .collect::<Vec<_>>();
    assert!(
        conversions
            .iter()
            .any(|command| matches!(command, Command::ConvertRaw { .. }))
    );
    assert!(
        conversions
            .iter()
            .any(|command| matches!(command, Command::ConvertCard { .. }))
    );
    assert!(game.legal_actions_for(1).unwrap().is_empty());
    for command in conversions {
        // Every accepted ordinary conversion must also be visible to humans and bots.
        let mut trial = game.clone();
        trial.apply("stored-crop", command.clone()).unwrap();
        assert!(
            game.legal_actions().contains(&command),
            "missing {command:?}"
        );
        assert!(game.observe(0).unwrap().legal_actions.contains(&command));
        assert!(
            game.observe_bot(0)
                .unwrap()
                .legal_actions
                .contains(&command)
        );
        drive(&mut trial, |g| g.harvest_observation().is_some());
        assert_eq!(trial.harvest_observation(), Some(receipt.clone()));
        assert_eq!(
            trial.lifecycle_observation().unwrap().holding,
            goods(&[(Good::Vegetable, 1)])
        );
        let food = trial.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        let vegetables = trial.state.players[0]
            .inventory
            .get(&Good::Vegetable)
            .copied()
            .unwrap_or(0);
        apply(
            &mut trial,
            Command::ChooseHarvest {
                player: 0,
                receipt: receipt.receipt,
                choice: HarvestUse::ConvertToFood4,
            },
        );
        drive(&mut trial, |g| {
            g.state.players[0].inventory.get(&Good::Food) == Some(&(food + 4))
        });
        assert_eq!(
            trial.state.players[0]
                .inventory
                .get(&Good::Vegetable)
                .copied()
                .unwrap_or(0),
            vegetables
        );
    }
}

#[test]
fn e_card_crop_fields_lettuce_receipt_food_keep_retry_undo_and_stale_quote() {
    for choice in [HarvestUse::KeepVegetable, HarvestUse::ConvertToFood4] {
        let mut game = fixture(&[CardId::Spices], goods(&[(Good::Vegetable, 1)]));
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::Spices,
                &Inventory::new(),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, id).unwrap();
        start(&mut game, "sow_and_bake");
        choose(&mut game, card_plan(CardId::LettucePatch));
        game.state.players[0].inventory = goods(&[(Good::Vegetable, 5)]);
        game.state.round = 4;
        game.state.phase = Phase::WorkPhaseComplete;
        game.state.current_player = None;
        drive(&mut game, |g| g.harvest_observation().is_some());
        let harvest = game.harvest_observation().unwrap();
        assert_eq!(game.decision_player(), Some(0));
        assert!(game.legal_actions_for(1).unwrap().is_empty());
        let before = game.clone();
        let mut stale = harvest.receipt;
        stale.harvest_event_id += 1;
        assert!(
            game.apply(
                "stale",
                Command::ChooseHarvest {
                    player: 0,
                    receipt: stale,
                    choice
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
        let command = Command::ChooseHarvest {
            player: 0,
            receipt: harvest.receipt,
            choice,
        };
        let transition = game.apply("fresh", command.clone()).unwrap();
        let after_choice = game.clone();
        assert_eq!(game.apply("fresh", command).unwrap(), transition);
        assert_eq!(game, after_choice);
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        let received = |g: &Game| match choice {
            HarvestUse::KeepVegetable => {
                g.state.players[0].inventory.get(&Good::Vegetable) == Some(&6)
            }
            HarvestUse::ConvertToFood4 => g.state.players[0].inventory.get(&Good::Food) == Some(&4),
        };
        drive(&mut game, received);
        drive(&mut restored, received);
        assert_eq!(game.state, restored.state);
        assert_eq!(game.state.players[0].card_crops.vegetable_count(), 2);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            if choice == HarvestUse::ConvertToFood4 {
                4
            } else {
                0
            }
        );
        let decision = game
            .record()
            .commands
            .iter()
            .find_map(|entry| match &entry.command {
                RecordDecision::ChooseHarvest {
                    source_card,
                    choice,
                    ..
                } => Some((*source_card, *choice)),
                _ => None,
            })
            .unwrap();
        assert_eq!(decision, (CardId::LettucePatch, choice));
        let public = serde_json::to_string(&game.record()).unwrap();
        assert!(
            !public.contains("activation_event_id")
                && !public.contains("harvest_event_id")
                && !public.contains("\"stack\"")
        );
        apply(&mut game, Command::Undo { player: 0 });
        assert_eq!(game.state, before.state);
    }
}

#[test]
fn e_card_crop_fields_depleted_lettuce_keeps_its_current_receipt_conversion() {
    let mut game = fixture(&[], Inventory::new());
    let source_permission = game
        .state
        .card_table
        .rule_source(0, CardId::LettucePatch)
        .unwrap();
    let source = game.state.players[0]
        .card_crops
        .sow(source_permission, 0, Crop::Vegetable, 0)
        .unwrap();
    game.state.players[0].card_crops.harvest(source).unwrap();
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    drive(&mut game, |g| g.harvest_observation().is_some());
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 0);
    let receipt = game.harvest_observation().unwrap().receipt;
    apply(
        &mut game,
        Command::ChooseHarvest {
            player: 0,
            receipt,
            choice: HarvestUse::ConvertToFood4,
        },
    );
    drive(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Food) == Some(&4)
    });
    assert!(game.validate_crop_source(0, source).is_err());
    let next = game.state.players[0]
        .card_crops
        .sow(source_permission, 0, Crop::Vegetable, 0)
        .unwrap();
    assert_ne!(next, source);
}

#[test]
fn e_card_crop_fields_return_stops_future_crops_but_keeps_received_goods() {
    let mut game = fixture(&[CardId::MadonnaStatue], goods(&[(Good::Vegetable, 2)]));
    start(&mut game, "sow_and_bake");
    choose(
        &mut game,
        FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
                Planting {
                    site: SowSite::Card {
                        card: CardId::LettucePatch,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
            ],
        },
    );
    let old_sources = game.harvest_sources(0);
    game.state.players[0].inventory = goods(&[(Good::Vegetable, 5)]);
    game.state.current_player = Some(0);
    start(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::MadonnaStatue,
            cost: CostChoice::ReturnImprovements {
                cards: vec![CardId::Beanfield, CardId::LettucePatch],
            },
        },
    );
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 0);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&5)
    );
    assert!(game.harvest_sources(0).is_empty());
    assert!(
        game.legal_sow_plans(0, &game.state.players[0].inventory, None)
            .is_empty()
    );
    assert_eq!(game.card_farm_facts(0).card_vegetable_fields, 0);
    assert!(
        old_sources
            .into_iter()
            .all(|source| game.validate_crop_source(0, source).is_err())
    );
}

#[test]
fn e_card_crop_fields_score_and_confirmed_prerequisites_keep_physical_counts() {
    let mut game = fixture(&[CardId::SchnapsDistillery], goods(&[(Good::Vegetable, 2)]));
    let before = game.state.players[0].farm.clone();
    start(&mut game, "sow_and_bake");
    choose(
        &mut game,
        FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
                Planting {
                    site: SowSite::Card {
                        card: CardId::LettucePatch,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
            ],
        },
    );
    assert_eq!(game.state.players[0].farm, before);
    let facts = game.card_farm_facts(0);
    assert_eq!(
        (
            facts.fields,
            facts.planted_fields,
            facts.card_vegetable_fields
        ),
        (0, 0, 2)
    );
    let owned = game
        .state
        .card_table
        .owned(0)
        .unwrap()
        .iter()
        .copied()
        .collect::<Vec<_>>();
    let context = cards::PlayContext {
        inventory: &game.state.players[0].inventory,
        owned_cards: &owned,
        occupations: 3,
        other_player_occupations: &[0; 4],
        farm: facts,
        occupation_food_cost: None,
        round: 1,
    };
    assert!(cards::quote_play(CardId::HerbGarden, &context, CostChoice::Resources).is_ok());
    assert!(cards::quote_play(CardId::StrawberryPatch, &context, CostChoice::Resources).is_ok());
    assert!(cards::quote_play(CardId::Hayrick, &context, CostChoice::Resources).is_err());
    assert_eq!(
        cards::on_play_with_facts(
            CardId::PlentifulFields,
            1,
            cards::OnPlayFacts {
                well_has_goblet: false,
                farm: facts,
                active_ploughs: 0,
                uniquely_fewest_occupations: false,
                first_occupation_play: false,
                timing: cards::CardPlayTiming::Ordinary,
            }
        )
        .unwrap(),
        vec![]
    );
    let score = game.calculate_outcome();
    assert_eq!(score.scores[0].farm.vegetables, 4);
    assert_eq!(score.scores[0].farm.fields, -1);
    assert_eq!(score.scores[0].farm.unused_cells, -13);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::SchnapsDistillery,
            &goods(&[
                (Good::Food, 100),
                (Good::Wood, 100),
                (Good::Stone, 100),
                (Good::Vegetable, 100),
            ]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, id).unwrap();
    assert_eq!(
        game.calculate_outcome().scores[0].cards - score.scores[0].cards,
        4
    );
}

#[test]
fn i_cost_straw_requires_current_grain_fields_and_excludes_card_vegetables() {
    let mut game = fixture(&[CardId::StrawThatchedRoof], goods(&[(Good::Grain, 3)]));
    let cells: Vec<_> = (7..=9).map(|n| CellId::try_from(n).unwrap()).collect();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: cells.clone(),
        })
        .unwrap()
        .0;
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Sow {
            plantings: cells
                .iter()
                .map(|&cell| Planting {
                    site: SowSite::FarmCell { cell },
                    crop: Crop::Grain,
                })
                .collect(),
        })
        .unwrap()
        .0;
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Beanfield)
        .unwrap();
    game.state.players[0]
        .card_crops
        .sow(source, 0, Crop::Vegetable, 0)
        .unwrap();
    let quote = |game: &Game| {
        game.state.card_table.prepare_play_with_conditions(
            0,
            CardId::StrawThatchedRoof,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            1,
        )
    };
    assert_eq!(game.card_farm_facts(0).grain_fields, 3);
    assert!(quote(&game).is_ok());
    for _ in 0..3 {
        game.state.players[0].farm.harvest_fields();
    }
    assert_eq!(game.card_farm_facts(0).grain_fields, 0);
    assert_eq!(game.card_farm_facts(0).fields, 3);
    assert_eq!(game.card_farm_facts(0).card_vegetable_fields, 1);
    assert!(quote(&game).is_err());
}
