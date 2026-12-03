use super::*;

fn museum() -> CardId {
    CardId::try_from(112005).unwrap()
}

#[test]
fn beer_museum_registers_its_actual_printed_cost_prerequisite_and_points() {
    let card = cards::card(museum()).expect("Beer Museum executes");
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 2), (Good::Clay, 2)])
        }
    );
    assert_eq!(
        card.prerequisite,
        cards::Prerequisite::OwnedGrain { minimum: 2 }
    );
    assert_eq!(card.printed_points, 2);
    assert!(!cards::has_bread_icon(museum()));
}

#[test]
fn beer_museum_prerequisite_counts_personal_physical_and_card_grain() {
    let mut base = Game::new(11, 0).unwrap();
    base.state.card_table = CardTable::new([
        vec![museum(), CardId::Academic, CardId::Acreage],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let play_stock = goods(&[(Good::Food, 10), (Good::Wood, 10), (Good::Clay, 10)]);
    for card in [CardId::Academic, CardId::Acreage] {
        let prepared = base
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &play_stock,
                CostChoice::Resources,
                base.card_play_conditions(0, Some(0)),
                1,
            )
            .unwrap();
        let event = base.allocate_id().unwrap();
        let farm = base.card_farm_facts(0);
        base.state
            .card_table
            .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    let cell = farm::CellId::try_from(2).unwrap();
    let mut planted = Farm::new()
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap()
        .0
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap()
        .0;
    planted.harvest_fields();
    planted.harvest_fields();
    let source = base
        .state
        .card_table
        .rule_source(0, CardId::Acreage)
        .unwrap();
    let stack = base.state.players[0]
        .card_crops
        .sow(source, 0, farm::Crop::Grain, 0)
        .unwrap();
    base.state.players[0].card_crops.harvest(stack).unwrap();
    base.state.players[0].card_crops.harvest(stack).unwrap();
    let planted_cards = base.state.players[0].card_crops.clone();
    base.state.players[0].card_crops = Default::default();
    for (personal, physical, card_field, expected) in [
        (1, false, false, false),
        (2, false, false, true),
        (0, true, false, false),
        (0, false, true, false),
        (1, true, false, true),
        (1, false, true, true),
        (0, true, true, true),
    ] {
        let mut game = base.clone();
        if physical {
            game.state.players[0].farm = planted.clone();
        }
        if card_field {
            game.state.players[0].card_crops = planted_cards.clone();
        }
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Clay, 2)]);
        if personal > 0 {
            game.state.players[0]
                .inventory
                .insert(Good::Grain, personal);
        }
        let result = game.state.card_table.prepare_play_with_conditions(
            0,
            museum(),
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            1,
        );
        assert_eq!(
            result.is_ok(),
            expected,
            "personal={personal}, farm={physical}, card={card_field}"
        );
        if let Ok(prepared) = result {
            let event = game.allocate_id().unwrap();
            let farm = game.card_farm_facts(0);
            game.state
                .card_table
                .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
                .unwrap();
        }
    }
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("museum-{}", game.ledger.len()), command)
        .unwrap();
}
fn drain(game: &mut Game) {
    for _ in 0..200 {
        if game.state.lifecycle.is_empty() || game.feeding_observation().is_some() {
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
    panic!("museum lifecycle did not settle");
}
fn feeding_fixture(round: u8) -> Game {
    feeding_fixture_with(round, std::array::from_fn(|_| vec![]))
}
fn feeding_fixture_with(round: u8, mut extra: [Vec<CardId>; PLAYER_COUNT]) -> Game {
    let mut game = Game::new(11, 0).unwrap();
    extra[0].push(museum());
    game.state.card_table = CardTable::new(extra).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            museum(),
            &goods(&[(Good::Wood, 2), (Good::Clay, 2), (Good::Grain, 2)]),
            CostChoice::Resources,
            None,
            round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Grain, 2), (Good::Food, 4)]);
    game.state.round = round;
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
        round,
        &feeding,
        None,
        Some(0),
        rounds::LifecycleEffect::AwaitFeed { player: 0 },
    )]);
    game.refresh_lifecycle_state();
    game
}
fn convert() -> Command {
    Command::ConvertCardBatch {
        player: 0,
        selections: vec![conversion_batches::CardConversionSelection {
            card: museum(),
            recipe_index: 0,
            units: 1,
        }],
    }
}
fn queue_field(game: &mut Game, round: u8) {
    game.state.round = round;
    game.state.lifecycle.clear();
    game.state.pending = None;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    for _ in 0..500 {
        if game.state.lifecycle.front().is_some_and(|step| {
            (step.event.boundary.is_none()
                && step.event.operation.target == "deferred-conversion-fulfill")
                || (step.event.operation.target == "harvest-field"
                    && step.event.boundary == Some(Boundary::End))
        }) {
            return;
        }
        normal_progress(game);
    }
    panic!("actual harvest field did not appear");
}
#[test]
fn beer_museum_consumes_once_now_and_fulfills_exactly_one_six_food_promise_later() {
    let mut game = feeding_fixture_with(
        4,
        [
            vec![CardId::FishingRod, CardId::MadonnaStatue],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
    );
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::FishingRod,
            &goods(&[(Good::Wood, 1)]),
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            4,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    let before = game.state.clone();
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("museum-conversion", convert()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("museum-conversion", convert()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("museum-conversion", convert()).unwrap(),
        accepted
    );
    drain(&mut game);
    drain(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[(Good::Grain, 1), (Good::Food, 4)])
    );
    assert_eq!(game.state.deferred_conversion_outputs.len(), 1);
    let output = &game.state.deferred_conversion_outputs[0];
    assert_eq!(output.goods, goods(&[(Good::Food, 6)]));
    assert_eq!(
        output.source,
        game.conversion_source(0, museum(), 0).unwrap()
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
        Some(rounds::LifecycleResult::CardConversionBatch { input, output, contributions, .. })
            if input == &goods(&[(Good::Grain, 1)]) && output.is_empty()
                && contributions.len() == 1 && contributions[0].deferred_output == goods(&[(Good::Food, 6)]))));
    let settled = game.clone();
    assert!(game.apply("museum-second-this-feeding", convert()).is_err());
    assert_eq!(game, settled);
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before);
    let mut returned = game.clone();
    let prepared = returned
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::MadonnaStatue,
            &returned.state.players[0].inventory,
            CostChoice::ReturnImprovements {
                cards: vec![museum(), CardId::FishingRod],
            },
            returned.card_play_conditions(0, None),
            5,
        )
        .unwrap();
    let event = returned.allocate_id().unwrap();
    let farm = returned.card_farm_facts(0);
    returned
        .state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    assert!(returned.state.card_table.rule_source(0, museum()).is_none());
    queue_field(&mut returned, 7);
    drain(&mut returned);
    assert_eq!(
        returned.state.players[0].inventory.get(&Good::Food),
        Some(&10)
    );
    assert!(returned.state.deferred_conversion_outputs.is_empty());
    queue_field(&mut game, 7);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("museum-delivery", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("museum-delivery", Command::Advance).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("museum-delivery", Command::Advance).unwrap(),
        accepted
    );
    drain(&mut game);
    drain(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
    assert!(game.state.deferred_conversion_outputs.is_empty());
    let fulfillment: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::DeferredConversionFulfillment { .. })
                )
        })
        .collect();
    assert_eq!(fulfillment.len(), 1);
    assert_eq!(
        fulfillment[0].operation.target,
        "deferred-conversion-fulfill"
    );
    queue_field(&mut game, 9);
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 10);
}
#[test]
fn beer_museum_quote_separates_immediate_and_deferred_food_without_bread_icon() {
    let game = feeding_fixture(4);
    let quote = cards::quote_conversion(
        museum(),
        0,
        1,
        &cards::ConversionContext {
            inventory: &game.state.players[0].inventory,
            owner_cards: &[museum()],
            cards_in_play: &[museum()],
            target: cards::Target::HarvestFeeding,
            boundary: Boundary::During,
            breeding: false,
            birth_settlement: false,
            used_input: 0,
            forbid_animal_to_food: false,
            vegetable_food_reduction: 0,
        },
    )
    .unwrap();
    assert_eq!(quote.input, goods(&[(Good::Grain, 1)]));
    assert!(quote.output.is_empty());
    assert_eq!(quote.deferred_output, goods(&[(Good::Food, 6)]));
}
#[test]
fn beer_museum_final_feeding_consumes_grain_without_inventing_another_harvest() {
    let mut game = feeding_fixture(14);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: museum(),
            recipe_index: 0,
            units: 1,
        },
    );
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 4);
    assert_eq!(game.state.deferred_conversion_outputs.len(), 1);
}

#[test]
fn beer_museum_waits_for_its_owners_almanac_field_phase_and_never_pays_twice() {
    for actor in [0, 1] {
        let mut hands: [Vec<CardId>; PLAYER_COUNT] = std::array::from_fn(|_| vec![]);
        hands[actor].push(CardId::Almanac);
        let mut game = feeding_fixture_with(4, hands);
        apply(&mut game, convert());
        drain(&mut game);
        game.state.round = 5;
        game.state.phase = Phase::Work;
        game.state.lifecycle.clear();
        game.state.pending = None;
        game.state.current_player = Some(actor);
        game.state.players[actor].inventory.insert(Good::Wood, 1);
        game.state.players[actor].inventory.insert(Good::Stone, 1);
        apply(
            &mut game,
            Command::Place {
                player: actor,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        let play = Command::ChooseCard {
            player: actor,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        };
        normal_until(&mut game, |game| game.legal_actions().contains(&play));
        apply(&mut game, play);
        normal_until(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food),
            Some(&if actor == 0 { 10 } else { 4 })
        );
        assert_eq!(
            game.state.deferred_conversion_outputs.len(),
            usize::from(actor == 1)
        );
        queue_field(&mut game, 7);
        drain(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&10));
        assert!(game.state.deferred_conversion_outputs.is_empty());
    }
}

#[test]
fn beer_museum_pays_once_during_owners_manure_field_phase() {
    let mut game = feeding_fixture_with(4, [vec![CardId::Manure], vec![], vec![], vec![], vec![]]);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![farm::CellId::try_from(2).unwrap()],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Sheep, 2);
    game.state.players[0].housing = livestock::recommend_housing(
        &game.effective_animal_capacities(0),
        &game.state.players[0].inventory,
    )
    .unwrap()
    .placements;
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::Manure,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            4,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
    apply(&mut game, convert());
    drain(&mut game);
    game.state.round = 5;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game.state.lifecycle.clear();
    game.state.pending = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    normal_until(&mut game, |game| {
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
    normal_until(&mut game, |game| {
        game.state.deferred_conversion_outputs.is_empty()
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&10));
    queue_field(&mut game, 7);
    drain(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&10));
    assert!(game.state.deferred_conversion_outputs.is_empty());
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
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Place { space, .. } if ["forest", "reed_bank", "fishing", "day_laborer", "p5_reed_stone_wood", "p5_build_room_or_traveling_players", "starting_player", "p5_wood_4", "p5_clay_3", "clay_pit", "grain_seeds", "plow_field"].contains(&space.as_str()) && (game.state.card_table.rule_source(0, museum()).is_some() || !["grain_seeds", "p5_wood_4", "p5_clay_3", "starting_player"].contains(&space.as_str())))).cloned())
            .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
    };
    apply(game, command);
}
fn normal_until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..3000 {
        if ready(game) {
            return;
        }
        assert!(
            game.state.round <= 7,
            "bounded first promised-food fulfillment: pending={:?} outputs={} stock={:?}",
            game.state.pending.as_ref().map(|pending| pending.stage),
            game.state.deferred_conversion_outputs.len(),
            game.state.players[0].inventory
        );
        normal_progress(game);
    }
    panic!("bounded Museum continuation");
}
#[test]
fn beer_museum_normal_deal_actual_conversion_and_next_field_save_retry_undo_public_record() {
    let seed = (0..300)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::G, Deck::Wa], None)
                .unwrap()
                .hands[0]
                .contains(&museum())
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::G, Deck::Wa]).unwrap();
    for space in [
        "grain_seeds",
        "p5_wood_4",
        "grain_seeds",
        "p5_clay_3",
        "starting_player",
    ] {
        normal_until(&mut game, |g| {
            g.state.lifecycle.is_empty() && g.state.pending.is_none() && g.state.current_player == Some(0) && g.legal_actions().iter().any(|command| matches!(command, Command::Place { player: 0, space: available, .. } if available == space))
        });
        let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, space: available, .. } if available == space)).unwrap();
        apply(&mut game, command);
        if space == "starting_player" {
            break;
        }
    }
    let card = Command::ChooseCard {
        player: 0,
        card: museum(),
        cost: CostChoice::Resources,
    };
    normal_until(&mut game, |g| g.legal_actions().contains(&card));
    apply(&mut game, card);
    normal_until(&mut game, |g| {
        g.state.round == 4
            && g.feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
    });
    let before = game.state.clone();
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let grain = game.state.players[0].inventory[&Good::Grain];
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.apply("normal-museum-convert", convert()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-museum-convert", convert()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("normal-museum-convert", convert()).unwrap(),
        accepted
    );
    drain(&mut game);
    drain(&mut saved);
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food
    );
    assert_eq!(game.state.players[0].inventory[&Good::Grain], grain - 1);
    assert_eq!(game.state.deferred_conversion_outputs.len(), 1);
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before);
    normal_until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && step.event.operation.target == "deferred-conversion-fulfill"
        })
    });
    assert_eq!(game.state.round, 7);
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game
        .apply("normal-museum-fulfill", Command::Advance)
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-museum-fulfill", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        saved
            .apply("normal-museum-fulfill", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food + 6))
    );
    assert!(game.state.deferred_conversion_outputs.is_empty());
    normal_until(&mut game, |g| {
        g.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    game.validate().unwrap();
    let record = game.record();
    assert!(
        !serde_json::to_string(&record)
            .unwrap()
            .contains("activation_event_id")
    );
    assert!(
        record.replay().unwrap().game().state == game.state,
        "public decisions reconstruct the next feeding decision"
    );
}
