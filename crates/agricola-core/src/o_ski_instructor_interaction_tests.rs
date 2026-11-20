//! Completed growth remains one operation across occupations, twins and round awards.
use super::*;
use crate::farm::FarmPlan;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("ski-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn key(game: &Game, card: CardId) -> Option<BoundaryKey> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .map(|choice| choice.key)
    })
}

fn next_command(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        if let Some(choice) = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::ChildProdigy)
        {
            return Command::ChooseEffectOption {
                player: timing.player,
                key: choice.key,
                option: EffectOption::PayThenReceive {
                    cost: goods(&[(Good::Wood, 2)]),
                    goods: Inventory::new(),
                },
            };
        }
        return timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    if let Some(feeding) = game.feeding_observation() {
        return Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        };
    }
    let legal = game.legal_actions();
    [
        "day_laborer",
        "fishing",
        "reed_bank",
        "clay_pit",
        "p5_clay_3",
        "grain_seeds",
        "p5_wood_4",
        "forest",
        "p5_reed_stone_wood",
        "plow_field",
    ]
    .into_iter()
    .find_map(|space| {
        legal.iter().find(
            |command| matches!(command, Command::Place { space: actual, .. } if actual == space),
        )
    })
    .cloned()
    .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_000 {
        if stop(game) {
            return;
        }
        let command = next_command(game);
        apply(game, command);
    }
    panic!("Ski Instructor interaction did not reach its boundary");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(player, Some(0)),
            game.state.round,
        )
        .unwrap();
    farm_actions::pay_inventory(
        &mut game.state.players[player].inventory,
        &prepared.quote().pay,
    )
    .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
}

fn fixture(owner: &[CardId], other: &[CardId]) -> Game {
    let mut game = Game::new(105_004, 0).unwrap();
    drive(&mut game, settled);
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => owner.to_vec(),
        1 => other.to_vec(),
        _ => vec![],
    }))
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 20), (Good::Wood, 12), (Good::Reed, 4)]);
    }
    game
}

fn add_room(game: &mut Game, player: usize) {
    let cell = game.state.players[player].farm.legal_room_cells()[0];
    let (farm, cost) = game.state.players[player]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[player].inventory, &cost).unwrap();
    game.state.players[player].farm = farm;
}

fn place(game: &mut Game, player: usize, space: &str) {
    let worker = game.state.players[player]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    let command = Command::Place {
        player,
        worker,
        space: space.into(),
    };
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
}

fn select_card(game: &mut Game, player: usize, card: CardId) {
    drive(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseCard { player: actor, card: selected, .. }
                if *actor == player && *selected == card)
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseCard { player: actor, card: selected, .. }
                if *actor == player && *selected == card)
        })
        .unwrap();
    apply(game, command);
}

fn activation(game: &Game) -> u64 {
    game.state
        .card_table
        .activation(CardId::SkiInstructor)
        .unwrap()
        .event_id
}

#[test]
fn o_ski_instructor_interaction_education_after_birth_stays_active_until_next_owner_birth() {
    let mut game = fixture(
        &[
            CardId::Magnate,
            CardId::CompulsoryEducation,
            CardId::SkiInstructor,
        ],
        &[CardId::VillageBeauty],
    );
    activate(&mut game, 0, CardId::Magnate);
    activate(&mut game, 0, CardId::CompulsoryEducation);
    activate(&mut game, 1, CardId::VillageBeauty);
    for player in 0..2 {
        add_room(&mut game, player);
    }
    game.state.round = 14;
    for space in ["family_growth_then_minor", "family_growth_without_room"] {
        if !game
            .state
            .spaces
            .iter()
            .any(|candidate| candidate.id == space)
        {
            game.state.spaces.push(round_space(space));
        }
    }
    place(&mut game, 0, "family_growth_then_minor");
    drive(&mut game, |game| {
        key(game, CardId::CompulsoryEducation).is_some()
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    let education = key(&game, CardId::CompulsoryEducation).unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: education,
        },
    );
    select_card(&mut game, 0, CardId::SkiInstructor);
    drive(&mut game, settled);
    let source = activation(&game);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source
        }),
        0
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    let instructor_food = game.state.players[0].inventory[&Good::Food];
    assert_eq!(instructor_food, 19);
    let beauty = game
        .during_ability_sources()
        .into_iter()
        .find(|(player, card, _)| *player == 1 && *card == CardId::VillageBeauty)
        .map(|(_, _, key)| Command::ChooseEffect { player: 1, key })
        .expect("the next player may grow at home");
    apply(&mut game, beauty);
    drive(&mut game, settled);
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        instructor_food + 1
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source
        }),
        0
    );
    game.state.current_player = Some(0);
    place(&mut game, 0, "family_growth_without_room");
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: source
        }),
        1
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
}

#[test]
fn o_ski_instructor_interaction_new_seed_seller_grain_can_fund_fee_without_begging() {
    let mut game = fixture(
        &[
            CardId::Woodcutter,
            CardId::CompulsoryEducation,
            CardId::SeedSeller,
        ],
        &[CardId::SkiInstructor],
    );
    activate(&mut game, 0, CardId::Woodcutter);
    activate(&mut game, 0, CardId::CompulsoryEducation);
    activate(&mut game, 1, CardId::SkiInstructor);
    add_room(&mut game, 0);
    game.state.players[0].inventory.insert(Good::Food, 1);
    game.state.players[0].inventory.remove(&Good::Grain);
    game.state.round = 14;
    if !game
        .state
        .spaces
        .iter()
        .any(|space| space.id == "family_growth_then_minor")
    {
        game.state
            .spaces
            .push(round_space("family_growth_then_minor"));
    }
    assert_eq!(game.state.round_starting_player, 0);
    place(&mut game, 0, "family_growth_then_minor");
    drive(&mut game, |game| {
        key(game, CardId::CompulsoryEducation).is_some()
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    let education = key(&game, CardId::CompulsoryEducation).unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: education,
        },
    );
    select_card(&mut game, 0, CardId::SeedSeller);
    let convert = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    let mut converted = false;
    for _ in 0..200 {
        let has_new_grain = game.state.players[0].inventory.get(&Good::Grain) == Some(&1);
        let legal = game.legal_actions();
        if has_new_grain && legal.contains(&convert) {
            apply(&mut game, convert.clone());
            converted = true;
            break;
        }
        if game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::CollectGrowthFood { .. }
            )
        }) {
            assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
            assert_eq!(
                game.state.players[0]
                    .inventory
                    .get(&Good::Food)
                    .copied()
                    .unwrap_or(0),
                0
            );
            assert!(game.state.trace.iter().any(|event| {
                event.stage == Stage::CardBody
                    && event.actor == 0
                    && event
                        .card
                        .as_ref()
                        .and_then(|card| card.result.as_ref())
                        .is_some_and(|result| result.card == CardId::SeedSeller)
            }));
            assert!(game.state.lifecycle_trace.iter().any(|event| {
                event.boundary.is_none() && matches!(&event.result,
                    Some(LifecycleResult::ImmediateCardReceipt { card: CardId::SeedSeller, from: GoodsSource::GeneralStock, goods: received, .. })
                        if received == &goods(&[(Good::Grain, 1)]))
            }));
            let mut probe = game.clone();
            let attempted = probe.apply("ski-new-grain-conversion-probe", convert.clone());
            assert!(
                legal.contains(&convert),
                "expected payer 0 to convert newly received Seed Seller Grain1 before the growth fee body; actual timing player {:?}, payer Food0/Grain1, ConvertRaw attempt: {attempted:?}",
                game.timing_observation().map(|timing| timing.player),
            );
        }
        let command = next_command(&game);
        apply(&mut game, command);
    }
    assert!(
        converted,
        "new grain must be convertible before collecting the fee"
    );
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[1].inventory[&Good::Food], 21);
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.boundary.is_none()
            && matches!(
                &event.result,
                Some(LifecycleResult::GrowthFoodTransfer {
                    payer: 0,
                    paid: 1,
                    begging: 0,
                    from: GoodsSource::PlayerStock { player: 0 },
                    ..
                })
            )
    }));
}

fn cooking(player: usize, card: CardId) -> Command {
    let recipe_index = cards::card(card)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit == goods(&[(Good::Sheep, 1)]))
        .unwrap();
    Command::ConvertCard {
        player,
        card,
        recipe_index,
        units: 1,
    }
}

fn fee_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        matches!(
            step.effect,
            rounds::LifecycleEffect::CollectGrowthFood { .. }
        )
    })
}

fn funding_fixture(cook_food: bool) -> Game {
    let other = if cook_food {
        vec![CardId::SkiInstructor, CardId::VillageBeauty]
    } else {
        vec![CardId::SkiInstructor]
    };
    let mut game = fixture(&[], &other);
    for card in other {
        activate(&mut game, 1, card);
    }
    for (player, card) in [
        CardId::Fireplace2,
        CardId::Fireplace3,
        CardId::CookingHearth4,
    ]
    .into_iter()
    .enumerate()
    {
        game.state.players[player].inventory.insert(Good::Clay, 10);
        activate(&mut game, player, card);
        game.state.players[player].inventory.insert(Good::Grain, 1);
        game.state.players[player].inventory.insert(Good::Sheep, 1);
    }
    add_room(&mut game, 0);
    if cook_food {
        add_room(&mut game, 1);
        game.state.players[0].inventory.remove(&Good::Grain);
    }
    game.state.players[0].inventory.remove(&Good::Food);
    game.state.round = 14;
    if !game
        .state
        .spaces
        .iter()
        .any(|space| space.id == "family_growth_then_minor")
    {
        game.state
            .spaces
            .push(round_space("family_growth_then_minor"));
    }
    place(&mut game, 0, "family_growth_then_minor");
    drive(&mut game, fee_body);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&game)
        }),
        0
    );
    game
}

fn assert_funding_owner(game: &Game, conversion: &Command) {
    assert_eq!(game.decision_player(), Some(0));
    assert_eq!(game.optional_continuation_player(), Some(0));
    assert!(!game.automatic_advance_available());
    let lifecycle = game.lifecycle_observation().unwrap();
    assert_eq!(lifecycle.actor, Some(1));
    assert!(lifecycle.requires_choice);
    assert_eq!(
        RecordDecision::Continue { player: 0 }
            .resolve(game)
            .unwrap(),
        Command::Advance
    );
    let owner = game.observe(0).unwrap();
    assert_eq!(owner.decision_player, Some(0));
    assert!(owner.legal_actions.contains(conversion));
    assert!(owner.legal_actions.contains(&Command::Advance));
    for viewer in 1..PLAYER_COUNT {
        let observation = game.observe(viewer).unwrap();
        assert_eq!(observation.decision_player, Some(0));
        assert!(observation.legal_actions.is_empty());
        assert!(
            RecordDecision::Continue { player: viewer }
                .resolve(game)
                .is_err()
        );
    }
    for (player, card) in [(1, CardId::Fireplace3), (2, CardId::CookingHearth4)] {
        assert_eq!(
            game.state.players[player].inventory.get(&Good::Grain),
            Some(&1)
        );
        assert_eq!(
            game.state.players[player].inventory.get(&Good::Sheep),
            Some(&1)
        );
        for command in [
            Command::ConvertRaw {
                player,
                good: Good::Grain,
                amount: 1,
            },
            cooking(player, card),
        ] {
            assert!(!game.legal_actions().contains(&command));
            let mut rejected = game.clone();
            assert!(
                rejected
                    .apply("foreign-funding-conversion", command)
                    .is_err()
            );
            assert!(
                rejected == *game,
                "rejected foreign conversion changed the fee"
            );
        }
    }
}

fn assert_paid_growth_receipt(game: &Game, paid: u32, begging: u32, from: GoodsSource) {
    let growth = game
        .state
        .trace
        .iter()
        .find(|event| event.stage == Stage::FamilyGrowBody)
        .unwrap();
    let growth_id = growth.operation.as_ref().unwrap().event_id;
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.boundary.is_none())
        .filter(|event| {
            matches!(
                event.result,
                Some(LifecycleResult::GrowthFoodTransfer { .. })
            )
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert!(
        matches!(&receipts[0].result, Some(LifecycleResult::GrowthFoodTransfer {
        source, payer: 0, paid: actual_paid, begging: actual_begging, from: actual_from, goods: received, ..
    }) if source.card() == CardId::SkiInstructor && source.activation_event_id() == activation(game)
        && source.trigger_event_id == growth_id && *actual_paid == paid && *actual_begging == begging
        && *actual_from == from && received == &goods(&[(Good::Food, 1)]))
    );
    assert_eq!(receipts[0].operation.parent_event_id, Some(growth_id));
}

#[test]
fn o_ski_instructor_interaction_raw_funding_owner_save_retry_undo_and_explicit_begging() {
    let mut game = funding_fixture(false);
    let convert = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    assert_funding_owner(&game, &convert);
    let checkpoint = game.state.clone();
    let mut undo = game.clone();
    apply(&mut undo, convert.clone());
    drive(&mut undo, |game| {
        fee_body(game) && game.state.players[0].inventory.get(&Good::Food) == Some(&1)
    });
    assert_eq!(undo.observe(0).unwrap().undo_available_for, Some(0));
    apply(&mut undo, Command::Undo { player: 0 });
    assert!(
        undo.state == checkpoint,
        "funding Undo must retain the birth and instructor choice"
    );
    assert_eq!(undo.state.players[0].workers.len(), 3);
    assert!(fee_body(&undo));
    let mut begged = game.clone();
    let pass = RecordDecision::Continue { player: 0 }
        .resolve(&begged)
        .unwrap();
    let accepted = begged.apply("decline-funding", pass.clone()).unwrap();
    let once = begged.clone();
    assert_eq!(begged.apply("decline-funding", pass).unwrap(), accepted);
    assert!(
        begged == once,
        "repeated deliberate begging collected twice"
    );
    assert!(matches!(
        begged.record().commands.last().map(|entry| &entry.command),
        Some(RecordDecision::Continue { player: 0 })
    ));
    drive(&mut begged, settled);
    assert_eq!(begged.state.players[0].begging, 1);
    assert_eq!(
        begged.state.players[0].inventory.get(&Good::Grain),
        Some(&1)
    );
    assert_paid_growth_receipt(&begged, 0, 1, GoodsSource::GeneralStock);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game
        .apply("saved-funding-conversion", convert.clone())
        .unwrap();
    restored
        .apply("saved-funding-conversion", convert.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("saved-funding-conversion", convert).unwrap(),
        accepted
    );
    assert!(
        game == once,
        "repeated funding conversion changed the state"
    );
    for candidate in [&mut game, &mut restored] {
        drive(candidate, settled);
    }
    assert!(
        game == restored,
        "saved funding conversion lost its growth continuation"
    );
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[1].inventory[&Good::Food], 21);
    assert_paid_growth_receipt(&game, 1, 0, GoodsSource::PlayerStock { player: 0 });
}

#[test]
fn o_ski_instructor_interaction_cooking_funds_fee_and_blocks_global_growth_during_children() {
    let mut game = funding_fixture(true);
    let convert = cooking(0, CardId::Fireplace2);
    let during = game.during_ability_sources();
    let beauty_attempt = during
        .iter()
        .find(|(player, card, _)| *player == 1 && *card == CardId::VillageBeauty)
        .map(|&(player, _, key)| {
            let mut probe = game.clone();
            let result = probe.apply(
                "fee-global-growth-probe",
                Command::ChooseEffect { player, key },
            );
            (result.is_ok(), result.err())
        });
    assert!(
        during.is_empty(),
        "global Village Beauty growth must wait for the fee; advertised sources {during:?}, Village Beauty choice accepted/error {beauty_attempt:?}"
    );
    assert_funding_owner(&game, &convert);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game
        .apply("saved-cooking-funding", convert.clone())
        .unwrap();
    restored
        .apply("saved-cooking-funding", convert.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("saved-cooking-funding", convert).unwrap(),
        accepted
    );
    assert!(game == once, "repeated cooking funding changed the state");
    for candidate in [&mut game, &mut restored] {
        for _ in 0..500 {
            if settled(candidate) {
                break;
            }
            if candidate.state.lifecycle.iter().any(|step| {
                matches!(
                    step.effect,
                    rounds::LifecycleEffect::CollectGrowthFood { .. }
                )
            }) {
                assert!(
                    candidate.during_ability_sources().is_empty(),
                    "global growth must stay closed through cooking and housing children"
                );
            }
            if fee_body(candidate)
                && candidate.state.players[0].inventory.get(&Good::Food) == Some(&2)
            {
                assert!(candidate.growth_food_funding_player().is_none());
                assert!(!candidate.raw_conversion_allowed(0));
            }
            let command = next_command(candidate);
            apply(candidate, command);
        }
        assert!(settled(candidate));
    }
    assert!(
        game == restored,
        "saved cooking funding lost its fee continuation"
    );
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Sheep)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[1].inventory[&Good::Food], 21);
    assert_eq!(game.state.players[1].workers.len(), 2);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.boundary.is_none()
                && matches!(&event.result,
        Some(LifecycleResult::CardConversion { source_card: CardId::Fireplace2, input, output, .. })
        if input == &goods(&[(Good::Sheep, 1)]) && output == &goods(&[(Good::Food, 2)])))
    );
    assert_paid_growth_receipt(&game, 1, 0, GoodsSource::PlayerStock { player: 0 });
}

#[test]
fn o_ski_instructor_interaction_twins_prodigy_and_midwife_keep_one_actual_receipt() {
    for payer_food in [3, 4] {
        let mut game = fixture(
            &[CardId::MotherOfTwins, CardId::ChildProdigy],
            &[CardId::SkiInstructor, CardId::Midwife],
        );
        for card in [CardId::MotherOfTwins, CardId::ChildProdigy] {
            activate(&mut game, 0, card);
        }
        for card in [CardId::SkiInstructor, CardId::Midwife] {
            activate(&mut game, 1, card);
        }
        add_room(&mut game, 0);
        game.state.players[0]
            .inventory
            .insert(Good::Food, payer_food);
        game.state.round = 14;
        if !game
            .state
            .spaces
            .iter()
            .any(|space| space.id == "family_growth_then_minor")
        {
            game.state
                .spaces
                .push(round_space("family_growth_then_minor"));
        }
        place(&mut game, 0, "family_growth_then_minor");
        drive(&mut game, |game| key(game, CardId::MotherOfTwins).is_some());
        let twins = key(&game, CardId::MotherOfTwins).unwrap();
        apply(
            &mut game,
            Command::ChooseEffect {
                player: 0,
                key: twins,
            },
        );
        drive(&mut game, |game| key(game, CardId::SkiInstructor).is_some());
        assert_eq!(game.state.players[0].workers.len(), 4);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            payer_food - 3
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let command = Command::ChooseEffect {
            player: 1,
            key: key(&game, CardId::SkiInstructor).unwrap(),
        };
        let accepted = game.apply("ski-twins-receipt", command.clone()).unwrap();
        restored
            .apply("ski-twins-receipt", command.clone())
            .unwrap();
        let once = game.clone();
        assert_eq!(game.apply("ski-twins-receipt", command).unwrap(), accepted);
        assert!(game == once, "repeated fee choice changed the state");
        for candidate in [&mut game, &mut restored] {
            drive(candidate, settled);
        }
        assert!(game == restored, "saved growth reactions diverged");
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(game.state.players[0].begging, u32::from(payer_food == 3));
        assert_eq!(game.state.players[1].inventory[&Good::Food], 23);
        assert_eq!(
            earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
            2
        );
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: activation(&game)
            }),
            0
        );
        let growths: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::FamilyGrowBody)
            .filter_map(|event| event.family.as_ref())
            .collect();
        assert_eq!(growths.len(), 1);
        assert_eq!(growths[0].newborn_workers, vec![2, 3]);
        assert!(growths[0].requires_room);
        let transfers: Vec<_> = game
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none())
            .filter(|event| {
                matches!(
                    event.result,
                    Some(LifecycleResult::GrowthFoodTransfer { .. })
                )
            })
            .collect();
        assert_eq!(transfers.len(), 1);
        let transfer = transfers[0];
        let expected_from = if payer_food == 3 {
            GoodsSource::GeneralStock
        } else {
            GoodsSource::PlayerStock { player: 0 }
        };
        assert!(
            matches!(&transfer.result, Some(LifecycleResult::GrowthFoodTransfer {
            source, payer: 0, paid, begging, from, goods: received, ..
        }) if source.card() == CardId::SkiInstructor && *paid == payer_food - 3
            && *begging == u32::from(payer_food == 3) && *from == expected_from
            && received == &goods(&[(Good::Food, 1)]))
        );
        assert_eq!(transfer.operation.target, "goods-receive");
        let after = game
            .state
            .lifecycle_trace
            .iter()
            .find(|event| {
                event.operation == transfer.operation
                    && event.actor == Some(1)
                    && event.boundary == Some(Boundary::After)
            })
            .expect("the committed transfer reaches the ordinary receipt After boundary");
        assert_eq!(
            after.result, transfer.result,
            "receipt reactions must observe the committed payment and physical source"
        );
    }
}

#[test]
fn o_ski_instructor_interaction_retired_occupation_preserves_neutrality_family_award() {
    let mut game = fixture(
        &[
            CardId::SkiInstructor,
            CardId::Woodcutter,
            CardId::Neutrality,
        ],
        &[],
    );
    activate(&mut game, 0, CardId::SkiInstructor);
    activate(&mut game, 0, CardId::Woodcutter);
    add_room(&mut game, 0);
    game.state.round = 5;
    place(&mut game, 0, "starting_player");
    select_card(&mut game, 0, CardId::Neutrality);
    drive(&mut game, settled);
    assert!(game.neutrality_source(6).is_some());
    game.state.current_player = Some(0);
    place(&mut game, 0, "p5_occupation_or_family_growth");
    drive(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::ChooseFamilyGrowth { player: 0 })
    });
    apply(&mut game, Command::ChooseFamilyGrowth { player: 0 });
    drive(&mut game, settled);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&game)
        }),
        1
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert_eq!(game.state.players[0].workers.len(), 3);
    drive(&mut game, |game| {
        game.state.round == 6 && game.state.phase == Phase::Work && settled(game)
    });
    assert_eq!(
        earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0),
        3
    );
    let awards: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none())
        .filter(|event| matches!(event.result, Some(LifecycleResult::CardPoints { source, bonus_points: 3 }) if source.card == CardId::Neutrality)).collect();
    assert_eq!(awards.len(), 1);
    assert_eq!(awards[0].round, 6);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&game)
        }),
        1
    );
}
