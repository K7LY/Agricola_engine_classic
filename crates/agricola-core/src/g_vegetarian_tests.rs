use super::*;
fn vegetarian() -> CardId {
    CardId::try_from(108057).unwrap()
}
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("vegetarian-{}", game.ledger.len()), command)
        .unwrap();
}
fn drain(game: &mut Game) {
    for _ in 0..200 {
        if game.state.lifecycle.is_empty()
            || game.feeding_observation().is_some()
            || game.baking_observation().is_some()
        {
            return;
        }
        if let Some(timing) = game.timing_observation() {
            if let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
            {
                apply(
                    game,
                    Command::ChooseEffect {
                        player: timing.player,
                        key: choice.key,
                    },
                );
            } else {
                apply(
                    game,
                    Command::FinishTiming {
                        player: timing.player,
                    },
                );
            }
        } else {
            apply(game, Command::Advance);
        }
    }
    panic!("vegetarian conversion did not settle");
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let stock = goods(&[
        (Good::Wood, 30),
        (Good::Clay, 30),
        (Good::Stone, 30),
        (Good::Reed, 30),
        (Good::Food, 30),
        (Good::Grain, 10),
        (Good::Vegetable, 10),
    ]);
    let prepared = game
        .state
        .card_table
        .prepare_play(owner, card, &stock, CostChoice::Resources, fee, 1)
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
}
fn fixture_with(active: &[CardId]) -> Game {
    let mut game = Game::new(11, 0).unwrap();
    let hand = active
        .iter()
        .copied()
        .chain([vegetarian(), CardId::JackOfAllTrades])
        .filter(|&card| cards::metadata(card).kind != cards::CardKind::MajorImprovement)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    game.state.card_table = CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    for &card in active {
        activate(&mut game, 0, card);
    }
    game.state.players[0].inventory =
        goods(&[(Good::Grain, 2), (Good::Vegetable, 2), (Good::Food, 4)]);
    game.state.round = 4;
    game.state.phase = Phase::Feeding;
    game.state.pending = None;
    game.state.current_player = Some(0);
    let harvest = game.operation("harvest", None).unwrap();
    game.state.round_context.harvest_id = Some(harvest.event_id);
    let feeding = game
        .operation("harvest-feeding", Some(harvest.event_id))
        .unwrap();
    game.state.lifecycle = std::collections::VecDeque::from([LifecycleStep::new(
        Phase::Feeding,
        4,
        &feeding,
        None,
        Some(0),
        rounds::LifecycleEffect::AwaitFeed { player: 0 },
    )]);
    game.refresh_lifecycle_state();
    game
}
fn fixture() -> Game {
    fixture_with(&[vegetarian()])
}
fn selection(card: CardId, recipe_index: usize) -> conversion_batches::CardConversionSelection {
    conversion_batches::CardConversionSelection {
        card,
        recipe_index,
        units: 1,
    }
}
#[test]
fn g_vegetarian_has_the_actual_one_player_occupation_definition() {
    let card = cards::card(vegetarian()).expect("Vegetarian executes");
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
    assert_eq!(cards::metadata(vegetarian()).min_players, Some(1));
}
#[test]
fn g_vegetarian_raw_crop_conversion_receives_separate_extra_food() {
    for good in [Good::Grain, Good::Vegetable] {
        let mut game = fixture();
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good,
                amount: 1,
            },
        );
        drain(&mut game);
        assert_eq!(game.state.players[0].inventory[&good], 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
        assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result, Some(rounds::LifecycleResult::Conversion { input, output, .. }) if input == &goods(&[(good, 1)]) && output == &goods(&[(Good::Food, 1)]))));
    }
}

#[test]
fn g_vegetarian_mixed_batch_rewards_only_the_crop_input_that_actually_produced_food() {
    let mut game = fixture_with(&[vegetarian(), CardId::SeedMaster, CardId::CookingHearth4]);
    let vegetable_recipe = cards::card(CardId::CookingHearth4)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Vegetable))
        .unwrap();
    apply(
        &mut game,
        Command::ConvertCardBatch {
            player: 0,
            selections: vec![
                selection(CardId::SeedMaster, 0),
                selection(CardId::CookingHearth4, vegetable_recipe),
            ],
        },
    );
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 7);
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.boundary.is_none())
        .filter_map(|event| match &event.result {
            Some(rounds::LifecycleResult::AbilityReceipt { source, goods, .. })
                if source.card() == vegetarian() =>
            {
                Some(goods)
            }
            _ => None,
        })
        .collect();
    assert_eq!(receipts, vec![&goods(&[(Good::Food, 1)])]);
}
#[test]
fn g_vegetarian_beer_museum_receives_one_food_now_and_six_once_at_next_owner_field() {
    for batch in [false, true] {
        let mut game = fixture_with(&[vegetarian(), CardId::BeerMuseum]);
        let command = if batch {
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![selection(CardId::BeerMuseum, 0)],
            }
        } else {
            Command::ConvertCard {
                player: 0,
                card: CardId::BeerMuseum,
                recipe_index: 0,
                units: 1,
            }
        };
        let before = game.state.clone();
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let accepted = game.apply("vegetarian-museum", command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("vegetarian-museum", command.clone()).unwrap(),
            accepted
        );
        assert_eq!(game, once);
        assert_eq!(saved.apply("vegetarian-museum", command).unwrap(), accepted);
        drain(&mut game);
        drain(&mut saved);
        assert_eq!(game, saved);
        assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
        let promise = game.state.deferred_conversion_outputs[0].clone();
        let bonus: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter_map(|event| match &event.result {
                Some(rounds::LifecycleResult::AbilityReceipt { source, goods, .. })
                    if source.card() == vegetarian() =>
                {
                    Some((source, goods))
                }
                _ => None,
            })
            .collect();
        assert_eq!(bonus.len(), 1);
        assert_eq!(bonus[0].0.trigger_event_id, promise.conversion.event_id);
        assert_eq!(bonus[0].1, &goods(&[(Good::Food, 1)]));
        apply(&mut saved, Command::Undo { player: 0 });
        assert!(saved.state == before);
        game.state.round = 5;
        game.state.phase = Phase::Work;
        game.state.current_player = None;
        let field = game.operation("harvest-field", None).unwrap();
        game.state.lifecycle = std::collections::VecDeque::from([LifecycleStep::new(
            Phase::Work,
            5,
            &field,
            None,
            Some(0),
            rounds::LifecycleEffect::DispatchDeferredConversionOutputs { owner: Some(0) },
        )]);
        drain(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 11);
        assert!(game.state.deferred_conversion_outputs.is_empty());
        let bonus_count = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.card() == vegetarian())).count();
        assert_eq!(bonus_count, 1);
    }
}
#[test]
fn g_vegetarian_all_cooking_recipe_kinds_reject_animals_and_keep_nonfood_animal_exchange() {
    let game = fixture_with(&[vegetarian(), CardId::CookingHearth4, CardId::ClayOven]);
    let stock = goods(&[
        (Good::Sheep, 3),
        (Good::Boar, 3),
        (Good::Cattle, 3),
        (Good::Grain, 3),
        (Good::Vegetable, 3),
    ]);
    let owner_cards: Vec<_> = game
        .state
        .card_table
        .rule_cards(0)
        .unwrap()
        .into_iter()
        .collect();
    for card in [
        CardId::CookingHearth4,
        CardId::MinorCookingHearth,
        CardId::StoneKitchen,
        CardId::Steamer,
        CardId::MeatSeller,
        CardId::Butcher,
        CardId::Barbecue,
    ] {
        for (index, recipe) in cards::card(card).unwrap().conversions.iter().enumerate() {
            if crate::animal_actions::has_animals(&recipe.input_per_unit) {
                let context = cards::ConversionContext {
                    inventory: &stock,
                    owner_cards: &owner_cards,
                    cards_in_play: &owner_cards,
                    target: recipe.trigger.target,
                    boundary: Boundary::During,
                    breeding: false,
                    birth_settlement: false,
                    used_input: 0,
                    forbid_animal_to_food: true,
                    vegetable_food_reduction: 0,
                };
                assert_eq!(
                    cards::quote_conversion(card, index, 1, &context),
                    Err(cards::CardError::ForbiddenConversion),
                    "{card:?} recipe {index}"
                );
            }
        }
    }
    let context = cards::ConversionContext {
        inventory: &stock,
        owner_cards: &owner_cards,
        cards_in_play: &owner_cards,
        target: cards::Target::Game,
        boundary: Boundary::During,
        breeding: false,
        birth_settlement: false,
        used_input: 0,
        forbid_animal_to_food: true,
        vegetable_food_reduction: 0,
    };
    let keeper = cards::card(CardId::SheepFarmer).unwrap();
    let recipe = keeper
        .conversions
        .iter()
        .position(|recipe| {
            crate::animal_actions::has_animals(&recipe.input_per_unit)
                && !recipe.output_per_unit.contains_key(&Good::Food)
        })
        .unwrap();
    assert!(cards::quote_conversion(CardId::SheepFarmer, recipe, 1, &context).is_ok());
}

#[test]
fn g_vegetarian_late_activation_rejects_admitted_scalar_and_batch_cooking_atomically() {
    for batch in [false, true] {
        let mut game = fixture_with(&[CardId::CookingHearth4]);
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        let recipe = cards::card(CardId::CookingHearth4)
            .unwrap()
            .conversions
            .iter()
            .position(|recipe| recipe.input_per_unit.contains_key(&Good::Sheep))
            .unwrap();
        let command = if batch {
            Command::ConvertCardBatch {
                player: 0,
                selections: vec![selection(CardId::CookingHearth4, recipe)],
            }
        } else {
            Command::ConvertCard {
                player: 0,
                card: CardId::CookingHearth4,
                recipe_index: recipe,
                units: 1,
            }
        };
        apply(&mut game, command);
        for _ in 0..20 {
            if game.state.lifecycle.front().is_some_and(|step| {
                matches!(
                    step.effect,
                    rounds::LifecycleEffect::ConvertCard { .. }
                        | rounds::LifecycleEffect::ConvertCardBatch { .. }
                )
            }) {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        activate(&mut game, 0, vegetarian());
        let before = game.clone();
        assert!(
            game.apply("vegetarian-cooking-forbidden-at-body", Command::Advance)
                .is_err()
        );
        assert_eq!(game, before);
        assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
    }
}
#[test]
fn g_vegetarian_borrowed_bonus_and_cooking_ban_end_with_the_same_lease() {
    let mut game = fixture_with(&[]);
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![vegetarian()],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, 0, CardId::JackOfAllTrades);
    activate(&mut game, 0, CardId::CookingHearth4);
    activate(&mut game, 1, vegetarian());
    let event_id = game.allocate_id().unwrap();
    let lease = occupation_sources::OccupationLease {
        source: occupation_sources::BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(1, vegetarian())
                .unwrap(),
            event_id,
        },
        expiry: occupation_sources::LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0,
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    let sheep = cards::card(CardId::CookingHearth4)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Sheep))
        .unwrap();
    assert!(
        game.card_conversion_quote(0, CardId::CookingHearth4, sheep, 1)
            .is_err()
    );
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        },
    );
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 6);
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.source == occupation_sources::RuleSource::Borrowed { source: lease.source })));
    assert_eq!(
        game.state.card_table.expire_occupation_lease(lease.expiry),
        Some(lease)
    );
    assert!(
        game.card_conversion_quote(0, CardId::CookingHearth4, sheep, 1)
            .is_ok()
    );
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        },
    );
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 7);
}
#[test]
fn g_vegetarian_deactivation_removes_bonus_but_keeps_lifetime_cooking_ban() {
    for discarded in [false, true] {
        let mut game = fixture_with(&[vegetarian(), CardId::CookingHearth4]);
        game.state.players[0].inventory.insert(Good::Sheep, 1);
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 1,
            },
        );
        drain(&mut game);
        if discarded {
            activate(&mut game, 0, CardId::JackOfAllTrades);
            assert!(
                !game
                    .state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&vegetarian())
            );
        } else {
            let source = game
                .state
                .card_table
                .physical_rule_source(0, vegetarian())
                .unwrap();
            let cause = game.allocate_id().unwrap();
            game.state
                .card_table
                .deactivate_occupation(0, vegetarian(), source.activation_event_id, cause)
                .unwrap();
        }
        let recipe = cards::card(CardId::CookingHearth4)
            .unwrap()
            .conversions
            .iter()
            .position(|recipe| recipe.input_per_unit.contains_key(&Good::Sheep))
            .unwrap();
        assert!(
            game.card_conversion_quote(0, CardId::CookingHearth4, recipe, 1)
                .is_err()
        );
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 1,
            },
        );
        drain(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 7);
    }
}

#[test]
fn g_vegetarian_early_riser_cannot_keep_an_unhoused_lamb_by_cooking_it() {
    let mut game = fixture_with(&[vegetarian(), CardId::EarlyRiser, CardId::Fireplace2]);
    let cell = farm::CellId::new(2, 0).unwrap();
    game.state.players[0].farm = Farm::new()
        .plan(farm::FarmPlan::Fence {
            edges: cell.edges().into_iter().collect(),
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Sheep, 2);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    game.state.players[0].housing = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap()
    .placements;
    game.state.lifecycle.clear();
    game.state.pending = None;
    game.state.round_context.harvest_id = None;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for _ in 0..500 {
        if game
            .breeding_observation()
            .is_some_and(|observation| observation.player == 0)
        {
            let lamb = Command::ChooseEarlyBreeding {
                player: 0,
                offspring: goods(&[(Good::Sheep, 1)]),
            };
            assert!(!game.legal_actions().contains(&lamb));
            let before = game.clone();
            assert!(game.apply("vegetarian-forbidden-lamb", lamb).is_err());
            assert_eq!(game, before);
            let none = Command::ChooseEarlyBreeding {
                player: 0,
                offspring: Inventory::new(),
            };
            assert!(game.legal_actions().contains(&none));
            apply(&mut game, none);
            assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
            return;
        }
        normal_progress(&mut game);
    }
    panic!("early breeding did not appear");
}

fn normal_progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                },
            )
    } else if let Some(feeding) = game.feeding_observation() {
        Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        }
    } else {
        let actions = game.legal_actions();
        actions.iter().find(|command| matches!(command, Command::ChooseTravelingPlayers { .. } | Command::FinishAction { .. })).cloned()
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["forest", "reed_bank", "fishing", "day_laborer", "p5_reed_stone_wood", "p5_build_room_or_traveling_players", "starting_player", "p5_wood_4", "clay_pit"].contains(&space.as_str()))).cloned())
            .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
    };
    apply(game, command);
}
fn normal_until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..2000 {
        if ready(game) {
            return;
        }
        assert!(game.state.round <= 3, "short Vegetarian integration");
        normal_progress(game);
    }
    panic!("short Vegetarian continuation");
}
fn normal_place(game: &mut Game, space: &str) {
    normal_until(game, |g| {
        g.legal_actions().iter().any(|command| matches!(command, Command::Place { player: 0, space: available, .. } if available == space))
    });
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, space: available, .. } if available == space)).unwrap();
    apply(game, command);
}
#[test]
fn g_vegetarian_normal_deal_actual_cooking_ban_and_raw_bonus_save_retry_undo_public_record() {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G], None)
                .unwrap()
                .hands[0]
                .contains(&vegetarian())
                && shuffled_round_order(seed)[..2].contains(&"major_or_minor".to_owned())
                && shuffled_round_order(seed)[..2].contains(&"sheep".to_owned())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G]).unwrap();
    normal_place(&mut game, "occupation");
    let card = Command::ChooseCard {
        player: 0,
        card: vegetarian(),
        cost: CostChoice::Resources,
    };
    normal_until(&mut game, |g| g.legal_actions().contains(&card));
    apply(&mut game, card);
    normal_place(&mut game, "p5_clay_3");
    normal_place(&mut game, "major_or_minor");
    let card = Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost: CostChoice::Resources,
    };
    normal_until(&mut game, |g| g.legal_actions().contains(&card));
    apply(&mut game, card);
    normal_place(&mut game, "sheep");
    normal_place(&mut game, "grain_seeds");
    normal_until(&mut game, |g| {
        g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
            && g.state.current_player == Some(0)
    });
    assert_eq!(game.state.round, 3);
    assert!(
        game.state.players[0]
            .inventory
            .get(&Good::Sheep)
            .is_some_and(|amount| *amount > 0)
    );
    let sheep = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Sheep))
        .unwrap();
    let forbidden = Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: sheep,
        units: 1,
    };
    let before = game.clone();
    assert!(!game.legal_actions().contains(&forbidden));
    assert!(game.apply("normal-cooking-ban", forbidden.clone()).is_err());
    assert_eq!(game, before);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(saved.apply("normal-cooking-ban", forbidden).is_err());
    assert_eq!(game, saved);
    let before = game.state.clone();
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let command = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    let accepted = game
        .apply("normal-vegetarian-raw", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-vegetarian-raw", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("normal-vegetarian-raw", command).unwrap(),
        accepted
    );
    drain(&mut game);
    drain(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food + 2))
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(
        !serde_json::to_string(&record)
            .unwrap()
            .contains("activation_event_id")
    );
    assert!(record.replay().unwrap().game().state == game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before);
}
#[test]
fn g_vegetarian_action_artist_cannot_offer_an_animal_to_food_ability() {
    let mut game = fixture_with(&[vegetarian(), CardId::ActionArtist]);
    game.state.lifecycle.clear();
    game.state.round = 1;
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_build_room_or_traveling_players".into(),
        },
    );
    for _ in 0..100 {
        if game
            .legal_actions()
            .contains(&Command::ChooseTravelingPlayers { player: 0 })
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    for _ in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        if let Some(timing) = game.timing_observation() {
            assert!(
                timing
                    .choices
                    .iter()
                    .all(|choice| choice.source_card != CardId::ActionArtist)
            );
        }
        normal_progress(&mut game);
    }
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
}

#[test]
fn g_vegetarian_actual_oven_baking_rewards_consumed_grain_once() {
    let mut game = fixture_with(&[vegetarian(), CardId::ClayOven]);
    let cause = game.operation("card-play", None).unwrap();
    game.offer_oven_bake(0, CardId::ClayOven, cause, None)
        .unwrap();
    apply(
        &mut game,
        Command::BeginBake {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 1,
        },
    );
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
    apply(&mut game, Command::FinishBake { player: 0 });
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
}
#[test]
fn g_vegetarian_allows_actual_milk_food_without_consuming_or_rewarding_cattle() {
    let mut game = fixture_with(&[vegetarian(), CardId::Woodcutter, CardId::MilkingStool]);
    game.state.players[0].inventory.insert(Good::Cattle, 2);
    game.state.phase = Phase::Harvest;
    game.state.current_player = None;
    let field = game
        .operation("harvest-field", game.state.round_context.harvest_id)
        .unwrap();
    game.state.lifecycle = [Boundary::Start, Boundary::During, Boundary::End]
        .into_iter()
        .map(|boundary| {
            LifecycleStep::new(
                Phase::Harvest,
                4,
                &field,
                Some(boundary),
                Some(0),
                rounds::LifecycleEffect::None,
            )
        })
        .collect();
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Cattle], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 5);
    assert!(game.state.lifecycle_trace.iter().all(|event| !matches!(&event.result, Some(rounds::LifecycleResult::AbilityReceipt { source, .. }) if source.card() == vegetarian())));
}
