//! Representative public contracts; shared drivers retain real dealt hands and replay.
use super::*;
use crate::cards::CardKind;
use crate::farm::{CellId, Crop, FarmPlan, HouseMaterial, Planting};

#[test]
fn z_scarecrow_normal_z_hand_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(4, 0, vec![cards::Deck::E, cards::Deck::Z]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Scarecrow)
    );
    place(&mut game, "plow_field");
    let plow = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Plow { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, plow);
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "plow_field");
    let plow = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Plow { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, plow);
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Scarecrow);
    until_turn(&mut game, 3, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    let before = game.state.clone();
    place(&mut game, "sow_and_bake");
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::SowWithScarecrow { .. },
                    ..
                }
            )
        })
        .expect("paid two-stack sow is an ordinary choice");
    game.apply("normal-scarecrow-sow", choice.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let retry = restored.state.clone();
    restored.apply("normal-scarecrow-sow", choice).unwrap();
    assert_eq!(restored.state, retry);
    let mut at_body = restored.clone();
    for _ in 0..80 {
        if at_body
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FarmBody)
        {
            break;
        }
        apply(&mut at_body, Command::Advance);
    }
    assert_eq!(
        at_body.state.pending.as_ref().unwrap().stage,
        Stage::FarmBody
    );
    for reactivate in [false, true] {
        let mut stale = at_body.clone();
        let mut table = serde_json::to_value(&stale.state.card_table).unwrap();
        let card = serde_json::to_value(CardId::Scarecrow).unwrap();
        if reactivate {
            let replacement = stale.allocate_id().unwrap();
            let activation = table["activations"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|entry| entry["card"] == card)
                .unwrap();
            let previous = activation["activation"]["event_id"].as_u64().unwrap();
            activation["activation"]["event_id"] = replacement.into();
            let mut history = table["play_history"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["event_id"] == previous)
                .unwrap()
                .clone();
            history["event_id"] = replacement.into();
            table["play_history"].as_array_mut().unwrap().push(history);
        } else {
            table["owned"][0]
                .as_array_mut()
                .unwrap()
                .retain(|owned| owned != &card);
            table["hands"][0].as_array_mut().unwrap().push(card.clone());
            table["activations"]
                .as_array_mut()
                .unwrap()
                .retain(|entry| entry["card"] != card);
        }
        stale.state.card_table = serde_json::from_value(table).unwrap();
        let before = stale.clone();
        assert!(matches!(
            stale.apply("stale-scarecrow-body", Command::Advance),
            Err(RuleError::InvalidFarmPlan(message)) if message.contains("activation")
        ));
        assert_eq!(
            stale, before,
            "a stale source cannot pay, sow, or accept the command"
        );
    }
    finish(&mut restored);
    restored.validate().unwrap();
    assert_eq!(
        restored.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 6)])
    );
    assert_eq!(restored.planted_crop_stack_count(0, Crop::Grain), 2);
    assert_eq!(
        restored.state.players[0]
            .farm
            .planted_field_count(Crop::Grain),
        1
    );
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn z_giant_pumpkin_normal_z_hand_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(282, 0, vec![cards::Deck::E, cards::Deck::Z]).unwrap();
    for card in [CardId::GiantPumpkin, CardId::HobbyFarmer] {
        assert!(game.state.card_table.hand(0).unwrap().contains(&card));
    }
    assert_eq!(game.round_order[0], "major_or_minor");
    play(&mut game, "occupation", CardId::HobbyFarmer);
    until_turn(&mut game, 1, 0);
    place(&mut game, "starting_player");
    let pumpkin = game
        .card_choices_for_card_at(0, "starting_player", CardId::GiantPumpkin)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, pumpkin);
    giant_pumpkin_finish_without_conversion(&mut game);
    assert_eq!(
        game.stored_crop_for(0, CardId::GiantPumpkin),
        goods(&[(Good::Vegetable, 1)])
    );
    giant_pumpkin_until_turn(&mut game, 2);
    place(&mut game, "p5_clay_3");
    giant_pumpkin_finish_without_conversion(&mut game);
    giant_pumpkin_until_turn(&mut game, 2);
    place(&mut game, "major_or_minor");
    let fireplace = game
        .card_choices_for_card_at(0, "major_or_minor", CardId::Fireplace2)
        .into_iter()
        .next()
        .expect("the normally collected clay pays for the fireplace");
    apply(&mut game, fireplace);
    giant_pumpkin_finish_without_conversion(&mut game);
    game.validate().unwrap();
    let before = game.state.clone();
    let score_before = game.calculate_outcome().scores[0].clone();
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert_eq!(score_before.farm.vegetables, 1);
    assert_eq!(
        score_before.cards, 3,
        "fireplace point and the stored pumpkin bonus"
    );
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    player: 0,
                    option: EffectOption::ConvertStoredCrop {
                        method: StoredCropConversionMethod::Equipment {
                            equipment_source,
                            ..
                        },
                    },
                    ..
                } if equipment_source.card() == CardId::Fireplace2)
        })
        .expect("normal owned equipment can consume the stored pumpkin");
    game.apply("normal-giant-cook", choice.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let retried = restored.state.clone();
    restored.apply("normal-giant-cook", choice).unwrap();
    assert_eq!(restored.state, retried);
    finish(&mut restored);
    restored.validate().unwrap();
    assert!(restored.stored_crop_for(0, CardId::GiantPumpkin).is_empty());
    assert_eq!(
        restored.state.players[0].inventory[&Good::Food],
        food_before + 2
    );
    assert!(
        !restored.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    let score_after = restored.calculate_outcome().scores[0].clone();
    assert_eq!(score_after.farm.vegetables, -1);
    assert_eq!(score_after.cards, score_before.cards - 2);
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn z_giant_pumpkin_actual_storage_and_equipment_conversion_are_source_bound() {
    let giant = CardId::GiantPumpkin;
    let mut game = Game::new(317, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 {
            vec![giant, CardId::Spices]
        } else {
            vec![]
        }
    }))
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Vegetable, 1), (Good::Food, 4)]);
    automatic(&mut game);
    let before_play = game.calculate_outcome().scores[0].clone();
    place(&mut game, "starting_player");
    let pumpkin = game
        .card_choices_for_card_at(0, "starting_player", giant)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, pumpkin);
    giant_pumpkin_finish_without_conversion(&mut game);
    let activation = game.state.card_table.activation(giant).unwrap().event_id;
    assert_eq!(
        game.stored_crop_for(0, giant),
        goods(&[(Good::Vegetable, 1)])
    );
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(game.planted_crop_stack_count(0, Crop::Vegetable), 0);
    assert_eq!(
        game.calculate_outcome().scores[0].farm.vegetables,
        before_play.farm.vegetables
    );
    assert_eq!(
        game.calculate_outcome().scores[0].cards,
        before_play.cards + 2
    );
    let quotes = game.stored_crop_conversion_quotes(0, giant);
    assert_eq!(quotes.len(), 1);
    assert_eq!(quotes[0].method, StoredCropConversionMethod::Raw);
    assert_eq!(quotes[0].input, goods(&[(Good::Vegetable, 1)]));
    assert_eq!(quotes[0].output, goods(&[(Good::Food, 1)]));
    let no_equipment = game.state.card_table.clone();
    for card in [CardId::Fireplace2, CardId::CookingHearth4, CardId::Spices] {
        let stock = match card {
            CardId::Fireplace2 => goods(&[(Good::Clay, 2)]),
            CardId::CookingHearth4 => goods(&[(Good::Clay, 4)]),
            _ => Inventory::new(),
        };
        let prepared = game
            .state
            .card_table
            .prepare_play(0, card, &stock, CostChoice::Resources, None, 1)
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.current_player = Some(0);
    let quotes = game.stored_crop_conversion_quotes(0, giant);
    assert_eq!(quotes.len(), 3);
    let raw = quotes
        .iter()
        .find(|quote| quote.method == StoredCropConversionMethod::Raw)
        .unwrap();
    assert_eq!(raw.output, goods(&[(Good::Food, 1)]));
    let hearth = quotes
        .iter()
        .find(|quote| {
            matches!(
                quote.method,
                StoredCropConversionMethod::Equipment {
                    equipment_source,
                    ..
                } if equipment_source.card() == CardId::CookingHearth4)
        })
        .unwrap();
    assert_eq!(hearth.output, goods(&[(Good::Food, 3)]));
    let fireplace = quotes
        .iter()
        .find(|quote| {
            matches!(
                quote.method,
                StoredCropConversionMethod::Equipment {
                    equipment_source,
                    ..
                } if equipment_source.card() == CardId::Fireplace2)
        })
        .unwrap();
    assert_eq!(fireplace.input, goods(&[(Good::Vegetable, 1)]));
    assert_eq!(fireplace.output, goods(&[(Good::Food, 2)]));
    let before = game.state.clone();
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseEffectOption { key: BoundaryKey::Ability {instance_id, ..}, option: EffectOption::ConvertStoredCrop { method: StoredCropConversionMethod::Equipment { equipment_source, .. } }, .. } if equipment_source.card() == CardId::Fireplace2 && (*instance_id == activation))).expect("source-bound withdrawal quote");
    game.apply("giant-cook", command.clone()).unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0,
        "selection cannot consume stored input"
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let partial = restored.state.clone();
    restored.apply("giant-cook", command).unwrap();
    assert_eq!(restored.state, partial);
    let mut lost = restored.clone();
    for _ in 0..20 {
        if matches!(
            lost.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::ConvertStoredCrop { .. })
        ) {
            break;
        }
        apply(&mut lost, Command::Advance);
    }
    lost.state.card_table = no_equipment;
    let lost_before = lost.state.clone();
    assert!(
        lost.apply("giant-equipment-lost", Command::Advance)
            .is_err()
    );
    assert_eq!(lost.state, lost_before);
    assert_eq!(
        lost.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    finish(&mut restored);
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert!(restored.stored_crop_for(0, giant).is_empty());
    assert_eq!(
        restored.state.players[0].inventory[&Good::Food],
        7,
        "real fireplace rate2 plus Spices1"
    );
    assert!(
        !restored.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(
        restored.calculate_outcome().scores[0].cards,
        2,
        "only the two equipment printed points remain"
    );
    assert!(restored.state.lifecycle_trace.iter().any(|event| matches!(&event.result,
        Some(LifecycleResult::StoredCropConversion { source, quote })
            if source.card() == giant
                && matches!(quote.method, StoredCropConversionMethod::Equipment { equipment_source, .. }
                    if equipment_source.card() == CardId::Fireplace2)
                && quote.input == goods(&[(Good::Vegetable, 1)]))));
    assert!(
        serde_json::to_value(restored.card_observation(0)).unwrap()["stored_crops"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    let mut overflow = restored.clone();
    overflow.state.players[0]
        .inventory
        .insert(Good::Food, u32::MAX);
    assert!(overflow.stored_crop_conversion_quotes(0, giant).is_empty());
}

fn giant_pumpkin_finish_without_conversion(game: &mut Game) {
    for _ in 0..120 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        let actions = game.legal_actions();
        let continuation = actions
            .iter()
            .find(|action| matches!(action, Command::Advance))
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| matches!(action, Command::FinishTiming { .. }))
            })
            .or_else(|| {
                actions
                    .iter()
                    .find(|action| matches!(action, Command::FinishAction { .. }))
            })
            .unwrap_or_else(|| {
                panic!("Giant Pumpkin route stalled before its chosen conversion: {actions:?}")
            })
            .clone();
        apply(game, continuation);
    }
    panic!("Giant Pumpkin operation did not settle");
}

fn giant_pumpkin_until_turn(game: &mut Game, round: u8) {
    for _ in 0..1000 {
        if game.state.round == round
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            return;
        }
        let actions = game.legal_actions();
        let continuation = actions.iter().find(|action| matches!(action, Command::Advance))
            .or_else(|| actions.iter().find(|action| matches!(action, Command::FinishTiming { .. })))
            .or_else(|| actions.iter().find(|action| matches!(action, Command::FinishAction { .. })))
            .or_else(|| actions.iter().find(|action| matches!(action,
                Command::Place { space, .. } if ["p5_wood_4", "reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "forest"].contains(&space.as_str()))))
            .unwrap_or_else(|| panic!("Giant Pumpkin route stalled before the next turn: {actions:?}"))
            .clone();
        apply(game, continuation);
    }
    panic!("Giant Pumpkin route did not reach the requested turn");
}

#[test]
fn z_pumpkin_oil_storage_is_actual_payment_not_cooking_or_personal_seed() {
    let oil = CardId::try_from(103319).unwrap();
    let mut game = Game::new(317, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 {
            vec![oil, CardId::Spices]
        } else {
            vec![]
        }
    }))
    .unwrap();
    plant_vegetable_fields(&mut game, 1);
    game.state.players[0].inventory = goods(&[(Good::Vegetable, 1), (Good::Food, 4)]);
    for card in [oil, CardId::Spices] {
        let quote = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        let facts = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(quote, event, facts, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    automatic(&mut game);
    let activation = game.state.card_table.activation(oil).unwrap().event_id;
    let before = game.state.clone();
    let choice = game.legal_actions().into_iter().find(|command| {
        matches!(command, Command::ChooseEffect { player: 0, key: BoundaryKey::Ability { instance_id, .. } } if *instance_id == activation)
    }).expect("stored vegetable opportunity exists");
    game.apply("oil-store", choice.clone()).unwrap();
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0,
        "claim does not manufacture stored vegetables"
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let retry = restored.state.clone();
    restored.apply("oil-store", choice).unwrap();
    assert_eq!(restored.state, retry);
    finish(&mut restored);
    assert_eq!(
        serde_json::to_value(restored.card_observation(0)).unwrap()["stored_crops"][0]["crops"]["vegetable"],
        1
    );
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert!(
        !restored.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(
        restored.state.players[0].inventory[&Good::Food],
        7,
        "Spices cannot turn storage into cooking"
    );
    assert!(!restored.legal_actions().iter().any(|command| {
        matches!(command, Command::ChooseEffect { key: BoundaryKey::Ability { instance_id, .. }, .. } if *instance_id == activation)
    }), "one storage per round");
    assert_eq!(
        restored.calculate_outcome().scores[0].farm.vegetables,
        game.calculate_outcome().scores[0].farm.vegetables,
        "stored vegetables stay in final crop totals"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    for round in 1..=3 {
        restored.state.round = round;
        restored.state.players[0]
            .inventory
            .insert(Good::Vegetable, 1);
        let store = restored.legal_actions().into_iter().find(|command| matches!(command,
            Command::ChooseEffect { key: BoundaryKey::Ability { instance_id, .. }, .. } if *instance_id == activation)).unwrap();
        apply(&mut restored, store);
        finish(&mut restored);
        assert_eq!(
            restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            u32::from(round)
        );
    }
    restored.state.round = 4;
    restored.state.players[0]
        .inventory
        .insert(Good::Vegetable, 1);
    assert!(!restored.legal_actions().iter().any(|command| matches!(command,
        Command::ChooseEffect { key: BoundaryKey::Ability { instance_id, .. }, .. } if *instance_id == activation)), "three storage payments exhaust the card");
    let mut lost = game.clone();
    for _ in 0..100 {
        let Some(step) = lost.state.lifecycle.front() else {
            panic!("storage has payment body");
        };
        if matches!(&step.effect, rounds::LifecycleEffect::PayAbility { .. }) {
            break;
        }
        apply(&mut lost, Command::Advance);
    }
    assert!(matches!(
        lost.state.lifecycle.front().map(|step| &step.effect),
        Some(rounds::LifecycleEffect::PayAbility { .. })
    ));
    lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let invalid_before = lost.state.clone();
    assert!(lost.apply("oil-source-lost", Command::Advance).is_err());
    assert_eq!(lost.state, invalid_before);
    assert_eq!(
        lost.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
}

#[test]
fn z_pumpkin_oil_normal_z_hand_save_retry_undo_and_public_record() {
    let oil = CardId::PumpkinOil;
    let mut game = Game::with_decks(1653, 0, vec![cards::Deck::E, cards::Deck::Z]).unwrap();
    for card in [oil, CardId::HobbyFarmer, CardId::LandAgent] {
        assert!(game.state.card_table.hand(0).unwrap().contains(&card));
    }
    place(&mut game, "plow_field");
    let plan = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .unwrap();
    apply(&mut game, plan);
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "occupation");
    let hobby = game
        .card_choices_for_card_at(0, "occupation", CardId::HobbyFarmer)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, hobby);
    automatic(&mut game);
    let sow = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Sow { .. },
                    ..
                }
            )
        })
        .expect("Hobby Farmer's real optional sow");
    apply(&mut game, sow);
    finish(&mut game);
    assert_eq!(
        game.state.players[0]
            .farm
            .planted_field_count(Crop::Vegetable),
        1
    );
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", oil);
    until_turn(&mut game, 2, 0);
    place(&mut game, "occupation");
    let land_agent = game
        .card_choices_for_card_at(0, "occupation", CardId::LandAgent)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, land_agent);
    let activation = game.state.card_table.activation(oil).unwrap().event_id;
    for _ in 0..1000 {
        if game.state.round == 3
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        // The shared eager driver would spend the vegetable in round two's handoff.
        let actions: Vec<_> = game
            .legal_actions()
            .into_iter()
            .filter(|command| !matches!(command,
                Command::ChooseEffect { key: BoundaryKey::Ability { instance_id, .. }, .. }
                    | Command::ChooseEffectOption { key: BoundaryKey::Ability { instance_id, .. }, .. }
                    if *instance_id == activation))
            .collect();
        let next = actions
            .iter()
            .find(|command| matches!(command, Command::Advance))
            .or_else(|| {
                actions.iter().find(|command| {
                    matches!(
                        command,
                        Command::FinishTiming { .. }
                            | Command::FinishAction { .. }
                            | Command::ChooseTravelingPlayers { .. }
                    )
                })
            })
            .or_else(|| {
                [
                    "p5_wood_4",
                    "p5_clay_3",
                    "reed_bank",
                    "clay_pit",
                    "fishing",
                    "day_laborer",
                    "grain_seeds",
                    "p5_reed_stone_wood",
                    "forest",
                ]
                .iter()
                .find_map(|space| {
                    actions.iter().find(|command| {
                        matches!(command,
                        Command::Place { space: actual, .. } if actual == space)
                    })
                })
            })
            .cloned()
            .unwrap_or_else(|| panic!("normal deal has a non-storage continuation: {actions:?}"));
        apply(&mut game, next);
    }
    assert_eq!(game.state.round, 3);
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    let before = game.state.clone();
    let choice = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseEffect { player: 0, key: BoundaryKey::Ability { instance_id, .. } } if *instance_id == activation)).unwrap();
    game.apply("normal-oil-store", choice.clone()).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let retried = restored.state.clone();
    restored.apply("normal-oil-store", choice).unwrap();
    assert_eq!(restored.state, retried);
    finish(&mut restored);
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn k_market_woman_normal_deal_weekly_market_paid_receipt_save_retry_undo_record() {
    let seed = (0..30_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::E, Deck::I, Deck::K], None)
                .unwrap()
                .hands;
            [CardId::MarketWoman, CardId::WeeklyMarket]
                .iter()
                .all(|card| hands[0].contains(card))
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::I, Deck::K]).unwrap();
    play(&mut game, "occupation", CardId::MarketWoman);
    until_turn(&mut game, 1, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&3));
    place(&mut game, "starting_player");
    let command = game
        .card_choices_for_card_at(0, "starting_player", CardId::WeeklyMarket)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, command);
    for _ in 0..100 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::MarketWoman)
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "goods-receive");
    assert_eq!(timing.boundary, Boundary::After);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&2)
    );
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::MarketWoman)
        .unwrap();
    assert_eq!(
        choice.effect,
        TimingEffect::Receive {
            goods: goods(&[(Good::Grain, 2)])
        }
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let accepted = game.apply("k-market-woman", command.clone()).unwrap();
    restored.apply("k-market-woman", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("k-market-woman", command).unwrap(), accepted);
    assert_eq!(game, once);
    restored = serde_json::from_str(&serde_json::to_string(&restored).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&2));
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| match &event.result {
            Some(LifecycleResult::AbilityReceipt {
                source,
                goods,
                from,
                ..
            }) if event.boundary.is_none() && source.card() == CardId::MarketWoman => {
                Some((goods, from))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        receipts,
        vec![(&goods(&[(Good::Grain, 2)]), &GoodsSource::GeneralStock)]
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
}

#[test]
fn k_market_woman_printed_occupation_fee_and_points() {
    let definition =
        cards::card(CardId::try_from(101292).unwrap()).expect("Market Woman executable");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(definition.id).min_players, Some(1));
}

#[test]
fn k_clapper_normal_k_occupation_save_retry_undo_record() {
    let seed = (0..30_000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Clapper)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    let fields = [2, 3].map(|cell| CellId::try_from(cell).unwrap());
    for (round, field) in (1..=2).zip(fields) {
        until_turn(&mut game, round, 0);
        place(&mut game, "grain_seeds");
        finish(&mut game);
        until_turn(&mut game, round, 0);
        place(&mut game, "plow_field");
        apply(
            &mut game,
            Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                decline_hedge_keeper: false,
                wood_carver: None,
                player: 0,
                renovation_cost: None,
                room_costs: vec![],
                plan: FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: vec![field],
                },
            },
        );
        finish(&mut game);
    }
    until_turn(&mut game, 3, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    play(&mut game, "starting_player", CardId::Clapper);
    assert!(!game.state.lifecycle_trace.iter().any(|event| {
        matches!(&event.result, Some(LifecycleResult::CropPlacement { source, .. }) if source.card() == CardId::Clapper)
    }));
    until_turn(&mut game, 4, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            renovation_cost: None,
            room_costs: vec![],
            plan: FarmPlan::Sow {
                plantings: fields
                    .into_iter()
                    .map(|cell| Planting {
                        site: cell.into(),
                        crop: Crop::Grain,
                    })
                    .collect(),
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let grain_before = game.state.players[0].farm.crops()[&Good::Grain];
    let family_before = game.state.players[0].workers.len();
    place(&mut game, "p5_occupation_or_family_growth");
    let occupation = game
        .card_choices_at(0, "p5_occupation_or_family_growth")
        .into_iter()
        .find(
            |command| matches!(command, Command::ChooseCard { card, .. } if *card != CardId::Lover),
        )
        .expect("ordinary dealt occupation is affordable");
    let Command::ChooseCard { card, .. } = occupation else {
        unreachable!()
    };
    assert_eq!(cards::metadata(card).kind, CardKind::Occupation);
    apply(&mut game, occupation);
    for _ in 0..100 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Clapper)
        }) {
            break;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|a| matches!(a, Command::ChooseEffect { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|a| matches!(a, Command::FinishAction { .. }))
            })
            .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
            .unwrap()
            .clone();
        apply(&mut game, command);
    }
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "action-use");
    assert_eq!(timing.boundary, Boundary::After);
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Clapper)
        .unwrap();
    assert!(
        matches!(&choice.effect, TimingEffect::PlaceCrops { stacks, amount: 1 } if stacks.len() == 2)
    );
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let accepted = game.apply("k-clapper", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("k-clapper", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].farm.crops()[&Good::Grain],
        grain_before + 2
    );
    assert!(game.state.card_table.owned(0).unwrap().contains(&card));
    assert_eq!(game.state.players[0].workers.len(), family_before);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record(), record_before);
}

#[test]
fn k_clapper_printed_cost_and_points() {
    let definition = cards::card(CardId::try_from(101127).unwrap()).expect("Clapper executable");
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1)])
        }
    );
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
}

#[test]
fn ploughs_limit_fields_by_action_space_and_exhaust_on_final_use() {
    for (card, uses) in [
        (CardId::SwingPlough, 2),
        (CardId::CrookedPlough, 1),
        (CardId::SteelPlow, 1),
    ] {
        let occupations = [
            CardId::OrganicFarmer,
            CardId::Constable,
            CardId::StorehouseClerk,
        ];
        let mut game = Game::new(1, 0).unwrap();
        game.state.card_table = CardTable::new(std::array::from_fn(|player| {
            if player == 0 {
                occupations.into_iter().chain([card]).collect()
            } else {
                vec![]
            }
        }))
        .unwrap();
        let stock = goods(&[(Good::Food, 10), (Good::Wood, 3), (Good::Stone, 1)]);
        for (index, id) in occupations.into_iter().chain([card]).enumerate() {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    id,
                    &stock,
                    CostChoice::Resources,
                    (id != card).then_some(u32::from(index > 0)),
                    1,
                )
                .unwrap();
            let event = game.allocate_id().unwrap();
            game.state.card_table.commit_play(prepared, event).unwrap();
        }
        assert!(game.upgraded_plow_plans(1, "plow_field").is_empty());
        assert_eq!(
            game.upgraded_plow_plans(0, "plow_and_sow").is_empty(),
            card != CardId::SteelPlow
        );
        let source = PlowSource::Card { card };
        let field_cells = [2, 3, 4, 7].map(|cell| CellId::try_from(cell).unwrap());
        let cells = &field_cells[..if card == CardId::SteelPlow { 4 } else { 3 }];
        assert!(
            game.upgraded_plow_plans(0, "plow_field")
                .contains(&FarmPlan::Plow {
                    source,
                    cells: cells.to_vec()
                })
        );
        let reference = game
            .validate_plow_source(
                0,
                "plow_field",
                false,
                &FarmPlan::Plow {
                    source,
                    cells: cells[..2].to_vec(),
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            game.validate_plow_source(
                0,
                "plow_and_sow",
                false,
                &FarmPlan::Plow {
                    source,
                    cells: cells.to_vec()
                }
            )
            .is_ok(),
            card == CardId::SteelPlow
        );
        assert!(
            game.validate_plow_source(
                0,
                "plow_field",
                true,
                &FarmPlan::Plow {
                    source,
                    cells: cells.to_vec()
                }
            )
            .is_err()
        );
        for _ in 0..uses {
            game.commit_plow_use(reference).unwrap();
        }
        assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
        assert!(
            game.validate_plow_source(
                0,
                "plow_field",
                false,
                &FarmPlan::Plow {
                    source,
                    cells: cells.to_vec()
                }
            )
            .is_err()
        );
    }
}

#[test]
fn k_ploughs_normal_k_hand_save_retry_undo_and_semantic_record() {
    let seed = (0..30_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands;
            [CardId::CrookedPlough, CardId::OrganicFarmer]
                .iter()
                .all(|card| hands[0].contains(card))
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::OrganicFarmer);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::CrookedPlough);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    place(&mut game, "plow_field");
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Plow {
            source: PlowSource::Card {
                card: CardId::CrookedPlough,
            },
            cells: [2, 3, 4]
                .map(|cell| CellId::try_from(cell).unwrap())
                .to_vec(),
        },
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game.apply("k-plough", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("k-plough", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].farm.fields().len(), 3);
    assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
    let record = game.record();
    let public = serde_json::to_string(&record).unwrap();
    assert!(public.contains("101119"));
    assert!(!public.contains("activation_event_id"));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
}

#[test]
fn k_ploughs_printed_costs_and_ordinary_space_limits() {
    for (numeric, occupations, uses) in [(101115, 3, 2), (101119, 1, 1)] {
        let id = CardId::try_from(numeric).unwrap();
        let definition = cards::card(id).expect("classic K plough is executable");
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: goods(&[(Good::Wood, 3)])
            }
        );
        assert_eq!(
            definition.prerequisite,
            cards::Prerequisite::Occupations {
                minimum: occupations
            }
        );
        assert_eq!(definition.printed_points, 0);
        assert!(definition.modifiers.iter().any(|modifier| matches!(modifier,
            cards::Modifier::PlowUpgrade { rule } if rule.maximum_fields == 3 && rule.maximum_uses == Some(uses)
                && rule.allowed_spaces == crate::ploughs::PlowSpaces::PlowField && rule.other_player_food_fee.is_none())));
    }
}

#[test]
fn i_wood_crops_copse_normal_i_hand_after_save_retry_undo_record_and_harvest() {
    let mut game = Game::with_decks(9, 0, vec![Deck::I]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Copse)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Fieldsman)
    );
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Fieldsman);
    until_turn(&mut game, 2, 0);
    let wood = game.state.players[0].inventory[&Good::Wood];
    play(&mut game, "starting_player", CardId::Copse);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood - 2);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "sow_and_bake");
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Sow {
            plantings: (0..2)
                .rev()
                .map(|slot| Planting {
                    site: SowSite::Card {
                        card: CardId::Copse,
                        slot,
                    },
                    crop: Crop::Wood,
                })
                .collect(),
        },
    };
    let accepted = game.apply("copse-wood-sow", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("copse-wood-sow", command).unwrap(), accepted);
    assert_eq!(game, once);
    for _ in 0..30 {
        if game.state.pending.as_ref().unwrap().stage == Stage::FarmAfter {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.pending.as_ref().unwrap().stage, Stage::FarmAfter);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 6)])
    );
    let slots = &game.state.players[0].card_crops.stacks()[&CardId::Copse];
    assert!(
        slots[&1].id < slots[&0].id,
        "the explicit reversed command allocates slot1 first"
    );
    game.validate().unwrap();
    apply(&mut game, Command::Advance);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "crop-sow");
    assert_eq!(timing.boundary, Boundary::After);
    let bonus = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Fieldsman)
        .unwrap();
    assert!(
        matches!(&bonus.effect, TimingEffect::PlaceCrops { stacks, amount: 1 } if stacks.len() == 2)
    );
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: bonus.key,
        },
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 8)])
    );
    assert!(game.state.players[0].farm.fields().is_empty());
    assert_eq!(game.card_farm_facts(0).card_vegetable_fields, 0);
    game.validate().unwrap();
    assert!(
        game.record()
            .commands
            .iter()
            .any(|entry| matches!(&entry.command,
            RecordDecision::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. }
                if plantings.iter().map(|planting| planting.site).collect::<Vec<_>>() == vec![
                    SowSite::Card { card: CardId::Copse, slot: 1 },
                    SowSite::Card { card: CardId::Copse, slot: 0 },
                ]))
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record(), record_before);
    restored.validate().unwrap();
    until_turn(&mut game, 5, 0);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 6)])
    );
    let harvests = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::CropHarvest { source: CropStackRef::Card { card: CardId::Copse, .. }, goods: harvested, .. }) if harvested == &goods(&[(Good::Wood, 1)]))).count();
    assert_eq!(harvests, 2);
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result, Some(LifecycleResult::FieldReceipt { source: CropStackRef::Card { card: CardId::Copse, .. }, goods: received, .. }) if received == &goods(&[(Good::Wood, 1)]))));
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn i_wood_crops_spinney_normal_i_hand_receipt_save_retry_undo_record() {
    let mut game = Game::with_decks(2248, 0, vec![Deck::I]).unwrap();
    let hand = game.state.card_table.hand(0).unwrap();
    assert!(hand.contains(&CardId::Spinney));
    let occupations: Vec<_> = [
        CardId::Fieldsman,
        CardId::WellBuilder,
        CardId::Bricklayer,
        CardId::ClayPlasterer,
    ]
    .into_iter()
    .filter(|card| hand.contains(card))
    .take(3)
    .collect();
    assert_eq!(occupations.len(), 3);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", occupations[0]);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", occupations[1]);
    until_turn(&mut game, 2, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    play(&mut game, "occupation", occupations[2]);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let wood = game.state.players[0].inventory[&Good::Wood];
    place(&mut game, "starting_player");
    let play_card = Command::ChooseCard {
        player: 0,
        card: CardId::Spinney,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&play_card));
    let accepted = game
        .apply("spinney-normal-play", play_card.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("spinney-normal-play", play_card).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut undo_play: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    undo_play.validate().unwrap();
    finish(&mut game);
    finish(&mut undo_play);
    assert_eq!(game, undo_play);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood - 1);
    apply(&mut undo_play, Command::Undo { player: 0 });
    assert_eq!(undo_play.state, before);
    assert_eq!(undo_play.record(), record_before);
    undo_play.validate().unwrap();
    until_turn(&mut game, 4, 1);
    let actor_wood = game.state.players[1]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    let owner_wood = game.state.players[0].inventory[&Good::Wood];
    let forest = game
        .state
        .spaces
        .iter()
        .find(|action| action.id == "forest")
        .unwrap()
        .accumulation[&Good::Wood];
    let worker = game.state.players[1]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker,
            space: "forest".into(),
        },
    );
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    assert_eq!(timing.operation.target, "action-use");
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Spinney)
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    let accepted = game.apply("spinney-normal-claim", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("spinney-normal-claim", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], owner_wood + 1);
    assert_eq!(
        game.state.players[1].inventory[&Good::Wood],
        actor_wood + forest - 1
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    assert!(game.record().commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffect {
            player: 0,
            effect: EffectReference::Ability {
                source_card: CardId::Spinney,
                ..
            }
        }
    )));
}

fn wood_crops_sow_copse(game: &mut Game) {
    place(game, "sow_and_bake");
    let sow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Sow {
            plantings: (0..2)
                .map(|slot| Planting {
                    site: SowSite::Card {
                        card: CardId::Copse,
                        slot,
                    },
                    crop: Crop::Wood,
                })
                .collect(),
        },
    };
    assert!(game.legal_actions().contains(&sow));
    apply(game, sow);
    finish(game);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 8)])
    );
}

fn wood_crops_manure_choice(game: &mut Game, round: u8) -> Command {
    until_hand_state(game, |game| {
        assert!(
            game.state.round <= round,
            "Manure route overshot round {round}"
        );
        game.state.round == round
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Manure)
            })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    Command::ChooseEffect {
        player: 0,
        key: timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Manure)
            .unwrap()
            .key,
    }
}

fn wood_crops_complete_manure(game: &mut Game) {
    for _ in 0..80 {
        if !game.has_in_flight_extra_field_harvest(0) {
            return;
        }
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(game, Command::Advance);
    }
    panic!("Copse extra Fields did not complete");
}

#[test]
fn i_wood_crops_real_manure_two_slot_receipts_save_retry_and_whole_undo() {
    let seed = (0..20_000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0];
            [CardId::Copse, CardId::Fieldsman, CardId::Manure]
                .iter()
                .all(|card| hand.contains(card))
        })
        .expect("real I hand with Copse, Fieldsman, and Manure");
    let mut game = manure_natural_i_deal_with_two_animals_from_seed(seed);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    play(&mut game, "occupation", CardId::Fieldsman);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fieldsman)
    );
    until_turn(&mut game, 4, 0);
    assert!(game.state.players[0].inventory[&Good::Wood] >= 4);
    play(&mut game, "starting_player", CardId::Copse);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Copse)
    );
    until_turn(&mut game, 4, 0);
    wood_crops_sow_copse(&mut game);
    until_turn(&mut game, 5, 0);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 6)])
    );
    assert!(game.card_farm_facts(0).total_animals >= 2);
    play(&mut game, "starting_player", CardId::Manure);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Manure)
    );
    let choice = wood_crops_manure_choice(&mut game, 5);
    let before = game.state.clone();
    let record_before = game.record();
    let trace_start = game.state.lifecycle_trace.len();
    let wood = game.state.players[0]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    let accepted = game.apply("copse-manure", choice.clone()).unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.apply("copse-manure", choice).unwrap(), accepted);
    assert_eq!(restored, game);
    wood_crops_complete_manure(&mut game);
    wood_crops_complete_manure(&mut restored);
    assert_eq!(restored, game);
    assert_eq!(game.state.round, 5);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 4)])
    );
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood + 2);
    let bodies: Vec<_> = game.state.lifecycle_trace[trace_start..]
        .iter()
        .filter_map(|event| match &event.result {
            Some(LifecycleResult::CropHarvest {
                source,
                source_player: 0,
                from:
                    GoodsSource::CropField {
                        player: 0,
                        source: provenance,
                    },
                goods: received,
                ..
            }) if event.boundary.is_none() && received == &goods(&[(Good::Wood, 1)]) => {
                assert_eq!(source, provenance);
                Some(*source)
            }
            _ => None,
        })
        .collect();
    assert_eq!(bodies.len(), 2);
    assert_ne!(bodies[0], bodies[1]);
    let receipts = game.state.lifecycle_trace[trace_start..]
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(&event.result,
            Some(LifecycleResult::FieldReceipt { source, goods: received, .. })
                if bodies.contains(source) && received == &goods(&[(Good::Wood, 1)]))
        })
        .count();
    assert_eq!(receipts, 2);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record(), record_before);
    let mut settled = game.clone();
    automatic(&mut settled);
    let record = settled.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, settled.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn i_wood_crops_ownership_fixture_layabout_manure_and_helper_use_actual_sown_stacks() {
    // Ownership and seed stocks are fixture inputs; both wood and opponent grain
    // stacks are created by legal Sow commands and harvested by real round steps.
    let mut game = manure_natural_i_deal_with_two_animals_from_seed(9);
    let cards = [
        CardId::Fieldsman,
        CardId::HarvestHelper,
        CardId::Copse,
        CardId::Manure,
        CardId::Layabout,
    ];
    game.state.card_table =
        crate::card_table::CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]])
            .unwrap();
    game.state.players[0].inventory.insert(Good::Wood, 20);
    game.state.players[0].inventory.insert(Good::Food, 20);
    for card in cards[..4].iter().copied() {
        let fee = (cards::metadata(card).kind == CardKind::Occupation).then_some(0);
        let ready = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, fee),
                game.state.round,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        let farm = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(ready, event, farm, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    let fields = [CellId::try_from(14).unwrap(), CellId::try_from(13).unwrap()];
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: fields.to_vec(),
        })
        .unwrap()
        .0;
    game.state.players[1].inventory.insert(Good::Grain, 2);
    until_turn(&mut game, 3, 1);
    let place_grain = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 1, space, .. } if space == "sow_and_bake")
        })
        .expect("opponent can sow in round 3");
    apply(&mut game, place_grain);
    automatic(&mut game);
    let grain_sow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 1,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Sow {
            plantings: fields
                .iter()
                .map(|&cell| Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                })
                .collect(),
        },
    };
    apply(&mut game, grain_sow);
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    wood_crops_sow_copse(&mut game);
    until_hand_state(&mut game, |game| {
        assert!(game.state.round <= 4);
        game.state.round == 4
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::HarvestHelper)
            })
    });
    assert_eq!(game.other_grain_fields(0).len(), 2);
    apply(&mut game, Command::FinishTiming { player: 0 });
    until_turn(&mut game, 5, 0);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 6)])
    );
    play(&mut game, "occupation", CardId::Layabout);
    let activation = game
        .state
        .card_table
        .activation(CardId::Layabout)
        .unwrap()
        .event_id;
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Layabout)
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    let manure = wood_crops_manure_choice(&mut game, 5);
    apply(&mut game, manure);
    wood_crops_complete_manure(&mut game);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 4)])
    );
    wood_crops_manure_choice(&mut game, 6);
    apply(&mut game, Command::FinishTiming { player: 0 });
    let trace_start = game.state.lifecycle_trace.len();
    until_hand_state(&mut game, |game| {
        assert!(game.state.round <= 7);
        if game.state.round == 7 {
            assert!(game.timing_observation().is_none_or(|timing| {
                timing
                    .choices
                    .iter()
                    .all(|choice| choice.source_card != CardId::HarvestHelper)
            }));
        }
        game.state.round == 7 && game.feeding_observation().is_some()
    });
    assert_ne!(game.feeding_observation().unwrap().player, 0);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(game.other_grain_fields(0).len(), 2);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 4)])
    );
    assert!(
        !game.state.lifecycle_trace[trace_start..]
            .iter()
            .any(|event| event.round == 7
                && event.boundary.is_none()
                && matches!(
                    &event.result,
                    Some(LifecycleResult::CropHarvest {
                        source_player: 0,
                        ..
                    })
                ))
    );
    let manure = wood_crops_manure_choice(&mut game, 8);
    apply(&mut game, manure);
    wood_crops_complete_manure(&mut game);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 2)])
    );
    let trace_start = game.state.lifecycle_trace.len();
    until_hand_state(&mut game, |game| {
        assert!(game.state.round <= 9);
        game.state.round == 9
            && game
                .feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(game.feeding_observation().unwrap().player, 0);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert!(game.state.players[0].card_crops.goods().is_empty());
    let resumed = game.state.lifecycle_trace[trace_start..].iter().filter(|event| event.round == 9 && event.boundary.is_none() && matches!(&event.result,
        Some(LifecycleResult::CropHarvest { source: CropStackRef::Card { card: CardId::Copse, .. }, source_player: 0, goods: received, .. }) if received == &goods(&[(Good::Wood, 1)]))).count();
    assert_eq!(resumed, 2);
}

#[test]
fn i_guest_interaction_church_warden_counts_used_guest_once_and_excludes_newborn() {
    for (family, grows, worked) in [(4, false, 5), (5, false, 6), (4, true, 5)] {
        let mut game = tavern_church_fixture(CardId::ChurchWarden);
        game.state.round = 14;
        for player in &mut game.state.players[1..] {
            player.workers.fill(Some("fishing".into()));
        }
        game.state.players[0].workers = vec![None; family];
        game.state.players[0].guest_workers = vec![GuestWorker {
            use_decision: crate::worker_availability::GuestUseDecision::Accepted,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            round: 14,
            space: None,
        }];
        let space = if grows {
            game.state
                .spaces
                .push(crate::round_space("family_growth_without_room"));
            "family_growth_without_room"
        } else {
            "day_laborer"
        };
        apply(
            &mut game,
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: space.into(),
            },
        );
        finish(&mut game);
        if grows {
            assert_eq!(game.state.players[0].workers.len(), 5);
            assert_eq!(game.state.players[0].newborns, BTreeSet::from([4]));
            assert_eq!(game.state.players[0].workers[4].as_deref(), Some(space));
            assert!(!game.worker_availability(0, 4).unwrap().is_available());
        }
        let before = game.clone();
        assert!(
            game.apply(
                "used-guest-cannot-act-again",
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    space: "forest".into(),
                },
            )
            .is_err()
        );
        assert_eq!(game, before);
        for (worker, space) in [
            "forest",
            "p5_wood_4",
            "p5_clay_3",
            "reed_bank",
            "grain_seeds",
        ]
        .into_iter()
        .enumerate()
        .take(family)
        {
            apply(
                &mut game,
                Command::Place {
                    player: 0,
                    worker,
                    space: space.into(),
                },
            );
            finish(&mut game);
        }
        assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
        assert_eq!(game.calculate_outcome().scores[0].cards, 0);
        apply(&mut game, Command::Advance);
        assert_eq!(game.state.work_phase_facts.players[0].spaces.len(), worked);
        assert_eq!(
            game.state.work_phase_facts.players[0]
                .spaces
                .iter()
                .filter(|used| used.as_str() == space)
                .count(),
            1,
        );
        assert_eq!(game.calculate_outcome().scores[0].cards, 3);
        until_hand_state(&mut game, |game| game.state.phase == Phase::GameComplete);
        assert_eq!(game.state.work_phase_facts.players[0].spaces.len(), worked);
        assert_eq!(game.state.outcome.as_ref().unwrap().scores[0].cards, 3);
        assert!(game.state.players[0].guest_workers.is_empty());
    }
}

#[test]
fn i_guest_interaction_family_growth_keeps_newborn_action_origin_through_return_and_undo() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Guest)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    for (round, space) in [
        (1, "forest"),
        (1, "p5_reed_stone_wood"),
        (2, "forest"),
        (2, "p5_reed_stone_wood"),
    ] {
        until_turn(&mut game, round, 0);
        place(&mut game, space);
        finish(&mut game);
    }
    until_turn(&mut game, 3, 0);
    place(&mut game, "p5_build_room_or_traveling_players");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            renovation_cost: None,
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            plan: FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap()],
                stables: vec![],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "fishing");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    play(&mut game, "starting_player", CardId::Guest);
    until_turn(&mut game, 5, 0);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    let before = game.state.clone();
    let record_before = game.record();
    let placement = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "p5_occupation_or_family_growth".into(),
    };
    game.apply("guest-growth-place", placement.clone()).unwrap();
    automatic(&mut game);
    assert_eq!(
        game.state.pending.as_ref().unwrap().worker,
        WorkerRef::Guest { index: 0 }
    );
    let action_event_id = game.state.pending.as_ref().unwrap().action_event_id;
    let choose = Command::ChooseFamilyGrowth { player: 0 };
    assert!(game.legal_actions().contains(&choose));
    let accepted = game.apply("guest-growth-choice", choose.clone()).unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        restored.apply("guest-growth-choice", choose).unwrap(),
        accepted
    );
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("p5_occupation_or_family_growth")
    );
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("p5_occupation_or_family_growth")
    );
    assert_eq!(i_guest_feeding_requirement(&game), 5);
    assert_eq!(game.calculate_outcome().scores[0].family, 9);
    let growth = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::FamilyGrowBody
                && event.actor == 0
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.parent_event_id == Some(action_event_id))
        })
        .unwrap();
    assert_eq!(growth.space, "p5_occupation_or_family_growth");
    assert_eq!(growth.family.as_ref().unwrap().newborn_workers, vec![2]);
    game.validate().unwrap();
    game.apply("guest-growth-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    game.validate().unwrap();
    game.apply("guest-growth-place-again", placement).unwrap();
    automatic(&mut game);
    apply(&mut game, Command::ChooseFamilyGrowth { player: 0 });
    finish(&mut game);
    until_turn(&mut game, 6, 0);
    assert!(game.state.players[0].guest_workers.is_empty());
    assert!(game.state.players[0].newborns.is_empty());
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    for worker in [
        WorkerRef::Guest { index: 0 },
        WorkerRef::Family { index: 2 },
    ] {
        let returns = game.state.lifecycle_trace.iter().filter(|event| {
            event.round == 5
                && event.actor == Some(0)
                && event.boundary.is_none()
                && matches!(
                    &event.result,
                    Some(LifecycleResult::WorkerReturn { worker: returned, from, to })
                        if returned == &worker
                            && from == "p5_occupation_or_family_growth"
                            && to == "home"
                )
        });
        assert_eq!(returns.count(), 1);
    }
    game.validate().unwrap();
    let replayed = game.record().replay().unwrap();
    assert_eq!(replayed.game().state.players, game.state.players);
    assert_eq!(replayed.game().state.spaces, game.state.spaces);
    assert_eq!(replayed.record(), game.record());
}

#[test]
fn i_guest_interaction_round14_real_card_play_has_no_round15_turn() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Guest)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    for round in 2..=12 {
        until_turn(&mut game, round, 0);
    }
    until_turn(&mut game, 13, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_hand_state(&mut game, |game| {
        game.state.round == 13
            && game
                .feeding_observation()
                .is_some_and(|feeding| feeding.player == 0)
    });
    assert!(game.state.players[0].inventory[&Good::Food] >= 2);
    apply(&mut game, Command::Feed { player: 0, food: 0 });
    until_turn(&mut game, 14, 0);
    let trace_start = game.state.trace.len();
    play(&mut game, "starting_player", CardId::Guest);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Guest)
    );
    assert_eq!(
        game.state.players[0].guest_workers,
        vec![GuestWorker {
            use_decision: crate::worker_availability::GuestUseDecision::Accepted,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            round: 15,
            space: None
        }]
    );
    until_turn(&mut game, 14, 0);
    assert_eq!(
        game.guest_availability(0, 0).unwrap(),
        worker_availability::WorkerAvailability::OutsideRound { round: 15 }
    );
    assert!(
        game.legal_actions()
            .iter()
            .all(|command| !matches!(command, Command::PlaceGuest { .. }))
    );
    let before = game.clone();
    assert!(
        game.apply(
            "unusable-round15-guest",
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "forest".into()
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    until_hand_state(&mut game, |game| game.state.phase == Phase::GameComplete);
    assert_eq!(game.state.round, 14);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(
        game.state.players[0].guest_workers,
        vec![GuestWorker {
            use_decision: crate::worker_availability::GuestUseDecision::Accepted,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            round: 15,
            space: None
        }]
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .skip(trace_start)
            .filter(|event| event.actor == 0 && event.stage == Stage::WorkerPlaceBody)
            .count(),
        2
    );
    assert_eq!(game.state.outcome.as_ref().unwrap().scores[0].family, 6);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn i_harvest_corn_storehouse_reseeding_is_visible_to_helper_save_undo_and_replay() {
    let seed = (0..10_000).find(|&seed| {
        let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None).unwrap().hands;
        hands[0].contains(&CardId::Gardener) && hands[0].contains(&CardId::HarvestHelper)
            && hands[1].contains(&CardId::CornStorehouse)
    }).expect("bounded ordinary I deal includes both harvest occupations and an opponent's Corn Storehouse");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    let place_other = |game: &mut Game, space: &str| {
        let command = game
            .legal_actions()
            .into_iter()
            .find(|c| {
                matches!(c,
            Command::Place { player: 1, space: chosen, .. } if chosen == space)
            })
            .unwrap();
        apply(game, command);
        automatic(game);
    };
    play(&mut game, "occupation", CardId::Gardener);
    until_turn(&mut game, 1, 1);
    place_other(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 1, 1);
    place_other(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::HarvestHelper);
    until_turn(&mut game, 2, 1);
    place_other(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 1);
    place_other(&mut game, "starting_player");
    let command = game
        .card_choices_for_card_at(1, "starting_player", CardId::CornStorehouse)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, command);
    finish(&mut game);
    let original = CellId::new(4, 2).unwrap();
    let reseeded = CellId::new(3, 2).unwrap();
    until_turn(&mut game, 3, 1);
    place_other(&mut game, "plow_field");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 1,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![original],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 3, 1);
    place_other(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 4, 1);
    place_other(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 1,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: original.into(),
                    crop: Crop::Grain,
                }],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 1);
    place_other(&mut game, "plow_field");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 1,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![reseeded],
            },
        },
    );
    finish(&mut game);
    until_hand_state(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.operation.target == "harvest-field"
                && t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::CornStorehouse)
        })
    });
    assert_eq!(game.state.round, 4);
    assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 2);
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&1));
    let timing = game.timing_observation().unwrap();
    let corn = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::CornStorehouse)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 1,
            key: corn.key,
        },
    );
    automatic(&mut game);
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 1,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: reseeded.into(),
                    crop: Crop::Grain,
                }],
            },
        },
    );
    automatic(&mut game);
    until_hand_state(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.operation.target == "harvest-feeding"
                && t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::HarvestHelper)
        })
    });
    assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 4);
    assert!(!game.state.players[1].inventory.contains_key(&Good::Grain));
    let before = game.state.clone();
    let before_record = game.record();
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    let food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let timing = game.timing_observation().unwrap();
    let helper = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::HarvestHelper)
        .unwrap();
    let TimingEffect::HarvestOtherGrainField { fields } = &helper.effect else {
        panic!("grain fields")
    };
    let source = fields
        .iter()
        .find_map(|&(owner, source)| {
            (owner == 1 && game.crop_site(owner, source) == Some(reseeded.into())).then_some(source)
        })
        .unwrap();
    let choose = Command::ChooseEffectOption {
        player: 0,
        key: helper.key,
        option: EffectOption::HarvestOtherGrainField { player: 1, source },
    };
    assert!(game.legal_actions_for(0).unwrap().contains(&choose));
    let accepted = game.apply("helper-new-corn-field", choose.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("helper-new-corn-field", choose).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Grain),
        Some(&(grain + 1))
    );
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(food + 2))
    );
    assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 3);
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(entry.command,
        RecordDecision::ChooseHarvestOtherGrainField { source_player: 1, site, .. } if site == reseeded.into())));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    game.apply("helper-new-corn-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, before);
    assert_eq!(game.record().commands, before_record.commands);
    assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 4);
    let timing = game.timing_observation().unwrap();
    let helper = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::HarvestHelper)
        .unwrap();
    let TimingEffect::HarvestOtherGrainField { fields } = &helper.effect else {
        panic!("grain fields after Undo")
    };
    let source = fields
        .iter()
        .find_map(|&(owner, source)| {
            (owner == 1 && game.crop_site(owner, source) == Some(original.into())).then_some(source)
        })
        .unwrap();
    game.apply(
        "helper-reselect-original-field",
        Command::ChooseEffectOption {
            player: 0,
            key: helper.key,
            option: EffectOption::HarvestOtherGrainField { player: 1, source },
        },
    )
    .unwrap();
    automatic(&mut game);
    assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 3);
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(entry.command,
        RecordDecision::ChooseHarvestOtherGrainField { source_player: 1, site, .. } if site == original.into())));
    assert!(!record.commands.iter().any(|entry| matches!(entry.command,
        RecordDecision::ChooseHarvestOtherGrainField { site, .. } if site == reseeded.into())));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    // Undo preserves the live event allocator; public replay has only surviving
    // decisions and therefore allocates fresh IDs for the replacement transfer.
    assert_eq!(replay.game().phase(), game.phase());
    assert_eq!(replay.game().state.round, game.state.round);
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.spaces, game.state.spaces);
    assert_eq!(replay.game().state.card_table, game.state.card_table);
    assert_eq!(replay.game().calculate_outcome(), game.calculate_outcome());
    assert_eq!(replay.record(), record);
}

#[test]
fn i_corn_storehouse_real_harvest_reseeds_depleted_field_and_replays_fieldsman() {
    let seed = (0..100_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::CornStorehouse)
                && hands[0].contains(&CardId::Fieldsman)
                && hands[1].contains(&CardId::FieldWorker)
        })
        .expect("bounded ordinary I deal has both owner cards and another player's Field Worker");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::CornStorehouse);
    until_turn(&mut game, 3, 0);
    place(&mut game, "plow_field");
    let cell = CellId::try_from(2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 3, 1);
    let occupation = game
        .legal_actions()
        .into_iter()
        .find(|a| matches!(a, Command::Place { player: 1, space, .. } if space == "occupation"))
        .unwrap();
    apply(&mut game, occupation);
    automatic(&mut game);
    let worker = game
        .card_choices_for_card_at(1, "occupation", CardId::FieldWorker)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, worker);
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "sow_and_bake");
    let sow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        room_costs: vec![],
        renovation_cost: None,
        plan: FarmPlan::Sow {
            plantings: vec![Planting {
                site: cell.into(),
                crop: Crop::Grain,
            }],
        },
    };
    apply(&mut game, sow.clone());
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 3);
    until_turn(&mut game, 4, 0);
    play(&mut game, "occupation", CardId::Fieldsman);
    for round in [5, 8] {
        until_turn(&mut game, round, 0);
        let grain = game.state.players[0].inventory[&Good::Grain];
        apply(
            &mut game,
            Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: grain,
            },
        );
        automatic(&mut game);
        assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    }
    until_hand_state(&mut game, |g| {
        g.state.round == 9
            && g.timing_observation().is_some_and(|t| {
                t.operation.target == "harvest-field"
                    && t.choices
                        .iter()
                        .any(|c| c.source_card == CardId::CornStorehouse)
            })
    });
    assert!(matches!(
        game.state.players[0].farm.cell(cell),
        crate::farm::Cell::Field { stacks, .. } if stacks.is_empty()
    ));
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    let before = game.state.clone();
    let food_before = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::CornStorehouse)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    automatic(&mut game);
    assert!(game.legal_actions_for(0).unwrap().contains(&sow));
    let accepted = game.apply("corn-natural-sow", sow.clone()).unwrap();
    assert_eq!(game.apply("corn-natural-sow", sow).unwrap(), accepted);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut undone = restored.clone();
    undone
        .apply("corn-natural-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(undone.state, before);
    undone.validate().unwrap();
    automatic(&mut game);
    automatic(&mut restored);
    while !game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .any(|c| c.source_card == CardId::Fieldsman)
    {
        let timing = game.timing_observation().unwrap();
        let worker = timing
            .choices
            .iter()
            .find(|c| c.source_card == CardId::FieldWorker)
            .expect("only the other player's mandatory sow reaction precedes Fieldsman");
        let command = Command::ChooseEffect {
            player: timing.player,
            key: worker.key,
        };
        apply(&mut game, command.clone());
        apply(&mut restored, command);
        automatic(&mut game);
        automatic(&mut restored);
    }
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 2);
    let timing = game.timing_observation().unwrap();
    let fieldsman = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Fieldsman)
        .unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: fieldsman.key,
    };
    let mut saved_after: Game =
        serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved_after.validate().unwrap();
    let accepted = game
        .apply("corn-natural-fieldsman", command.clone())
        .unwrap();
    assert_eq!(
        saved_after
            .apply("corn-natural-fieldsman", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(
        game.apply("corn-natural-fieldsman", command).unwrap(),
        accepted
    );
    automatic(&mut game);
    automatic(&mut saved_after);
    if let Some(timing) = game.timing_observation()
        && let Some(worker) = timing
            .choices
            .iter()
            .find(|c| c.source_card == CardId::FieldWorker)
    {
        let command = Command::ChooseEffect {
            player: timing.player,
            key: worker.key,
        };
        apply(&mut game, command.clone());
        apply(&mut saved_after, command);
        automatic(&mut game);
        automatic(&mut saved_after);
    }
    assert_eq!(game, saved_after);
    assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 4);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(food_before + 1))
    );
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn i_corn_storehouse_normal_i_play_saves_retries_undoes_and_replays() {
    let card = CardId::CornStorehouse;
    let seed = (0..100)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&card)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    place(&mut game, "starting_player");
    let command = game.card_choices_for_card_at(0, "starting_player", card).into_iter().find(|command| matches!(command, Command::ChooseCard { cost: cards::CostChoice::ResourceAlternative { goods }, .. } if goods == &crate::goods(&[(Good::Wood, 2), (Good::Reed, 2)]))).unwrap();
    let accepted = game.apply("i-corn-real-play", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("i-corn-real-play", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert!(game.state.card_table.owned(0).unwrap().contains(&card));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Wood),
        Some(&(before.players[0].inventory[&Good::Wood] - 2))
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), None);
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    game.apply("i-corn-real-undo", Command::Undo { player: 0 })
        .unwrap();
    game.validate().unwrap();
    assert_eq!(game.state, before);
}

fn plant_vegetable_fields(game: &mut Game, count: usize) {
    let cells = [CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()];
    let (farm, _) = game.state.players[0]
        .farm
        .clone()
        .plan(FarmPlan::Plow {
            source: crate::PlowSource::Ordinary,
            cells: cells[..count].to_vec(),
        })
        .unwrap();
    let (farm, _) = farm
        .plan(FarmPlan::Sow {
            plantings: cells[..count]
                .iter()
                .copied()
                .map(|cell| Planting {
                    site: (cell).into(),
                    crop: Crop::Vegetable,
                })
                .collect(),
        })
        .unwrap();
    game.state.players[0].farm = farm;
}

fn apply(game: &mut Game, command: Command) {
    let id = format!("hand-{}", game.ledger.len());
    game.apply(&id, command).unwrap();
}

fn automatic(game: &mut Game) {
    for _ in 0..200 {
        if !game.legal_actions().contains(&Command::Advance) {
            return;
        }
        apply(game, Command::Advance);
    }
    panic!("automatic child failed to finish");
}

fn finish(game: &mut Game) {
    finish_with_card(game, None);
}

fn finish_with_card(game: &mut Game, card: Option<CardId>) {
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.housing_observation().is_some() {
            game.recommend()
                .expect("housing recommendation keeps the maximum headcount")
        } else {
            actions
                .iter()
                .find(|a| {
                    matches!(
                        a,
                        Command::ChooseTableConversion { accept: false, .. }
                            | Command::UseStoredGood {
                                action: crate::stored_goods::StoredGoodAction::Deposit {
                                    amount: 0
                                },
                                ..
                            }
                            | Command::ChooseGovernor {
                                choice: crate::governor::GovernorChoice::Keep { .. },
                                ..
                            }
                            | Command::ChooseFenceMarker { .. }
                            | Command::ChooseBakingMarker { .. }
                            | Command::ChooseImmediateRemodel { .. }
                            | Command::ChooseCropWithdrawal { .. }
                            | Command::ChooseImmediateCardEffect { .. }
                            | Command::ChooseEffect { .. }
                            | Command::ChooseEffectOption { .. }
                            | Command::ChooseHousing { .. }
                            | Command::ReorderFutureRounds { .. }
                    )
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| matches!(a, Command::FinishAction { .. }))
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| matches!(a, Command::ChooseCard { .. }))
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| matches!(a, Command::ChooseFarm { .. }))
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| matches!(a, Command::FinishBake { .. }))
                })
                .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
                .cloned()
                .or_else(|| {
                    game.recommend().filter(|command| {
                        !matches!(
                            command,
                            Command::Undo { .. }
                                | Command::UseStoredGood { .. }
                                | Command::ReturnPersonalGood { .. }
                                | Command::ConvertRaw { .. }
                                | Command::ConvertCard { .. }
                                | Command::ConvertCardBatch { .. }
                                | Command::InspectFutureRounds { .. }
                                | Command::ActivateTemporaryGuest { .. }
                                | Command::CommitTemporaryGuest { .. }
                                | Command::GrowAdultFamily { .. }
                                | Command::SkipWorkTurn { .. }
                                | Command::UseSchoolhouse { .. }
                        )
                    })
                })
                .unwrap_or_else(|| {
                    panic!(
                        "unexpected unresolved choice: card={card:?}, actions={actions:?}, pending={:?}, lifecycle={:?}",
                        game.state.pending,
                        game.state.lifecycle.front()
                    )
                })
        };
        apply(game, command);
    }
    panic!("hand action failed to finish: card={card:?}");
}

fn until_turn(game: &mut Game, round: u8, player: usize) {
    until_hand_state(game, |game| {
        game.state.round == round
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(player)
    });
}

fn until_hand_state(game: &mut Game, reached: impl Fn(&Game) -> bool) {
    for _ in 0..1000 {
        if reached(game) {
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
                "forest",
            ]
            .iter()
            .find_map(|id| {
                actions
                    .iter()
                    .find(|a| matches!(a, Command::Place {space, ..} | Command::PlaceGuest {space, ..} if space==id))
            })
            .cloned()
            .unwrap_or_else(|| panic!("filler action exists: round={} current={:?} actions={actions:?}", game.state.round, game.state.current_player))
        } else {
            actions
                .iter()
                .find(|a| {
                    matches!(
                        a,
                        Command::ChooseImmediateCardEffect { .. }
                            | Command::ChooseEffect { .. }
                            | Command::ChooseEffectOption { .. }
                            | Command::FinishAction { .. }
                            | Command::ChooseTravelingPlayers { .. }
                            | Command::ChooseBreeding { .. }
                    )
                })
                .or_else(|| {
                    actions
                        .iter()
                        .filter(|a| matches!(a, Command::Feed { .. }))
                        .max_by_key(|a| match a {
                            Command::Feed { food, .. } => *food,
                            _ => 0,
                        })
                })
                .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
                .cloned()
                .unwrap_or_else(|| panic!("unexpected lifecycle choice: {actions:?}"))
        };
        apply(game, command);
    }
    panic!("did not reach requested work turn");
}

fn place(game: &mut Game, space: &str) {
    let worker = game.state.players[0]
        .workers
        .iter()
        .enumerate()
        .find_map(|(worker, placement)| {
            (placement.is_none() && !game.state.players[0].newborns.contains(&worker))
                .then_some(worker)
        })
        .expect("an unplaced worker");
    let command = Command::Place {
        player: 0,
        worker,
        space: space.into(),
    };
    apply(game, command);
    automatic(game);
}

fn play(game: &mut Game, space: &str, card: CardId) {
    place(game, space);
    let command = game
        .card_choices_for_card_at(0, space, card)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no legal play for {card}"));
    apply(game, command);
    finish_with_card(game, Some(card));
}

fn until_work_phase_start_timing(game: &mut Game, round: u8) {
    let safe_spaces = [
        "day_laborer",
        "grain_seeds",
        "plow_field",
        "starting_player",
        "p5_build_room_or_traveling_players",
        "build_rooms_or_stables",
    ];
    for _ in 0..1000 {
        if game.timing_observation().is_some_and(|timing| {
            timing.round == round
                && timing.operation.target == "work-phase"
                && timing.boundary == Boundary::Start
        }) {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            safe_spaces
                .iter()
                .find_map(|id| {
                    actions.iter().find(
                        |action| matches!(action, Command::Place { space, .. } if space == id),
                    )
                })
                .cloned()
                .expect("a filler action that preserves board-goods spaces")
        } else {
            actions
                .iter()
                .find(|action| matches!(action, Command::FinishTiming { .. }))
                .or_else(|| {
                    actions
                        .iter()
                        .find(|action| matches!(action, Command::FinishAction { .. }))
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|action| matches!(action, Command::ChooseTravelingPlayers { .. }))
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|action| matches!(action, Command::ChooseFarm { .. }))
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|action| matches!(action, Command::Advance))
                })
                .cloned()
                .unwrap_or_else(|| panic!("unexpected choice before work-phase.start: {actions:?}"))
        };
        apply(game, command);
    }
    panic!("did not reach work-phase.start timing");
}

#[test]
fn real_work_phase_board_goods_choices_save_replay_and_preserve_take_source() {
    let mut game = Game::new(573, 0).unwrap();
    let hand = game.state.card_table.hand(0).unwrap();
    assert!(hand.contains(&CardId::WoodDistributor));
    assert!(hand.contains(&CardId::Foreman));

    let wood_before = game.state.players[0]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    play(&mut game, "occupation", CardId::WoodDistributor);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Wood),
        Some(&(wood_before + 2))
    );
    until_turn(&mut game, 1, 0);
    play(&mut game, "p5_occupation_or_family_growth", CardId::Foreman);
    until_work_phase_start_timing(&mut game, 2);

    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    assert_eq!(timing.choices.len(), 2);
    let foreman = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Foreman)
        .unwrap();
    assert!(matches!(
        foreman.effect,
        TimingEffect::PlaceGoodsOnActionSpace { .. }
    ));
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: foreman.key,
            option: EffectOption::ActionSpace {
                space: "fishing".into(),
            },
        },
    );
    automatic(&mut game);

    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices.len(), 1);
    let distributor = timing.choices[0].clone();
    assert_eq!(distributor.source_card, CardId::WoodDistributor);
    assert_eq!(
        distributor.effect,
        TimingEffect::DistributeActionSpaceGoods {
            good: Good::Wood,
            from: "forest".into(),
            destinations: ["clay_pit", "reed_bank", "fishing"]
                .map(str::to_owned)
                .to_vec(),
            amount_each: 2,
        }
    );
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: distributor.key,
        },
    );
    automatic(&mut game);

    let saved = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let json = serde_json::to_string(&record).unwrap();
    assert!(json.contains("\"kind\":\"action_space\",\"space\":\"fishing\""));
    assert!(!json.contains("instance_id"));
    assert!(!json.contains("event_id"));
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);

    let forest = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "forest")
        .unwrap();
    assert_eq!(forest.accumulation.get(&Good::Wood), None);
    for id in ["clay_pit", "reed_bank", "fishing"] {
        let space = game
            .state
            .spaces
            .iter()
            .find(|space| space.id == id)
            .unwrap();
        assert_eq!(space.accumulation.get(&Good::Wood), Some(&2));
    }
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert_eq!(
        game.state.current_player,
        Some(game.state.round_starting_player)
    );
    until_turn_on_spaces(&mut game, 2, 0, &["day_laborer"]);
    place(&mut game, "fishing");
    finish(&mut game);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food_before + 3))
    );
    let food_bundle = game
        .state
        .trace
        .iter()
        .flat_map(|event| &event.goods)
        .find(|bundle| bundle.goods.get(&Good::Food) == Some(&3))
        .unwrap();
    assert_eq!(
        food_bundle.from,
        GoodsSource::ActionSpace {
            space: "fishing".into()
        }
    );
}

#[test]
fn real_seed_seller_then_woodcutter_preserves_immediate_and_trigger_provenance_and_replay() {
    let mut game = Game::new(818, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::SeedSeller)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Woodcutter)
    );
    // Discarded event allocation must not change later persisted ability keys.
    place(&mut game, "forest");
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.record().commands.is_empty());
    play(&mut game, "occupation", CardId::SeedSeller);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    let activation = game
        .state
        .card_table
        .activation(CardId::SeedSeller)
        .unwrap();
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|e| {
            e.boundary.is_none()
                && matches!(e.result, Some(LifecycleResult::ImmediateCardReceipt { .. }))
        })
        .unwrap();
    assert_eq!(receipt.operation.parent_event_id, Some(activation.event_id));
    assert!(
        matches!(receipt.result, Some(LifecycleResult::ImmediateCardReceipt {card:CardId::SeedSeller, activation_event_id,..}) if activation_event_id==activation.event_id)
    );
    assert!(
        !game
            .state
            .trace
            .iter()
            .any(|e| e.stage == Stage::CardPaymentBody)
    );
    until_turn(&mut game, 1, 0);
    play(
        &mut game,
        "p5_occupation_or_family_growth",
        CardId::Woodcutter,
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    let record_len = game.record().commands.len();
    place(&mut game, "forest");
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "goods-take");
    let key = timing.choices[0].key;
    assert_eq!(
        key,
        BoundaryKey::Ability {
            instance_id: game
                .state
                .card_table
                .activation(CardId::Woodcutter)
                .unwrap()
                .event_id,
            ability_index: 0
        }
    );
    let selected = Command::ChooseEffect { player: 0, key };
    let id = "real-woodcutter";
    let first = game.apply(id, selected.clone()).unwrap();
    assert_eq!(game.apply(id, selected.clone()).unwrap(), first);
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&7));
    let record = game.record();
    assert!(record.commands.iter().any(|entry| {
        matches!(
            entry.command,
            RecordDecision::ChooseEffect {
                effect: EffectReference::Ability {
                    source_card: CardId::Woodcutter,
                    ability_index: 0
                },
                ..
            }
        )
    }));
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.spaces, game.state.spaces);
    assert_eq!(replay.game().state.phase, game.state.phase);
    assert_eq!(
        replay.game().state.current_player,
        game.state.current_player
    );
    assert_eq!(
        replay
            .game()
            .record()
            .commands
            .into_iter()
            .map(|entry| entry.command)
            .collect::<Vec<_>>(),
        record
            .commands
            .iter()
            .map(|entry| entry.command.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(replay.record(), record);
    let mut invalid = record.clone();
    let effect = invalid
        .commands
        .iter_mut()
        .find_map(|entry| match &mut entry.command {
            RecordDecision::ChooseEffect { effect, .. } => Some(effect),
            _ => None,
        })
        .unwrap();
    *effect = EffectReference::Ability {
        source_card: CardId::SeedSeller,
        ability_index: 0,
    };
    assert!(matches!(invalid.replay(), Err(RuleError::InvalidRecord(_))));
    game.validate().unwrap();
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().commands.len(), record_len);
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.spaces, game.state.spaces);
}

#[test]
fn occupation_fees_follow_owned_count_across_both_action_spaces() {
    for first_space in ["occupation", "p5_occupation_or_family_growth"] {
        let mut game = Game::new(16425, 0).unwrap();
        let second_space = if first_space == "occupation" {
            "p5_occupation_or_family_growth"
        } else {
            "occupation"
        };
        play(&mut game, first_space, CardId::Woodcutter);
        let first_fee = u32::from(first_space != "occupation");
        assert_eq!(game.state.players[0].inventory[&Good::Food], 2 - first_fee);
        until_turn(&mut game, 1, 0);
        play(&mut game, second_space, CardId::ReedCollector);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            1 - first_fee
        );
        until_turn(&mut game, 2, 0);
        place(&mut game, "day_laborer");
        finish(&mut game);
        until_turn(&mut game, 2, 0);
        let before = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        play(
            &mut game,
            "p5_occupation_or_family_growth",
            CardId::ClayDeliveryman,
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            before - 2
        );
        assert_eq!(game.record().replay().unwrap().game().state, game.state);
    }
}

#[test]
fn starting_player_minor_uses_hand_then_bonus_is_additional_card_receipt() {
    let mut game = Game::new(57, 0).unwrap();
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::FishingRod);
    assert_eq!(game.state.starting_player, 0);
    assert!(
        !game
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::FishingRod)
    );
    until_turn(&mut game, 2, 0);
    let food = game.state.players[0].inventory[&Good::Food];
    // Filler took fishing in round1, so base food is one at round2.
    place(&mut game, "fishing");
    let base = game.state.pending.as_ref().unwrap().bundles[0].goods[&Good::Food];
    assert_eq!(
        game.timing_observation().unwrap().choices[0].effect,
        TimingEffect::Receive {
            goods: goods(&[(Good::Food, 1)])
        }
    );
    finish(&mut game);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        food + base + 1
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn real_raft_choice_is_semantic_forward_only_and_replays_the_selected_bundle() {
    let mut game = Game::new(12, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Raft)
    );
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::Raft);
    until_turn(&mut game, 2, 0);

    let record_len = game.record().commands.len();
    let reed_before = game.state.players[0]
        .inventory
        .get(&Good::Reed)
        .copied()
        .unwrap_or(0);
    place(&mut game, "fishing");
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices.len(), 1);
    assert_eq!(timing.choices[0].source_card, CardId::Raft);
    let key = timing.choices[0].key;
    let selected = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::Receive {
            goods: goods(&[(Good::Reed, 1)]),
        },
    };
    let transition = game.apply("real-raft-reed", selected.clone()).unwrap();
    assert_eq!(game.apply("real-raft-reed", selected).unwrap(), transition);
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    assert_eq!(
        game.state.players[0].inventory[&Good::Reed],
        reed_before + 1
    );

    let record = game.record();
    let recorded = record
        .commands
        .iter()
        .find_map(|entry| match &entry.command {
            RecordDecision::ChooseEffectOption { effect, option, .. } => Some((effect, option)),
            _ => None,
        })
        .expect("raft option decision is recorded");
    assert_eq!(
        recorded,
        (
            &EffectReference::Ability {
                source_card: CardId::Raft,
                ability_index: 0,
            },
            &EffectOption::Receive {
                goods: goods(&[(Good::Reed, 1)]),
            }
        )
    );
    let json = serde_json::to_value(&record).unwrap();
    let option_json = json["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["command"]["type"] == "choose_effect_option")
        .unwrap();
    assert!(option_json["command"].get("key").is_none());
    assert_eq!(option_json["command"]["effect"]["source_card"], "101022");
    assert_eq!(option_json["command"]["option"]["goods"]["reed"], 1);
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);

    let mut invalid = record.clone();
    let option = invalid
        .commands
        .iter_mut()
        .find_map(|entry| match &mut entry.command {
            RecordDecision::ChooseEffectOption { option, .. } => Some(option),
            _ => None,
        })
        .unwrap();
    *option = EffectOption::Receive {
        goods: goods(&[(Good::Food, 1), (Good::Reed, 1)]),
    };
    assert!(matches!(invalid.replay(), Err(RuleError::InvalidRecord(_))));

    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.record().commands.len(), record_len);
    assert!(
        !game
            .record()
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::ChooseEffectOption { .. }))
    );
}

#[test]
fn failed_final_card_payment_returns_to_choice_without_spending_or_losing_the_hand() {
    let mut game = Game::with_decks(95, 0, vec![Deck::E, Deck::Delta]).unwrap();
    for card in [CardId::Engineer, CardId::MarketStall] {
        assert!(game.state.card_table.hand(0).unwrap().contains(&card));
    }
    play(&mut game, "occupation", CardId::Engineer);
    until_turn(&mut game, 1, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "starting_player");
    let choice = Command::ChooseCard {
        player: 0,
        card: CardId::MarketStall,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&choice));
    apply(&mut game, choice);
    until_hand_state(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "card-play"
                && timing.boundary == Boundary::Before
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Engineer)
        })
    });
    let convert = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    assert!(game.legal_actions().contains(&convert));
    apply(&mut game, convert);
    until_hand_state(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
    let inventory = game.state.players[0].inventory.clone();
    apply(&mut game, Command::Advance);
    let pending = game.state.pending.as_ref().unwrap();
    assert_eq!(pending.stage, Stage::ActionChoice);
    assert!(pending.card_play.is_none());
    assert_eq!(game.state.players[0].inventory, inventory);
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::MarketStall)
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.validate().unwrap();
    finish(&mut game);
    assert!(game.state.pending.is_none());
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::MarketStall)
    );
}

#[test]
fn real_field_watchman_grant_records_only_the_effect_and_farm_decisions() {
    let mut game = (0_u64..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::FieldWatchman)
        })
        .expect("a deterministic deal includes Field Watchman");
    play(&mut game, "occupation", CardId::FieldWatchman);
    until_turn(&mut game, 1, 0);
    let before = game.state.clone();
    let record_len = game.record().commands.len();
    place(&mut game, "grain_seeds");
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "action-use");
    assert_eq!(timing.boundary, Boundary::After);
    assert_eq!(timing.choices[0].source_card, CardId::FieldWatchman);
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: timing.choices[0].key,
        },
    );
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.state, game.state);
    let farm_choice = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .expect("Field Watchman opens an explicit one-field choice");
    apply(&mut game, farm_choice);
    automatic(&mut game);
    if game.timing_observation().is_some() {
        apply(&mut game, Command::FinishTiming { player: 0 });
    }
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.fields().len(), 1);

    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffect {
            effect: EffectReference::Ability {
                source_card: CardId::FieldWatchman,
                ability_index: 0,
            },
            ..
        }
    )));
    assert!(
        record
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::ChooseFarm { .. }))
    );
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state.players, game.state.players);
    assert_eq!(replayed.game().state.spaces, game.state.spaces);
    assert_eq!(replayed.record(), record);
    game.validate().unwrap();

    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().commands.len(), record_len);
}

#[test]
fn real_batched_nonfood_conversion_is_stable_in_the_public_record_and_replay() {
    let mut game = Game::new(25, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::ClayFirer)
    );
    place(&mut game, "p5_clay_3");
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::ClayFirer);
    until_turn(&mut game, 2, 0);
    let clay_before = game.state.players[0].inventory[&Good::Clay];
    let stone_before = game.state.players[0]
        .inventory
        .get(&Good::Stone)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::ClayFirer,
            recipe_index: 1,
            units: 1,
        },
    );
    automatic(&mut game);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        clay_before - 3
    );
    assert_eq!(
        game.state.players[0].inventory[&Good::Stone],
        stone_before + 2
    );

    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ConvertCard {
            player: 0,
            card: CardId::ClayFirer,
            recipe_index: 1,
            units: 1,
        }
    )));
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record.clone());
    assert_eq!(
        replayed
            .game()
            .record()
            .commands
            .into_iter()
            .map(|entry| entry.command)
            .collect::<Vec<_>>(),
        record
            .commands
            .iter()
            .map(|entry| entry.command.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn real_market_crier_distribution_is_semantic_and_replays_each_recipient() {
    let mut game = Game::new(26, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::MarketCrier)
    );
    play(&mut game, "occupation", CardId::MarketCrier);
    until_turn(&mut game, 1, 0);
    place(&mut game, "grain_seeds");
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices.len(), 1);
    assert_eq!(timing.choices[0].source_card, CardId::MarketCrier);
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: timing.choices[0].key,
        },
    );
    finish(&mut game);

    assert_eq!(game.state.players[0].inventory[&Good::Grain], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
    for player in 1..PLAYER_COUNT {
        assert_eq!(game.state.players[player].inventory[&Good::Grain], 1);
    }
    let record = game.record();
    assert!(record.commands.iter().any(|entry| {
        matches!(
            entry.command,
            RecordDecision::ChooseEffect {
                effect: EffectReference::Ability {
                    source_card: CardId::MarketCrier,
                    ability_index: 0
                },
                ..
            }
        )
    }));
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(
        replayed
            .game()
            .record()
            .commands
            .into_iter()
            .map(|entry| entry.command)
            .collect::<Vec<_>>(),
        record
            .commands
            .into_iter()
            .map(|entry| entry.command)
            .collect::<Vec<_>>()
    );
}

#[test]
fn vegetable_field_prerequisites_use_fields_that_currently_contain_vegetables() {
    let hands = [
        vec![CardId::StrawberryPatch, CardId::HerbGarden],
        vec![],
        vec![],
        vec![],
        vec![],
    ];
    let mut game = Game::new(57, 0).unwrap();
    game.state.card_table = CardTable::new(hands.clone()).unwrap();
    let offered = game.card_choices_at(0, "starting_player");
    assert!(!offered.iter().any(|choice| {
        matches!(
            choice,
            Command::ChooseCard {
                card: CardId::HerbGarden | CardId::StrawberryPatch,
                ..
            }
        )
    }));

    plant_vegetable_fields(&mut game, 1);
    let offered = game.card_choices_at(0, "starting_player");
    assert!(offered.iter().any(|choice| {
        matches!(
            choice,
            Command::ChooseCard {
                card: CardId::HerbGarden,
                ..
            }
        )
    }));
    assert!(!offered.iter().any(|choice| {
        matches!(
            choice,
            Command::ChooseCard {
                card: CardId::StrawberryPatch,
                ..
            }
        )
    }));

    let mut game = Game::new(57, 0).unwrap();
    game.state.card_table = CardTable::new(hands).unwrap();
    plant_vegetable_fields(&mut game, 2);
    let offered = game.card_choices_at(0, "starting_player");
    assert!(offered.iter().any(|choice| {
        matches!(
            choice,
            Command::ChooseCard {
                card: CardId::StrawberryPatch,
                ..
            }
        )
    }));
}

#[test]
fn real_granary_alternative_cost_survives_the_final_record_replay() {
    let mut game = Game::new(2, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Granary)
    );
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_clay_3");
    until_turn(&mut game, 1, 0);
    place(&mut game, "starting_player");
    let choice = Command::ChooseCard {
        player: 0,
        card: CardId::Granary,
        cost: CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Clay, 3)]),
        },
    };
    assert!(game.legal_actions().contains(&choice));
    apply(&mut game, choice);
    finish(&mut game);

    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Granary)
    );
    assert_eq!(
        game.state
            .card_table
            .reservations()
            .filter(|reservation| reservation.source == CardId::Granary)
            .map(|reservation| reservation.round)
            .collect::<Vec<_>>(),
        vec![8, 10, 12]
    );
    let replayed = game.record().replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    replayed.validate().unwrap();
}

#[test]
fn real_pass_left_card_replays_receipt_and_final_hand_location() {
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::CornSheaf)
                .then_some(game)
        })
        .expect("a deterministic seed deals Corn Sheaf to player zero");
    let grain_before = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);

    play(&mut game, "starting_player", CardId::CornSheaf);

    assert_eq!(
        game.state.players[0].inventory.get(&Good::Grain).copied(),
        Some(grain_before + 1)
    );
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::CornSheaf)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::CornSheaf)
    );
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseCard {
            card: CardId::CornSheaf,
            ..
        }
    )));
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    replayed.validate().unwrap();
}

#[test]
fn real_immediate_card_choice_record_replays_the_surviving_semantic_decision() {
    let mut game = Game::new(4, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::BuildingMaterial)
    );
    let wood = ImmediateCardOption::Receive {
        goods: goods(&[(Good::Wood, 1)]),
    };
    let clay = ImmediateCardOption::Receive {
        goods: goods(&[(Good::Clay, 1)]),
    };

    for option in [wood, clay.clone()] {
        place(&mut game, "starting_player");
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::BuildingMaterial,
                cost: CostChoice::Resources,
            },
        );
        automatic(&mut game);
        assert_eq!(
            game.immediate_card_choice_observation()
                .unwrap()
                .source_card,
            CardId::BuildingMaterial
        );
        apply(
            &mut game,
            Command::ChooseImmediateCardEffect {
                player: 0,
                source_card: CardId::BuildingMaterial,
                option,
            },
        );
        finish(&mut game);
        if !game.state.players[0].inventory.contains_key(&Good::Clay) {
            apply(&mut game, Command::Undo { player: 0 });
            assert!(game.record().commands.is_empty());
        }
    }

    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::BuildingMaterial)
    );
    let record = game.record();
    let choices = record
        .commands
        .iter()
        .filter_map(|entry| match &entry.command {
            RecordDecision::ChooseImmediateCardEffect {
                player,
                source_card,
                option,
            } => Some((*player, *source_card, option.clone())),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(choices, vec![(0, CardId::BuildingMaterial, clay.clone())]);
    let json = serde_json::to_string(&record).unwrap();
    assert!(json.contains("choose_immediate_card_effect"));
    assert!(!json.contains("activation_event_id"));
    assert!(!json.contains("instance_id"));
    game.validate().unwrap();
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);

    let replayed = record.replay().unwrap();
    let replayed_game = replayed.game();
    assert_eq!(replayed_game.state.phase, game.state.phase);
    assert_eq!(replayed_game.state.round, game.state.round);
    assert_eq!(
        replayed_game.state.current_player,
        game.state.current_player
    );
    assert_eq!(replayed_game.state.players, game.state.players);
    assert_eq!(replayed_game.state.spaces, game.state.spaces);
    assert_eq!(
        replayed_game.state.card_table.major_supply(),
        game.state.card_table.major_supply()
    );
    for player in 0..PLAYER_COUNT {
        assert_eq!(
            replayed_game.state.card_table.hand(player),
            game.state.card_table.hand(player)
        );
        assert_eq!(
            replayed_game.state.card_table.owned(player),
            game.state.card_table.owned(player)
        );
    }
    let semantic_reservations = |candidate: &Game| {
        candidate
            .state
            .card_table
            .reservations()
            .map(|reservation| {
                (
                    reservation.source,
                    reservation.source_schedule_ordinal,
                    reservation.source_played_round,
                    reservation.owner,
                    reservation.round,
                    reservation.goods.clone(),
                    reservation.resolution.clone(),
                    reservation.status,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        semantic_reservations(replayed_game),
        semantic_reservations(&game)
    );
    assert_eq!(replayed_game.state.pending, game.state.pending);
    for candidate in [&game, replayed_game] {
        let choice = candidate
            .state
            .lifecycle_trace
            .iter()
            .find(|event| {
                matches!(
                    event.result,
                    Some(LifecycleResult::ImmediateCardChoice {
                        source_card: CardId::BuildingMaterial,
                        ref option,
                    }) if *option == clay
                )
            })
            .unwrap();
        let receipt = candidate
            .state
            .lifecycle_trace
            .iter()
            .find(|event| {
                matches!(
                    event.result,
                    Some(LifecycleResult::ImmediateCardReceipt {
                        card: CardId::BuildingMaterial,
                        ref goods,
                        ..
                    }) if *goods == crate::goods(&[(Good::Clay, 1)])
                )
            })
            .unwrap();
        assert_eq!(
            receipt.operation.parent_event_id,
            Some(choice.operation.event_id)
        );
        assert!(matches!(
            receipt.result,
            Some(LifecycleResult::ImmediateCardReceipt {
                activation_event_id,
                ..
            }) if activation_event_id == choice.operation.event_id
        ));
    }
    assert_eq!(replayed.record(), record);
    replayed.validate().unwrap();

    let mut invalid = record.clone();
    let decision = invalid
        .commands
        .iter_mut()
        .find_map(|entry| match &mut entry.command {
            RecordDecision::ChooseImmediateCardEffect { option, .. } => Some(option),
            _ => None,
        })
        .unwrap();
    *decision = ImmediateCardOption::Receive {
        goods: goods(&[(Good::Food, 1)]),
    };
    assert!(matches!(invalid.replay(), Err(RuleError::InvalidRecord(_))));
}

#[test]
fn real_animal_pass_left_record_keeps_the_housing_decision() {
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::BoarBreeding)
                .then_some(game)
        })
        .expect("a deterministic seed deals Boar Breeding to player zero");
    play(&mut game, "starting_player", CardId::BoarBreeding);

    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::BoarBreeding)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert!(!game.state.players[0].housing_pending);
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseCard {
            card: CardId::BoarBreeding,
            ..
        }
    )));
    assert!(
        record
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::ChooseHousing { .. }))
    );
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    replayed.validate().unwrap();
}

#[test]
fn i_sow_bonuses_real_i_hand_save_retry_undo_and_public_replay() {
    let fieldsman = CardId::try_from(101219).unwrap();
    let planter = CardId::try_from(101090).unwrap();
    let (seed, second) = (0..10_000)
        .find_map(|seed| {
            let hand = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .clone();
            if !hand.contains(&fieldsman) || !hand.contains(&planter) {
                return None;
            }
            [
                CardId::WellBuilder,
                CardId::ClayPlasterer,
                CardId::Bricklayer,
            ]
            .into_iter()
            .find(|card| hand.contains(card))
            .map(|card| (seed, card))
        })
        .expect("ordinary I deal includes both sow cards and a second occupation");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", fieldsman);
    until_turn(&mut game, 1, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", second);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", planter);
    until_turn(&mut game, 3, 0);
    place(&mut game, "plow_field");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![CellId::try_from(2).unwrap()],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let grain_before = game.state.players[0].inventory[&Good::Grain];
    place(&mut game, "sow_and_bake");
    let command = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        renovation_cost: None,
        room_costs: vec![],
        player: 0,
        plan: FarmPlan::Sow {
            plantings: vec![Planting {
                site: CellId::try_from(2).unwrap().into(),
                crop: Crop::Grain,
            }],
        },
    };
    assert!(game.legal_actions().contains(&command));
    let failed = game.clone();
    let mut no_seed = command.clone();
    if let Command::ChooseFarm {
        plan: FarmPlan::Sow { plantings },
        ..
    } = &mut no_seed
    {
        plantings[0].crop = Crop::Vegetable;
    }
    assert!(!game.legal_actions().contains(&no_seed));
    assert!(game.apply("i-sow-bonus", no_seed).is_err());
    assert_eq!(
        game, failed,
        "a rejected seed choice does not mutate or consume its ID"
    );
    let accepted = game.apply("i-sow-bonus", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("i-sow-bonus", command).unwrap(), accepted);
    assert_eq!(game, once);
    for _ in 0..30 {
        if game.state.pending.as_ref().unwrap().stage == Stage::FarmAfter {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.pending.as_ref().unwrap().stage, Stage::FarmAfter);
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&5),
        "Planter Box applies to the sow body; Fieldsman waits for crop-sow.after"
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let body = game.state.trace.last().unwrap().clone();
    assert_eq!(body.stage, Stage::FarmBody);
    apply(&mut game, Command::Advance);
    apply(&mut restored, Command::Advance);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "crop-sow");
    assert_eq!(timing.boundary, Boundary::After);
    let bonus = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == fieldsman)
        .unwrap();
    assert_eq!(bonus.execution, abilities::Execution::Mandatory);
    let command = Command::ChooseEffect {
        player: 0,
        key: bonus.key,
    };
    let accepted = game
        .apply("fieldsman-grain-after", command.clone())
        .unwrap();
    restored
        .apply("fieldsman-grain-after", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("fieldsman-grain-after", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored = serde_json::from_str(&serde_json::to_string(&restored).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored, game);
    assert!(
        game.state.trace.contains(&body),
        "sow body evidence is immutable"
    );
    let placements: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| match &event.result {
            Some(LifecycleResult::CropPlacement {
                source,
                stacks,
                amount,
                ..
            }) if event.boundary.is_none() && source.card() == fieldsman => {
                Some((event, source, stacks, amount))
            }
            _ => None,
        })
        .collect();
    assert_eq!(placements.len(), 1);
    let (placement, source, stacks, amount) = placements[0];
    assert_eq!(*amount, 2);
    assert_eq!(stacks.len(), 1);
    assert_eq!(placement.operation.target, "crop-place");
    assert_eq!(
        placement.operation.parent_event_id,
        Some(source.trigger_event_id)
    );
    assert_eq!(
        Some(source.trigger_event_id),
        body.operation.as_ref().map(|operation| operation.event_id)
    );
    assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(
        &event.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == fieldsman
    )));
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Grain),
        Some(&7)
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        grain_before - 1
    );
    game.validate().unwrap();
    let replayed = game.record().replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record(), record_before);
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn i_sow_bonuses_mixed_card_fields_after_effect_save_retry_undo_replay() {
    let (seed, second) = (0..10_000)
        .find_map(|seed| {
            let hand = setup::deal_cards_from_pool(seed, &[Deck::E, Deck::I], None)
                .unwrap()
                .hands[0]
                .clone();
            if !hand.contains(&CardId::Fieldsman) || !hand.contains(&CardId::Beanfield) {
                return None;
            }
            [
                CardId::WellBuilder,
                CardId::ClayPlasterer,
                CardId::Bricklayer,
            ]
            .into_iter()
            .find(|card| hand.contains(card))
            .map(|card| (seed, card))
        })
        .expect("ordinary E/I hand includes Fieldsman, Beanfield and a second occupation");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::Fieldsman);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", second);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Beanfield);
    until_turn(&mut game, 3, 0);
    place(&mut game, "plow_field");
    let cell = CellId::try_from(2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            },
        },
    );
    finish(&mut game);
    for round in 4..=9 {
        until_turn(&mut game, round, 0);
    }
    for round in [10, 11] {
        until_turn(&mut game, round, 0);
        place(&mut game, "vegetable");
        finish(&mut game);
    }
    until_turn(&mut game, 11, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let mut three_targets = game.clone();
    let seeds = game.state.players[0].inventory[&Good::Vegetable];
    assert!(seeds >= 2);
    place(&mut game, "sow_and_bake");
    let sow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        room_costs: vec![],
        player: 0,
        plan: FarmPlan::Sow {
            plantings: vec![
                Planting {
                    site: cell.into(),
                    crop: Crop::Vegetable,
                },
                Planting {
                    site: crate::crop_fields::SowSite::Card {
                        card: CardId::Beanfield,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                },
            ],
        },
    };
    assert!(game.legal_actions().contains(&sow));
    apply(&mut game, sow);
    for _ in 0..30 {
        if game.state.pending.as_ref().unwrap().stage == Stage::FarmAfter {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.pending.as_ref().unwrap().stage, Stage::FarmAfter);
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Vegetable),
        Some(&2)
    );
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 2);
    let body = game.state.trace.last().unwrap().clone();
    game.validate().unwrap();
    apply(&mut game, Command::Advance);
    let timing = game.timing_observation().unwrap();
    let bonus = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Fieldsman)
        .unwrap();
    assert!(
        matches!(&bonus.effect, TimingEffect::PlaceCrops { stacks, amount: 1 } if stacks.len() == 2)
    );
    let command = Command::ChooseEffect {
        player: 0,
        key: bonus.key,
    };
    let accepted = game
        .apply("fieldsman-mixed-after", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("fieldsman-mixed-after", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].farm.crops().get(&Good::Vegetable),
        Some(&3)
    );
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 3);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Vegetable)
            .copied()
            .unwrap_or(0),
        seeds - 2
    );
    assert!(game.state.trace.contains(&body));
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::FarmBody && event.operation == body.operation)
            .count(),
        1
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record(), record_before);
    restored.validate().unwrap();
    assert_eq!(restored.record().replay().unwrap().game().state, before);
    // A subsequent three-target sow keeps the original whole-operation count:
    // Fieldsman's mandatory After effect is inapplicable rather than blocking.
    until_turn(&mut three_targets, 12, 0);
    place(&mut three_targets, "vegetable");
    finish(&mut three_targets);
    until_turn(&mut three_targets, 12, 0);
    place(&mut three_targets, "plow_field");
    let second_cell = CellId::try_from(3).unwrap();
    apply(
        &mut three_targets,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![second_cell],
            },
        },
    );
    finish(&mut three_targets);
    until_turn(&mut three_targets, 13, 0);
    place(&mut three_targets, "sow_and_bake");
    apply(
        &mut three_targets,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Sow {
                plantings: vec![
                    Planting {
                        site: cell.into(),
                        crop: Crop::Vegetable,
                    },
                    Planting {
                        site: second_cell.into(),
                        crop: Crop::Vegetable,
                    },
                    Planting {
                        site: crate::crop_fields::SowSite::Card {
                            card: CardId::Beanfield,
                            slot: 0,
                        },
                        crop: Crop::Vegetable,
                    },
                ],
            },
        },
    );
    finish(&mut three_targets);
    assert_eq!(
        three_targets.state.players[0]
            .farm
            .crops()
            .get(&Good::Vegetable),
        Some(&4)
    );
    assert_eq!(
        three_targets.state.players[0].card_crops.vegetable_count(),
        2
    );
    assert!(!three_targets.state.lifecycle_trace.iter().any(|event| matches!(
        &event.result, Some(LifecycleResult::CropPlacement { source, .. }) if source.card() == CardId::Fieldsman
    )));
    three_targets.validate().unwrap();
    assert_eq!(
        three_targets.record().replay().unwrap().game().state,
        three_targets.state
    );
}

#[test]
fn i_family_renovation_real_i_hand_growth_save_retry_undo_public_replay() {
    let seed = (0..2000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0];
            hand.contains(&CardId::FarmSteward)
                && hand.contains(&CardId::SocialClimber)
                && Game::with_decks(seed, 0, vec![Deck::I])
                    .unwrap()
                    .round_order[4]
                    == "renovate_then_improvement"
        })
        .expect("normal I hand contains the two occupations");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::FarmSteward);
    until_turn(&mut game, 2, 0);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::SocialClimber);
    let renovate_round = game
        .round_order
        .iter()
        .position(|s| s == "renovate_then_improvement")
        .unwrap() as u8
        + 1;
    until_turn(&mut game, renovate_round, 0);
    let stone_before = game.state.players[0]
        .inventory
        .get(&Good::Stone)
        .copied()
        .unwrap_or(0);
    place(&mut game, "renovate_then_improvement");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            renovation_cost: None,
            room_costs: vec![],
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Stone)
            .copied()
            .unwrap_or(0),
        stone_before + 3
    );
    until_turn(&mut game, renovate_round + 1, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let activation = game
        .state
        .card_table
        .activation(CardId::FarmSteward)
        .unwrap()
        .event_id;
    place(&mut game, "p5_occupation_or_family_growth");
    let choose = Command::ChooseFamilyGrowth { player: 0 };
    assert!(game.legal_actions().contains(&choose));
    let receipt = game
        .apply("real-farm-steward-growth", choose.clone())
        .unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        restored.apply("real-farm-steward-growth", choose).unwrap(),
        receipt
    );
    assert_eq!(restored, game);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored, game);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(game.state.players[0].newborns.contains(&2));
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn all_supported_handcards_activate_and_keep_scores_and_reservations() {
    let hands: Vec<_> = CardId::IMPLEMENTED
        .into_iter()
        .filter(|&id| cards::metadata(id).kind != CardKind::MajorImprovement)
        .collect();
    let ordered = std::iter::once(CardId::Alms)
        .chain(
            hands
                .iter()
                .copied()
                .filter(|&id| cards::metadata(id).kind == CardKind::Occupation),
        )
        .chain(hands.iter().copied().filter(|&id| {
            id != CardId::Alms && cards::metadata(id).kind == CardKind::MinorImprovement
        }))
        .collect::<Vec<_>>();
    let occupation_fillers = [
        CardId::GrainFarmer,
        CardId::SmallFarmer,
        CardId::LandscapePainter,
        CardId::Freemason,
        CardId::Hermit,
        CardId::TileMaker,
    ];
    let improvement_fillers = [
        CardId::Rake,
        CardId::WoodenPath,
        CardId::ClayPath,
        CardId::PavedRoad,
        CardId::WoodenStrongbox,
        CardId::Horse,
    ];
    let mut activated = 0;
    let mut scheduled = 0;
    let mut score = 0;

    for card in ordered {
        let definition = cards::card(card).unwrap();
        let (occupation_count, improvement_count) = match definition.prerequisite {
            cards::Prerequisite::Occupations { minimum }
            | cards::Prerequisite::OccupationsAndEmptyPhysicalFields {
                occupations: minimum,
                ..
            }
            | cards::Prerequisite::OccupationsAndBakingImprovement {
                occupations: minimum,
            }
            | cards::Prerequisite::OccupationsAndPlantedFields {
                occupations: minimum,
                ..
            }
            | cards::Prerequisite::OccupationsAndPastures {
                occupations: minimum,
                ..
            } => (minimum as usize, 0),
            cards::Prerequisite::OccupationsAndImprovements {
                occupations,
                improvements,
            } => (occupations as usize, improvements as usize),
            cards::Prerequisite::ReturnOwnedImprovements { count } => (0, usize::from(count)),
            _ => (0, 0),
        };
        let setup_occupations: Vec<_> = occupation_fillers
            .into_iter()
            .filter(|&candidate| candidate != card)
            .take(occupation_count)
            .collect();
        let setup_improvements: Vec<_> = improvement_fillers
            .into_iter()
            .filter(|&candidate| candidate != card)
            .take(improvement_count)
            .collect();
        let mut hand = vec![card];
        hand.extend(&setup_occupations);
        hand.extend(&setup_improvements);

        let mut game = Game::new(57, 0).unwrap();
        game.state.card_table = CardTable::new(std::array::from_fn(|player| {
            if player == 0 { hand.clone() } else { vec![] }
        }))
        .unwrap();
        game.state.players[0].inventory = goods(&[
            (Good::Food, 100),
            (Good::Wood, 6),
            (Good::Clay, 6),
            (Good::Reed, 6),
            (Good::Stone, 6),
            (Good::Grain, 6),
            (Good::Vegetable, 6),
            (Good::Sheep, 6),
            (Good::Boar, 6),
            (Good::Cattle, 6),
        ]);
        if card == CardId::Almanac {
            for good in [Good::Sheep, Good::Boar, Good::Cattle] {
                game.state.players[0].inventory.remove(&good);
            }
        }
        for setup in setup_occupations.iter().chain(&setup_improvements).copied() {
            let occupation_fee = (cards::metadata(setup).kind == CardKind::Occupation).then(|| {
                u32::from(
                    game.state
                        .card_table
                        .owned(0)
                        .unwrap()
                        .iter()
                        .any(|&owned| cards::metadata(owned).kind == CardKind::Occupation),
                )
            });
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    setup,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    occupation_fee,
                    game.state.round,
                )
                .unwrap();
            let event_id = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, event_id)
                .unwrap();
        }

        let fields = [
            CellId::new(4, 2).unwrap(),
            CellId::new(3, 2).unwrap(),
            CellId::new(2, 2).unwrap(),
            CellId::new(1, 2).unwrap(),
        ];
        let (farm, _) = game.state.players[0]
            .farm
            .plan(FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: fields.to_vec(),
            })
            .unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Sow {
                plantings: fields
                    .into_iter()
                    .zip(match definition.prerequisite {
                        cards::Prerequisite::PlantedCropFields {
                            grain: 3,
                            vegetable: 0,
                        }
                        | cards::Prerequisite::GrainFields { minimum: 3.. } => [Crop::Grain; 4],
                        _ => [Crop::Vegetable, Crop::Vegetable, Crop::Grain, Crop::Grain],
                    })
                    .take(match definition.prerequisite {
                        cards::Prerequisite::EmptyCropFields { minimum }
                        | cards::Prerequisite::EmptyPhysicalFields { minimum }
                        | cards::Prerequisite::OccupationsAndEmptyPhysicalFields {
                            fields: minimum,
                            ..
                        } => fields.len().saturating_sub(minimum as usize),
                        _ => fields.len(),
                    })
                    .map(|(cell, crop)| Planting {
                        site: cell.into(),
                        crop,
                    })
                    .collect(),
            })
            .unwrap();
        let pasture = CellId::new(4, 1).unwrap();
        let (farm, _) = farm
            .plan(FarmPlan::Fence {
                edges: pasture.edges().to_vec(),
            })
            .unwrap();
        game.state.players[0].farm = farm;
        if let cards::Prerequisite::FamilyMembers { minimum } = definition.prerequisite {
            while game.state.players[0].farm.room_count() < minimum as usize {
                let cell = game.state.players[0].farm.legal_room_cells()[0];
                game.state.players[0].farm = game.state.players[0]
                    .farm
                    .plan(FarmPlan::Build {
                        rooms: vec![cell],
                        stables: vec![],
                    })
                    .unwrap()
                    .0;
            }
            game.state.players[0].workers.resize(minimum as usize, None);
        }
        if let cards::Prerequisite::BuiltStables { minimum }
        | cards::Prerequisite::UnfencedStables { minimum } = definition.prerequisite
        {
            let stables = game.state.players[0]
                .farm
                .unused_cells()
                .into_iter()
                .take(minimum as usize)
                .collect();
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Build {
                    rooms: vec![],
                    stables,
                })
                .unwrap()
                .0;
        }
        if matches!(
            definition.prerequisite,
            cards::Prerequisite::WoodenHouseAndRemovableStable
        ) {
            let stable = game.state.players[0].farm.legal_room_cells()[0];
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Build {
                    rooms: vec![],
                    stables: vec![stable],
                })
                .unwrap()
                .0;
        }
        if matches!(
            definition.prerequisite,
            cards::Prerequisite::VacantFamilyRoom
        ) {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Build {
                    rooms: vec![CellId::new(2, 0).unwrap()],
                    stables: vec![],
                })
                .unwrap()
                .0;
        }
        if matches!(
            definition.prerequisite,
            cards::Prerequisite::UnusedFarmCells { .. }
        ) {
            let cells = game.state.players[0]
                .farm
                .unused_cells()
                .into_iter()
                .collect();
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells,
                })
                .unwrap()
                .0;
        }
        if matches!(
            definition.prerequisite,
            cards::Prerequisite::HouseMaterial {
                material: HouseMaterial::Stone
            }
        ) {
            while game.state.players[0].farm.material() != HouseMaterial::Stone {
                game.state.players[0].farm = game.state.players[0]
                    .farm
                    .clone()
                    .plan(FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::NextMaterial,
                    })
                    .unwrap()
                    .0;
            }
        }
        if matches!(
            definition.prerequisite,
            cards::Prerequisite::OwnerFamilyOnFishing
        ) {
            game.state.players[0].workers[0] = Some("fishing".into());
        }
        let required_improvement = match definition.prerequisite {
            cards::Prerequisite::ReturnOwnedImprovement { one_of }
            | cards::Prerequisite::OwnedImprovement { one_of } => Some(match one_of {
                cards::ImprovementGroup::Fireplace => CardId::Fireplace2,
                cards::ImprovementGroup::Oven | cards::ImprovementGroup::OvenOrCookingHearth => {
                    CardId::ClayOven
                }
                cards::ImprovementGroup::Well | cards::ImprovementGroup::AnyWell => CardId::Well,
                cards::ImprovementGroup::Pottery => CardId::Pottery,
                cards::ImprovementGroup::Joinery => CardId::Joinery,
                cards::ImprovementGroup::CookingHearth => CardId::CookingHearth4,
            }),
            cards::Prerequisite::OccupationsAndBakingImprovement { .. } => Some(CardId::ClayOven),
            _ => None,
        };
        if let Some(returned) = required_improvement {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    returned,
                    &game.state.players[0].inventory,
                    CostChoice::Resources,
                    None,
                    game.state.round,
                )
                .unwrap();
            let event_id = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, event_id)
                .unwrap();
        }
        let space = if cards::metadata(card).kind == CardKind::Occupation {
            "occupation"
        } else {
            "starting_player"
        };
        let reservations_before = game.state.card_table.reservations().count();
        play(&mut game, space, card);
        match definition.play_disposition {
            cards::PlayDisposition::PassToChosenPlayerWithOccupationMarker => {
                assert!(
                    (1..PLAYER_COUNT).any(|player| {
                        game.state.card_table.hand(player).unwrap().contains(&card)
                    })
                );
                assert!(
                    game.state
                        .card_table
                        .marked_occupation_plays(0)
                        .any(|play| play.card == card)
                );
            }
            cards::PlayDisposition::PassToChosenNeighbor => {
                assert!(crate::spittoon::neighbors(0).into_iter().any(|neighbor| {
                    game.state
                        .card_table
                        .hand(neighbor)
                        .unwrap()
                        .contains(&card)
                }));
            }
            cards::PlayDisposition::PassLeft => {
                assert!(game.state.card_table.hand(1).unwrap().contains(&card));
            }
            cards::PlayDisposition::ReturnOwnHand => {
                assert!(game.state.card_table.hand(0).unwrap().contains(&card));
                assert!(!game.state.card_table.owned(0).unwrap().contains(&card));
                assert!(game.state.card_table.activation(card).is_none());
            }
            cards::PlayDisposition::Keep => {
                assert!(game.state.card_table.owned(0).unwrap().contains(&card));
                score += cards::score(card, &game.state.players[0].inventory).unwrap();
            }
        }
        scheduled += game
            .state
            .card_table
            .reservations()
            .count()
            .saturating_sub(reservations_before);
        let expected_major_supply = 10
            - usize::from(
                matches!(
                    definition.prerequisite,
                    cards::Prerequisite::OwnedImprovement { .. }
                        | cards::Prerequisite::OccupationsAndBakingImprovement { .. }
                ) || card == CardId::ExtraEffort,
            );
        assert_eq!(
            game.state.card_table.major_supply().len(),
            expected_major_supply
        );
        activated += 1;
    }
    assert_eq!(activated, hands.len());
    assert!(scheduled > 20);
    assert!(score > 0);
}

fn optional_continuation_normal_fixture() -> Game {
    let mut game = Game::with_decks(1, 0, vec![Deck::E]).unwrap();
    play(&mut game, "occupation", CardId::ClassicStoneCarrier);
    until_turn(&mut game, 1, 0);
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, space, .. } if space == "p5_reed_stone_wood")).unwrap();
    apply(&mut game, command);
    for _ in 0..100 {
        if game.optional_continuation_player().is_some() {
            return game;
        }
        apply(&mut game, Command::Advance);
    }
    panic!("real Carrier optional opportunity");
}

#[test]
fn optional_continuation_owner_wire_retry_save_tamper_and_placement_undo_are_consistent() {
    let mut game = optional_continuation_normal_fixture();
    let before = game.clone();
    assert_eq!(game.optional_continuation_player(), Some(0));
    let continuation = RecordDecision::Continue { player: 0 };
    for player in [1, PLAYER_COUNT] {
        assert!(RecordDecision::Continue { player }.resolve(&game).is_err());
        assert_eq!(game, before);
    }
    let command = continuation.resolve(&game).unwrap();
    assert_eq!(command, Command::Advance);
    let first = game.apply("continue-once", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("continue-once", command.clone()).unwrap(), first);
    assert_eq!(game, once);
    assert!(
        game.apply("continue-once", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(game, once);
    let mut bot = before.clone();
    bot.apply_bot("continue-once", command).unwrap();
    assert_eq!(game.state, bot.state);
    assert_eq!(game.ledger.last().unwrap().decision, Some(continuation));
    game.validate().unwrap();
    bot.validate().unwrap();
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    for decision in [None, Some(RecordDecision::Continue { player: 1 })] {
        let mut tampered = game.clone();
        tampered.ledger.last_mut().unwrap().decision = decision;
        assert!(
            tampered.validate().is_err(),
            "pre-command continuation is reconstructed"
        );
    }
    let placement_before = game.undo.as_ref().unwrap().state.clone();
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, placement_before);
    assert!(
        !game
            .record()
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::Continue { .. }))
    );
    game.validate().unwrap();
    let bot_once = bot.clone();
    assert!(
        bot.apply("human-undo-bot-continue", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot, bot_once);
    {
        let value = serde_json::json!({"type":"continue","player":0});
        let decision: RecordDecision = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decision).unwrap(), value);
        for extra in ["id", "count", "event_id"] {
            let mut bad = value.clone();
            bad[extra] = serde_json::json!(1);
            assert!(serde_json::from_value::<RecordDecision>(bad).is_err());
        }
        let mut game = Game::with_decks(1, 0, vec![Deck::E]).unwrap();
        let before = game.clone();
        assert_eq!(game.optional_continuation_player(), None);
        assert_eq!(game.record_decision(&Command::Advance).unwrap(), None);
        assert!(decision.resolve(&game).is_err());
        assert_eq!(game, before);
        automatic(&mut game);
        assert!(
            decision.resolve(&game).is_err(),
            "a placement choice cannot be skipped"
        );
        game.state.phase = Phase::GameComplete;
        game.state.current_player = None;
        game.state.lifecycle.clear();
        assert_eq!(game.optional_continuation_player(), None);
        assert!(decision.resolve(&game).is_err());
    }
    {
        let game = optional_continuation_normal_fixture();
        let before = game.clone();
        assert!(
            game.legal_actions_for(0)
                .unwrap()
                .contains(&Command::Advance)
        );
        assert!(
            !game
                .legal_actions_for(1)
                .unwrap()
                .contains(&Command::Advance)
        );
        assert_eq!(game, before);
    }
}

#[test]
fn optional_continuation_batch_replays_repeated_windows_and_next_placement() {
    fn validate_saved_prefix(game: &Game) {
        let restored: Game = serde_json::from_str(&serde_json::to_string(game).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, *game);
    }
    let mut game = (0..2000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::ClassicStoneCarrier) && hand.contains(&CardId::Quarryman))
                .then_some(game)
        })
        .expect("a normal E deal includes both occupations");
    play(&mut game, "occupation", CardId::ClassicStoneCarrier);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::Quarryman);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker,
            space: "p5_reed_stone_wood".into(),
        },
    );
    for _ in 0..50 {
        validate_saved_prefix(&game);
        if game.state.pending.as_ref().unwrap().taken {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let instance_id = game
        .state
        .card_table
        .activation(CardId::ClassicStoneCarrier)
        .unwrap()
        .event_id;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: BoundaryKey::Ability {
                instance_id,
                ability_index: 0,
            },
        },
    );
    for _ in 0..100 {
        validate_saved_prefix(&game);
        if game.action_receipt_facts().unwrap().advance.is_some() && game.state.lifecycle.is_empty()
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.state.pending.is_some());
    let command = Command::ConvertCardBatch {
        player: 0,
        selections: vec![CardConversionSelection {
            card: CardId::Quarryman,
            recipe_index: 0,
            units: game.state.players[0].inventory[&Good::Stone],
        }],
    };
    let mut bot_game = game.clone();
    let first = game.apply("real-action-batch", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("real-action-batch", command.clone()).unwrap(),
        first
    );
    assert_eq!(game, once);
    bot_game.apply_bot("real-action-batch", command).unwrap();
    assert_eq!(game.state, bot_game.state);
    for _ in 0..100 {
        validate_saved_prefix(&game);
        validate_saved_prefix(&bot_game);
        if !game.legal_actions().contains(&Command::Advance) {
            break;
        }
        apply(&mut game, Command::Advance);
        apply(&mut bot_game, Command::Advance);
        assert_eq!(game.state, bot_game.state);
    }
    let facts = game.action_receipt_facts().unwrap();
    assert!(facts.advance.unwrap().fee_due());
    assert_eq!(facts.advance.unwrap().escrowed_food(), 1);
    assert_eq!(game.optional_continuation_player(), None);
    assert!(
        RecordDecision::Continue { player: 0 }
            .resolve(&game)
            .is_err()
    );
    let settlement = Command::ChooseEffectOption {
        player: 0,
        key: BoundaryKey::Ability {
            instance_id,
            ability_index: 1,
        },
        option: EffectOption::SettleActionAdvance { pay_fee: true },
    };
    apply(&mut game, settlement.clone());
    bot_game.apply_bot("real-batch-fee", settlement).unwrap();
    finish(&mut game);
    finish(&mut bot_game);
    assert_eq!(game.state, bot_game.state);
    validate_saved_prefix(&game);
    validate_saved_prefix(&bot_game);
    let record = game.record();
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.record(), record);
    let next_command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { .. }))
        .unwrap();
    let mut next = game.clone();
    next.apply("next-real-placement", next_command).unwrap();
    automatic(&mut next);
    validate_saved_prefix(&next);
    assert_eq!(next.record().replay().unwrap().game().state, next.state);
    assert!(
        replayed.game().state.pending.is_none(),
        "replay must complete the worker action"
    );
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(
        bot_game.record().replay().unwrap().game().state,
        bot_game.state
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    validate_saved_prefix(&game);
    assert_eq!(game.record().replay().unwrap().game().state, before);
    let bot_done = bot_game.clone();
    assert!(
        bot_game
            .apply("human-undo-batch-bot", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_done);
}

#[test]
fn optional_continuation_required_settlement_setup_is_mechanical() {
    let mut game = optional_continuation_normal_fixture();
    let instance_id = game
        .state
        .card_table
        .activation(CardId::ClassicStoneCarrier)
        .unwrap()
        .event_id;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: BoundaryKey::Ability {
                instance_id,
                ability_index: 0,
            },
        },
    );
    for _ in 0..100 {
        if game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionUseEnd)
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(
        game.action_receipt_facts()
            .unwrap()
            .advance
            .unwrap()
            .fee_due()
    );
    assert!(game.legal_actions().contains(&Command::Advance));
    assert_eq!(
        game.optional_continuation_player(),
        None,
        "required settlement setup does not decline an optional opportunity"
    );
    assert_eq!(game.record_decision(&Command::Advance).unwrap(), None);
    assert!(
        RecordDecision::Continue { player: 0 }
            .resolve(&game)
            .is_err()
    );
    let mut optional = game.clone();
    optional.state.players[0].inventory.insert(Good::Grain, 1);
    assert!(
        optional
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::ConvertRaw { .. }))
    );
    assert_eq!(optional.optional_continuation_player(), Some(0));
    assert!(!optional.automatic_advance_available());
    assert_eq!(
        optional.record_decision(&Command::Advance).unwrap(),
        Some(RecordDecision::Continue { player: 0 })
    );
    let before = game.clone();
    apply(&mut game, Command::Advance);
    assert!(!game.legal_actions().contains(&Command::Advance));
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    for pay_fee in [false, true] {
        let command = Command::ChooseEffectOption {
            player: 0,
            key: BoundaryKey::Ability {
                instance_id,
                ability_index: 1,
            },
            option: EffectOption::SettleActionAdvance { pay_fee },
        };
        let mut direct = before.clone();
        let mut setup = game.clone();
        apply(&mut direct, command.clone());
        apply(&mut setup, command);
        assert_eq!(direct.state, setup.state);
        finish(&mut direct);
        finish(&mut setup);
        assert_eq!(direct.state, setup.state);
        assert_eq!(setup.record().replay().unwrap().game().state, setup.state);
        assert_eq!(direct.record().replay().unwrap().game().state, direct.state);
    }
}

#[test]
fn optional_continuation_preserves_valid_legacy_records_and_rejects_missing_declines() {
    let mut initial = Game::with_decks(1, 0, vec![Deck::E]).unwrap();
    automatic(&mut initial);
    let legacy: GameRecord =
        serde_json::from_str(&serde_json::to_string(&initial.record()).unwrap()).unwrap();
    assert_eq!(legacy.replay().unwrap().game().state, initial.state);
    let mut game = optional_continuation_normal_fixture();
    automatic(&mut game);
    assert!(game.state.pending.is_none());
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let complete = game.record();
    assert!(
        complete
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::Continue { .. }))
    );
    let mut lost = complete;
    lost.commands
        .retain(|entry| !matches!(entry.command, RecordDecision::Continue { .. }));
    assert!(
        lost.replay().unwrap().game().state.pending.is_some(),
        "old partial record stays at the unrecorded opportunity"
    );
    let next = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { .. }))
        .unwrap();
    apply(&mut game, next);
    automatic(&mut game);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    let mut lost = game.record();
    lost.commands
        .retain(|entry| !matches!(entry.command, RecordDecision::Continue { .. }));
    assert!(
        lost.replay().is_err(),
        "do not guess a lost deliberate decline to accept a later placement"
    );
}

fn i_hide_normal_terminal_window() -> Game {
    let mut game = Game::with_decks(55115, 0, vec![Deck::E, Deck::I, Deck::K]).unwrap();
    let wanted = [CardId::HideFarmer, CardId::YeomanFarmer, CardId::Constable];
    assert!(
        wanted
            .iter()
            .all(|card| game.state.card_table.hand(2).unwrap().contains(card))
    );
    for _ in 0..10_000 {
        if game.timing_observation().is_some_and(|timing| {
            timing.player == 2
                && timing.operation.target == "final-scoring"
                && timing.boundary == Boundary::Start
        }) {
            assert!(
                wanted
                    .iter()
                    .all(|card| game.state.card_table.owned(2).unwrap().contains(card))
            );
            assert_eq!(game.state.players[2].begging, 0);
            assert!(
                game.state.players[2]
                    .inventory
                    .get(&Good::Grain)
                    .copied()
                    .unwrap_or(0)
                    >= 1
            );
            return game;
        }
        let actions = game.legal_actions();
        let next_card = wanted.iter().find_map(|card| {
            actions.iter().find(|command| matches!(command, Command::ChooseCard { player: 2, card: candidate, .. } if candidate == card)).cloned()
        });
        let idle_owner = game.state.current_player == Some(2)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty();
        let place_at = |space: &str| {
            actions.iter().find(|command| matches!(command, Command::Place { space: candidate, .. } if candidate == space)).cloned()
        };
        let owner_place = if idle_owner {
            let stock = &game.state.players[2].inventory;
            let food = stock.get(&Good::Food).copied().unwrap_or(0);
            let grain = stock.get(&Good::Grain).copied().unwrap_or(0);
            let missing_card = wanted
                .iter()
                .any(|card| !game.state.card_table.owned(2).unwrap().contains(card));
            (missing_card && food >= 2)
                .then(|| place_at("occupation"))
                .flatten()
                .or_else(|| {
                    (food < 8)
                        .then(|| place_at("day_laborer").or_else(|| place_at("fishing")))
                        .flatten()
                })
                .or_else(|| (grain < 2).then(|| place_at("grain_seeds")).flatten())
                .or_else(|| {
                    (game.state.players[2].farm.unused_cells().len() > 4)
                        .then(|| place_at("plow_field"))
                        .flatten()
                })
        } else {
            None
        };
        let filler = [
            "p5_wood_4",
            "p5_clay_3",
            "reed_bank",
            "clay_pit",
            "forest",
            "p5_reed_stone_wood",
            "starting_player",
            "p5_build_room_or_traveling_players",
            "grain_seeds",
            "day_laborer",
            "fishing",
        ]
        .iter()
        .find_map(|space| place_at(space));
        let feeding = game.feeding_observation().map(|feeding| Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        });
        let command = next_card
            .or(owner_place)
            .or(filler)
            .or(feeding)
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| matches!(command, Command::ChooseTravelingPlayers { .. }))
                    .cloned()
            })
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| {
                        matches!(
                            command,
                            Command::ChooseFarm {
                                plan: FarmPlan::Plow { .. },
                                ..
                            }
                        )
                    })
                    .cloned()
            })
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| {
                        matches!(
                            command,
                            Command::FinishAction { .. }
                                | Command::FinishTiming { .. }
                                | Command::FinishBake { .. }
                        )
                    })
                    .cloned()
            })
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| matches!(command, Command::Advance))
                    .cloned()
            })
            .unwrap_or_else(|| panic!("terminal fixture has no scripted command: {actions:?}"));
        apply(&mut game, command);
    }
    panic!("normal history did not reach Hide Farmer terminal window");
}

fn i_hide_assert_saved_public_history(game: &Game, exact_events: bool) {
    let restored: Game = serde_json::from_value(serde_json::to_value(game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, *game);
    let record = game.record();
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    if exact_events {
        assert_eq!(replayed.game().state, game.state);
    } else {
        // Undo keeps live IDs monotonic; public replay rebuilds only surviving decisions.
        assert_eq!(replayed.game().phase(), game.phase());
        assert_eq!(replayed.game().state.round, game.state.round);
        assert_eq!(replayed.game().state.players, game.state.players);
        assert_eq!(replayed.game().state.spaces, game.state.spaces);
        assert_eq!(replayed.game().state.card_table, game.state.card_table);
        assert_eq!(
            replayed.game().calculate_outcome(),
            game.calculate_outcome()
        );
    }
    assert_eq!(replayed.record(), record);
}

#[test]
fn i_hide_farmer_normal_history_terminal_conversion_payment_constable_save_undo_replay() {
    let mut game = i_hide_normal_terminal_window();
    let before = game.clone();
    let record_before = game.record();
    let unused = game.state.players[2].farm.unused_cells().len() as u32;
    assert!(unused > 0);
    i_hide_assert_saved_public_history(&game, true);
    let conversion = Command::ConvertRaw {
        player: 2,
        good: Good::Grain,
        amount: 1,
    };
    assert!(game.legal_actions_for(2).unwrap().contains(&conversion));
    let mut bot = game.clone();
    bot.apply_bot("i-hide-terminal-bot-convert", conversion.clone())
        .unwrap();
    automatic(&mut bot);
    assert!(
        bot.apply("i-hide-terminal-bot-undo", Command::Undo { player: 2 })
            .is_err()
    );
    i_hide_assert_saved_public_history(&bot, true);
    let accepted = game
        .apply("i-hide-terminal-convert", conversion.clone())
        .unwrap();
    let queued = game.clone();
    assert_eq!(
        game.apply("i-hide-terminal-convert", conversion.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, queued);
    let mut restored: Game =
        serde_json::from_value(serde_json::to_value(&queued).unwrap()).unwrap();
    restored.validate().unwrap();
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game, restored);
    let converted = game.clone();
    i_hide_assert_saved_public_history(&game, true);
    assert!(
        game.apply("i-hide-terminal-foreign-undo", Command::Undo { player: 4 })
            .is_err()
    );
    assert_eq!(game, converted);
    game.apply(
        "i-hide-terminal-conversion-undo",
        Command::Undo { player: 2 },
    )
    .unwrap();
    assert_eq!(game.state, before.state);
    assert_eq!(game.record(), record_before);
    i_hide_assert_saved_public_history(&game, true);
    game.apply("i-hide-terminal-convert-again", conversion)
        .unwrap();
    automatic(&mut game);
    let before_payment = game.clone();
    let record_before_payment = game.record();
    assert!(
        game.state.players[2]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            >= unused
    );
    assert_eq!(game.calculate_outcome().scores[2].cards, 0);
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::HideFarmer)
        .unwrap()
        .key;
    let payment = Command::ChooseEffectOption {
        player: 2,
        key,
        option: EffectOption::PayUnusedCells { amount: unused },
    };
    let paid = game.apply("i-hide-terminal-pay", payment.clone()).unwrap();
    assert_eq!(
        game.apply("i-hide-terminal-pay", payment.clone()).unwrap(),
        paid
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for saved in [&mut game, &mut restored] {
        for _ in 0..100 {
            if saved.phase() == Phase::GameComplete {
                break;
            }
            let actions = saved.legal_actions();
            let command = actions
                .iter()
                .find(|command| matches!(command, Command::FinishTiming { .. }))
                .or_else(|| {
                    actions
                        .iter()
                        .find(|command| matches!(command, Command::Advance))
                })
                .cloned()
                .unwrap();
            apply(saved, command);
        }
        assert_eq!(saved.phase(), Phase::GameComplete);
    }
    assert_eq!(game, restored);
    let score = &game.outcome().unwrap().scores[2];
    assert_eq!(score.farm.unused_cells, 0);
    assert_eq!(
        score.cards, 5,
        "paid unused land qualifies for Constable after Yeoman removes other negatives"
    );
    assert_eq!(
        game.state.players[2].farm,
        before_payment.state.players[2].farm
    );
    assert_eq!(
        game.state.players[2]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        before_payment.state.players[2]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            - unused
    );
    i_hide_assert_saved_public_history(&game, false);
    game.apply("i-hide-terminal-payment-undo", Command::Undo { player: 2 })
        .unwrap();
    assert_eq!(game.state, before_payment.state);
    assert_eq!(game.record(), record_before_payment);
    assert_eq!(
        game.calculate_outcome().scores[2].farm.unused_cells,
        -(unused as i32)
    );
    assert_eq!(game.calculate_outcome().scores[2].cards, 0);
    i_hide_assert_saved_public_history(&game, false);
}

#[test]
fn i_special_animals_real_i_deal_short_save_retry_undo_public_replay() {
    let mut game = (0..10000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::PigBreeder) && hand.contains(&CardId::ShepherdsCrook))
                .then_some(game)
        })
        .expect("normal classic I deal contains both cards");
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::ShepherdsCrook);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::PigBreeder,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Boar], 1);
    assert!(game.housing_observation().is_some());
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let decision = Command::ChooseHousing {
        player: 0,
        plan: game.housing_observation().unwrap().recommended,
    };
    let transition = game.apply("pig-normal-housing", decision.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("pig-normal-housing", decision.clone()).unwrap(),
        transition
    );
    assert_eq!(game, once);
    restored.apply("pig-normal-housing", decision).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    let completed = game.clone();
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    // Continue the independent completed fork. Undo keeps allocation IDs
    // monotonic; record replay intentionally rebuilds its own operation IDs.
    game = completed;
    until_turn(&mut game, 2, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    place(&mut game, "fences");
    let cells: Vec<_> = (1..=4).map(|x| CellId::new(x, 1).unwrap()).collect();
    let mut edges = std::collections::BTreeSet::new();
    for cell in cells {
        for edge in cell.edges() {
            if !edges.insert(edge) {
                edges.remove(&edge);
            }
        }
    }
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Fence {
                edges: edges.into_iter().collect(),
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    automatic(&mut game);
    let timing = game
        .timing_observation()
        .expect("actual fence after triggers Crook");
    assert_eq!(timing.choices[0].source_card, CardId::ShepherdsCrook);
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: timing.choices[0].key,
        },
    );
    automatic(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let housing = Command::ChooseHousing {
        player: 0,
        plan: game.housing_observation().unwrap().recommended,
    };
    game.apply("crook-normal-housing", housing.clone()).unwrap();
    restored.apply("crook-normal-housing", housing).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

fn i_special_natural_round12() -> Game {
    use crate::farm::{Animal, AnimalPen, AnimalPlacement};
    use crate::livestock::HousingPlan;
    let mut game = Game::with_decks(69, 0, vec![Deck::I]).unwrap();
    let hand = game.state.card_table.hand(0).unwrap();
    assert!(hand.contains(&CardId::PigBreeder));
    assert!(hand.contains(&CardId::ShepherdsCrook));
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::ShepherdsCrook);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::PigBreeder);
    until_turn(&mut game, 2, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let boundary = |cells: &[CellId]| {
        let mut edges = BTreeSet::new();
        for cell in cells {
            for edge in cell.edges() {
                if !edges.insert(edge) {
                    edges.remove(&edge);
                }
            }
        }
        edges
    };
    place(&mut game, "fences");
    let sheep_cells: Vec<_> = (1..=4).map(|x| CellId::new(x, 1).unwrap()).collect();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Fence {
                edges: boundary(&sheep_cells).into_iter().collect(),
            },
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
    assert_eq!(game.state.players[0].inventory[&Good::Boar], 1);
    let boar_cells = [CellId::new(1, 2).unwrap(), CellId::new(2, 2).unwrap()];
    for _ in 0..10000 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::PigBreeder)
        }) {
            assert_eq!(game.state.round, 12);
            game.validate().unwrap();
            return game;
        }
        assert!(
            game.state.round <= 12,
            "missed Pig Breeder's actual round end"
        );
        let actions = game.legal_actions();
        let command = if let Some(housing) = game.housing_observation() {
            let boars = housing.owned.get(&Good::Boar).copied().unwrap_or(0);
            if housing.player == 0 && game.state.round == 12 && boars > 2 {
                Command::ChooseHousing {
                    player: 0,
                    plan: HousingPlan {
                        placements: vec![
                            AnimalPlacement {
                                pen: AnimalPen::Pasture {
                                    anchor: sheep_cells[0],
                                },
                                animal: Animal::Sheep,
                                count: housing.owned[&Good::Sheep],
                            },
                            AnimalPlacement {
                                pen: AnimalPen::Pasture {
                                    anchor: boar_cells[0],
                                },
                                animal: Animal::Boar,
                                count: 2,
                            },
                        ],
                        released: goods(&[(Good::Boar, boars - 2)]),
                    },
                }
            } else {
                Command::ChooseHousing {
                    player: housing.player,
                    plan: housing.recommended,
                }
            }
        } else if let Some(feeding) = game.feeding_observation() {
            Command::Feed {
                player: feeding.player,
                food: feeding.required.min(feeding.available_food),
            }
        } else if let Some(breeding) = game.breeding_observation() {
            game.breeding_choices(breeding.player)
                .into_iter()
                .next()
                .unwrap()
        } else if game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            let actor = &game.state.players[0];
            let second_pasture = actor.farm.pastures().len() == 2;
            let preferred = if game.state.round == 12 && actor.inventory[&Good::Boar] < 2 {
                vec!["wild_boar", "day_laborer", "fishing"]
            } else if actor.inventory.get(&Good::Food).copied().unwrap_or(0) < 8 {
                vec!["day_laborer", "fishing"]
            } else if !second_pasture && actor.inventory.get(&Good::Wood).copied().unwrap_or(0) >= 4
            {
                vec!["fences"]
            } else if !second_pasture {
                vec!["forest", "p5_wood_4"]
            } else {
                vec![]
            };
            preferred
                .into_iter()
                .chain([
                    "p5_wood_4",
                    "p5_clay_3",
                    "reed_bank",
                    "clay_pit",
                    "grain_seeds",
                    "p5_reed_stone_wood",
                    "starting_player",
                    "stone_1",
                    "stone_2",
                    "vegetable",
                    "forest",
                    "fishing",
                    "day_laborer",
                ])
                .find_map(|id| {
                    actions.iter().find(
                        |action| matches!(action, Command::Place { space, .. } if space == id),
                    )
                })
                .cloned()
                .unwrap_or_else(|| {
                    panic!(
                        "owner round {} needs an ordinary action: {actions:?}",
                        game.state.round
                    )
                })
        } else if game.state.pending.as_ref().is_some_and(|pending| {
            pending.player == 0 && pending.space == "fences" && pending.stage == Stage::ActionChoice
        }) {
            let edges = boundary(&boar_cells)
                .difference(game.state.players[0].farm.fences())
                .copied()
                .collect();
            Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                decline_hedge_keeper: false,
                wood_carver: None,
                player: 0,
                room_costs: vec![],
                renovation_cost: None,
                plan: FarmPlan::Fence { edges },
            }
        } else {
            actions
                .iter()
                .find(|action| {
                    matches!(
                        action,
                        Command::FinishAction { .. }
                            | Command::ChooseTravelingPlayers { .. }
                            | Command::Advance
                    )
                })
                .or_else(|| {
                    [
                        "p5_wood_4",
                        "p5_clay_3",
                        "reed_bank",
                        "clay_pit",
                        "p5_reed_stone_wood",
                        "starting_player",
                        "p5_build_room_or_traveling_players",
                        "grain_seeds",
                        "stone_1",
                        "stone_2",
                        "vegetable",
                        "forest",
                        "fishing",
                        "day_laborer",
                    ]
                    .iter()
                    .find_map(|id| {
                        actions.iter().find(
                            |action| matches!(action, Command::Place {space, ..} if space == id),
                        )
                    })
                })
                .cloned()
                .unwrap_or_else(|| panic!("unresolved normal decision: {actions:?}"))
        };
        apply(&mut game, command);
    }
    panic!("normal history did not reach round 12");
}

#[test]
fn i_special_pig_natural_round12_birth_save_retry_undo_public_replay() {
    let mut game = i_special_natural_round12();
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(game.state.players[0].inventory[&Good::Boar], 2);
    let sheep = game.state.players[0].inventory[&Good::Sheep];
    assert!(sheep >= 2);
    assert_eq!(game.state.players[0].farm.pastures().len(), 2);
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::PigBreeder)
        .unwrap();
    let effect = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let transition = game.apply("pig-round12-effect", effect.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("pig-round12-effect", effect).unwrap(),
        transition
    );
    assert_eq!(game, once);
    let queued: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    queued.validate().unwrap();
    automatic(&mut game);
    let before = game.clone();
    let record_before = game.record();
    assert_eq!(
        game.breeding_observation().unwrap().eligible,
        vec![Good::Boar]
    );
    let choices = game.breeding_choices(0);
    assert!(!choices.is_empty());
    assert!(choices.iter().all(|choice| matches!(choice, Command::ChooseBreeding { offspring, .. } if offspring == &goods(&[(Good::Boar, 1)]))));
    assert!(
        game.apply(
            "pig-round12-wrong-species",
            Command::ChooseBreeding {
                player: 0,
                offspring: goods(&[(Good::Sheep, 1)]),
                placements: game.state.players[0].housing.clone()
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let selected = choices[0].clone();
    let transition = game.apply("pig-round12-birth", selected.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("pig-round12-birth", selected).unwrap(),
        transition
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut undoable = game.clone();
    for _ in 0..200 {
        if matches!(
            undoable.state.lifecycle.front().map(|step| &step.effect),
            Some(crate::rounds::LifecycleEffect::RevealRound)
        ) {
            break;
        }
        assert!(undoable.legal_actions().contains(&Command::Advance));
        apply(&mut undoable, Command::Advance);
    }
    assert!(matches!(
        undoable.state.lifecycle.front().map(|step| &step.effect),
        Some(crate::rounds::LifecycleEffect::RevealRound)
    ));
    assert_eq!(undoable.state.players[0].inventory[&Good::Boar], 3);
    undoable.validate().unwrap();
    apply(&mut undoable, Command::Undo { player: 0 });
    assert_eq!(undoable.state, before.state);
    assert_eq!(undoable.record(), record_before);
    undoable.validate().unwrap();
    assert_eq!(
        undoable.record().replay().unwrap().game().state,
        undoable.state
    );
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Boar], 3);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], sheep);
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    let revealed = game.clone();
    assert_eq!(
        game.apply("pig-after-reveal-undo", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(game, revealed);
}

#[test]
fn i_wooden_hut_extension_real_hand_save_retry_undo_and_public_record() {
    let id = CardId::try_from(101081).unwrap();
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&id)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let before = game.clone();
    place(&mut game, "starting_player");
    let command = game
        .card_choices_for_card_at(0, "starting_player", id)
        .into_iter()
        .next()
        .expect("printed card fee is affordable");
    game.apply("wood-extension", command.clone()).unwrap();
    let prepared = game.clone();
    game.apply("wood-extension", command.clone()).unwrap();
    assert_eq!(game, prepared);
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    automatic(&mut restored);
    assert!(restored.state.pending.as_ref().is_some_and(|pending| {
        pending.space == "farm_grant" && pending.stage == Stage::ActionChoice
    }));
    assert!(!restored.state.card_table.hand(1).unwrap().contains(&id));
    let room_choice_save = serde_json::to_value(&restored).unwrap();
    restored = serde_json::from_value(room_choice_save).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    let legal = restored.legal_actions();
    assert!(!legal.contains(&Command::FinishAction { player: 0 }));
    let room_cells = restored.state.players[0].farm.legal_room_cells();
    assert!(room_cells.len() >= 2);
    let room_command = legal
        .iter()
        .rev()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .unwrap()
        .clone();
    for invalid in [
        Command::FinishAction { player: 0 },
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: room_cells[..2].to_vec(),
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
            renovation_cost: None,
        },
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![],
                stables: vec![room_cells[0]],
            },
            room_costs: vec![],
            renovation_cost: None,
        },
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![CellId::new(4, 2).unwrap()],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            renovation_cost: None,
        },
    ] {
        let before_invalid = restored.clone();
        assert!(restored.apply("wood-room-selection", invalid).is_err());
        assert_eq!(restored, before_invalid);
    }
    let transition = restored
        .apply("wood-room-selection", room_command.clone())
        .unwrap();
    let selected = restored.clone();
    assert_eq!(
        restored.apply("wood-room-selection", room_command).unwrap(),
        transition
    );
    assert_eq!(restored, selected);
    finish(&mut restored);
    assert_eq!(restored.state.players[0].farm.room_count(), 3);
    assert!(restored.state.card_table.hand(1).unwrap().contains(&id));
    let room = restored
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::FarmBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.target == "room-build")
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert!(room.cost.is_empty());
    assert_eq!(
        restored.state.players[0].inventory.get(&Good::Wood),
        Some(&2)
    );
    assert_eq!(restored.state.players[0].inventory.get(&Good::Reed), None);
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    restored
        .apply("wood-extension-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before.state);
    place(&mut restored, "starting_player");
    restored.apply("wood-extension-replay", command).unwrap();
    finish(&mut restored);
    assert_eq!(restored.state.players[0].farm.room_count(), 3);
    restored.validate().unwrap();
    let record = restored.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.record(), record);
    // Undo keeps allocator IDs monotonic; compare public outcomes on the replacement branch.
    assert_eq!(replay.game().state.players, restored.state.players);
    assert_eq!(replay.game().state.spaces, restored.state.spaces);
    assert_eq!(replay.game().state.phase, restored.state.phase);
    for player in 0..5 {
        assert_eq!(
            replay.game().state.card_table.hand(player).unwrap(),
            restored.state.card_table.hand(player).unwrap()
        );
    }
}
#[test]
fn i_wooden_hut_extension_room_modifiers_do_not_change_printed_fee() {
    let mut game = Game::new(57, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 {
            vec![CardId::Carpenter, CardId::WoodenHutExtension]
        } else {
            vec![]
        }
    }))
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 1)]);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Carpenter,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let instance = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, instance)
        .unwrap();
    play(&mut game, "starting_player", CardId::WoodenHutExtension);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    let room = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::FarmBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.target == "room-build")
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert!(room.cost.is_empty());
    assert_eq!(room.room_costs, vec![cards::RoomCostChoice::Ordinary]);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::WoodenHutExtension)
    );
}

#[test]
fn i_wooden_hut_extension_natural_house_reaction_delays_passing() {
    let decks = vec![Deck::I, Deck::G];
    let id = CardId::WoodenHutExtension;
    let seed = (0..10000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands;
            hands[0].contains(&id) && hands[0].contains(&CardId::Architect)
        })
        .expect("normal deal contains the extension and its house reaction");
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    play(&mut game, "occupation", CardId::Architect);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.clone();
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    place(&mut game, "starting_player");
    let card_command = game
        .card_choices_for_card_at(0, "starting_player", id)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card_command);
    automatic(&mut game);
    let room_command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .unwrap();
    apply(&mut game, room_command);
    automatic(&mut game);
    let timing = game
        .timing_observation()
        .expect("house-extend reaction waits before disposition");
    assert_eq!(timing.operation.target, "house-extend");
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Architect)
        .unwrap();
    let reaction = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    assert!(!game.state.card_table.hand(1).unwrap().contains(&id));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    let transition = restored
        .apply("wood-house-reaction", reaction.clone())
        .unwrap();
    let once = restored.clone();
    assert_eq!(
        restored.apply("wood-house-reaction", reaction).unwrap(),
        transition
    );
    assert_eq!(restored, once);
    assert!(!restored.state.card_table.hand(1).unwrap().contains(&id));
    finish(&mut restored);
    assert_eq!(restored.state.players[0].farm.room_count(), 3);
    assert_eq!(
        restored.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food + 2
    );
    assert!(restored.state.card_table.hand(1).unwrap().contains(&id));
    let house_after = restored
        .state
        .trace
        .iter()
        .position(|event| {
            event.boundary == Some(Boundary::After)
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.target == "house-extend")
        })
        .unwrap();
    let disposition = restored
        .state
        .trace
        .iter()
        .rposition(|event| event.stage == Stage::CardDisposition)
        .unwrap();
    assert!(house_after < disposition);
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    restored
        .apply("wood-house-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before.state);
}

#[test]
fn i_wooden_hut_extension_blocked_or_nonwood_skips_build_and_still_pays_card_fee() {
    for case in 0..3 {
        let id = CardId::WoodenHutExtension;
        let mut game = Game::new(57, 0).unwrap();
        game.state.card_table = CardTable::new(std::array::from_fn(|player| {
            if player == 0 { vec![id] } else { vec![] }
        }))
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 1)]);
        if case == 0 {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: crate::PlowSource::Ordinary,
                    cells: CellId::all().skip(2).collect(),
                })
                .unwrap()
                .0;
        } else {
            for _ in 0..case {
                game.state.players[0].farm = game.state.players[0]
                    .farm
                    .plan(FarmPlan::Renovate {
                        route: crate::farm::RenovationRoute::NextMaterial,
                    })
                    .unwrap()
                    .0;
            }
        }
        let farm = game.state.players[0].farm.clone();
        play(&mut game, "starting_player", id);
        assert_eq!(game.state.players[0].farm, farm);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.state.card_table.hand(1).unwrap().contains(&id));
        assert!(
            !game
                .state
                .trace
                .iter()
                .any(|event| event.space == "farm_grant")
        );
    }
}

#[test]
fn i_harvest_real_i_hand_prefix_and_helper_receipt_public_record() {
    let seed = (0..2000)
        .find(|&seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            hand.contains(&CardId::Gardener)
                && hand.contains(&CardId::HarvestHelper)
                && game.round_order[0] == "sow_and_bake"
        })
        .expect("bounded classic I deal has both occupations and early sowing");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::Gardener);
    until_turn(&mut game, 1, 1);
    let place_other = |game: &mut Game, space: &str| {
        let worker = game.state.players[1]
            .workers
            .iter()
            .position(Option::is_none)
            .unwrap();
        apply(
            game,
            Command::Place {
                player: 1,
                worker,
                space: space.into(),
            },
        );
        automatic(game);
    };
    place_other(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 1, 1);
    place_other(&mut game, "plow_field");
    let cell = CellId::new(4, 2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 1,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let before_play = game.state.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    play(&mut game, "occupation", CardId::HarvestHelper);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
    let completed_play = game.clone();
    game.apply("i-harvest-play-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before_play);
    game = completed_play;
    until_turn(&mut game, 2, 1);
    place_other(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 1,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    for _ in 0..500 {
        if game.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::HarvestHelper)
        }) {
            break;
        }
        let actions = game.legal_actions();
        let command = actions.iter().find(|c| matches!(c, Command::FinishTiming { .. } | Command::FinishAction { .. } | Command::ChooseTravelingPlayers { .. }))
            .or_else(|| actions.iter().find(|c| matches!(c, Command::Advance)))
            .or_else(|| actions.iter().find(|c| matches!(c, Command::Place { space, .. } if ["p5_wood_4", "p5_clay_3", "reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "forest", "p5_build_room_or_traveling_players", "starting_player"].contains(&space.as_str()))))
            .cloned().unwrap_or_else(|| panic!("unexpected short harvest route: {actions:?}"));
        apply(&mut game, command);
    }
    assert_eq!(game.state.round, 4);
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::ChooseEffectOption {
                    option: EffectOption::HarvestOtherGrainField { player: 1, .. },
                    ..
                }
            )
        })
        .unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let result = game
        .apply("i-harvest-helper-field", command.clone())
        .unwrap();
    assert_eq!(
        restored
            .apply("i-harvest-helper-field", command.clone())
            .unwrap(),
        result
    );
    assert_eq!(
        game.apply("i-harvest-helper-field", command).unwrap(),
        result
    );
    assert_eq!(game, restored);
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(game.state.players[1].farm.crops()[&Good::Grain], 1);
    let record = game.record();
    let selected = record
        .commands
        .iter()
        .find(|entry| {
            matches!(
                entry.command,
                RecordDecision::ChooseHarvestOtherGrainField { .. }
            )
        })
        .unwrap();
    let json = serde_json::to_string(&selected.command).unwrap();
    assert!(!json.contains("stack") && !json.contains("activation") && !json.contains("event_id"));
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn i_clay_deposit_printed_definition_and_prerequisite() {
    let id = CardId::try_from(101337).unwrap();
    let definition = cards::card(id).expect("classic Clay Deposit definition");
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(
        definition.prerequisite,
        cards::Prerequisite::Occupations { minimum: 3 }
    );
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.play_disposition, cards::PlayDisposition::Keep);
    let table = CardTable::new([vec![id], vec![], vec![], vec![], vec![]]).unwrap();
    assert!(
        table
            .prepare_play(0, id, &Inventory::new(), CostChoice::Resources, None, 1)
            .is_err()
    );
}

fn clay_deposit_fixture() -> Game {
    let id = CardId::try_from(101337).unwrap();
    let occupations = [CardId::Carpenter, CardId::Woodcutter, CardId::ReedCollector];
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        occupations.into_iter().chain([id]).collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for card in occupations.into_iter().chain([id]) {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &goods(&[(Good::Food, 10)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        game.create_card_action_space(0, card, activation).unwrap();
    }
    game
}

#[test]
fn i_clay_deposit_nonowner_pays_owner_before_fixed_clay_receipt() {
    let mut game = clay_deposit_fixture();
    game.state.current_player = Some(1);
    game.state.players[0].inventory.clear();
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    let place = Command::Place {
        player: 1,
        worker: 0,
        space: "clay_deposit".into(),
    };
    assert!(game.legal_actions().contains(&place));
    game.apply("use-deposit", place).unwrap();
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::GoodsTakeBefore)
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 1)]));
    assert!(game.state.players[1].inventory.is_empty());
    let paid = game.clone();
    for player in [0, 1] {
        for choice in [
            CardActionSpaceChoice::Goods,
            CardActionSpaceChoice::BonusPoints,
        ] {
            assert!(
                !game
                    .legal_actions_for(player)
                    .unwrap()
                    .contains(&Command::ChooseCardActionSpace { player, choice })
            );
            assert!(
                game.apply(
                    &format!("foreign-deposit-choice-{player}-{choice:?}"),
                    Command::ChooseCardActionSpace { player, choice }
                )
                .is_err()
            );
            assert_eq!(game, paid);
        }
    }
    finish(&mut game);
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Clay, 5)]));
    assert_eq!(game.calculate_outcome().scores[1].cards, 0);
    assert!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "clay_deposit")
            .unwrap()
            .accumulation
            .is_empty()
    );
}

#[test]
fn i_clay_deposit_owner_bonus_commits_only_at_success_body_without_food() {
    let mut game = clay_deposit_fixture();
    game.state.players[0].inventory.clear();
    place(&mut game, "clay_deposit");
    let choices = game.legal_actions();
    assert_eq!(choices.len(), 2);
    let choice: Command = serde_json::from_value(
        serde_json::json!({"type":"choose_card_action_space", "player":0, "choice":"bonus_points"}),
    )
    .unwrap();
    assert!(choices.contains(&choice));
    game.apply("owner-bonus", choice.clone()).unwrap();
    let prepared = game.clone();
    game.apply("owner-bonus", choice).unwrap();
    assert_eq!(game, prepared);
    assert_eq!(game.calculate_outcome().scores[0].cards, 0);
    apply(&mut game, Command::Advance);
    assert_eq!(game.calculate_outcome().scores[0].cards, 2);
    assert!(game.state.players[0].inventory.is_empty());
    finish(&mut game);
    assert_eq!(game.calculate_outcome().scores[0].cards, 2);
    game.apply("undo-owner-bonus", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.calculate_outcome().scores[0].cards, 0);
}

#[test]
fn i_clay_deposit_owner_goods_and_extra_space_food_preserve_normal_receipts() {
    for choice in [
        CardActionSpaceChoice::Goods,
        CardActionSpaceChoice::BonusPoints,
    ] {
        let mut game = clay_deposit_fixture();
        game.state.players[0].inventory.clear();
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == "clay_deposit")
            .unwrap()
            .accumulation = goods(&[(Good::Food, 1)]);
        place(&mut game, "clay_deposit");
        apply(
            &mut game,
            Command::ChooseCardActionSpace { player: 0, choice },
        );
        finish(&mut game);
        let expected = if choice == CardActionSpaceChoice::Goods {
            goods(&[(Good::Food, 1), (Good::Clay, 5)])
        } else {
            goods(&[(Good::Food, 1)])
        };
        assert_eq!(game.state.players[0].inventory, expected);
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            if choice == CardActionSpaceChoice::BonusPoints {
                2
            } else {
                0
            }
        );
        assert!(
            game.state
                .spaces
                .iter()
                .find(|s| s.id == "clay_deposit")
                .unwrap()
                .accumulation
                .is_empty()
        );
        assert!(
            !game
                .state
                .trace
                .iter()
                .any(|event| event.goods.iter().any(|bundle| bundle.goods.is_empty()))
        );
    }
}

#[test]
fn i_clay_deposit_fee_and_occupancy_reject_without_mutation() {
    let mut game = clay_deposit_fixture();
    game.state.current_player = Some(1);
    game.state.players[1].inventory.clear();
    let place = Command::Place {
        player: 1,
        worker: 0,
        space: "clay_deposit".into(),
    };
    let before = game.clone();
    assert!(!game.legal_actions().contains(&place));
    assert!(game.apply("unfunded-deposit", place.clone()).is_err());
    assert_eq!(game, before);
    game.state.players[1].inventory = goods(&[(Good::Food, 1)]);
    game.state.players[0].workers[0] = Some("clay_deposit".into());
    let occupied = game.clone();
    assert!(!game.legal_actions().contains(&place));
    assert!(game.apply("occupied-deposit", place).is_err());
    assert_eq!(game, occupied);
    assert!(
        game.apply(
            "nonowner-bonus",
            Command::ChooseCardActionSpace {
                player: 1,
                choice: CardActionSpaceChoice::BonusPoints
            }
        )
        .is_err()
    );
}

#[test]
fn i_clay_deposit_real_hand_save_retry_undo_and_public_record() {
    let id = CardId::ClayDeposit;
    let safe = [
        CardId::WellBuilder,
        CardId::ClayPlasterer,
        CardId::ClayHutBuilder,
        CardId::Bricklayer,
        CardId::Butcher,
        CardId::Manservant,
        CardId::MilkingHand,
        CardId::StoneCarver,
        CardId::Cabinetmaker,
        CardId::WaterCarrier,
        CardId::FieldWorker,
        CardId::Cowherd,
    ];
    let seed = (0..5000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&id)
                && safe.iter().filter(|card| hands[0].contains(card)).count() >= 3
        })
        .expect("a normal I deal has the card and three supported occupations");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    let occupations: Vec<_> = safe
        .into_iter()
        .filter(|card| game.state.card_table.hand(0).unwrap().contains(card))
        .take(3)
        .collect();
    play(&mut game, "occupation", occupations[0]);
    until_turn(&mut game, 1, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", occupations[1]);
    until_turn(&mut game, 3, 0);
    play(&mut game, "occupation", occupations[2]);
    until_turn(&mut game, 3, 0);
    play(&mut game, "starting_player", id);
    let space = game
        .state
        .spaces
        .iter()
        .find(|s| s.id == "clay_deposit")
        .unwrap();
    assert!(space.refill.is_empty() && space.accumulation.is_empty());
    assert_eq!(space.immediate, goods(&[(Good::Clay, 5)]));
    assert!(game.state.card_table.owned(0).unwrap().contains(&id));
    until_turn(&mut game, 4, 0);
    let before = game.clone();
    let points_before = game.calculate_outcome().scores[0].cards;
    place(&mut game, "clay_deposit");
    let choose = Command::ChooseCardActionSpace {
        player: 0,
        choice: CardActionSpaceChoice::BonusPoints,
    };
    game.apply("real-deposit-bonus", choose.clone()).unwrap();
    let prepared = game.clone();
    game.apply("real-deposit-bonus", choose.clone()).unwrap();
    assert_eq!(game, prepared);
    assert_eq!(game.calculate_outcome().scores[0].cards, points_before);
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    let pending = serde_json::to_value(&restored).unwrap();
    for (path, value) in [
        ("/state/pending/action_use/card_space_bonus/points", 3),
        ("/state/pending/action_use/card_space_bonus/source/owner", 1),
        (
            "/state/pending/action_use/card_space_bonus/source/activation_event_id",
            0,
        ),
    ] {
        let mut edited = pending.clone();
        *edited.pointer_mut(path).expect("pending earned-point fact") = serde_json::json!(value);
        let forged: Game = serde_json::from_value(edited).unwrap();
        assert!(forged.validate().is_err());
    }
    finish(&mut restored);
    assert_eq!(
        restored.calculate_outcome().scores[0].cards,
        points_before + 2
    );
    assert_eq!(
        restored.state.players[0].inventory,
        before.state.players[0].inventory
    );
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    let completed = restored.clone();
    restored.apply("real-deposit-bonus", choose).unwrap();
    assert_eq!(restored, completed);
    restored
        .apply("real-deposit-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before.state);
    place(&mut restored, "clay_deposit");
    apply(
        &mut restored,
        Command::ChooseCardActionSpace {
            player: 0,
            choice: CardActionSpaceChoice::Goods,
        },
    );
    finish(&mut restored);
    assert_eq!(
        restored.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        before.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0)
            + 5
    );
    assert_eq!(restored.calculate_outcome().scores[0].cards, points_before);
    let record = restored.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.record(), record);
    // Undo preserves internal IDs; public replay rebuilds surviving decisions.
    assert_eq!(replay.game().state.players, restored.state.players);
    assert_eq!(replay.game().state.spaces, restored.state.spaces);
    assert_eq!(
        replay.game().state.current_player,
        restored.state.current_player
    );
    assert_eq!(
        replay.game().calculate_outcome(),
        restored.calculate_outcome()
    );
    restored.validate().unwrap();
    let mut tampered = serde_json::to_value(&completed).unwrap();
    let trace = tampered["state"]["trace"].as_array_mut().unwrap();
    let fact = trace
        .iter_mut()
        .find(|event| event["action_use"]["card_space_bonus"].is_object())
        .unwrap();
    fact["action_use"]["card_space_bonus"]["points"] = serde_json::json!(3);
    let forged: Game = serde_json::from_value(tampered).unwrap();
    assert!(forged.validate().is_err());

    until_turn(&mut restored, 5, 1);
    let worker = restored.state.players[1]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        &mut restored,
        Command::Place {
            player: 1,
            worker,
            space: "day_laborer".into(),
        },
    );
    finish(&mut restored);
    until_turn(&mut restored, 5, 1);
    let before_fee = restored.clone();
    let owner_food = restored.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let visitor_food = restored.state.players[1].inventory[&Good::Food];
    let visitor_clay = restored.state.players[1]
        .inventory
        .get(&Good::Clay)
        .copied()
        .unwrap_or(0);
    let worker = restored.state.players[1]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    let placement = Command::Place {
        player: 1,
        worker,
        space: "clay_deposit".into(),
    };
    assert!(restored.legal_actions_for(1).unwrap().contains(&placement));
    let transition = restored
        .apply("real-deposit-visitor", placement.clone())
        .unwrap();
    crate::e_crop_tests::drive(&mut restored, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::GoodsTakeBefore)
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        restored.state.players[0].inventory.get(&Good::Food),
        Some(&(owner_food + 1))
    );
    assert_eq!(
        restored.state.players[1].inventory.get(&Good::Food),
        Some(&(visitor_food - 1))
    );
    assert_eq!(
        restored.state.players[1]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        visitor_clay
    );
    let mut resumed: Game =
        serde_json::from_value(serde_json::to_value(&restored).unwrap()).unwrap();
    resumed.validate().unwrap();
    let paid = resumed.clone();
    assert_eq!(
        resumed.apply("real-deposit-visitor", placement).unwrap(),
        transition
    );
    assert_eq!(resumed, paid);
    finish(&mut restored);
    finish(&mut resumed);
    assert_eq!(resumed, restored);
    assert_eq!(
        resumed.state.players[1].inventory[&Good::Clay],
        visitor_clay + 5
    );
    let record = resumed.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state.players, resumed.state.players);
    assert_eq!(replay.game().state.spaces, resumed.state.spaces);
    assert_eq!(
        replay.game().calculate_outcome(),
        resumed.calculate_outcome()
    );
    assert_eq!(replay.record(), record);
    resumed
        .apply("real-deposit-visitor-undo", Command::Undo { player: 1 })
        .unwrap();
    assert_eq!(resumed.state, before_fee.state);
    assert_eq!(resumed.record().commands, before_fee.record().commands);
    resumed.validate().unwrap();
}

#[test]
fn i_take_cards_normal_i_hand_save_retry_undo_and_record() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            [CardId::ClayDigger, CardId::Juggler]
                .iter()
                .all(|card| hands[0].contains(card))
                && hands[1].contains(&CardId::StreetMusician)
        })
        .expect("a normal I hand contains both occupations");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::ClayDigger);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "clay_digger")
            .unwrap()
            .accumulation,
        goods(&[(Good::Clay, 3)])
    );
    until_turn(&mut game, 1, 0);
    place(&mut game, "fishing");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::Juggler);
    until_turn(&mut game, 3, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 3, 1);
    let worker = game.state.players[1]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker,
            space: "occupation".into(),
        },
    );
    automatic(&mut game);
    let artist = game
        .card_choices_for_card_at(1, "occupation", CardId::StreetMusician)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, artist);
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before_state = game.state.clone();
    let before_record = game.record();
    let before = game.state.players[0].clone();
    place(&mut game, "p5_build_room_or_traveling_players");
    for _ in 0..40 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    for _ in 0..40 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Juggler)
        }) {
            break;
        }
        let command = game.recommend().expect("traveling action continues");
        apply(&mut game, command);
    }
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.boundary, Boundary::After);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Juggler)
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    let before_choice = game.clone();
    assert!(
        game.apply(
            "i-take-foreign-double",
            Command::ChooseEffect { player: 1, key }
        )
        .is_err()
    );
    assert_eq!(game, before_choice);
    let accepted = game.apply("i-take-double", command.clone()).unwrap();
    assert_eq!(
        game.apply("i-take-double", command.clone()).unwrap(),
        accepted
    );
    let contract = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .action_food_double
        .as_ref()
        .unwrap();
    assert_eq!(contract.payments.len(), 1);
    assert_eq!(contract.payments[0].source.card(), CardId::StreetMusician);
    assert_eq!(contract.payments[0].source.user(), 1);
    assert_eq!(contract.payments[0].goods, goods(&[(Good::Food, 1)]));
    assert_eq!(
        contract.payments[0].source.activation_event_id(),
        game.state
            .card_table
            .activation(CardId::StreetMusician)
            .unwrap()
            .event_id
    );
    let value = serde_json::to_value(&game).unwrap();
    for (pointer, replacement) in [
        (
            "/state/pending/action_food_double/payments/0/source/source/owner",
            0,
        ),
        (
            "/state/pending/action_food_double/source/source/source/activation_event_id",
            u64::MAX,
        ),
        ("/state/pending/action_food_double/food", 99),
    ] {
        let mut tampered = value.clone();
        *tampered
            .pointer_mut(pointer)
            .expect("saved live food contract") = replacement.into();
        let altered: Game = serde_json::from_value(tampered).unwrap();
        assert!(altered.validate().is_err());
    }
    let mut restored: Game = serde_json::from_value(value).unwrap();
    restored.validate().unwrap();
    let fee_ready = |game: &Game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    &step.effect,
                    rounds::LifecycleEffect::TransferActionFoodFees { payer: 0, .. }
                )
        })
    };
    crate::i_take_card_tests::drive(&mut game, fee_ready);
    crate::i_take_card_tests::drive(&mut restored, fee_ready);
    assert_eq!(game, restored);
    let recipient_food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let fee_checkpoint = game.clone();
    assert_eq!(game.apply("i-take-double", command).unwrap(), accepted);
    assert_eq!(game, fee_checkpoint);
    restored = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let foreign_reaction = |game: &Game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 1
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::StreetMusician)
        })
    };
    crate::i_take_card_tests::drive(&mut game, foreign_reaction);
    crate::i_take_card_tests::drive(&mut restored, foreign_reaction);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(recipient_food + 1))
    );
    assert!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            > before.inventory.get(&Good::Food).copied().unwrap_or(0)
    );
    let public = game.record();
    let replay = public.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), public);
    let mut completed = game.clone();
    crate::i_take_card_tests::finish(&mut completed);
    let completed_record = completed.record();
    let completed_replay = completed_record.replay().unwrap();
    completed_replay.validate().unwrap();
    assert_eq!(completed_replay.game().state, completed.state);
    assert_eq!(completed_replay.record(), completed_record);
    let confirmed_other_choice = completed.clone();
    assert!(matches!(
        completed.apply(
            "i-take-after-foreign-choice-undo",
            Command::Undo { player: 0 }
        ),
        Err(RuleError::UndoUnavailable)
    ));
    assert_eq!(completed, confirmed_other_choice);
    // The automatic fee is reversible until another player's deliberate reaction.
    game.apply("i-take-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state.players[0], before);
    assert_eq!(game.state, before_state);
    assert_eq!(game.record(), before_record);
    game.validate().unwrap();
    // Replacing the canceled double with the normal take leaves no artist toll.
    place(&mut game, "p5_build_room_or_traveling_players");
    for _ in 0..40 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    crate::i_take_card_tests::finish(&mut game);
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        before_state.players[1].inventory.get(&Good::Food)
    );
    let declined = game.record();
    let replay = declined.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.spaces, game.state.spaces);
    assert_eq!(replay.game().calculate_outcome(), game.calculate_outcome());
    assert_eq!(replay.record(), declined);
}

#[test]
fn i_take_cards_clay_digger_real_visitor_save_retry_undo_and_public_record() {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::ClayDigger)
        })
        .expect("normal I hand contains Clay Digger");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::ClayDigger);
    until_turn(&mut game, 1, 1);
    let worker = game.state.players[1]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker,
            space: "fishing".into(),
        },
    );
    finish(&mut game);
    until_turn(&mut game, 2, 1);
    let before = game.state.clone();
    let before_record = game.record();
    let owner_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let visitor_food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let visitor_clay = game.state.players[1]
        .inventory
        .get(&Good::Clay)
        .copied()
        .unwrap_or(0);
    let clay = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "clay_digger")
        .unwrap()
        .accumulation[&Good::Clay];
    assert_eq!(clay, 4);
    assert!(visitor_food >= 3);
    let worker = game.state.players[1]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    let placement = Command::Place {
        player: 1,
        worker,
        space: "clay_digger".into(),
    };
    assert!(game.legal_actions_for(1).unwrap().contains(&placement));
    let accepted = game
        .apply("i-take-visitor-placement", placement.clone())
        .unwrap();
    crate::i_take_card_tests::drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::GoodsTakeBefore)
            && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(owner_food + 3))
    );
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        visitor_food - 3
    );
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        visitor_clay
    );
    let paid = game.clone();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        game.apply("i-take-visitor-placement", placement).unwrap(),
        accepted
    );
    assert_eq!(game, paid);
    crate::i_take_card_tests::finish(&mut game);
    crate::i_take_card_tests::finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Clay),
        Some(&(visitor_clay + clay))
    );
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(owner_food + 3))
    );
    assert!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == "clay_digger")
            .unwrap()
            .accumulation
            .is_empty()
    );
    let public = game.record();
    let replay = public.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), public);
    game.apply("i-take-visitor-undo", Command::Undo { player: 1 })
        .unwrap();
    assert_eq!(game.state, before);
    assert_eq!(game.record(), before_record);
    game.validate().unwrap();
}

#[test]
fn i_tavern_and_church_warden_printed_contracts() {
    let tavern = cards::card(CardId::try_from(101100).unwrap()).expect("classic Tavern definition");
    assert_eq!(
        tavern.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 2), (Good::Stone, 2)])
        }
    );
    assert_eq!(tavern.prerequisite, cards::Prerequisite::None);
    assert_eq!(tavern.printed_points, 2);
    assert_eq!(tavern.play_disposition, cards::PlayDisposition::Keep);
    let church_id = CardId::try_from(101227).unwrap();
    let church = cards::card(church_id).expect("classic Church Warden definition");
    assert_eq!(church.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(church.prerequisite, cards::Prerequisite::None);
    assert_eq!(church.printed_points, 0);
    assert_eq!(cards::metadata(church_id).min_players, Some(1));
}

fn tavern_church_fixture(id: CardId) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([vec![id], vec![], vec![], vec![], vec![]]).unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            id,
            &goods(&[(Good::Food, 10), (Good::Wood, 2), (Good::Stone, 2)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.create_card_action_space(0, id, activation).unwrap();
    game
}

#[test]
fn i_tavern_fixed_food_owner_points_and_other_free_access() {
    for (player, choice) in [
        (0, Some(CardActionSpaceChoice::Goods)),
        (0, Some(CardActionSpaceChoice::BonusPoints)),
        (1, None),
    ] {
        let mut game = tavern_church_fixture(CardId::try_from(101100).unwrap());
        game.state.current_player = Some(player);
        game.state.players[0].inventory.clear();
        game.state.players[1].inventory.clear();
        let place = Command::Place {
            player,
            worker: 0,
            space: "tavern".into(),
        };
        assert!(game.legal_actions().contains(&place));
        game.apply("use-tavern", place).unwrap();
        automatic(&mut game);
        if let Some(choice) = choice {
            apply(&mut game, Command::ChooseCardActionSpace { player, choice });
            assert_eq!(game.calculate_outcome().scores[0].cards, 2);
        }
        finish(&mut game);
        let points_choice = choice == Some(CardActionSpaceChoice::BonusPoints);
        assert_eq!(
            game.state.players[player].inventory,
            if points_choice {
                Inventory::new()
            } else {
                goods(&[(Good::Food, 3)])
            }
        );
        if player != 0 {
            assert!(game.state.players[0].inventory.is_empty());
        }
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            if points_choice { 4 } else { 2 }
        );
        assert!(
            game.state
                .spaces
                .iter()
                .find(|space| space.id == "tavern")
                .unwrap()
                .refill
                .is_empty()
        );
        assert!(
            game.placement_permission(
                (player + 1) % PLAYER_COUNT,
                crate::WorkerRef::Family { index: 0 },
                "tavern"
            )
            .is_err()
        );
    }
}

#[test]
fn i_church_warden_immediate_wood_uses_shared_remaining_round_table() {
    let id = CardId::try_from(101227).unwrap();
    for round in 1..=14 {
        let expected = match round {
            1..=5 => 4,
            6..=8 => 3,
            9..=11 => 2,
            12..=13 => 1,
            _ => 0,
        };
        assert_eq!(
            cards::on_play(id, round).unwrap(),
            if expected == 0 {
                vec![]
            } else {
                vec![cards::Effect::Receive {
                    source: id,
                    goods: goods(&[(Good::Wood, expected)]),
                }]
            }
        );
    }
}

#[test]
fn i_church_warden_scores_all_players_from_frozen_round14_worked_people() {
    let mut game = tavern_church_fixture(CardId::try_from(101227).unwrap());
    game.state.round = 14;
    let spaces = [
        "forest",
        "p5_wood_4",
        "p5_clay_3",
        "reed_bank",
        "occupation",
    ];
    for (player, count) in [(0, 4), (1, 5), (2, 5), (3, 2), (4, 5)] {
        game.state.players[player].workers = spaces[..count]
            .iter()
            .map(|space| Some((*space).into()))
            .collect();
    }
    game.state.players[2].newborns.insert(4);
    assert!(
        game.calculate_outcome()
            .scores
            .iter()
            .all(|score| score.cards == 0),
        "work-end facts have not been captured"
    );
    game.state.phase = Phase::WorkPhaseComplete;
    apply(&mut game, Command::Advance);
    game.state.work_phase_facts.players[4]
        .spaces
        .push("day_laborer".into());
    let scores = game.calculate_outcome().scores;
    assert_eq!(
        scores.iter().map(|score| score.cards).collect::<Vec<_>>(),
        [0, 3, 0, 0, 3]
    );
    for player in &mut game.state.players {
        player.workers.fill(None);
        player.newborns.clear();
    }
    assert_eq!(
        game.calculate_outcome()
            .scores
            .iter()
            .map(|score| score.cards)
            .collect::<Vec<_>>(),
        [0, 3, 0, 0, 3],
        "worker return does not replace the frozen work-end facts"
    );
    game.state.round = 13;
    assert!(
        game.calculate_outcome()
            .scores
            .iter()
            .all(|score| score.cards == 0)
    );
}

#[test]
fn i_tavern_church_warden_real_hand_save_retry_undo_and_public_record() {
    let tavern = CardId::Tavern;
    let church = CardId::ChurchWarden;
    let seed = (0..5000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&tavern) && hands[0].contains(&church)
        })
        .expect("a normal I deal contains both cards");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", church);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&4));
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let inventory = game.state.players[0].inventory.clone();
    play(&mut game, "starting_player", tavern);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        inventory[&Good::Wood] - 2
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Stone)
            .copied()
            .unwrap_or(0),
        inventory[&Good::Stone] - 2
    );
    until_turn(&mut game, 3, 0);
    let before = game.clone();
    place(&mut game, "tavern");
    let waiting = game.clone();
    assert!(
        game.apply(
            "tavern-wrong-actor",
            Command::ChooseCardActionSpace {
                player: 1,
                choice: CardActionSpaceChoice::BonusPoints,
            }
        )
        .is_err()
    );
    assert_eq!(game, waiting);
    let choose = Command::ChooseCardActionSpace {
        player: 0,
        choice: CardActionSpaceChoice::BonusPoints,
    };
    game.apply("real-tavern-points", choose.clone()).unwrap();
    let prepared = game.clone();
    game.apply("real-tavern-points", choose.clone()).unwrap();
    assert_eq!(game, prepared);
    let saved = serde_json::to_string(&game).unwrap();
    let mut tampered = serde_json::to_value(&game).unwrap();
    *tampered
        .pointer_mut("/state/pending/action_use/card_space_bonus/points")
        .expect("prepared Tavern points") = 99.into();
    let forged: Game = serde_json::from_value(tampered).unwrap();
    assert!(forged.validate().is_err());
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    finish(&mut restored);
    assert_eq!(restored.calculate_outcome().scores[0].cards, 4);
    assert_eq!(
        restored.state.players[0].inventory,
        before.state.players[0].inventory
    );
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    let completed = restored.clone();
    restored.apply("real-tavern-points", choose).unwrap();
    assert_eq!(restored, completed);
    restored
        .apply("real-tavern-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before.state);
    place(&mut restored, "tavern");
    apply(
        &mut restored,
        Command::ChooseCardActionSpace {
            player: 0,
            choice: CardActionSpaceChoice::Goods,
        },
    );
    finish(&mut restored);
    assert_eq!(
        restored.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        before.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            + 3
    );
    assert_eq!(restored.calculate_outcome().scores[0].cards, 2);
    let replay = restored.record().replay().unwrap();
    assert_eq!(replay.game().state.players, restored.state.players);
    assert_eq!(replay.game().state.spaces, restored.state.spaces);
    assert_eq!(
        replay.game().calculate_outcome(),
        restored.calculate_outcome()
    );
    restored.validate().unwrap();
}

#[test]
fn i_church_warden_ignores_prior_round_facts_before_final_work_end() {
    let mut game = tavern_church_fixture(CardId::ChurchWarden);
    game.state.players[1].workers = [
        "forest",
        "p5_wood_4",
        "p5_clay_3",
        "reed_bank",
        "occupation",
    ]
    .into_iter()
    .map(|space| Some(space.into()))
    .collect();
    game.state.round = 13;
    game.capture_work_phase_end();
    assert_eq!(game.state.work_phase_facts.players[1].spaces.len(), 5);
    game.state.round = 14;
    game.state.round_context.work_id = game.allocate_id().unwrap();
    assert_eq!(
        game.calculate_outcome().scores[1].cards,
        0,
        "round14 setup must not reuse round13 worked people"
    );
}

#[test]
fn i_church_warden_natural_five_people_final_work_save_undo_and_replay() {
    fn settle_action(game: &mut Game) {
        for _ in 0..200 {
            if game.state.pending.is_none() {
                return;
            }
            let command = game
                .legal_actions()
                .into_iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::ChooseImmediateCardEffect { .. }
                            | Command::ChooseEffect { .. }
                            | Command::ChooseEffectOption { .. }
                            | Command::FinishAction { .. }
                            | Command::ChooseFarm { .. }
                            | Command::Advance
                    )
                })
                .expect("finish the placed action");
            apply(game, command);
        }
        panic!("bounded action completion");
    }
    fn drive_to(game: &mut Game, reached: fn(&Game) -> bool) {
        for _ in 0..4000 {
            if reached(game) {
                return;
            }
            let actions = game.legal_actions();
            let command = if game.state.phase == Phase::Work
                && game.state.pending.is_none()
                && game.state.lifecycle.is_empty()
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
                    "vegetable",
                    "stone_1",
                    "stone_2",
                    "plow_field",
                ]
                .iter()
                .find_map(|space| {
                    actions.iter().find(|command| {
                    matches!(command, Command::Place { space: chosen, .. } if chosen == space)
                })
                })
                .cloned()
                .expect("enough filler spaces for five actual people")
            } else {
                actions
                    .iter()
                    .find(|command| {
                        matches!(
                            command,
                            Command::ChooseImmediateCardEffect { .. }
                                | Command::ChooseEffect { .. }
                                | Command::ChooseEffectOption { .. }
                                | Command::FinishAction { .. }
                                | Command::ChooseTravelingPlayers { .. }
                                | Command::ChooseFarm { .. }
                        )
                    })
                    .or_else(|| {
                        actions
                            .iter()
                            .filter(|command| matches!(command, Command::Feed { .. }))
                            .max_by_key(|command| match command {
                                Command::Feed { food, .. } => *food,
                                _ => 0,
                            })
                    })
                    .or_else(|| {
                        actions
                            .iter()
                            .find(|command| matches!(command, Command::Advance))
                    })
                    .cloned()
                    .expect("ordinary recorded lifecycle decision")
            };
            apply(game, command);
        }
        panic!("bounded natural Church Warden route did not reach its checkpoint");
    }
    let seed = (0..5000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::ChurchWarden)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::ChurchWarden);
    for _ in 0..80 {
        drive_to(&mut game, |game| {
            game.state.phase == Phase::Work
                && game.state.current_player == Some(0)
                && game.state.pending.is_none()
                && game.state.lifecycle.is_empty()
        });
        if game.state.round == 14 {
            break;
        }
        let actions = game.legal_actions();
        let growth = ["p5_occupation_or_family_growth", "family_growth_then_minor", "family_growth_without_room"]
            .into_iter().find(|space| game.can_grow_family(0, space)
                && actions.iter().any(|command| matches!(command, Command::Place { space: chosen, .. } if chosen == space)));
        let stock = &game.state.players[0].inventory;
        if let Some(space) = growth {
            place(&mut game, space);
            let choose = Command::ChooseFamilyGrowth { player: 0 };
            if game.legal_actions().contains(&choose) {
                apply(&mut game, choose);
            }
            settle_action(&mut game);
        } else if game.state.players[0].farm.room_count() < 5
            && stock.get(&Good::Wood).copied().unwrap_or(0) >= 5
            && stock.get(&Good::Reed).copied().unwrap_or(0) >= 2
            && actions.iter().any(|command| matches!(command, Command::Place { space, .. } if space == "build_rooms_or_stables"))
        {
            place(&mut game, "build_rooms_or_stables");
            let build = game.legal_actions().into_iter().find(|command| {
                matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. }
                    if rooms.len() == 1 && stables.is_empty())
            }).expect("affordable one-room build");
            apply(&mut game, build);
            settle_action(&mut game);
        } else {
            let preferred = if stock.get(&Good::Reed).copied().unwrap_or(0) < 2 {
                ["reed_bank", "p5_reed_stone_wood", "forest", "fishing", "day_laborer"]
            } else {
                ["forest", "p5_reed_stone_wood", "fishing", "day_laborer", "reed_bank"]
            };
            let space = preferred.into_iter().find(|space| actions.iter().any(|command| {
                matches!(command, Command::Place { space: chosen, .. } if chosen == space)
            })).or_else(|| ["p5_wood_4", "p5_clay_3", "clay_pit", "grain_seeds", "starting_player", "vegetable", "stone_1", "stone_2", "plow_field"].into_iter().find(|space| actions.iter().any(|command| matches!(command, Command::Place { space: chosen, .. } if chosen == space)))).expect("an ordinary resource action");
            place(&mut game, space);
            settle_action(&mut game);
        }
    }
    assert_eq!(game.state.round, 14);
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert!(game.state.players[0].newborns.is_empty());
    drive_to(&mut game, |game| {
        game.state.round == 14
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.players[0]
                .workers
                .iter()
                .filter(|space| space.is_none())
                .count()
                == 1
    });
    assert_eq!(game.calculate_outcome().scores[0].cards, 0);
    let before = game.clone();
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    let placement = Command::Place {
        player: 0,
        worker,
        space: "forest".into(),
    };
    game.apply("church-final-person", placement.clone())
        .unwrap();
    settle_action(&mut game);
    drive_to(&mut game, |game| {
        game.state.phase == Phase::WorkPhaseComplete
    });
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert_eq!(
        game.calculate_outcome().scores[0].cards,
        0,
        "five placements await their work End"
    );
    let placed = game.clone();
    game.apply("church-final-person", placement.clone())
        .unwrap();
    assert_eq!(game, placed);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    game.apply("church-final-person-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before.state);
    game.validate().unwrap();
    game.apply("church-final-person-redo", placement).unwrap();
    settle_action(&mut game);
    drive_to(&mut game, |game| {
        game.calculate_outcome().scores[0].cards == 3
    });
    drive_to(&mut restored, |game| {
        game.calculate_outcome().scores[0].cards == 3
    });
    assert_eq!(game.state.work_phase_facts.players[0].spaces.len(), 5);
    assert_eq!(game.calculate_outcome(), restored.calculate_outcome());
    drive_to(&mut game, |game| {
        game.state.players[0].workers.iter().all(Option::is_none)
    });
    assert_eq!(
        game.calculate_outcome().scores[0].cards,
        3,
        "return home retains worked-person evidence"
    );
    let mut returned: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    returned.validate().unwrap();
    drive_to(&mut game, |game| game.state.phase == Phase::GameComplete);
    drive_to(&mut returned, |game| {
        game.state.phase == Phase::GameComplete
    });
    assert_eq!(game, returned);
    assert_eq!(game.state.outcome.as_ref().unwrap().scores[0].cards, 3);
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.spaces, game.state.spaces);
    assert_eq!(replay.game().calculate_outcome(), game.calculate_outcome());
    assert_eq!(replay.record(), record);
    game.validate().unwrap();
}

fn manure_natural_i_deal_with_two_animals() -> Game {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Manure)
        })
        .expect("classic I deal contains Manure");
    manure_natural_i_deal_with_two_animals_from_seed(seed)
}

fn manure_natural_i_deal_with_two_animals_from_seed(seed: u64) -> Game {
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::SheepAndFood,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "build_rooms_or_stables");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Build {
                rooms: vec![],
                stables: vec![CellId::new(4, 2).unwrap()],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::SheepAndFood,
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    until_turn(&mut game, 3, 0);
    game
}

#[test]
fn i_manure_real_i_hand_prerequisite_play_and_empty_extra_harvest_record() {
    let mut game = manure_natural_i_deal_with_two_animals();
    let before = game.state.clone();
    play(&mut game, "starting_player", CardId::Manure);
    let completed = game.clone();
    game.apply("manure-normal-play-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    game = completed;
    for step in 0..400 {
        if game.timing_observation().is_some_and(|t| {
            t.operation.target == "round"
                && t.boundary == Boundary::End
                && t.choices.iter().any(|c| c.source_card == CardId::Manure)
        }) {
            break;
        }
        let actions = game.legal_actions();
        let command = actions.iter().find(|c| matches!(c,
            Command::FinishTiming { .. } | Command::FinishAction { .. } | Command::ChooseTravelingPlayers { .. }))
            .or_else(|| actions.iter().find(|c| matches!(c, Command::Advance)))
            .or_else(|| actions.iter().find(|c| matches!(c, Command::Place { space, .. }
                if ["p5_wood_4", "p5_clay_3", "reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "forest", "p5_build_room_or_traveling_players", "starting_player"].contains(&space.as_str()))))
            .cloned().unwrap_or_else(|| panic!("unexpected manure prefix: {actions:?}"));
        game.apply(&format!("manure-prefix-{step}"), command)
            .unwrap();
    }
    assert_eq!(game.state.round, 3);
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Manure)
        .unwrap();
    let command = Command::ChooseEffect {
        player: timing.player,
        key: choice.key,
    };
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut undo_game = game.clone();
    let extra_checkpoint = undo_game.state.clone();
    undo_game
        .apply("manure-natural-undo-choice", command.clone())
        .unwrap();
    undo_game
        .apply("manure-natural-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(undo_game.state, extra_checkpoint);
    undo_game.validate().unwrap();
    let transition = game.apply("manure-normal-extra", command.clone()).unwrap();
    assert_eq!(
        restored
            .apply("manure-normal-extra", command.clone())
            .unwrap(),
        transition
    );
    assert_eq!(
        game.apply("manure-normal-extra", command).unwrap(),
        transition
    );
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.round == 3
                && event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::End)
                && event.actor == Some(0))
    );
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn i_manure_natural_nonempty_receipt_save_retry_undo_and_public_replay() {
    let mut game = manure_natural_i_deal_with_two_animals();
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "plow_field");
    let cell = CellId::try_from(2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    play(&mut game, "starting_player", CardId::Manure);
    until_hand_state(&mut game, |game| {
        game.state.round == 5
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Manure)
            })
    });
    assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 2);
    let before = game.clone();
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Manure)
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    assert!(
        game.apply(
            "manure-wrong-actor",
            Command::ChooseEffect { player: 1, key }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    game.apply("manure-natural-crops", command.clone()).unwrap();
    until_hand_state(&mut game, |game| {
        game.state.players[0].farm.crops().get(&Good::Grain) == Some(&1)
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        grain
    );
    let partial = game.clone();
    game.apply("manure-natural-crops", command.clone()).unwrap();
    assert_eq!(game, partial);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut tampered = serde_json::to_value(&game).unwrap();
    *tampered
        .pointer_mut("/state/round_context/harvest_holding/0/grain")
        .expect("real outstanding harvest grain") = 9.into();
    let forged: Game = serde_json::from_value(tampered).unwrap();
    assert!(forged.validate().is_err());
    game.apply("manure-natural-crops-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before.state);
    game.validate().unwrap();
    let undone = game.clone();
    game.apply("manure-natural-crops", command.clone()).unwrap();
    assert_eq!(game, undone, "retry of undone ID cannot harvest again");
    game.apply("manure-natural-crops-redo", command).unwrap();
    until_hand_state(&mut game, |game| {
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0)
            == game.state.players[0]
                .farm
                .crops()
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0)
                + 1
    });
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Grain),
        Some(&(grain + 1))
    );
    assert_eq!(game.state.players[0].farm.crops()[&Good::Grain], 1);
    for player in 1..PLAYER_COUNT {
        assert_eq!(
            game.state.players[player].inventory,
            before.state.players[player].inventory
        );
        assert_eq!(
            game.state.players[player].farm,
            before.state.players[player].farm
        );
    }
    assert_eq!(game.state.players, restored.state.players);
    assert_eq!(game.calculate_outcome(), restored.calculate_outcome());
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| event.round == 5
                && matches!(
                    event.operation.target.as_str(),
                    "harvest" | "harvest-feeding" | "harvest-breeding"
                ))
    );
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.spaces, game.state.spaces);
    assert_eq!(replay.game().calculate_outcome(), game.calculate_outcome());
    assert_eq!(replay.record(), record);
    game.validate().unwrap();
}

#[test]
fn i_animal_feed_real_i_hand_cultivation_save_retry_undo_and_record() {
    let seed = (0..1000)
        .find(|&seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::AnimalFeed)
                && game.round_order[0] == "sow_and_bake"
        })
        .expect("bounded I deal contains feed and early sowing");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    let fields: Vec<_> = [14, 13, 12, 11]
        .into_iter()
        .map(|n| CellId::try_from(n).unwrap())
        .collect();
    for (round, &cell) in (1..=4).zip(&fields) {
        until_turn(&mut game, round, 0);
        place(&mut game, "plow_field");
        apply(
            &mut game,
            Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                decline_hedge_keeper: false,
                wood_carver: None,
                player: 0,
                room_costs: vec![],
                renovation_cost: None,
                plan: FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: vec![cell],
                },
            },
        );
        finish(&mut game);
        until_turn(&mut game, round, 0);
        place(&mut game, "grain_seeds");
        finish(&mut game);
    }
    until_turn(&mut game, 5, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            room_costs: vec![],
            renovation_cost: None,
            plan: FarmPlan::Sow {
                plantings: fields
                    .into_iter()
                    .map(|cell| Planting {
                        site: cell.into(),
                        crop: Crop::Grain,
                    })
                    .collect(),
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    assert_eq!(game.card_farm_facts(0).planted_fields, 4);
    let before = game.state.clone();
    place(&mut game, "starting_player");
    let command = game
        .card_choices_for_card_at(0, "starting_player", CardId::AnimalFeed)
        .into_iter()
        .next()
        .unwrap();
    let result = game.apply("i-feed-normal-play", command.clone()).unwrap();
    assert_eq!(game.apply("i-feed-normal-play", command).unwrap(), result);
    finish(&mut game);
    let completed = game.clone();
    let saved = serde_json::to_string(&game).unwrap();
    let restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    game.apply("i-feed-normal-play-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    game = completed;
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);

    // Continue the accepted normal I deal through the real final-round harvest.
    // The livestock is acquired through a public action, with no state injection.
    for round in 6..=14 {
        until_turn(&mut game, round, 0);
    }
    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::SheepAndFood,
        },
    );
    finish(&mut game);
    until_hand_state(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.operation.target == "final-scoring"
                && t.boundary == Boundary::Before
                && t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::AnimalFeed)
        })
    });
    assert_eq!(game.state.round, 14);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert!(
        !game
            .state
            .round_context
            .terminal_animal_receipts
            .contains_key(&0)
    );
    let phase_before = game.clone();
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::AnimalFeed)
        .unwrap()
        .key;
    let choose = Command::ChooseEffect { player: 0, key };
    assert_eq!(
        game.record_decision(&choose)
            .unwrap()
            .unwrap()
            .resolve(&game)
            .unwrap(),
        choose
    );
    assert!(
        game.apply(
            "feed-terminal-wrong-owner",
            Command::ChooseEffect { player: 1, key }
        )
        .is_err()
    );
    assert_eq!(game, phase_before);
    let result = game.apply("feed-terminal-receive", choose.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("feed-terminal-receive", choose.clone()).unwrap(),
        result
    );
    assert_eq!(game, once);
    automatic(&mut game);
    assert!(game.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    assert_eq!(
        game.state.round_context.terminal_animal_receipts[&0],
        goods(&[(Good::Sheep, 1)])
    );
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    let mut tampered = restored.clone();
    tampered
        .state
        .round_context
        .terminal_animal_receipts
        .get_mut(&0)
        .unwrap()
        .insert(Good::Sheep, 2);
    assert!(tampered.validate().is_err());
    tampered = restored.clone();
    tampered
        .state
        .round_context
        .terminal_animal_receipts
        .remove(&0);
    assert!(tampered.validate().is_err());
    game.apply("feed-terminal-receipt-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, phase_before.state);
    game.validate().unwrap();
    assert_eq!(game.record(), phase_before.record());
    game.apply("feed-terminal-receive-again", choose).unwrap();
    automatic(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for saved in [&mut game, &mut restored] {
        let housing = saved.housing_observation().unwrap().recommended;
        apply(
            saved,
            Command::ChooseHousing {
                player: 0,
                plan: housing,
            },
        );
        until_hand_state(saved, |g| g.phase() == Phase::GameComplete);
    }
    assert_eq!(restored, game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert!(game.state.round_context.terminal_animal_receipts[&0].is_empty());
    assert!(!game.animal_feed_due(0));
    assert_eq!(game.outcome(), restored.outcome());
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    // Public records omit the undone branch and allocate runtime receipt IDs
    // afresh. Compare every state field and the trace's full structure, goods,
    // actors and source relationships while renumbering only opaque IDs.
    fn canonical_trace(
        value: &mut serde_json::Value,
        ids: &mut std::collections::BTreeMap<u64, u64>,
    ) {
        match value {
            serde_json::Value::Object(fields) => {
                for (key, value) in fields {
                    if (key.ends_with("_event_id")
                        || matches!(key.as_str(), "event_id" | "instance_id" | "bundle_id"))
                        && let Some(id) = value.as_u64()
                    {
                        let next = ids.len() as u64;
                        *value = (*ids.entry(id).or_insert(next)).into();
                    } else {
                        canonical_trace(value, ids);
                    }
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    canonical_trace(item, ids);
                }
            }
            _ => {}
        }
    }
    let mut live = serde_json::to_value(&game.state).unwrap();
    let mut replayed = serde_json::to_value(&replay.game().state).unwrap();
    canonical_trace(
        &mut live["lifecycle_trace"],
        &mut std::collections::BTreeMap::new(),
    );
    canonical_trace(
        &mut replayed["lifecycle_trace"],
        &mut std::collections::BTreeMap::new(),
    );
    let different: Vec<_> = live
        .as_object()
        .unwrap()
        .keys()
        .filter(|key| live[*key] != replayed[*key])
        .collect();
    assert!(
        different.is_empty(),
        "public terminal replay differs in {different:?}"
    );
    assert_eq!(replay.record(), record);
}

#[test]
fn i_businessman_normal_i_hand_save_retry_undo_and_public_record() {
    let cheap = [
        CardId::WoodenPath,
        CardId::FishTrap,
        CardId::Punner,
        CardId::Rake,
    ];
    let (seed, minors) = (0..10_000)
        .find_map(|seed| {
            let hand = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .clone();
            let minors: Vec<_> = cheap
                .iter()
                .copied()
                .filter(|card| hand.contains(card))
                .take(2)
                .collect();
            (hand.contains(&CardId::Businessman) && minors.len() == 2).then_some((seed, minors))
        })
        .expect("normal I hand contains Businessman and two affordable minors");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::Businessman);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: minors[0],
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Businessman)
        .unwrap();
    let trigger = timing.operation.event_id;
    let activation = choice.source_activation_event_id.unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let accepted = game
        .apply("businessman-additional-opportunity", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("businessman-additional-opportunity", command)
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    automatic(&mut game);
    let granted_action = game.state.pending.as_ref().unwrap().action_operation();
    assert_eq!(granted_action.parent_event_id, Some(trigger));
    assert_ne!(granted_action.event_id, trigger);
    assert!(
        game.observe(1)
            .unwrap()
            .legal_actions
            .iter()
            .all(|choice| !matches!(choice, Command::ChooseCard { .. }))
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let choice = Command::ChooseCard {
        player: 0,
        card: minors[1],
        cost: CostChoice::Resources,
    };
    for current in [&mut game, &mut restored] {
        let accepted = current
            .apply("businessman-additional-card", choice.clone())
            .unwrap();
        let once = current.clone();
        assert_eq!(
            current
                .apply("businessman-additional-card", choice.clone())
                .unwrap(),
            accepted
        );
        assert_eq!(*current, once);
        finish(current);
        current.validate().unwrap();
        assert!(current.state.trace.iter().any(|event| {
            event
                .card
                .as_ref()
                .is_some_and(|fact| fact.card == minors[1])
                && event.operation.as_ref().is_some_and(|operation| {
                    operation.parent_event_id == Some(granted_action.event_id)
                })
        }));
        assert_eq!(
            current
                .state
                .card_table
                .activation(CardId::Businessman)
                .unwrap()
                .event_id,
            activation
        );
    }
    assert_eq!(game, restored);
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn i_businessman_merchant_natural_repeated_sequence_save_undo_and_public_replay() {
    fn choose_effect(game: &mut Game, source: CardId, id: &str) {
        automatic(game);
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == source)
            .unwrap()
            .key;
        game.apply(id, Command::ChooseEffect { player: 0, key })
            .unwrap();
        automatic(game);
    }
    fn sequence_mut(
        action: &mut cards::GrantedAction,
    ) -> (&mut Vec<cards::ImprovementOpportunity>, &mut usize) {
        match action {
            cards::GrantedAction::AdditionalImprovementSequence {
                opportunities,
                index,
            } => (opportunities, index),
            cards::GrantedAction::AfterPayingSupply { action, .. }
            | cards::GrantedAction::AfterPayingTriggerActor { action, .. } => sequence_mut(action),
            _ => panic!("expected a repeated improvement sequence"),
        }
    }
    fn assert_saved_sequence(game: &Game, expected_index: usize) {
        let mut saved: Game = serde_json::from_str(&serde_json::to_string(game).unwrap()).unwrap();
        saved.validate().unwrap();
        assert_eq!(&saved, game);
        let pending = saved.state.pending.as_mut().unwrap();
        let (opportunities, index) = sequence_mut(pending.granted_action.as_mut().unwrap());
        assert_eq!(*index, expected_index);
        assert_eq!(
            opportunities,
            &vec![
                cards::ImprovementOpportunity::Minor,
                cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 0 },
            ]
        );
        *index = 1 - expected_index;
        assert!(saved.validate().is_err());
        let mut tampered = game.clone();
        let (opportunities, _) = sequence_mut(
            tampered
                .state
                .pending
                .as_mut()
                .unwrap()
                .granted_action
                .as_mut()
                .unwrap(),
        );
        opportunities.clear();
        assert!(tampered.validate().is_err());
        let record = game.record();
        let replay = record.replay().unwrap();
        replay.validate().unwrap();
        assert_eq!(&replay.game().state, &game.state);
        assert_eq!(replay.record(), record);
    }
    // Ordinary mixed E/I deal: Merchant is E179 and Businessman is I228.
    // The fixed seed is checked against the real dealer, without a custom pool.
    let seed = 7324;
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::I]).unwrap();
    for card in [
        CardId::Businessman,
        CardId::Merchant,
        CardId::WoodenPath,
        CardId::Punner,
    ] {
        assert!(game.state.card_table.hand(0).unwrap().contains(&card));
    }
    play(&mut game, "occupation", CardId::Businessman);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::Merchant);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    let before_record = game.record();
    let stock = game.state.players[0].inventory.clone();
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::WoodenPath,
            cost: CostChoice::Resources,
        },
    );
    choose_effect(&mut game, CardId::Businessman, "businessman-original-extra");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Fireplace2,
            cost: CostChoice::Resources,
        },
    );
    choose_effect(&mut game, CardId::Merchant, "businessman-merchant-repeat");
    assert_saved_sequence(&game, 0);
    let once = game.clone();
    assert!(
        game.apply(
            "businessman-first-repeat-cannot-be-major",
            Command::ChooseCard {
                player: 0,
                card: CardId::CookingHearth4,
                cost: CostChoice::ReturnImprovement {
                    card: CardId::Fireplace2,
                },
            },
        )
        .is_err()
    );
    assert_eq!(game, once);
    assert!(
        game.apply(
            "businessman-wrong-player",
            Command::ChooseCard {
                player: 1,
                card: CardId::Punner,
                cost: CostChoice::Resources,
            },
        )
        .is_err()
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        let command = Command::ChooseCard {
            player: 0,
            card: CardId::Punner,
            cost: CostChoice::Resources,
        };
        let accepted = current
            .apply("businessman-repeated-minor", command.clone())
            .unwrap();
        let once = current.clone();
        assert_eq!(
            current
                .apply("businessman-repeated-minor", command)
                .unwrap(),
            accepted
        );
        assert_eq!(*current, once);
        automatic(current);
        assert_saved_sequence(current, 1);
        apply(
            current,
            Command::ChooseCard {
                player: 0,
                card: CardId::CookingHearth4,
                cost: CostChoice::ReturnImprovement {
                    card: CardId::Fireplace2,
                },
            },
        );
        finish(current);
        current.validate().unwrap();
    }
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or_default(),
        stock[&Good::Food] - 1
    );
    assert_eq!(
        game.state.players[0].inventory[&Good::Wood],
        stock[&Good::Wood] - 2
    );
    assert_eq!(
        game.state.players[0].inventory[&Good::Clay],
        stock[&Good::Clay] - 2
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::CookingHearth4)
    );
    assert!((0..PLAYER_COUNT).all(|player| {
        !game
            .state
            .card_table
            .owned(player)
            .unwrap()
            .contains(&CardId::Fireplace2)
    }));
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    game.validate().unwrap();
    assert_eq!(game.state, before);
    assert_eq!(game.record(), before_record);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn e_action_ploughs_have_classic_printed_costs_and_limits() {
    for (numeric, wood, occupations, uses) in [(101061, 4, 3, 2), (101062, 3, 2, 1)] {
        let id = CardId::try_from(numeric).unwrap();
        let definition = cards::card(id).expect("complete classic plough definition");
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: [(Good::Wood, wood)].into()
            }
        );
        assert_eq!(
            definition.prerequisite,
            cards::Prerequisite::Occupations {
                minimum: occupations
            }
        );
        assert_eq!(definition.printed_points, 0);
        let value = serde_json::to_value(&definition).unwrap();
        assert!(
            value["modifiers"].as_array().unwrap().iter().any(|m| {
                m["plow_upgrade"]["rule"]["maximum_fields"] == 3
                    && m["plow_upgrade"]["rule"]["maximum_uses"] == uses
            }),
            "typed plough modifier: {value}"
        );
    }
}

#[test]
fn e_action_ploughs_real_hand_save_retry_undo_and_public_record() {
    let seed = (0..30_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::E], None)
                .unwrap()
                .hands;
            [
                CardId::TurnwrestPlow,
                CardId::Woodcutter,
                CardId::Greengrocer,
            ]
            .iter()
            .all(|card| hands[0].contains(card))
        })
        .expect("a classic E deal contains the plough and its two occupations");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
    play(&mut game, "occupation", CardId::Woodcutter);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::Greengrocer);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::TurnwrestPlow);
    until_turn(&mut game, 3, 0);
    let before = game.clone();
    place(&mut game, "plow_field");
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        player: 0,
        room_costs: vec![],
        plan: FarmPlan::Plow {
            source: PlowSource::Card {
                card: CardId::TurnwrestPlow,
            },
            cells: vec![
                CellId::try_from(2).unwrap(),
                CellId::try_from(3).unwrap(),
                CellId::try_from(4).unwrap(),
            ],
        },
    };
    assert!(game.legal_actions().contains(&command));
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("bot-selected-plough", command.clone())
        .unwrap();
    finish(&mut bot_game);
    let bot_completed = bot_game.clone();
    bot_game
        .apply_bot("bot-selected-plough", command.clone())
        .unwrap();
    assert_eq!(bot_game, bot_completed);
    assert!(
        bot_game
            .apply_bot("bot-plough-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        bot_game
            .apply("human-undo-bot-plough", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_completed);
    let bot_saved = serde_json::to_string(&bot_game).unwrap();
    let bot_restored: Game = serde_json::from_str(&bot_saved).unwrap();
    bot_restored.validate().unwrap();
    assert_eq!(bot_restored, bot_game);
    let bot_record = bot_game.record();
    assert!(
        bot_record
            .commands
            .iter()
            .any(|entry| entry.source == CommandSource::Bot
                && matches!(
                    entry.command,
                    RecordDecision::ChooseFarm {
                        plan: FarmPlan::Plow {
                            source: PlowSource::Card {
                                card: CardId::TurnwrestPlow
                            },
                            ..
                        },
                        ..
                    }
                ))
    );
    let bot_replay = bot_record.replay().unwrap();
    bot_replay.validate().unwrap();
    assert_eq!(bot_replay.game().state, bot_game.state);
    assert_eq!(bot_replay.record(), bot_record);
    game.apply("real-plough", command.clone()).unwrap();
    let prepared = game.clone();
    game.apply("real-plough", command.clone()).unwrap();
    assert_eq!(game, prepared);
    let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    game.validate().unwrap();
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.fields().len(), 3);
    let activation = game
        .state
        .card_table
        .activation(CardId::TurnwrestPlow)
        .unwrap()
        .event_id;
    assert_eq!(
        game.state
            .plow_uses
            .get(&activation)
            .and_then(|uses| uses.get(&0)),
        Some(&1)
    );
    assert!(game.upgraded_plow_plans(0, "plow_field").is_empty());
    assert_eq!(bot_game.state, game.state);
    let snapshot = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&snapshot).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let public = serde_json::to_string(&record).unwrap();
    assert!(public.contains("101062"));
    assert!(!public.contains("activation_event_id"));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "public record reproduces all rule state including plough usage"
    );
    restored
        .apply("undo-real-plough", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before.state);
    place(&mut restored, "plow_field");
    apply(&mut restored, command);
    finish(&mut restored);
    assert_eq!(
        restored
            .state
            .plow_uses
            .get(&activation)
            .and_then(|uses| uses.get(&0)),
        Some(&1)
    );
}

#[test]
fn legacy_physical_sow_public_record_replays_at_the_same_decision() {
    let mut game = (0..1000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| game.round_order[0] == "sow_and_bake")
        .unwrap();
    place(&mut game, "plow_field");
    let cell = CellId::new(4, 2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            },
            room_costs: vec![],
        },
    );
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            },
            room_costs: vec![],
        },
    );
    finish(&mut game);
    game.validate().unwrap();
    let canonical = game.record();
    let mut legacy = serde_json::to_value(&canonical).unwrap();
    let mut replaced = 0;
    let mut removed_plow_sources = 0;
    for entry in legacy["commands"].as_array_mut().unwrap() {
        if entry["command"]["type"] != "choose_farm" {
            continue;
        }
        let plan = &mut entry["command"]["plan"];
        if plan["type"] == "plow" && plan["source"]["kind"] == "ordinary" {
            assert_eq!(plan["cells"].as_array().unwrap().len(), 1);
            assert_eq!(
                plan.as_object_mut().unwrap().remove("source").unwrap(),
                serde_json::json!({"kind":"ordinary"})
            );
            removed_plow_sources += 1;
        }
        if plan["type"] != "sow" {
            continue;
        }
        if let Some(plantings) = plan["plantings"].as_array_mut() {
            for planting in plantings {
                let object = planting.as_object_mut().unwrap();
                let site = object.remove("site").unwrap();
                assert_eq!(site["kind"], "farm_cell");
                object.insert("cell".into(), site["cell"].clone());
                replaced += 1;
            }
        }
    }
    assert_eq!(replaced, 1);
    assert!(removed_plow_sources > 0);
    let legacy: GameRecord =
        serde_json::from_value(legacy).expect("old public plow and sow record loads");
    assert_eq!(legacy, canonical);
    let replay = legacy.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), canonical);
}

#[test]
fn e_card_crop_fields_are_executable_with_classic_prerequisites() {
    // A missing executable definition leaves these real dealt cards unplayable.
    for (id, occupations, points) in [("101018", 2, 1), ("101047", 3, 1), ("101032", 0, 0)] {
        let card: CardId = id.parse().unwrap();
        let definition = cards::card(card).expect("classic crop card has a full executable rule");
        assert_eq!(definition.printed_points, points);
        assert_eq!(
            definition.prerequisite,
            if occupations == 0 {
                cards::Prerequisite::None
            } else {
                cards::Prerequisite::Occupations {
                    minimum: occupations,
                }
            }
        );
    }
}

fn card_crop_real_lettuce_harvest_fixture() -> Game {
    let mut game = Game::with_decks(61, 0, vec![Deck::E]).unwrap();
    for card in [
        CardId::LettucePatch,
        CardId::PotatoDibber,
        CardId::MadonnaStatue,
        CardId::SeasonalWorker,
        CardId::Greengrocer,
        CardId::Undergardener,
    ] {
        assert!(game.trusted_private_hand(0).unwrap().contains(&card));
    }
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::SeasonalWorker);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::Greengrocer);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::PotatoDibber);
    until_turn(&mut game, 3, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    play(&mut game, "occupation", CardId::Undergardener);
    until_turn(&mut game, 4, 0);
    play(&mut game, "starting_player", CardId::LettucePatch);
    until_turn(&mut game, 4, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: SowSite::Card {
                        card: CardId::LettucePatch,
                        slot: 0,
                    },
                    crop: Crop::Vegetable,
                }],
            },
            room_costs: vec![],
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 3);
    crate::e_crop_tests::drive(&mut game, |g| g.harvest_observation().is_some());
    game
}

#[test]
fn e_card_crop_fields_real_hand_save_retry_undo_and_public_record_replay() {
    let mut game = card_crop_real_lettuce_harvest_fixture();
    let receipt = game.harvest_observation().unwrap().receipt;
    let before = game.state.clone();
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let vegetables = game.state.players[0]
        .inventory
        .get(&Good::Vegetable)
        .copied()
        .unwrap_or(0);
    let command = Command::ChooseHarvest {
        player: 0,
        receipt,
        choice: HarvestUse::ConvertToFood4,
    };
    let transition = game.apply("real-harvest", command.clone()).unwrap();
    let chosen = game.clone();
    assert_eq!(game.apply("real-harvest", command).unwrap(), transition);
    assert_eq!(game, chosen);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let received = |g: &Game| g.state.players[0].inventory.get(&Good::Food) == Some(&(food + 4));
    crate::e_crop_tests::drive(&mut game, received);
    crate::e_crop_tests::drive(&mut restored, received);
    assert_eq!(game.state, restored.state);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Vegetable)
            .copied()
            .unwrap_or(0),
        vegetables
    );
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 2);
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game.state, restored.state);
    game.validate().unwrap();
    let replayed = game.record().replay().unwrap();
    replayed.validate().unwrap();
    assert!(
        replayed.game().state == game.state,
        "public replay stops at the same decision boundary"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    game.validate().unwrap();
    apply(
        &mut game,
        Command::ChooseHarvest {
            player: 0,
            receipt,
            choice: HarvestUse::KeepVegetable,
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Vegetable) == Some(&(vegetables + 1))
    });
    automatic(&mut game);
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "keep-vegetable replay matches the decision boundary"
    );
}

#[test]
fn e_card_crop_fields_real_madonna_return_preserves_receipts_history_and_undo() {
    let mut game = card_crop_real_lettuce_harvest_fixture();
    let vegetables = game.state.players[0]
        .inventory
        .get(&Good::Vegetable)
        .copied()
        .unwrap_or(0);
    let receipt = game.harvest_observation().unwrap().receipt;
    apply(
        &mut game,
        Command::ChooseHarvest {
            player: 0,
            receipt,
            choice: HarvestUse::KeepVegetable,
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Vegetable) == Some(&(vegetables + 1))
    });
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.round == 8
            && g.state.phase == Phase::Work
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 2);
    let before = game.state.clone();
    let record_before = game.record();
    let old_sources = game.harvest_sources(0);
    assert_eq!(old_sources.len(), 1);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Vegetable),
        Some(&(vegetables + 1))
    );
    place(&mut game, "starting_player");
    let choice = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![CardId::PotatoDibber, CardId::LettucePatch],
        },
    };
    assert!(game.legal_actions().contains(&choice));
    let transition = game.apply("crop-madonna-return", choice.clone()).unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored, game);
    let completed = game.clone();
    assert_eq!(
        game.apply("crop-madonna-return", choice).unwrap(),
        transition
    );
    assert_eq!(
        game, completed,
        "retry cannot repeat the return or alter receipts"
    );
    assert_eq!(game.state.players[0].card_crops.vegetable_count(), 0);
    assert_eq!(game.state.players[0].inventory, before.players[0].inventory);
    assert_eq!(game.state.players[0].farm, before.players[0].farm);
    assert!(
        game.state
            .card_table
            .activation(CardId::LettucePatch)
            .is_none()
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::PotatoDibber)
            .is_none()
    );
    assert!(game.harvest_sources(0).is_empty());
    assert!(
        old_sources
            .into_iter()
            .all(|source| game.validate_crop_source(0, source).is_err())
    );
    assert!(
        game.state
            .lifecycle_trace
            .starts_with(&before.lifecycle_trace)
    );
    assert!(game.state.trace.starts_with(&before.trace));
    assert_eq!(
        serde_json::to_value(&game.state.players[0].card_crops).unwrap()["next_stack_id"],
        serde_json::to_value(&before.players[0].card_crops).unwrap()["next_stack_id"]
    );
    game.validate().unwrap();
    let replayed = game.record().replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(
        replayed
            .game()
            .record()
            .commands
            .iter()
            .map(|entry| &entry.command)
            .collect::<Vec<_>>(),
        game.record()
            .commands
            .iter()
            .map(|entry| &entry.command)
            .collect::<Vec<_>>()
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record().commands, record_before.commands);
    restored.validate().unwrap();
}

#[test]
fn madonna_statue_real_hand_save_undo_and_public_record_replay() {
    let mut game = Game::new(666, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::MadonnaStatue)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::FishingRod)
    );
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_reed_stone_wood");
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::FishingRod);
    for round in 2..=3 {
        until_turn(&mut game, round, 0);
        place(&mut game, "p5_reed_stone_wood");
        if round == 2 {
            until_turn(&mut game, round, 0);
            place(&mut game, "day_laborer");
        }
    }
    let well_round = if game
        .state
        .spaces
        .iter()
        .any(|space| space.id == "major_or_minor")
    {
        3
    } else {
        4
    };
    until_turn(&mut game, well_round, 0);
    play(&mut game, "major_or_minor", CardId::Well);
    until_turn(&mut game, well_round + 1, 0);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "starting_player");
    let choice = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![CardId::Well, CardId::FishingRod],
        },
    };
    assert!(game.legal_actions().contains(&choice));
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("madonna-bot-choice", choice.clone())
        .unwrap();
    finish(&mut bot_game);
    bot_game.validate().unwrap();
    let bot_completed = bot_game.clone();
    bot_game
        .apply_bot("madonna-bot-choice", choice.clone())
        .unwrap();
    assert_eq!(
        bot_game, bot_completed,
        "resending must not repeat the returns"
    );
    assert!(
        bot_game
            .apply_bot("madonna-bot-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        bot_game
            .apply("madonna-human-undo-bot", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_completed);
    let bot_saved = serde_json::to_string(&bot_game).unwrap();
    let bot_restored: Game = serde_json::from_str(&bot_saved).unwrap();
    bot_restored.validate().unwrap();
    assert_eq!(bot_restored, bot_game);
    assert_eq!(
        bot_game.record().replay().unwrap().game().state,
        bot_game.state
    );
    apply(&mut game, choice.clone());
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored.state, game.state);
    game.validate().unwrap();
    assert!(game.state.card_table.major_supply().contains(&CardId::Well));
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FishingRod)
    );
    assert!(
        game.state
            .card_table
            .reservations()
            .filter(|r| r.source == CardId::Well && r.round > game.state.round)
            .all(|r| r.status == crate::card_table::ReservationStatus::Cancelled)
    );
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(&entry.command, RecordDecision::ChooseCard { card, cost, .. } if *card == CardId::MadonnaStatue && serde_json::to_value(cost).unwrap() == match &choice { Command::ChooseCard { cost, .. } => serde_json::to_value(cost).unwrap(), _ => unreachable!() })));
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().commands, record_before.commands);
    game.validate().unwrap();
}

#[test]
fn real_animal_dealer_choice_replays_semantically_and_undo_removes_the_branch() {
    let mut game = Game::new(970, 0).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::AnimalDealer)
    );
    play(&mut game, "occupation", CardId::AnimalDealer);
    let sheep_round = u8::try_from(
        game.round_order
            .iter()
            .position(|space| space == "sheep")
            .unwrap()
            + 1,
    )
    .unwrap();
    until_turn(&mut game, sheep_round, 0);
    let before = game.state.clone();
    let record_len = game.record().commands.len();

    place(&mut game, "sheep");
    finish(&mut game);
    let record = game.record();
    assert!(record.commands.iter().any(|entry| {
        matches!(
            entry.command,
            RecordDecision::ChooseEffect {
                player: 0,
                effect: EffectReference::Ability {
                    source_card: CardId::AnimalDealer,
                    ability_index: 0,
                },
            }
        )
    }));
    let json = serde_json::to_string(&record).unwrap();
    assert!(!json.contains("instance_id"));
    let decoded: GameRecord = serde_json::from_str(&json).unwrap();
    let replay = decoded.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);

    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().commands.len(), record_len);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn room_bases_immediate_stone_house_extension_remains_free() {
    let mut game = Game::new(57, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 {
            vec![CardId::Carpenter, CardId::StoneHouseExtension]
        } else {
            vec![]
        }
    }))
    .unwrap();
    game.state.players[0].farm = Farm::new()
        .plan(FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0
        .plan(FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Stone, 3), (Good::Reed, 1)]);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Carpenter,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let instance = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, instance)
        .unwrap();
    play(&mut game, "starting_player", CardId::StoneHouseExtension);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    let room = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::FarmBody
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|op| op.target == "room-build")
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert!(room.cost.is_empty());
    assert_eq!(room.room_costs, vec![cards::RoomCostChoice::Ordinary]);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::StoneHouseExtension)
    );
}

#[test]
fn sheep_dealt_cards_birth_save_retry_undo_and_public_record_agree() {
    let mut game = Game::with_decks(341, 0, vec![Deck::E]).unwrap();
    let hand = game.state.card_table.hand(0).unwrap();
    assert!(hand.contains(&CardId::ShepherdsPipe) && hand.contains(&CardId::Shepherd));
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Shepherd);
    until_turn(&mut game, 2, 0);
    place(&mut game, "fences");
    let cell = CellId::new(4, 2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Fence {
                edges: cell.edges().into_iter().collect(),
            },
            room_costs: vec![],
        },
    );
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "sheep");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    play(&mut game, "starting_player", CardId::ShepherdsPipe);
    until_turn(&mut game, 4, 0);
    place(&mut game, "sheep");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "build_rooms_or_stables");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![],
                stables: vec![cell],
            },
            room_costs: vec![],
        },
    );
    finish(&mut game);
    for _ in 0..1000 {
        if game
            .breeding_observation()
            .is_some_and(|birth| birth.player == 0)
        {
            break;
        }
        let command = game.recommend().expect("round can progress");
        apply(&mut game, command);
    }
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 4);
    assert!(game.breeding_observation().is_some());
    let before = game.state.clone();
    let command = game.breeding_choices(0).into_iter().next().unwrap();
    assert!(
        matches!(&command, Command::ChooseBreeding { offspring, .. } if offspring.get(&Good::Sheep) == Some(&2))
    );
    let accepted = game.apply("saved-two-lambs", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("saved-two-lambs", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for step in 0..100 {
        if game.state.players[0].inventory[&Good::Sheep] == 6
            && !game.state.players[0].housing_pending
        {
            break;
        }
        let command = game.recommend().unwrap();
        let id = format!("saved-birth-step-{step}");
        let accepted = game.apply(&id, command.clone()).unwrap();
        let once = game.clone();
        assert_eq!(game.apply(&id, command.clone()).unwrap(), accepted);
        assert_eq!(game, once);
        assert_eq!(restored.apply(&id, command).unwrap(), accepted);
        assert_eq!(game, restored);
    }
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 6);
    game.validate().unwrap();
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before);
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game, restored);
    let replayed = game.record().replay().unwrap();
    assert!(
        replayed.game().state == game.state,
        "public record reaches the same stable decision"
    );
}

#[test]
fn oven_minor_selected_payment_save_undo_and_public_record_agree() {
    let mut game = (0..1000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|g| {
            g.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::BakingTray)
        })
        .unwrap();
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::BakingTray);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    place(&mut game, "starting_player");
    let selected = CostChoice::ResourceReduction {
        base: Box::new(CostChoice::Resources),
        goods: goods(&[(Good::Clay, 1)]),
    };
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::ClayOven,
        cost: selected.clone(),
    };
    assert!(game.legal_actions().contains(&command));
    let chosen = game.apply("oven-minor-choice", command.clone()).unwrap();
    let after_choice = game.clone();
    assert_eq!(game.apply("oven-minor-choice", command).unwrap(), chosen);
    assert_eq!(game, after_choice);

    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let start = game.state.trace.len();
    for step in 0..64 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::Advance | Command::FinishBake { .. }))
            .expect("oven purchase has automatic steps or optional bake finish");
        let id = format!("oven-minor-resume-{step}");
        let accepted = game.apply(&id, command.clone()).unwrap();
        let after = game.clone();
        assert_eq!(game.apply(&id, command.clone()).unwrap(), accepted);
        assert_eq!(game, after);
        restored.apply(&id, command).unwrap();
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    game.validate().unwrap();

    assert_eq!(game, restored);
    let actual_cost = goods(&[(Good::Clay, 2), (Good::Stone, 1)]);
    let mut expected = before.players[0].inventory.clone();
    crate::farm_actions::pay_inventory(&mut expected, &actual_cost).unwrap();
    assert_eq!(game.state.players[0].inventory, expected);
    let events: Vec<_> = game.state.trace[start..]
        .iter()
        .filter(|event| matches!(event.stage, Stage::CardPaymentBody | Stage::CardBody))
        .collect();
    assert_eq!(events.len(), 2);
    for event in events {
        assert_eq!(event.card.as_ref().unwrap().payment, actual_cost);
    }
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::ClayOven)
    );
    let record = game.record();
    assert!(record.commands.iter().any(|e| matches!(&e.command, RecordDecision::ChooseCard { card: CardId::ClayOven, cost, .. } if serde_json::to_value(cost).unwrap() == serde_json::to_value(&selected).unwrap())));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn room_bases_normal_build_preserves_choice_payment_save_undo_and_public_record() {
    let mut game = (0..1000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Carpenter)
        })
        .unwrap();
    play(&mut game, "occupation", CardId::Carpenter);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    place(&mut game, "build_rooms_or_stables");
    let selected = vec![cards::RoomCostChoice::Card {
        card: CardId::Carpenter,
    }];
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        },
        room_costs: selected.clone(),
    };
    assert!(
        game.legal_actions().contains(&command),
        "stock {:?}, actions {:?}",
        game.state.players[0].inventory,
        game.legal_actions()
    );
    let choose_id = "deduplicated-room-base";
    let chosen = game.apply(choose_id, command.clone()).unwrap();
    let after_choose = game.clone();
    let repeated = game.apply(choose_id, command.clone()).unwrap();
    assert_eq!(repeated, chosen);
    assert_eq!(game, after_choose);

    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let start = game.state.trace.len();
    for step in 0..64 {
        if game.state.pending.is_none() {
            break;
        }
        let id = format!("deduplicated-room-payment-{step}");
        let transition = game.apply(&id, Command::Advance).unwrap();
        let once = game.clone();
        let repeated = game.apply(&id, Command::Advance).unwrap();
        assert_eq!(repeated, transition);
        assert_eq!(game, once);
        restored.apply(&id, Command::Advance).unwrap();
    }
    assert!(game.state.pending.is_none());
    game.validate().unwrap();

    assert_eq!(game, restored);
    for event in &game.state.trace[start..] {
        if event.stage == Stage::PaymentBody {
            assert_eq!(event.farm.as_ref().unwrap().room_costs, selected);
            assert_eq!(
                event.farm.as_ref().unwrap().cost,
                goods(&[(Good::Wood, 3), (Good::Reed, 2)])
            );
        }
    }
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(&entry.command, RecordDecision::ChooseFarm { room_costs, .. } if room_costs == &selected)));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert!(!game.record().commands.iter().any(|entry| matches!(&entry.command, RecordDecision::ChooseFarm { room_costs, .. } if room_costs == &selected)));
}

#[test]
fn cost_reductions_normal_renovation_payment_fact_save_and_replay_agree() {
    let mut game = (0..1000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Renovator)
        })
        .unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Renovator);
    for _ in 0..2000 {
        if game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game
                .state
                .spaces
                .iter()
                .any(|space| space.id == "renovate_then_improvement")
        {
            break;
        }
        let actions = game.legal_actions();
        let command = if game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            [
                "day_laborer",
                "fishing",
                "grain_seeds",
                "forest",
                "p5_wood_4",
                "p5_clay_3",
                "reed_bank",
                "clay_pit",
                "p5_reed_stone_wood",
                "starting_player",
            ]
            .iter()
            .find_map(|space| {
                actions.iter().find(
                    |command| matches!(command, Command::Place { space: id, .. } if id == space),
                )
            })
            .cloned()
            .unwrap()
        } else {
            actions
                .iter()
                .find(|command| matches!(command, Command::Advance | Command::FinishAction { .. }))
                .cloned()
                .or_else(|| game.recommend())
                .unwrap()
        };
        apply(&mut game, command);
    }
    assert!(
        game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game
                .state
                .spaces
                .iter()
                .any(|space| space.id == "renovate_then_improvement"),
        "renovation action was not reached: round={} phase={:?} pending={:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    let mut expected = game.state.players[0].inventory.clone();
    crate::farm_actions::pay_inventory(&mut expected, &goods(&[(Good::Reed, 1)])).unwrap();
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "renovate_then_improvement");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
        },
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for step in 0..50 {
        if game.state.pending.as_ref().unwrap().stage == Stage::ActionChoice {
            break;
        }
        let id = format!("discounted-renovation-{step}");
        let result = game.apply(&id, Command::Advance).unwrap();
        assert_eq!(result, restored.apply(&id, Command::Advance).unwrap());
        let after = game.clone();
        assert_eq!(game.apply(&id, Command::Advance).unwrap(), result);
        assert_eq!(game, after, "command retransmission must not pay twice");
        for event in result.events.iter().filter(|event| {
            matches!(
                event.stage,
                Stage::PaymentBody | Stage::PaymentAfter | Stage::FarmBody | Stage::FarmAfter
            )
        }) {
            assert_eq!(event.farm.as_ref().unwrap().cost, goods(&[(Good::Reed, 1)]));
        }
    }
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    assert_eq!(game.state.players[0].inventory, expected);
    assert_eq!(game, restored);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.validate().unwrap();
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.validate().unwrap();
}

#[test]
fn other_occupation_improvements_normal_game_play_pays_resources_and_adds_two_card_points() {
    for (card, cost) in [
        (CardId::Outhouse, goods(&[(Good::Wood, 1), (Good::Clay, 1)])),
        (CardId::Bust, goods(&[(Good::Stone, 1)])),
    ] {
        let mut game = Game::new(57, 0).unwrap();
        game.state.card_table = CardTable::new(std::array::from_fn(|player| {
            if player == 0 { vec![card] } else { vec![] }
        }))
        .unwrap();
        game.state.players[0].inventory = cost;
        play(&mut game, "starting_player", card);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.state.card_table.owned(0).unwrap().contains(&card));
        assert!(!game.state.card_table.hand(0).unwrap().contains(&card));
        assert_eq!(
            cards::score(card, &game.state.players[0].inventory).unwrap(),
            2
        );
    }
}

#[test]
fn stone_carrier_normal_deal_mixed_take_save_retry_undo_and_public_record() {
    fn validate_saved_prefix(game: &Game) {
        let restored: Game = serde_json::from_str(&serde_json::to_string(game).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, *game);
    }

    let mut game = (0..1000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::ClassicStoneCarrier)
                .then_some(game)
        })
        .expect("a normally dealt Stone Carrier");
    play(&mut game, "occupation", CardId::ClassicStoneCarrier);
    until_turn(&mut game, 1, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker,
            space: "p5_reed_stone_wood".into(),
        },
    );
    for _ in 0..50 {
        if game.state.pending.as_ref().unwrap().taken {
            break;
        }
        apply(&mut game, Command::Advance);
        validate_saved_prefix(&game);
    }
    let instance_id = game
        .state
        .card_table
        .activation(CardId::ClassicStoneCarrier)
        .unwrap()
        .event_id;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: crate::abilities::BoundaryKey::Ability {
                instance_id,
                ability_index: 0,
            },
        },
    );
    for _ in 0..200 {
        validate_saved_prefix(&game);
        if !game.legal_actions().contains(&Command::Advance) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(
        game.action_receipt_facts()
            .unwrap()
            .advance
            .unwrap()
            .fee_due()
    );
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    for field in 0..8 {
        let mut tampered = restored.clone();
        let pending = tampered.state.pending.as_mut().unwrap();
        match field {
            0 => pending.action_cause.as_mut().unwrap().player = 1,
            1 => pending.action_cause.as_mut().unwrap().work_turn_event_id += 1,
            2 => pending.action_cause.as_mut().unwrap().action_event_id += 1,
            3 => {
                pending.action_use.received.insert(Good::Wood, 99);
            }
            4 => pending.receipt_advance.as_mut().unwrap().status = ActionAdvanceStatus::Paid,
            5 => {
                pending.receipt_advance.as_mut().unwrap().status = ActionAdvanceStatus::FeeDue {
                    backing: AdvanceBacking::EscrowedFood,
                }
            }
            6 => {
                let source = &mut pending.receipt_advance.as_mut().unwrap().source;
                source.source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        activation_event_id: source.activation_event_id() + 1,
                        ..source.source.physical()
                    },
                };
            }
            7 => {
                pending
                    .receipt_advance
                    .as_mut()
                    .unwrap()
                    .source
                    .trigger_event_id += 1
            }
            _ => unreachable!(),
        }
        assert!(tampered.validate().is_err(), "tampered stone field {field}");
    }
    let payment = Command::ChooseEffectOption {
        player: 0,
        key: crate::abilities::BoundaryKey::Ability {
            instance_id,
            ability_index: 1,
        },
        option: EffectOption::SettleActionAdvance { pay_fee: true },
    };
    assert!(game.legal_actions().contains(&payment));
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("stone-bot-fee", payment.clone())
        .unwrap();
    let bot_once = bot_game.clone();
    bot_game
        .apply_bot("stone-bot-fee", payment.clone())
        .unwrap();
    assert_eq!(bot_game, bot_once);
    finish(&mut bot_game);
    validate_saved_prefix(&bot_game);
    assert_eq!(
        bot_game.record().replay().unwrap().game().state,
        bot_game.state
    );
    let bot_done = bot_game.clone();
    assert!(
        bot_game
            .apply_bot("stone-bot-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        bot_game
            .apply("stone-human-undo-bot", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_done);
    game.apply("stone-normal-fee", payment.clone()).unwrap();
    let once = game.clone();
    game.apply("stone-normal-fee", payment.clone()).unwrap();
    assert_eq!(game, once);
    restored.apply("stone-normal-fee", payment).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state, bot_game.state);
    game.validate().unwrap();
    let replayed = game.record().replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(
        replayed
            .game()
            .record()
            .commands
            .iter()
            .map(|entry| &entry.command)
            .collect::<Vec<_>>(),
        game.record()
            .commands
            .iter()
            .map(|entry| &entry.command)
            .collect::<Vec<_>>()
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn wildlife_reserve_real_i_hand_prerequisite_payment_housing_save_retry_undo_replay() {
    use crate::farm::{Animal, AnimalPen, AnimalPlacement};
    use crate::livestock::HousingPlan;
    let (seed, second_occupation) = (0..10_000)
        .find_map(|seed| {
            let hand = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .clone();
            if !hand.contains(&CardId::WildlifeReserve) || !hand.contains(&CardId::PigCatcher) {
                return None;
            }
            [
                CardId::WellBuilder,
                CardId::ClayPlasterer,
                CardId::Bricklayer,
            ]
            .into_iter()
            .find(|card| hand.contains(card))
            .map(|card| (seed, card))
        })
        .expect("ordinary I deal contains the reserve and two supported occupations");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "starting_player");
    let before_rejection = game.clone();
    let play_reserve = Command::ChooseCard {
        player: 0,
        card: CardId::WildlifeReserve,
        cost: cards::CostChoice::Resources,
    };
    assert!(!game.legal_actions().contains(&play_reserve));
    assert!(
        game.apply("reserve-missing-occupations", play_reserve.clone())
            .is_err()
    );
    assert_eq!(game, before_rejection);
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::PigCatcher);
    until_turn(&mut game, 2, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    play(&mut game, "occupation", second_occupation);
    until_turn(&mut game, 3, 0);
    let before_play = game.state.clone();
    let record_before_play = game.record();
    let wood_before = game.state.players[0].inventory[&Good::Wood];
    place(&mut game, "starting_player");
    assert!(game.legal_actions().contains(&play_reserve));
    let accepted = game
        .apply("reserve-real-play", play_reserve.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("reserve-real-play", play_reserve).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored, game);
    game.validate().unwrap();
    assert_eq!(
        game.state.players[0].inventory[&Good::Wood],
        wood_before - 2
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::WildlifeReserve)
    );
    assert!(game.state.trace.iter().any(|event| {
        event.card.as_ref().is_some_and(|fact| {
            fact.card == CardId::WildlifeReserve && fact.payment == goods(&[(Good::Wood, 2)])
        })
    }));
    let record = game.record();
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before_play);
    assert_eq!(restored.record(), record_before_play);
    restored.validate().unwrap();

    for round in [4, 5] {
        until_turn(&mut game, round, 0);
        let before_take = game.state.clone();
        let record_before_take = game.record();
        place(&mut game, "forest");
        let key = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::PigCatcher)
            .unwrap()
            .key;
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        for _ in 0..200 {
            if game.housing_observation().is_some() {
                break;
            }
            let actions = game.legal_actions();
            let command = actions
                .iter()
                .find(|command| matches!(command, Command::FinishTiming { .. }))
                .or_else(|| {
                    actions
                        .iter()
                        .find(|command| matches!(command, Command::Advance))
                })
                .cloned()
                .expect("boar receipt reaches ordinary housing");
            apply(&mut game, command);
        }
        assert!(game.housing_observation().is_some());
        let mut placements = vec![AnimalPlacement {
            pen: AnimalPen::Card {
                card: CardId::WildlifeReserve,
            },
            animal: Animal::Boar,
            count: 1,
        }];
        if round == 5 {
            assert_eq!(game.state.players[0].inventory[&Good::Boar], 2);
            let invalid = Command::ChooseHousing {
                player: 0,
                plan: HousingPlan {
                    placements: vec![AnimalPlacement {
                        pen: AnimalPen::Card {
                            card: CardId::WildlifeReserve,
                        },
                        animal: Animal::Boar,
                        count: 2,
                    }],
                    released: Inventory::new(),
                },
            };
            assert!(!game.legal_actions().contains(&invalid));
            let before_invalid = game.clone();
            assert!(game.apply("reserve-two-boars-rejected", invalid).is_err());
            assert_eq!(game, before_invalid);
            placements.push(AnimalPlacement {
                pen: AnimalPen::House {},
                animal: Animal::Boar,
                count: 1,
            });
        }
        placements.sort_by_key(|placement| placement.pen);
        let choice = Command::ChooseHousing {
            player: 0,
            plan: HousingPlan {
                placements,
                released: Inventory::new(),
            },
        };
        assert!(game.legal_actions().contains(&choice));
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        saved.validate().unwrap();
        let id = format!("reserve-real-housing-{round}");
        let receipt = game.apply(&id, choice.clone()).unwrap();
        assert_eq!(saved.apply(&id, choice.clone()).unwrap(), receipt);
        assert_eq!(saved, game);
        let once = game.clone();
        assert_eq!(game.apply(&id, choice).unwrap(), receipt);
        assert_eq!(game, once);
        finish(&mut game);
        finish(&mut saved);
        assert_eq!(saved, game);
        game.validate().unwrap();
        let record = game.record();
        let replayed = record.replay().unwrap();
        assert_eq!(replayed.game().state, game.state);
        assert_eq!(replayed.record(), record);
        apply(&mut saved, Command::Undo { player: 0 });
        assert_eq!(saved.state, before_take);
        assert_eq!(saved.record(), record_before_take);
        saved.validate().unwrap();
    }
}

#[test]
fn pig_catcher_real_i_hand_save_retry_undo_and_public_record() {
    let seed = (0..256)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::PigCatcher)
        })
        .expect("bounded I deal contains Pig Catcher");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::PigCatcher);
    until_turn(&mut game, 1, 0);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "forest");
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::PigCatcher)
        .unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let result = game.apply("pig-real-choice", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("pig-real-choice", command).unwrap(), result);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Boar], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
    assert!(
        game.state.players[0]
            .housing
            .iter()
            .any(|p| p.animal == crate::farm::Animal::Boar && p.count == 1)
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result,Some(LifecycleResult::AbilityReceipt {source,goods,..}) if source.card()==CardId::PigCatcher && goods.get(&Good::Boar)==Some(&1))));
    let record = game.record();
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
    game.validate().unwrap();
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    game.validate().unwrap();
}

#[test]
fn take_retention_real_mushroom_collector_validates_and_replays_public_decisions() {
    let mut game = (0_u64..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::MushroomCollector)
        })
        .expect("a deterministic deal includes Mushroom Collector");
    play(&mut game, "occupation", CardId::MushroomCollector);
    until_turn(&mut game, 1, 0);
    let before = game.state.clone();
    let record_len = game.record().commands.len();
    let food_before = game.state.players[0].inventory[&Good::Food];
    place(&mut game, "forest");
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.boundary, Boundary::Before);
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::MushroomCollector)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    // Administrative saves at every child step reconstruct their accepted history.
    let mut saw_reward = false;
    for _ in 0..200 {
        restored.validate().unwrap();
        let saved = serde_json::to_value(&restored).unwrap();
        let checked: Game = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(checked, restored);
        checked.validate().unwrap();
        if let Some(pending) = restored.state.pending.as_ref()
            && !pending.take_retentions.is_empty()
        {
            let mut corrupted = saved;
            corrupted["state"]["pending"]["take_retentions"][0]["reward"]["food"] =
                serde_json::json!(9);
            let corrupted: Game = serde_json::from_value(corrupted).unwrap();
            assert!(corrupted.validate().is_err());
        }
        saw_reward |= restored.state.lifecycle.iter().any(|step| {
            matches!(
                &step.event.subject,
                Some(LifecycleSubject::AbilityReceipt { source, .. })
                    if source.card() == CardId::MushroomCollector
            )
        });
        if restored.state.pending.is_none() && restored.state.lifecycle.is_empty() {
            break;
        }
        let command = restored
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::FinishTiming { .. }))
            .or_else(|| restored.recommend())
            .expect("retained take continues");
        apply(&mut restored, command);
    }
    assert!(
        saw_reward,
        "the queued card reward is covered by snapshot validation"
    );
    assert!(restored.state.pending.is_none());

    assert_eq!(
        restored.state.players[0].inventory[&Good::Food],
        food_before + 2
    );
    assert_eq!(restored.state.players[0].inventory[&Good::Wood], 2);
    assert_eq!(
        restored
            .state
            .spaces
            .iter()
            .find(|space| space.id == "forest")
            .unwrap()
            .accumulation,
        goods(&[(Good::Wood, 1)])
    );
    let receipt = restored.state.lifecycle_trace.iter().find(|event| event.boundary.is_none()
        && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::MushroomCollector)).unwrap();
    assert_eq!(
        receipt.operation.parent_event_id,
        Some(timing.operation.event_id)
    );
    assert!(
        matches!(&receipt.result, Some(LifecycleResult::AbilityReceipt { source, goods, .. })
        if source.key == choice.key && Some(source.activation_event_id()) == choice.source_activation_event_id
            && source.trigger_event_id == timing.operation.event_id && goods.get(&Good::Food) == Some(&2))
    );
    let record = restored.record();
    assert_eq!(record.commands.len(), record_len + 2);
    assert_eq!(
        record.commands.last().unwrap().command,
        RecordDecision::ChooseEffect {
            player: 0,
            effect: EffectReference::Ability {
                source_card: CardId::MushroomCollector,
                ability_index: 0
            },
        }
    );
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, restored.state);
    assert_eq!(replayed.record(), record);
    restored.validate().unwrap();
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record().commands.len(), record_len);
    restored.validate().unwrap();
}

#[test]
fn immediate_farm_real_dealt_field_validates_and_replays_public_decisions() {
    let mut game = (0_u64..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Field)
        })
        .expect("a deterministic deal includes Field");
    let before = game.state.clone();
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Field,
            cost: CostChoice::Resources,
        },
    );
    while game.state.pending.as_ref().unwrap().stage != Stage::CardBody {
        apply(&mut game, Command::Advance);
    }
    apply(&mut game, Command::Advance);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    automatic(&mut restored);
    assert_eq!(restored.state.pending.as_ref().unwrap().space, "farm_grant");
    restored.validate().unwrap();

    let mut tampered = restored.clone();
    tampered.state.pending.as_mut().unwrap().completion =
        PendingCompletion::ImmediateCardEffect { optional: false };
    assert!(matches!(
        tampered.validate(),
        Err(RuleError::InvalidSnapshot(_))
    ));
    let mut tampered = restored.clone();
    tampered
        .state
        .pending
        .as_mut()
        .unwrap()
        .suspended_pending
        .as_mut()
        .unwrap()
        .stage = Stage::CardAfter;
    assert!(matches!(
        tampered.validate(),
        Err(RuleError::InvalidSnapshot(_))
    ));

    let plan = FarmPlan::Plow {
        source: crate::PlowSource::Ordinary,
        cells: vec![CellId::new(2, 0).unwrap()],
    };
    apply(
        &mut restored,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: plan.clone(),
        },
    );
    finish(&mut restored);
    assert_eq!(restored.state.players[0].farm.fields().len(), 1);
    assert_eq!(restored.state.players[0].inventory[&Good::Food], 1);
    assert!(
        restored
            .state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Field)
    );
    restored.validate().unwrap();
    let record = restored.record();
    assert_eq!(record.commands.len(), 3);
    assert_eq!(
        record.commands[2].command,
        RecordDecision::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan,
            room_costs: vec![]
        }
    );
    assert!(
        !record
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::ChooseEffect { .. }))
    );
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, restored.state);
    assert_eq!(replayed.record(), record);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert!(restored.record().commands.is_empty());
    restored.validate().unwrap();
}

fn mason_record_finish(game: &mut Game) {
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|command| {
                matches!(
                    command,
                    Command::Advance
                        | Command::FinishAction { .. }
                        | Command::FinishTiming { .. }
                        | Command::FinishBake { .. }
                )
            })
            .cloned()
            .or_else(|| game.recommend())
            .unwrap();
        apply(game, command);
    }
    panic!("Mason's parent action did not finish");
}

fn mason_record_until_turn(game: &mut Game, round: u8) {
    for _ in 0..1000 {
        if game.state.round == round
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            actions
                .iter()
                .find(|command| {
                    matches!(command, Command::Place { space, .. }
                if !matches!(space.as_str(), "occupation" | "p5_wood_4" | "p5_reed_stone_wood"
                    | "reed_bank" | "p5_clay_3" | "build_rooms_or_stables"
                    | "renovate_then_improvement" | "family_growth_then_minor"
                    | "family_growth_without_room"))
                })
                .cloned()
                .expect("a filler action leaves Mason's planned resources available")
        } else {
            actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::Advance
                            | Command::FinishAction { .. }
                            | Command::FinishTiming { .. }
                            | Command::FinishBake { .. }
                            | Command::ChooseTravelingPlayers { .. }
                    )
                })
                .cloned()
                .or_else(|| game.recommend())
                .unwrap()
        };
        apply(game, command);
    }
    panic!("did not reach Mason's normal work turn");
}

#[test]
fn mason_real_deal_normal_build_and_renovations_save_retry_undo_public_record() {
    let card = CardId::try_from(101191).unwrap();
    let mut game = (0..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state.card_table.hand(0).unwrap().contains(&card)
                && game.round_order[4] == "renovate_then_improvement"
        })
        .expect("a deterministic normal deal includes Mason and a round-five renovation");
    play(&mut game, "occupation", card);
    mason_record_until_turn(&mut game, 1);
    place(&mut game, "p5_reed_stone_wood");
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 2);
    place(&mut game, "p5_wood_4");
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 2);
    place(&mut game, "p5_reed_stone_wood");
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 3);
    place(&mut game, "reed_bank");
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 3);
    place(&mut game, "p5_clay_3");
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 4);
    place(&mut game, "build_rooms_or_stables");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![CellId::new(2, 0).unwrap(), CellId::new(3, 0).unwrap()],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
        },
    );
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 4);
    place(&mut game, "p5_reed_stone_wood");
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 5);
    place(&mut game, "renovate_then_improvement");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
        },
    );
    mason_record_finish(&mut game);
    assert!(game.during_ability_choices().is_empty());
    mason_record_until_turn(&mut game, 5);
    place(&mut game, "p5_reed_stone_wood");
    mason_record_finish(&mut game);
    mason_record_until_turn(&mut game, 6);
    place(&mut game, "renovate_then_improvement");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
        },
    );
    automatic(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    apply(&mut game, Command::FinishAction { player: 0 });
    automatic(&mut game);
    // A later foreign decision separates this claim from the owner's
    // renovation attempt, which otherwise shares one undo checkpoint.
    let foreign_action = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player, space, .. } if *player != 0 && matches!(space.as_str(),
            "forest" | "clay_pit" | "day_laborer" | "grain_seeds" | "fishing"))
        })
        .expect("a later foreign action can leave Mason's claim available");
    apply(&mut game, foreign_action);
    mason_record_finish(&mut game);
    let before = game.state.clone();
    let actor = game.decision_player();
    let record_len = game.record().commands.len();
    let (_, _, key) = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, source, _)| *source == card)
        .unwrap();
    game.apply("mason-real-claim", Command::ChooseEffect { player: 0, key })
        .unwrap();
    game.validate().unwrap();
    let mut game: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    game.validate().unwrap();
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![CellId::new(3, 1).unwrap()],
            stables: vec![],
        },
        room_costs: vec![cards::RoomCostChoice::Ordinary],
    };
    game.apply("mason-real-room", command.clone()).unwrap();
    let accepted = game.clone();
    game.apply("mason-real-room", command).unwrap();
    assert_eq!(game, accepted);
    mason_record_finish(&mut game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.room_count(), 5);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
    assert_eq!(game.state.players[0].inventory, before.players[0].inventory);
    assert_eq!(game.state.players[0].workers, before.players[0].workers);
    assert_eq!(game.decision_player(), actor);
    assert!(game.during_ability_choices().is_empty());
    let record = game.record();
    assert_eq!(record.commands.len(), record_len + 2);
    assert!(record.commands.iter().any(|entry| matches!(entry.command,
        RecordDecision::ChooseEffect { effect: EffectReference::Ability { source_card, .. }, .. } if source_card == card)));
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().commands.len(), record_len);
    game.validate().unwrap();
}

#[test]
fn free_farm_occupations_real_master_builder_restores_parent_and_replays() {
    let mut game = (0..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::MasterBuilder)
        })
        .expect("a real deal includes Master Builder");
    play(&mut game, "occupation", CardId::MasterBuilder);
    // Reach five rooms using recorded placements and ordinary paid extensions.
    for _ in 0..4_000 {
        if game.state.players[0].farm.room_count() == 5
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(0)
        {
            break;
        }
        let actions = game.active_decision_actions();
        let player = game.decision_player().unwrap_or(0);
        let actor = &game.state.players[player];
        let build = actions
            .iter()
            .find(|command| {
                matches!(command,
            Command::ChooseFarm { player: 0, plan: FarmPlan::Build { rooms, stables }, .. }
                if rooms.len() == 1 && stables.is_empty())
            })
            .cloned();
        let command = if let Some(build) = build {
            build
        } else if game.state.pending.is_some()
            || !game.state.lifecycle.is_empty()
            || game.state.phase != Phase::Work
        {
            actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::FinishTiming { .. }
                            | Command::FinishAction { .. }
                            | Command::Advance
                    )
                })
                .cloned()
                .or_else(|| game.recommend())
                .expect("an ordinary lifecycle decision")
        } else {
            let wants_room = player == 0 && actor.farm.room_count() < 5;
            let wood = actor.inventory.get(&Good::Wood).copied().unwrap_or(0);
            let reed = actor.inventory.get(&Good::Reed).copied().unwrap_or(0);
            let spaces: &[&str] = if wants_room && wood >= 5 && reed >= 2 {
                &[
                    "build_rooms_or_stables",
                    "p5_build_room_or_traveling_players",
                ]
            } else if wants_room && wood < 5 {
                &[
                    "forest",
                    "p5_wood_4",
                    "p5_reed_stone_wood",
                    "day_laborer",
                    "fishing",
                ]
            } else if wants_room {
                &["reed_bank", "p5_reed_stone_wood", "day_laborer", "fishing"]
            } else {
                &[
                    "day_laborer",
                    "fishing",
                    "grain_seeds",
                    "clay_pit",
                    "p5_clay_3",
                    "starting_player",
                ]
            };
            spaces
                .iter()
                .find_map(|space| {
                    actions.iter().find(|command|
                matches!(command, Command::Place { space: candidate, .. } if candidate == space))
                })
                .cloned()
                .or_else(|| {
                    actions
                        .iter()
                        .find(|command| matches!(command, Command::Place { .. }))
                        .cloned()
                })
                .expect("a safe placement")
        };
        apply(&mut game, command);
    }
    assert_eq!(game.state.players[0].farm.room_count(), 5);
    assert_eq!(game.state.current_player, Some(0));
    game.validate().unwrap();
    let before = game.state.clone();
    let record_len = game.record().commands.len();
    let placement = game
        .active_decision_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { space, .. } if space == "plow_field"))
        .expect("a parent farm placement");
    apply(&mut game, placement);
    automatic(&mut game);
    let parent = game.state.pending.clone();
    let lifecycle = game.state.lifecycle.clone();
    assert!(parent.is_some());
    let claim = game.during_ability_choices().into_iter().next().unwrap();
    game.apply("real-master-claim", claim.clone()).unwrap();
    let mut game: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    game.validate().unwrap();
    let accepted = game.clone();
    game.apply("real-master-claim", claim).unwrap();
    assert_eq!(game, accepted);
    let inventory = game.state.players[0].inventory.clone();
    let build = game
        .active_decision_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, .. }
            if rooms.len() == 1 && stables.is_empty())
        })
        .expect("the free room decision");
    apply(&mut game, build);
    for _ in 0..100 {
        if game.state.pending == parent && game.state.lifecycle == lifecycle {
            break;
        }
        let command = game
            .active_decision_actions()
            .into_iter()
            .find(|command| matches!(command, Command::Advance | Command::FinishTiming { .. }))
            .expect("free room completion");
        apply(&mut game, command);
    }
    assert_eq!(game.state.pending, parent);
    assert_eq!(game.state.lifecycle, lifecycle);
    assert_eq!(game.state.players[0].farm.room_count(), 6);
    assert_eq!(game.state.players[0].inventory, inventory);
    assert!(game.during_ability_choices().is_empty());
    game.validate().unwrap();
    finish(&mut game);
    game.validate().unwrap();
    let record = game.record();
    assert_eq!(record.replay().unwrap().game().state, game.state);
    assert_eq!(record.replay().unwrap().record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().commands.len(), record_len);
    assert_eq!(game.during_ability_choices().len(), 1);
    game.validate().unwrap();
}

#[test]
fn free_farm_occupations_real_hobby_farmer_nested_save_retry_undo_and_public_record() {
    let mut game = (0_u64..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::HobbyFarmer)
        })
        .expect("a deterministic deal includes Hobby Farmer");
    place(&mut game, "plow_field");
    let cell = CellId::new(4, 2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan: FarmPlan::Plow {
                source: crate::PlowSource::Ordinary,
                cells: vec![cell],
            },
        },
    );
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    let before = game.state.clone();
    let record_len = game.record().commands.len();
    place(&mut game, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::HobbyFarmer,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    assert_eq!(game.state.pending.as_ref().unwrap().space, "farm_grant");
    assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
    game.validate().unwrap();
    let mut game: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    game.validate().unwrap();
    let plan = FarmPlan::Sow {
        plantings: vec![Planting {
            site: (cell).into(),
            crop: Crop::Vegetable,
        }],
    };
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        room_costs: vec![],
        player: 0,
        plan: plan.clone(),
    };
    game.apply("hobby-sow", command.clone()).unwrap();
    let mut game: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game.clone();
    game.apply("hobby-sow", command).unwrap();
    assert_eq!(game, accepted);
    finish(&mut game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].inventory.get(&Good::Vegetable), None);
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
    let record = game.record();
    assert_eq!(record.commands.len(), record_len + 3);
    assert_eq!(
        record.commands.last().unwrap().command,
        RecordDecision::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            room_costs: vec![],
            player: 0,
            plan
        }
    );
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record().commands.len(), record_len);
    game.validate().unwrap();
}

#[test]
fn real_milking_hand_harvest_choice_survives_save_and_public_record_replay() {
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::MilkingHand)
                .then_some(game)
        })
        .expect("a deterministic seed deals Milking Hand to player zero");

    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Cattle,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::MilkingHand);

    for _ in 0..10_000 {
        if game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest-field" && timing.boundary == Boundary::During
        }) {
            break;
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
                "p5_reed_stone_wood",
                "p5_build_room_or_traveling_players",
                "grain_seeds",
                "plow_field",
                "starting_player",
            ]
            .iter()
            .find_map(|space| {
                actions
                    .iter()
                    .find(|action| matches!(action, Command::Place { space: offered, .. } if offered == space))
            })
            .cloned()
            .expect("a non-animal filler action remains")
        } else {
            game.recommend()
                .unwrap_or_else(|| panic!("no recommendation before harvest timing"))
        };
        apply(&mut game, command);
    }
    let timing = game
        .timing_observation()
        .expect("round 4 reaches the regular harvest field timing");
    assert_eq!(timing.choices.len(), 1);
    assert_eq!(timing.choices[0].source_card, CardId::MilkingHand);
    assert_eq!(
        timing.choices[0].effect,
        TimingEffect::Receive {
            goods: goods(&[(Good::Food, 1)])
        }
    );
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: timing.choices[0].key,
        },
    );
    for _ in 0..100 {
        if game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            == food_before + 1
            && !game.legal_actions().contains(&Command::Advance)
        {
            break;
        }
        let command = game
            .recommend()
            .expect("harvest continuation remains deterministic");
        apply(&mut game, command);
    }
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food_before + 1
    );

    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    assert!(record.commands.iter().any(|entry| {
        matches!(
            entry.command,
            RecordDecision::ChooseEffect {
                effect: EffectReference::Ability {
                    source_card: CardId::MilkingHand,
                    ability_index: 0,
                },
                ..
            }
        )
    }));
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
}

#[test]
fn real_greenhouse_decline_is_preserved_by_the_public_record_replay() {
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::Greenhouse) && hand.contains(&CardId::WaterCarrier))
                .then_some(game)
        })
        .expect("a deterministic seed deals Greenhouse and Water Carrier to player zero");

    place(&mut game, "p5_wood_4");
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::WaterCarrier);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Greenhouse);

    for _ in 0..20_000 {
        if game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "round"
                && timing.boundary == Boundary::Start
                && timing.round == 6
        }) {
            break;
        }
        let command = game
            .recommend()
            .unwrap_or_else(|| panic!("no recommendation before the Greenhouse due round"));
        apply(&mut game, command);
    }
    let timing = game
        .timing_observation()
        .expect("Greenhouse creates its optional round-start decision");
    assert_eq!(timing.round, 6);
    assert!(
        game.state
            .card_table
            .reservations()
            .any(|reservation| reservation.source == CardId::Greenhouse
                && reservation.round == 6
                && reservation.status == crate::card_table::ReservationStatus::Pending)
    );
    apply(&mut game, Command::FinishTiming { player: 0 });
    automatic(&mut game);
    assert!(
        game.state
            .card_table
            .reservations()
            .any(|reservation| reservation.source == CardId::Greenhouse
                && reservation.round == 6
                && reservation.status == crate::card_table::ReservationStatus::Declined)
    );

    let record = game.record();
    assert!(matches!(
        record.commands.last().map(|entry| &entry.command),
        Some(RecordDecision::FinishTiming { player: 0 })
    ));
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
}

#[test]
fn legacy_pending_administrative_snapshot_defaults_to_no_take_retentions() {
    let mut game = Game::new(57, 0).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    assert!(game.state.pending.is_some());
    let mut wire = serde_json::to_value(&game).unwrap();
    fn omit_retentions(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                map.remove("take_retentions");
                for child in map.values_mut() {
                    omit_retentions(child);
                }
            }
            serde_json::Value::Array(items) => {
                for child in items {
                    omit_retentions(child);
                }
            }
            _ => {}
        }
    }
    omit_retentions(&mut wire);
    let mut restored: Game =
        serde_json::from_value(wire).expect("snapshot missing legacy take-retention fields");
    assert_eq!(restored, game);
    restored.validate().unwrap();
    finish(&mut restored);
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn retained_wood_after_frame_and_queued_rewards_validate_and_replay() {
    let mut game = (0_u64..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            [CardId::MushroomCollector, CardId::BerryPicker]
                .iter()
                .all(|card| game.state.card_table.hand(0).unwrap().contains(card))
        })
        .expect("a real deal includes both occupations");
    play(&mut game, "occupation", CardId::MushroomCollector);
    until_turn(&mut game, 1, 0);
    play(
        &mut game,
        "p5_occupation_or_family_growth",
        CardId::BerryPicker,
    );
    until_turn(&mut game, 2, 0);
    let food_before = game.state.players[0].inventory[&Good::Food];
    place(&mut game, "forest");
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::MushroomCollector)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    let mut saw_retained_fact = false;
    for _ in 0..200 {
        let wire = serde_json::to_value(&game).unwrap();
        let restored: Game = serde_json::from_value(wire.clone()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, game);
        if let Some(frames) = wire["state"]["timing_frames"].as_array() {
            for (index, frame) in frames.iter().enumerate() {
                if frame["context"]["retained_from_action_space"]["wood"] == 1 {
                    saw_retained_fact = true;
                    let mut corrupted = wire.clone();
                    corrupted["state"]["timing_frames"][index]["context"]["retained_from_action_space"]
                        ["wood"] = serde_json::json!(2);
                    let corrupted: Game = serde_json::from_value(corrupted).unwrap();
                    assert!(corrupted.validate().is_err());
                }
            }
        }
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = game.recommend().expect("retained wood resolves");
        apply(&mut game, command);
    }
    assert!(saw_retained_fact);
    assert!(game.state.pending.is_none());
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        food_before + 3
    );
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.validate().unwrap();
}

#[test]
fn farm_reactions_legacy_active_timing_and_undo_save_validate() {
    fn strip_new_fields(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(object) => {
                object.remove("source_ability_uses");
                if object.contains_key("actual_conversion_input") {
                    object.remove("work_turn_event_id");
                }
                object.remove("resume_work_player");
                for value in object.values_mut() {
                    strip_new_fields(value);
                }
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    strip_new_fields(value);
                }
            }
            _ => {}
        }
    }
    let mut game = Game::new(818, 0).unwrap();
    play(&mut game, "occupation", CardId::Woodcutter);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    assert!(game.timing_observation().is_some());
    game.validate().unwrap();
    let mut saved = serde_json::to_value(&game).unwrap();
    strip_new_fields(&mut saved);
    let restored: Game = serde_json::from_value(saved).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let mut tampered = serde_json::to_value(&game).unwrap();
    tampered["state"]["timing_frames"][0]["context"]["work_turn_event_id"] =
        serde_json::json!(999_999);
    let tampered: Game = serde_json::from_value(tampered).unwrap();
    assert!(tampered.validate().is_err());
}

#[test]
fn farm_reactions_real_farmer_fence_save_undo_and_public_record() {
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            (game.round_order[0] == "fences"
                && game
                    .state
                    .card_table
                    .hand(0)
                    .unwrap()
                    .contains(&CardId::Farmer))
            .then_some(game)
        })
        .expect("a seed deals Farmer and reveals fences in round one");
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Farmer);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    place(&mut game, "fences");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            room_costs: vec![],
            plan: FarmPlan::Fence {
                edges: CellId::new(4, 2).unwrap().edges().to_vec(),
            },
        },
    );
    automatic(&mut game);
    let key = game.timing_observation().unwrap().choices[0].key;
    assert_eq!(
        game.timing_observation().unwrap().choices[0].source_card,
        CardId::Farmer
    );
    let saved = serde_json::to_string(&game).unwrap();
    let mut game: Game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    let choice = Command::ChooseEffect { player: 0, key };
    game.apply("real-farmer-receipt", choice.clone()).unwrap();
    let accepted = game.clone();
    game.apply("real-farmer-receipt", choice.clone()).unwrap();
    assert_eq!(game, accepted);
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), None);
    assert!(!game.state.players[0].housing_pending);
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffect {
            effect: EffectReference::Ability {
                source_card: CardId::Farmer,
                ability_index: 0
            },
            ..
        }
    )));
    assert!(
        record
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::ChooseHousing { .. }))
    );
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    game.validate().unwrap();
}

#[test]
fn farm_reactions_real_pastor_deferred_claim_public_record() {
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Pastor)
                .then_some(game)
        })
        .expect("a seed deals Pastor to player zero");
    play(&mut game, "occupation", CardId::Pastor);
    for _ in 0..2_000 {
        if game
            .state
            .players
            .iter()
            .skip(1)
            .all(|player| player.farm.room_count() >= 3)
            && !game.during_ability_choices().is_empty()
        {
            break;
        }
        let actions = game.legal_actions();
        if actions.contains(&Command::Advance) {
            apply(&mut game, Command::Advance);
            continue;
        }
        let player = game.decision_player().unwrap();
        let actor = &game.state.players[player];
        let build = actions
            .iter()
            .find(|command| {
                matches!(command,
            Command::ChooseFarm { plan: FarmPlan::Build { rooms, .. }, .. } if !rooms.is_empty())
            })
            .cloned();
        let command = if let Some(build) = build {
            build
        } else if game.state.pending.is_some() || !game.state.lifecycle.is_empty() {
            game.recommend().expect("existing child decision")
        } else {
            let wants_room = player != 0 && actor.farm.room_count() == 2;
            let spaces: &[&str] = if wants_room
                && actor.inventory.get(&Good::Wood).copied().unwrap_or(0) >= 5
                && actor.inventory.get(&Good::Reed).copied().unwrap_or(0) >= 2
            {
                &[
                    "build_rooms_or_stables",
                    "p5_build_room_or_traveling_players",
                ]
            } else if wants_room && actor.inventory.get(&Good::Wood).copied().unwrap_or(0) < 5 {
                &[
                    "forest",
                    "p5_wood_4",
                    "p5_reed_stone_wood",
                    "day_laborer",
                    "fishing",
                    "grain_seeds",
                ]
            } else if wants_room {
                &[
                    "reed_bank",
                    "p5_reed_stone_wood",
                    "day_laborer",
                    "fishing",
                    "grain_seeds",
                ]
            } else {
                &[
                    "day_laborer",
                    "fishing",
                    "grain_seeds",
                    "p5_wood_4",
                    "clay_pit",
                    "plow_field",
                ]
            };
            spaces
                .iter()
                .find_map(|space| {
                    actions.iter().find(|command| {
                        matches!(command,
                Command::Place { space: candidate, .. } if candidate == space)
                    })
                })
                .cloned()
                .or_else(|| {
                    actions
                        .into_iter()
                        .find(|command| matches!(command, Command::Place { .. }))
                })
                .expect("a filler placement")
        };
        apply(&mut game, command);
    }
    // Defer the payment until the ongoing card interrupts an ordinary foreign
    // placement, where there is no pending action or lifecycle to restore it.
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let actions = game.active_decision_actions();
        let command = actions
            .iter()
            .find(|command| matches!(command, Command::FinishAction { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| matches!(command, Command::Advance))
            })
            .or_else(|| {
                actions
                    .iter()
                    .find(|command| matches!(command, Command::FinishTiming { .. }))
            })
            .cloned()
            .expect("the extension can finish while Pastor waits");
        apply(&mut game, command);
    }
    if game.state.current_player == Some(0) {
        let command = game.active_decision_actions().into_iter()
            .find(|command| matches!(command, Command::Place { space, .. }
                if ["day_laborer", "fishing", "grain_seeds", "forest", "p5_wood_4", "clay_pit", "p5_clay_3", "reed_bank", "p5_reed_stone_wood"].contains(&space.as_str())))
            .expect("an available goods placement keeps the two-room house");
        apply(&mut game, command);
        while game.state.pending.is_some() || !game.state.lifecycle.is_empty() {
            let command = game
                .active_decision_actions()
                .into_iter()
                .find(|command| matches!(command, Command::FinishAction { .. } | Command::Advance))
                .expect("owner filler action completes without claiming Pastor");
            apply(&mut game, command);
        }
    }
    assert!(game.state.pending.is_none());
    assert!(game.state.lifecycle.is_empty());
    let interrupted_player = game.state.current_player.unwrap();
    assert_ne!(interrupted_player, 0);
    let choice = game
        .during_ability_choices()
        .into_iter()
        .next()
        .expect("last other player built a third room");
    let wood = game.state.players[0]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    game.apply("real-pastor-claim", choice.clone()).unwrap();
    let saved = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    let accepted = game.clone();
    game.apply("real-pastor-claim", choice).unwrap();
    assert_eq!(game, accepted);
    automatic(&mut game);
    assert_eq!(game.state.current_player, Some(interrupted_player));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Wood),
        Some(&(wood + 3))
    );
    assert!(game.during_ability_choices().is_empty());
    game.validate().unwrap();
    let mut tampered = serde_json::to_value(&game).unwrap();
    tampered["state"]
        .as_object_mut()
        .unwrap()
        .remove("source_ability_uses");
    let tampered: Game = serde_json::from_value(tampered).unwrap();
    assert!(
        tampered.validate().is_err(),
        "used source history cannot be erased by legacy loading"
    );
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffect {
            effect: EffectReference::Ability {
                source_card: CardId::Pastor,
                ability_index: 0
            },
            ..
        }
    )));
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn legacy_oven_granted_baking_timing_restores_provenance_and_rejects_tampering() {
    fn omit_baking_source(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(object) => {
                object.remove("baking_source_card");
                for child in object.values_mut() {
                    omit_baking_source(child);
                }
            }
            serde_json::Value::Array(array) => {
                for child in array {
                    omit_baking_source(child);
                }
            }
            _ => {}
        }
    }
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::BreadSeller)
                && !hand.contains(&CardId::MasterBaker)
                && game.round_order[..3]
                    .iter()
                    .any(|space| space == "major_or_minor"))
            .then_some(game)
        })
        .expect("a normal Bread Seller deal with an early improvement action");
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::BreadSeller);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "major_or_minor");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::ClayOven,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    assert_eq!(
        game.baking_observation().unwrap().source,
        BakingSource::Card {
            card: CardId::ClayOven
        }
    );
    apply(
        &mut game,
        Command::BeginBake {
            player: 0,
            card: CardId::ClayOven,
            recipe_index: 0,
            units: 1,
        },
    );
    automatic(&mut game);
    apply(&mut game, Command::FinishBake { player: 0 });
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices.len(), 1);
    assert_eq!(timing.choices[0].source_card, CardId::BreadSeller);
    assert!(game.undo.is_some());
    game.validate().unwrap();
    let wire = serde_json::to_value(&game).unwrap();
    assert_eq!(
        wire["state"]["timing_frames"][0]["context"]["baking_source_card"],
        serde_json::to_value(CardId::ClayOven).unwrap()
    );
    let mut tampered = wire.clone();
    tampered["state"]["timing_frames"][0]["context"]["baking_source_card"] =
        serde_json::to_value(CardId::StoneOven).unwrap();
    let tampered: Game = serde_json::from_value(tampered).unwrap();
    assert!(tampered.validate().is_err());
    let mut legacy = wire;
    omit_baking_source(&mut legacy);
    let mut restored: Game = serde_json::from_value(legacy).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    finish(&mut restored);
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    restored.validate().unwrap();
    apply(&mut restored, Command::Undo { player: 0 });
    restored.validate().unwrap();
}

#[test]
fn real_master_baker_foreign_bakes_preserve_choices_history_and_repeatability() {
    fn place_for(game: &mut Game, player: usize, space: &str) {
        let command = game
            .legal_actions_for(player)
            .unwrap()
            .into_iter()
            .find(|command| matches!(command, Command::Place { space: id, .. } if id == space))
            .unwrap_or_else(|| {
                panic!(
                    "no placement for player {player} on {space} in round {}: {:?}",
                    game.state.round, game.state.players[player].inventory
                )
            });
        apply(game, command);
        automatic(game);
    }
    let mut game = (0..1000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            (game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::MasterBaker)
                && game.round_order[..2].iter().any(|s| s == "major_or_minor")
                && game.round_order[..3].iter().any(|s| s == "sow_and_bake"))
            .then_some(game)
        })
        .expect("a normally dealt E game with early baking spaces");
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 1, 1);
    place_for(&mut game, 1, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::MasterBaker);
    until_turn(&mut game, 2, 0);
    play(&mut game, "major_or_minor", CardId::Fireplace3);
    until_turn(&mut game, 2, 1);
    place_for(&mut game, 1, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 3, 1);
    place_for(&mut game, 1, "major_or_minor");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 1,
            card: CardId::Fireplace2,
            cost: CostChoice::Resources,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 3, 1);
    place_for(&mut game, 1, "sow_and_bake");
    apply(
        &mut game,
        Command::BeginBake {
            player: 1,
            card: CardId::Fireplace2,
            recipe_index: 4,
            units: 1,
        },
    );
    automatic(&mut game);
    let parent = game.baking_observation().unwrap().operation.unwrap();
    apply(&mut game, Command::FinishBake { player: 1 });
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    assert_eq!(timing.operation, parent);
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.undo_barrier_warning().is_some());
    assert_eq!(game.decision_player(), Some(0));
    assert!(game.legal_actions_for(1).unwrap().is_empty());
    let command = Command::ChooseEffect {
        player: 0,
        key: timing.choices[0].key,
    };
    assert!(game.legal_actions_for(0).unwrap().contains(&command));
    let saved = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    game.apply("foreign-master-baker", command.clone()).unwrap();
    let once = game.clone();
    game.apply("foreign-master-baker", command).unwrap();
    assert_eq!(game, once);
    assert!(
        game.apply("foreign-undo", Command::Undo { player: 1 })
            .is_err()
    );
    assert_eq!(game, once);
    let child = game.baking_observation().unwrap();
    assert_eq!(child.player, 0);
    assert_eq!(
        child.source,
        BakingSource::Card {
            card: CardId::MasterBaker
        }
    );
    assert_eq!(child.cause, parent);
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let command = Command::BeginBake {
        player: 0,
        card: CardId::Fireplace3,
        recipe_index: 4,
        units: 1,
    };
    assert_eq!(game.observe_bot(0).unwrap().decision_player, Some(0));
    assert!(game.observe_bot(1).unwrap().legal_actions.is_empty());
    assert!(game.recommend_for(1).unwrap().is_none());
    assert!(game.legal_actions_for(0).unwrap().contains(&command));
    game.apply_bot("foreign-begin-bake", command).unwrap();
    automatic(&mut game);
    let child_operation = game.baking_observation().unwrap().operation.unwrap();
    assert_ne!(child_operation.event_id, parent.event_id);
    let saved = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    game.apply_bot("foreign-finish-bake", Command::FinishBake { player: 0 })
        .unwrap();
    automatic(&mut game);
    assert!(game.state.baking.is_none());
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food_before + 2))
    );
    assert_eq!(game.decision_player(), Some(1));
    finish(&mut game);
    let record = game.record();
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);

    // A later completed bake gives a fresh response even when the first was used.
    until_turn(&mut game, 4, 1);
    place_for(&mut game, 1, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 4, 1);
    place_for(&mut game, 1, "sow_and_bake");
    apply(
        &mut game,
        Command::BeginBake {
            player: 1,
            card: CardId::Fireplace2,
            recipe_index: 4,
            units: 1,
        },
    );
    automatic(&mut game);
    apply(&mut game, Command::FinishBake { player: 1 });
    automatic(&mut game);
    let second = game.timing_observation().unwrap();
    assert_eq!(second.player, 0);
    assert_ne!(second.operation.event_id, parent.event_id);
    assert_eq!(second.choices[0].source_card, CardId::MasterBaker);
    apply(&mut game, Command::FinishTiming { player: 0 });
    automatic(&mut game);
    finish(&mut game);
    let replayed = game.record().replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
}

#[test]
fn real_master_baker_normal_deal_receipt_survives_save_retry_and_public_record() {
    let mut game = (0..1000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            (game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::MasterBaker)
                && game.round_order[..2].iter().any(|s| s == "major_or_minor")
                && game.round_order[..3].iter().any(|s| s == "sow_and_bake"))
            .then_some(game)
        })
        .expect("a normally dealt E game with early baking spaces");
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::MasterBaker);
    until_turn(&mut game, 2, 0);
    play(&mut game, "major_or_minor", CardId::Fireplace2);
    until_turn(&mut game, 2, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::BeginBake {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index: 4,
            units: 1,
        },
    );
    automatic(&mut game);
    apply(&mut game, Command::FinishBake { player: 0 });
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices.len(), 1);
    assert_eq!(timing.choices[0].source_card, CardId::MasterBaker);
    let saved = serde_json::to_string(&game).unwrap();
    let mut game: Game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: timing.choices[0].key,
    };
    game.apply("master-baker-receipt", command.clone()).unwrap();
    let once = game.clone();
    game.apply("master-baker-receipt", command).unwrap();
    assert_eq!(game, once);
    finish(&mut game);
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find_map(|event| match &event.result {
            Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                if source.card() == CardId::MasterBaker && event.boundary.is_none() =>
            {
                Some((event, goods))
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(receipt.1, &goods(&[(Good::Food, 1)]));
    assert_eq!(
        receipt.0.operation.parent_event_id,
        Some(timing.operation.event_id)
    );
    let record = game.record();
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
}

#[test]
fn classic_card_animal_legacy_rejects_overlap_but_accepts_unaffected_data() {
    fn legacy_record(game: &Game) -> crate::GameRecord {
        let mut value = serde_json::to_value(game.record()).unwrap();
        value.as_object_mut().unwrap().remove("rules_revision");
        serde_json::from_value(value).unwrap()
    }
    fn legacy_snapshot(game: &Game) -> Game {
        let mut value = serde_json::to_value(game).unwrap();
        value.as_object_mut().unwrap().remove("rules_revision");
        serde_json::from_value(value).unwrap()
    }
    let mut game = Game::with_decks(7, 0, vec![Deck::E]).unwrap();
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Stonecutter);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::AnimalYard);
    // Dealt Trough is not an owned modifier; this legacy game is unaffected.
    let unaffected = legacy_record(&game);
    let replayed = unaffected.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.record(), unaffected);
    assert_eq!(replayed.game().state.players, game.state.players);
    let mut admitted = legacy_snapshot(&game);
    admitted.validate().unwrap();
    let unchanged = admitted.clone();
    let last = game.ledger.last().unwrap();
    assert_eq!(
        admitted.apply(&last.id, last.command.clone()).unwrap(),
        last.transition
    );
    assert_eq!(admitted, unchanged);
    let rejected_before = serde_json::to_value(&admitted).unwrap();
    assert!(
        admitted
            .apply(
                "bad-upgrade",
                Command::ChooseAnimal {
                    player: 0,
                    choice: AnimalChoice::Cattle,
                }
            )
            .is_err()
    );
    assert_eq!(serde_json::to_value(&admitted).unwrap(), rejected_before);
    let command = admitted.recommend().unwrap();
    admitted
        .apply("admitted-current-mutation", command)
        .unwrap();
    assert_eq!(
        serde_json::to_value(&admitted).unwrap()["rules_revision"],
        "card-batch-272-v2"
    );
    admitted.validate().unwrap();

    until_turn(&mut game, 3, 0);
    play(&mut game, "starting_player", CardId::DrinkingTrough);
    game.validate().unwrap();
    game.record().replay().unwrap().validate().unwrap();
    let legacy = legacy_record(&game);
    let result = legacy.replay();
    assert!(
        result.is_err(),
        "legacy overlap must be rejected before silent reinterpretation"
    );
    let reason = result.unwrap_err().to_string();
    assert!(
        reason.contains("RUL-037") && reason.contains("101058") && reason.contains("player 0"),
        "{reason}"
    );
    let reason = legacy_snapshot(&game).validate().unwrap_err().to_string();
    assert!(reason.contains("RUL-037"), "{reason}");
    let mut unknown = serde_json::to_value(game.record()).unwrap();
    unknown["rules_revision"] = serde_json::json!("future-rules");
    let unknown: crate::GameRecord = serde_json::from_value(unknown).unwrap();
    assert!(
        unknown
            .replay()
            .unwrap_err()
            .to_string()
            .contains("unsupported rules revision")
    );
    let mut unknown = serde_json::to_value(&game).unwrap();
    unknown["rules_revision"] = serde_json::json!("future-rules");
    let unknown: Game = serde_json::from_value(unknown).unwrap();
    assert!(
        unknown
            .validate()
            .unwrap_err()
            .to_string()
            .contains("unsupported rules revision")
    );

    apply(&mut game, Command::Undo { player: 0 });
    // Administrative saves retain the cancelled old branch; public records do not.
    assert!(
        legacy_snapshot(&game)
            .validate()
            .unwrap_err()
            .to_string()
            .contains("RUL-037")
    );
    legacy_record(&game).replay().unwrap().validate().unwrap();
}

#[test]
fn yard_trough_dealt_minor_payments_mixed_housing_save_retry_undo_record() {
    use crate::farm::{Animal, AnimalPen, AnimalPlacement};
    let seed = 7;
    let mut game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
    assert!(
        [
            CardId::AnimalYard,
            CardId::DrinkingTrough,
            CardId::Stonecutter
        ]
        .iter()
        .all(|id| game.state.card_table.hand(0).unwrap().contains(id))
    );
    let occupation = CardId::Stonecutter;
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", occupation);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::AnimalYard);
    until_turn(&mut game, 3, 0);
    play(&mut game, "starting_player", CardId::DrinkingTrough);
    let paid = game
        .state
        .trace
        .iter()
        .filter(|e| e.stage == Stage::CardBody)
        .filter_map(|e| e.card.as_ref())
        .filter(|f| [CardId::AnimalYard, CardId::DrinkingTrough].contains(&f.card))
        .collect::<Vec<_>>();
    assert_eq!(paid.len(), 2);
    assert!(paid.iter().all(|f| f.payment == goods(&[(Good::Wood, 2)])));
    until_turn(&mut game, 3, 0);
    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::SheepAndFood,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    let before = game.state.clone();
    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Cattle,
        },
    );
    for _ in 0..100 {
        if game.housing_observation().is_some() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let plan = crate::livestock::HousingPlan {
        placements: vec![
            AnimalPlacement {
                pen: AnimalPen::Card {
                    card: CardId::AnimalYard,
                },
                animal: Animal::Sheep,
                count: 1,
            },
            AnimalPlacement {
                pen: AnimalPen::Card {
                    card: CardId::AnimalYard,
                },
                animal: Animal::Cattle,
                count: 1,
            },
        ],
        released: Inventory::new(),
    };
    let choice = Command::ChooseHousing {
        player: 0,
        plan: plan.clone(),
    };
    assert!(game.legal_actions().contains(&choice));
    let accepted = game
        .apply("yard-trough-mixed-choice", choice.clone())
        .unwrap();
    let after = game.clone();
    assert_eq!(
        game.apply("yard-trough-mixed-choice", choice).unwrap(),
        accepted
    );
    assert_eq!(game, after);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].housing, plan.placements);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);

    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Cattle,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    let before_third = game.state.clone();
    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Boar,
        },
    );
    for _ in 0..100 {
        if game.housing_observation().is_some() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let rejected = Command::ChooseHousing {
        player: 0,
        plan: crate::livestock::HousingPlan {
            placements: [Animal::Sheep, Animal::Boar, Animal::Cattle]
                .into_iter()
                .map(|animal| AnimalPlacement {
                    pen: AnimalPen::Card {
                        card: CardId::AnimalYard,
                    },
                    animal,
                    count: 1,
                })
                .collect(),
            released: Inventory::new(),
        },
    };
    assert!(!game.legal_actions().contains(&rejected));
    let unchanged = game.clone();
    assert!(game.apply("trough-cannot-expand-yard", rejected).is_err());
    assert_eq!(game, unchanged);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let recommended = game.housing_observation().unwrap().recommended;
    assert!(recommended.released.is_empty());
    assert!(
        recommended
            .placements
            .iter()
            .any(|placement| placement.pen == AnimalPen::House {} && placement.count == 1)
    );
    let choice = Command::ChooseHousing {
        player: 0,
        plan: recommended,
    };
    let accepted = game
        .apply("yard-third-animal-uses-house", choice.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("yard-third-animal-uses-house", choice.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored
        .apply("yard-third-animal-uses-house", choice)
        .unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    let record = game.record();
    let replayed = record.replay().unwrap();
    replayed.validate().unwrap();
    assert_eq!(replayed.record(), record);
    // Undo keeps internal IDs monotonic; public replay retains the surviving decisions.
    assert_eq!(replayed.game().state.players, game.state.players);
    assert_eq!(replayed.game().state.spaces, game.state.spaces);
    assert_eq!(replayed.game().state.card_table, game.state.card_table);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before_third);
}

#[test]
fn plane_real_hand_conversion_choice_survives_save_and_public_record() {
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::Plane) && hand.contains(&CardId::Cabinetmaker)).then_some(game)
        })
        .expect("a deterministic E/I/K deal contains Plane and Cabinetmaker");
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Cabinetmaker);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Plane);
    for _ in 0..10_000 {
        if game.feeding_observation().is_some_and(|f| f.player == 0) {
            break;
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
                actions.iter().find(
                    |a| matches!(a, Command::Place { space: offered, .. } if offered == space),
                )
            })
            .cloned()
            .expect("a non-animal filler action remains")
        } else {
            game.recommend().expect("progress to the first feeding")
        };
        apply(&mut game, command);
    }
    assert_eq!(game.state.round, 4);
    assert_eq!(game.feeding_observation().unwrap().player, 0);
    let before = game.state.players[0].inventory.clone();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Cabinetmaker,
            recipe_index: 0,
            units: 1,
        },
    );
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.choices[0].source_card, CardId::Plane);
    let saved = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    let command = Command::ChooseEffectOption {
        player: 0,
        key: timing.choices[0].key,
        option: EffectOption::PayThenReceive {
            cost: goods(&[(Good::Wood, 1)]),
            goods: goods(&[(Good::Food, 2)]),
        },
    };
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("bot-plane-choice", command.clone())
        .unwrap();
    automatic(&mut bot_game);
    let bot_completed = bot_game.clone();
    bot_game
        .apply_bot("bot-plane-choice", command.clone())
        .unwrap();
    assert_eq!(bot_game, bot_completed);
    assert!(
        bot_game
            .apply_bot("bot-plane-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        bot_game
            .apply("human-undo-bot-plane", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_completed);
    let bot_saved = serde_json::to_string(&bot_game).unwrap();
    let bot_restored: Game = serde_json::from_str(&bot_saved).unwrap();
    bot_restored.validate().unwrap();
    assert_eq!(bot_restored, bot_game);
    let bot_record = bot_game.record();
    assert!(
        bot_record
            .commands
            .iter()
            .any(|entry| entry.source == CommandSource::Bot
                && matches!(
                    entry.command,
                    RecordDecision::ChooseEffectOption {
                        effect: EffectReference::Ability {
                            source_card: CardId::Plane,
                            ability_index: 0
                        },
                        ..
                    }
                ))
    );
    assert_eq!(bot_record.replay().unwrap().game().state, bot_game.state);
    let outcome = game.apply("real-plane-choice", command.clone()).unwrap();
    assert_eq!(game.apply("real-plane-choice", command).unwrap(), outcome);
    automatic(&mut game);
    assert!(game.feeding_observation().is_some());
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        before[&Good::Wood] - 2
    );
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before.get(&Good::Food).copied().unwrap_or(0) + 4
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|e| matches!(
        e.command,
        RecordDecision::ChooseEffectOption {
            effect: EffectReference::Ability {
                source_card: CardId::Plane,
                ability_index: 0
            },
            ..
        }
    )));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    assert_eq!(bot_game.state, game.state);
}

#[test]
fn conservator_real_hand_direct_renovation_preserves_save_record_retry_and_undo() {
    let mut game = (0..1000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Conservator)
                .then_some(game)
        })
        .expect("a real E/I/K deal contains Conservator");
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::Conservator);
    for _ in 0..20_000 {
        if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(0)
            && game.state.spaces.iter().any(|s| {
                s.id == "renovate_then_improvement" && game.space_occupants(&s.id).is_empty()
            })
        {
            break;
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
                actions.iter().find(
                    |a| matches!(a, Command::Place { space: offered, .. } if offered == space),
                )
            })
            .cloned()
            .expect("a safe filler action remains")
        } else {
            game.recommend()
                .expect("progress to the first renovation action")
        };
        apply(&mut game, command);
    }
    let before_placement = game.state.clone();
    let inventory = game.state.players[0].inventory.clone();
    place(&mut game, "renovate_then_improvement");
    let selected = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        player: 0,
        plan: FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::DirectToStone,
        },
        room_costs: vec![],
    };
    assert!(game.legal_actions().contains(&selected));
    let saved = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    let receipt = game
        .apply("real-direct-renovation", selected.clone())
        .unwrap();
    let selected_once = game.clone();
    assert_eq!(
        game.apply("real-direct-renovation", selected).unwrap(),
        receipt
    );
    assert_eq!(game, selected_once);
    for i in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = if game
            .legal_actions()
            .contains(&Command::FinishAction { player: 0 })
        {
            Command::FinishAction { player: 0 }
        } else {
            game.recommend().expect("finish the selected renovation")
        };
        let saved = serde_json::to_string(&game).unwrap();
        let mut resumed: Game = serde_json::from_str(&saved).unwrap();
        let id = format!("real-renovation-after-{i}");
        let receipt = game.apply(&id, command.clone()).unwrap();
        assert_eq!(resumed.apply(&id, command.clone()).unwrap(), receipt);
        assert_eq!(resumed, game);
        let once = game.clone();
        assert_eq!(game.apply(&id, command).unwrap(), receipt);
        assert_eq!(game, once);
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Stone)
            .copied()
            .unwrap_or(0),
        inventory[&Good::Stone] - 2
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0),
        inventory[&Good::Reed] - 1
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|e| matches!(
        e.command,
        RecordDecision::ChooseFarm {
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::DirectToStone
            },
            ..
        }
    )));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before_placement);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn extra_card_play_real_merchant_save_retry_undo_and_public_record() {
    let cheap = [
        CardId::FishingRod,
        CardId::Spices,
        CardId::WoodenPath,
        CardId::Clogs,
        CardId::BreadPaddle,
    ];
    let mut game = (0..10_000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::Merchant)
                && cheap.iter().filter(|card| hand.contains(card)).count() >= 2)
                .then_some(game)
        })
        .expect("normal E/I/K deal with Merchant and two cheap improvements");
    let minors: Vec<_> = cheap
        .into_iter()
        .filter(|card| game.state.card_table.hand(0).unwrap().contains(card))
        .take(2)
        .collect();
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Merchant);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: minors[0],
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Merchant)
        .unwrap();
    let effect = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let trigger_id = timing.operation.event_id;
    let source_activation = choice.source_activation_event_id;
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        current.apply("merchant-license", effect.clone()).unwrap();
        automatic(current);
        assert!(current.legal_actions().iter().any(
            |command| matches!(command, Command::ChooseCard { card, .. } if *card == minors[1])
        ));
        assert!(
            current
                .observe(1)
                .unwrap()
                .legal_actions
                .iter()
                .all(|command| !matches!(command, Command::ChooseCard { .. }))
        );
        assert_eq!(
            current.observe(0).unwrap().cards.hand,
            current
                .state
                .card_table
                .hand(0)
                .unwrap()
                .iter()
                .copied()
                .collect::<Vec<_>>()
        );
        let nested = serde_json::to_string(current).unwrap();
        *current = serde_json::from_str(&nested).unwrap();
        current.validate().unwrap();
        let play = Command::ChooseCard {
            player: 0,
            card: minors[1],
            cost: CostChoice::Resources,
        };
        current
            .apply("merchant-additional-card", play.clone())
            .unwrap();
        finish(current);
        let completed = current.clone();
        current.apply("merchant-license", effect.clone()).unwrap();
        current.apply("merchant-additional-card", play).unwrap();
        assert_eq!(*current, completed);
        assert_eq!(
            current.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            food_before - 1
        );
        assert_eq!(
            current
                .state
                .trace
                .iter()
                .filter(|event| event.boundary == Some(Boundary::After)
                    && event
                        .card
                        .as_ref()
                        .is_some_and(|fact| fact.card == minors[1]))
                .count(),
            1
        );
        assert!(current.state.lifecycle_trace.iter().any(|event| event.operation.parent_event_id == Some(trigger_id) && matches!(&event.subject, Some(LifecycleSubject::AbilityPayment { source, .. }) if source.card() == CardId::Merchant && Some(source.activation_event_id()) == source_activation)));
        current.validate().unwrap();
        assert_eq!(
            current.record().replay().unwrap().game().state,
            current.state
        );
    }
    assert_eq!(restored, game);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record(), record_before);
}

#[test]
fn extra_card_play_real_writing_desk_nested_save_retry_undo_and_replay() {
    let (mut game, occupations) = (0..10_000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            let hand = game.trusted_private_hand(0).unwrap();
            if !hand.contains(&CardId::WritingDesk) {
                return None;
            }
            let occupations: Vec<_> = hand
                .iter()
                .copied()
                .filter(|card| {
                    *card != CardId::Merchant
                        && *card != CardId::Patron
                        && cards::card(*card).is_ok_and(|definition| {
                            definition.kind == CardKind::Occupation
                                && definition.cost == cards::CardCost::OccupationActionFee
                                && definition.additional_play_cost.is_empty()
                        })
                })
                .take(4)
                .collect();
            (occupations.len() == 4).then_some((game, occupations))
        })
        .expect("a normal E deal includes Writing Desk and four ordinary occupations");
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", occupations[0]);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", occupations[1]);
    until_turn(&mut game, 2, 0);
    place(&mut game, "fishing");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "fishing");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    play(&mut game, "starting_player", CardId::WritingDesk);
    until_turn(&mut game, 4, 0);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: occupations[2],
            cost: CostChoice::Resources,
        },
    );
    for _ in 0..250 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WritingDesk)
        }) {
            break;
        }
        let command = game
            .recommend()
            .expect("normal occupation receipts can resolve");
        apply(&mut game, command);
    }
    let timing = game.timing_observation().unwrap();
    let claim = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WritingDesk)
        .unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: claim.key,
    };
    game.apply("desk-real-claim", command.clone()).unwrap();
    automatic(&mut game);
    assert!(game.legal_actions().contains(&Command::ChooseCard {
        player: 0,
        card: occupations[3],
        cost: CostChoice::Resources,
    }));
    let food_before_extra = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        let extra = Command::ChooseCard {
            player: 0,
            card: occupations[3],
            cost: CostChoice::Resources,
        };
        current.apply("desk-real-extra", extra.clone()).unwrap();
        finish(current);
        let completed = current.clone();
        current.apply("desk-real-claim", command.clone()).unwrap();
        current.apply("desk-real-extra", extra).unwrap();
        assert_eq!(*current, completed);
        assert_eq!(
            current.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            food_before_extra - 2
        );
        assert!(
            current
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&occupations[3])
        );
        assert!(current.state.pending.is_none() && current.state.lifecycle.is_empty());
        assert_eq!(current.decision_player(), Some(1));
        current.validate().unwrap();
        assert_eq!(
            current.record().replay().unwrap().game().state,
            current.state
        );
    }
    assert_eq!(restored, game);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    assert_eq!(restored.record(), record_before);
    restored.validate().unwrap();
}

#[test]
fn brush_real_e_hand_two_food_contributions_batch_bot_save_undo_and_record() {
    let turn = |game: &mut Game, round| {
        for _ in 0..5000 {
            if game.state.round == round
                && game.state.phase == Phase::Work
                && game.state.pending.is_none()
                && game.state.lifecycle.is_empty()
                && game.state.current_player == Some(0)
            {
                return;
            }
            let command = if game.state.phase == Phase::Work
                && game.state.pending.is_none()
                && game.state.lifecycle.is_empty()
            {
                let actions = game.legal_actions();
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
                    actions.iter().find(
                        |action| matches!(action, Command::Place { space: id, .. } if id == space),
                    )
                })
                .cloned()
                .expect("ordinary filler placement")
            } else {
                game.recommend()
                    .expect("normal round and feeding continuation")
            };
            apply(game, command);
        }
        panic!("real Brush batch route did not reach round {round}");
    };
    let mut game = (0..20_000)
        .find_map(|seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::E], None)
                .unwrap()
                .hands;
            if !hands[0].contains(&CardId::GypsyCrock) || !hands[0].contains(&CardId::BrushMaker) {
                return None;
            }
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            game.state
                .spaces
                .iter()
                .any(|s| s.id == "major_or_minor")
                .then_some(game)
        })
        .expect("normal E deal with Crock, Brush and the first-round improvement action");
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    turn(&mut game, 1);
    play(&mut game, "starting_player", CardId::GypsyCrock);
    for (round, equipment) in [(2, CardId::CookingHearth4), (3, CardId::Fireplace2)] {
        turn(&mut game, round);
        place(&mut game, "p5_clay_3");
        finish(&mut game);
        turn(&mut game, round);
        play(&mut game, "major_or_minor", equipment);
    }
    turn(&mut game, 4);
    play(&mut game, "occupation", CardId::BrushMaker);
    // The normal driver leaves animal spaces untouched. Wild Boar is revealed
    // by round 9, so its round-10 accumulation supplies both original inputs.
    turn(&mut game, 10);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "wild_boar");
    assert!(game.housing_observation().is_some());
    let boars = game.state.players[0].inventory[&Good::Boar];
    assert!(boars >= 2);
    let initial_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let batch = Command::ConvertCardBatch {
        player: 0,
        selections: [CardId::Fireplace2, CardId::CookingHearth4]
            .map(|card| CardConversionSelection {
                card,
                recipe_index: cards::card(card)
                    .unwrap()
                    .conversions
                    .iter()
                    .position(|recipe| recipe.input_per_unit.contains_key(&Good::Boar))
                    .unwrap(),
                units: 1,
            })
            .to_vec(),
    };
    let transition = game
        .apply("real-brush-two-pan-batch", batch.clone())
        .unwrap();
    let accepted = game.clone();
    assert_eq!(
        game.apply("real-brush-two-pan-batch", batch).unwrap(),
        transition
    );
    assert_eq!(game, accepted);
    let batch_saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    batch_saved.validate().unwrap();
    assert_eq!(batch_saved, game);
    automatic(&mut game);
    let timing = game
        .timing_observation()
        .expect("batch conversion after window");
    let brush = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::BrushMaker)
        .unwrap();
    assert_eq!(
        brush.effect,
        TimingEffect::StoreConvertedAnimals {
            animal: Good::Boar,
            maximum: 2
        }
    );
    let command = Command::ChooseEffectOption {
        player: 0,
        key: brush.key,
        option: EffectOption::StoreConvertedAnimals { amount: 2 },
    };
    assert!(game.legal_actions().contains(&command));
    let mut bot = game.clone();
    bot.apply_bot("real-brush-two-pan-bot", command.clone())
        .unwrap();
    let bot_saved: Game = serde_json::from_str(&serde_json::to_string(&bot).unwrap()).unwrap();
    bot_saved.validate().unwrap();
    assert_eq!(bot_saved, bot);
    finish(&mut bot);
    let bot_completed = bot.clone();
    bot.apply_bot("real-brush-two-pan-bot", command.clone())
        .unwrap();
    assert_eq!(bot, bot_completed);
    assert_eq!(
        bot.apply_bot("real-brush-bot-undo", Command::Undo { player: 0 }),
        Err(RuleError::BotUndoForbidden)
    );
    assert!(
        bot.apply("real-brush-human-undo-bot", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot, bot_completed);
    let selected = game
        .apply("real-brush-two-pan-store", command.clone())
        .unwrap();
    let accepted = game.clone();
    assert_eq!(
        game.apply("real-brush-two-pan-store", command).unwrap(),
        selected
    );
    assert_eq!(game, accepted);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored, game);
    assert_eq!(bot.state, game.state);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Boar)
            .copied()
            .unwrap_or(0),
        boars - 2
    );
    assert_eq!(
        game.state.players[0].inventory[&Good::Food] - initial_food,
        6
    );
    assert_eq!(game.state.card_animal_states.len(), 1);
    assert_eq!(
        game.state.card_animal_states[0].holding,
        crate::card_animals::CardAnimalHolding::StoredConverted {
            animals: goods(&[(Good::Boar, 2)]),
        }
    );
    let contributions = game
        .state
        .lifecycle_trace
        .iter()
        .find_map(|event| match &event.result {
            Some(LifecycleResult::CardConversionBatch { contributions, .. }) => Some(contributions),
            _ => None,
        })
        .unwrap();
    assert_eq!(contributions.len(), 2);
    assert!(
        contributions
            .iter()
            .all(|c| c.input.get(&Good::Boar) == Some(&1)
                && c.output.get(&Good::Food).copied().unwrap_or(0) > 0)
    );
    for current in [&game, &bot] {
        current.validate().unwrap();
        let record = current.record();
        let replay = record.replay().unwrap();
        replay.validate().unwrap();
        assert_eq!(replay.record(), record);
        assert_eq!(replay.game().state, current.state);
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    game.validate().unwrap();
}

#[test]
fn mendicant_real_hand_final_choice_preserves_save_retry_undo_and_record() {
    let mut game = (0..1000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Mendicant)
                .then_some(game)
        })
        .expect("a real E/I/K deal contains Mendicant");
    play(&mut game, "occupation", CardId::Mendicant);
    for _ in 0..20_000 {
        if game
            .timing_observation()
            .is_some_and(|timing| timing.operation.target == "final-scoring")
        {
            break;
        }
        let actions = game.legal_actions();
        let command = if let Some(feeding) = game.feeding_observation() {
            Command::Feed {
                player: feeding.player,
                food: 0,
            }
        } else if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            ["p5_wood_4", "p5_clay_3", "reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "p5_build_room_or_traveling_players", "starting_player"]
                .iter().find_map(|space| actions.iter().find(|action| matches!(action, Command::Place { space: candidate, .. } if candidate == space))).cloned().expect("filler action")
        } else {
            actions
                .iter()
                .find(|action| {
                    matches!(
                        action,
                        Command::FinishTiming { .. }
                            | Command::FinishAction { .. }
                            | Command::ChooseTravelingPlayers { .. }
                            | Command::FinishBake { .. }
                    )
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|action| matches!(action, Command::Advance))
                })
                .cloned()
                .unwrap_or_else(|| panic!("unexpected final route decision: {actions:?}"))
        };
        apply(&mut game, command);
    }
    let timing = game.timing_observation().expect("Mendicant final choice");
    assert_eq!(timing.operation.target, "final-scoring");
    assert_eq!(timing.choices[0].source_card, CardId::Mendicant);
    let key = timing.choices[0].key;
    let before = game.state.clone();
    let initial = game.state.players[0].begging;
    assert!(initial >= 2);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::DiscardBegging { amount: 2 },
    };
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("bot-mendicant-final-choice", command.clone())
        .unwrap();
    automatic(&mut bot_game);
    assert_eq!(bot_game.state.phase, Phase::GameComplete);
    let bot_completed = bot_game.clone();
    bot_game
        .apply_bot("bot-mendicant-final-choice", command.clone())
        .unwrap();
    assert_eq!(bot_game, bot_completed);
    assert!(
        bot_game
            .apply_bot("bot-mendicant-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        bot_game
            .apply("human-undo-bot-mendicant", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_completed);
    let bot_restored: Game =
        serde_json::from_value(serde_json::to_value(&bot_game).unwrap()).unwrap();
    bot_restored.validate().unwrap();
    assert_eq!(bot_restored, bot_game);
    let bot_record = bot_game.record();
    assert!(bot_record.commands.iter().any(|entry| {
        entry.source == CommandSource::Bot
            && matches!(
                &entry.command,
                crate::record::RecordDecision::ChooseEffectOption {
                    effect: crate::record::EffectReference::Ability {
                        source_card: CardId::Mendicant,
                        ability_index: 0
                    },
                    option: EffectOption::DiscardBegging { amount: 2 },
                    ..
                }
            )
    }));
    let bot_replay = bot_record.replay().unwrap();
    bot_replay.validate().unwrap();
    assert_eq!(bot_replay.game().state, bot_game.state);
    assert_eq!(bot_replay.record(), bot_record);
    let first = game
        .apply("mendicant-final-choice", command.clone())
        .unwrap();
    let duplicate = game
        .apply("mendicant-final-choice", command.clone())
        .unwrap();
    assert_eq!(first, duplicate);
    assert_eq!(
        restored
            .apply("mendicant-final-choice", command.clone())
            .unwrap(),
        first
    );
    let mut during: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for _ in 0..30 {
        if game.state.phase == Phase::GameComplete {
            break;
        }
        let command = game.legal_actions().into_iter().next().unwrap();
        apply(&mut game, command.clone());
        apply(&mut restored, command.clone());
        apply(&mut during, command);
        assert_eq!(restored.state, game.state);
        assert_eq!(during.state, game.state);
    }
    assert_eq!(game.state.phase, Phase::GameComplete);
    assert_eq!(game.state.players[0].begging, initial - 2);
    assert_eq!(
        game.outcome().unwrap().scores[0].begging,
        -((initial - 2) as i32) * 3
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        &entry.command,
        crate::record::RecordDecision::ChooseEffectOption {
            option: EffectOption::DiscardBegging { amount: 2 },
            ..
        }
    )));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(bot_game.state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.state.players[0].begging, initial);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
}

#[test]
fn grocer_real_hand_purchase_save_retry_undo_and_public_record() {
    let mut game = (0..1000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Grocer)
                .then_some(game)
        })
        .expect("normal deal contains Grocer");
    place(&mut game, "occupation");
    let play = game
        .card_choices_for_card_at(0, "occupation", CardId::Grocer)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play);
    automatic(&mut game);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Grocer)
    );
    assert_ne!(game.state.current_player, Some(0));
    let actor = game.state.current_player;
    let before = game.state.clone();
    let before_goods = game.state.players[0].inventory.clone();
    let purchase = game
        .during_ability_choices()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseEffect { player: 0, .. }))
        .unwrap();
    // Accepted normal-deal history: interrupt a foreign ordinary farm choice,
    // then verify snapshot reconstruction shares its accepted-choice barrier.
    let mut foreign_farm = game.clone();
    let foreign_owner = actor.unwrap();
    let foreign_place = foreign_farm
        .legal_actions_for(foreign_owner)
        .unwrap()
        .into_iter()
        .find(|command| matches!(command, Command::Place { space, .. } if space == "plow_field"))
        .expect("foreign player can plow in the first round");
    apply(&mut foreign_farm, foreign_place);
    automatic(&mut foreign_farm);
    let foreign_pending = foreign_farm.state.pending.clone().unwrap();
    assert_eq!(foreign_pending.player, foreign_owner);
    assert!(foreign_pending.granted_action.is_none());
    assert!(
        foreign_farm
            .legal_actions_for(0)
            .unwrap()
            .contains(&purchase)
    );
    apply(&mut foreign_farm, purchase.clone());
    automatic(&mut foreign_farm);
    assert_eq!(foreign_farm.state.pending, Some(foreign_pending));
    assert_eq!(foreign_farm.undo.as_ref().unwrap().actor, 0);
    let before_invalid = foreign_farm.clone();
    assert!(
        foreign_farm
            .apply(
                "real-grocer-invalid-foreign-plow",
                Command::ChooseFarm {
                    wood_substitution: None,
                    construction_payment: None,
                    decline_hedge_keeper: false,
                    wood_carver: None,
                    renovation_cost: None,
                    player: foreign_owner,
                    plan: FarmPlan::Plow {
                        cells: vec![CellId::new(0, 0).unwrap()],
                        source: crate::ploughs::PlowSource::Ordinary,
                    },
                    room_costs: vec![],
                }
            )
            .is_err()
    );
    assert_eq!(foreign_farm, before_invalid);
    apply(
        &mut foreign_farm,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: foreign_owner,
            plan: FarmPlan::Plow {
                cells: vec![CellId::new(4, 2).unwrap()],
                source: crate::ploughs::PlowSource::Ordinary,
            },
            room_costs: vec![],
        },
    );
    automatic(&mut foreign_farm);
    assert_eq!(
        foreign_farm.state.players[foreign_owner]
            .farm
            .fields()
            .len(),
        1
    );
    let foreign_completed = foreign_farm.clone();
    assert!(
        foreign_farm
            .apply(
                "real-grocer-undo-after-foreign-plow",
                Command::Undo { player: 0 }
            )
            .is_err()
    );
    assert_eq!(foreign_farm, foreign_completed);
    foreign_farm
        .validate()
        .expect("accepted foreign-choice barrier must reconstruct in snapshot validation");
    let foreign_saved: Game =
        serde_json::from_str(&serde_json::to_string(&foreign_farm).unwrap()).unwrap();
    foreign_saved.validate().unwrap();
    assert_eq!(foreign_saved, foreign_farm);
    let foreign_record = foreign_farm.record();
    let foreign_replay = foreign_record.replay().unwrap();
    foreign_replay.game().validate().unwrap();
    assert_eq!(foreign_replay.game().state, foreign_farm.state);
    assert_eq!(foreign_replay.record(), foreign_record);
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("bot-grocer-purchase", purchase.clone())
        .unwrap();
    automatic(&mut bot_game);
    let bot_completed = bot_game.clone();
    bot_game
        .apply_bot("bot-grocer-purchase", purchase.clone())
        .unwrap();
    assert_eq!(bot_game, bot_completed);
    assert!(
        bot_game
            .apply_bot("bot-grocer-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        bot_game
            .apply("human-undo-bot-grocer", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_completed);
    let bot_saved = serde_json::to_string(&bot_game).unwrap();
    let bot_restored: Game = serde_json::from_str(&bot_saved).unwrap();
    bot_restored.validate().unwrap();
    assert_eq!(bot_restored, bot_game);
    let bot_record = bot_game.record();
    assert!(
        bot_record
            .commands
            .iter()
            .any(|entry| entry.source == CommandSource::Bot
                && matches!(
                    entry.command,
                    RecordDecision::ChooseEffect {
                        effect: EffectReference::Ability {
                            source_card: CardId::Grocer,
                            ability_index: 0
                        },
                        ..
                    }
                ))
    );
    let bot_replay = bot_record.replay().unwrap();
    bot_replay.game().validate().unwrap();
    assert_eq!(bot_replay.game().state, bot_game.state);
    assert_eq!(bot_replay.record(), bot_record);
    game.apply("real-grocer-purchase", purchase.clone())
        .unwrap();
    let accepted = game.clone();
    game.apply("real-grocer-purchase", purchase.clone())
        .unwrap();
    assert_eq!(game, accepted);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(restored.state, game.state);
    assert_eq!(game.state.current_player, actor);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0),
        before_goods.get(&Good::Reed).copied().unwrap_or(0) + 1
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        before_goods.get(&Good::Food).copied().unwrap_or(0) - 1
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffect {
            effect: EffectReference::Ability {
                source_card: CardId::Grocer,
                ability_index: 0
            },
            ..
        }
    )));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    assert_eq!(bot_game.state, game.state);
    assert_eq!(
        bot_game.observe(0).unwrap().cards.stocks,
        game.observe(0).unwrap().cards.stocks
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, purchase);
    automatic(&mut game);
    assert_eq!(game.state.players, restored.state.players);
    assert_eq!(game.state.current_player, restored.state.current_player);
    assert_eq!(
        game.state.source_ability_uses,
        restored.state.source_ability_uses
    );
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(
        replay.game().state.source_ability_uses,
        game.state.source_ability_uses
    );
    assert_eq!(replay.record(), game.record());
}

#[test]
fn clay_roof_real_e_hand_room_payment_save_retry_undo_and_public_record() {
    let mut game = (0..2000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![cards::Deck::E]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::ClayRoof) && hand.contains(&CardId::Carpenter)).then_some(game)
        })
        .expect("normal E deal with the two printed cards");
    play(&mut game, "occupation", CardId::Carpenter);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::ClayRoof);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    for _ in 0..100 {
        if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(0)
        {
            break;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            actions.iter().find(|a| matches!(a, Command::Place { space, .. } if ["reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood"].contains(&space.as_str()))).cloned().expect("filler leaves the planned Clay space unused")
        } else {
            actions
                .iter()
                .find(|a| {
                    matches!(
                        a,
                        Command::Advance
                            | Command::FinishAction { .. }
                            | Command::ChooseEffect { .. }
                            | Command::ChooseEffectOption { .. }
                    )
                })
                .cloned()
                .expect("automatic continuation")
        };
        apply(&mut game, command);
    }
    assert_eq!(game.state.round, 2);
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    place(&mut game, "build_rooms_or_stables");
    let choice = cards::RoomCostChoice::Modified {
        base_card: Some(CardId::Carpenter),
        substitutions: cards::HouseCostPlan {
            designer: None,
            construction_discount: None,
            contractor_resource: None,
            reed: cards::ReedCostPlan::Roofs { clay: 2, wood: 0 },
            frame: None,
        },
    };
    let selected = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        },
        room_costs: vec![choice],
        renovation_cost: None,
    };
    assert!(game.legal_actions().contains(&selected));
    let saved = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("bot-clay-roof-room", selected.clone())
        .unwrap();
    finish(&mut bot_game);
    bot_game.validate().unwrap();
    let bot_completed = bot_game.clone();
    bot_game
        .apply_bot("bot-clay-roof-room", selected.clone())
        .unwrap();
    assert_eq!(bot_game, bot_completed);
    assert!(
        bot_game
            .apply_bot("bot-roof-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_completed);
    let receipt = game
        .apply("normal-clay-roof-room", selected.clone())
        .unwrap();
    let accepted = game.clone();
    assert_eq!(
        game.apply("normal-clay-roof-room", selected).unwrap(),
        receipt
    );
    assert_eq!(game, accepted);
    let mut stages = Vec::new();
    for step in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let pending = game.state.pending.as_ref().expect("room continuation");
        stages.push(pending.stage);
        let command = if pending.stage == Stage::ActionChoice {
            Command::FinishAction { player: 0 }
        } else {
            Command::Advance
        };
        let mut restored: Game =
            serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        restored.validate().unwrap();
        let id = format!("roof-room-continue-{step}");
        let result = game.apply(&id, command.clone()).unwrap();
        assert_eq!(restored.apply(&id, command.clone()).unwrap(), result);
        assert_eq!(restored, game);
        let completed = restored.clone();
        assert_eq!(restored.apply(&id, command).unwrap(), result);
        assert_eq!(restored, completed);
        game.validate().unwrap();
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    for stage in [
        Stage::FarmBefore,
        Stage::PaymentBefore,
        Stage::PaymentBody,
        Stage::PaymentAfter,
        Stage::FarmBody,
        Stage::FarmAfter,
    ] {
        assert!(stages.contains(&stage), "missing {stage:?} checkpoint");
    }
    assert_eq!(bot_game.state.players[0], game.state.players[0]);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        before.players[0].inventory[&Good::Wood] - 3
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        before.players[0].inventory[&Good::Clay] - 2
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0),
        0
    );
    let record = game.record();
    assert!(record.commands.iter().any(|e| matches!(&e.command, RecordDecision::ChooseFarm { room_costs, .. } if *room_costs == [choice])));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    game.apply("normal-roof-undo", Command::Undo { player: 0 })
        .unwrap();
    game.validate().unwrap();
    assert_eq!(game.state, before);
}

#[test]
fn alpha_hedge_master_awards_one_point_for_the_fence_operation_it_grants() {
    let card = CardId::HedgeMaster;
    let mut game = Game::new(57, 0).unwrap();
    game.state.card_table = CardTable::new([vec![card], vec![], vec![], vec![], vec![]]).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 4), (Good::Food, 2)]);

    place(&mut game, "occupation");
    let play = game
        .card_choices_for_card_at(0, "occupation", card)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play);
    automatic(&mut game);
    let fence = game.legal_actions().into_iter().find(|command| {
        matches!(command, Command::ChooseFarm { plan: FarmPlan::Fence { edges }, .. } if edges.len() == 4)
    }).expect("playing the occupation grants an ordinary fence operation");
    apply(&mut game, fence);
    finish(&mut game);

    assert_eq!(game.state.players[0].farm.fences().len(), 4);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert_eq!(game.calculate_outcome().scores[0].cards, 1);
    assert_eq!(game.state.players[0].workers.iter().flatten().count(), 1);
}

#[test]
fn fence_contracts_real_hedge_keeper_payment_save_retry_undo_and_public_record() {
    let mut game = (0..10_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.round_order[0] == "fences"
                && game
                    .state
                    .card_table
                    .hand(0)
                    .unwrap()
                    .contains(&CardId::HedgeKeeper)
        })
        .expect("normal deal with Hedge Keeper and fences");
    play(&mut game, "occupation", CardId::HedgeKeeper);
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    let before = game.state.clone();
    place(&mut game, "fences");
    let choice = game.legal_actions().into_iter().find(|command| matches!(command,Command::ChooseFarm { plan: FarmPlan::Fence { edges }, .. } if edges.len()==4)).unwrap();
    let saved = serde_json::to_string(&game).unwrap();
    let mut game: Game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    game.apply("real-hedge-fence", choice.clone()).unwrap();
    let selected = game.clone();
    game.apply("real-hedge-fence", choice).unwrap();
    assert_eq!(game, selected);
    finish(&mut game);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    let fact = game
        .state
        .trace
        .iter()
        .find(|event| event.stage == Stage::FarmAfter)
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert_eq!(fact.cost, goods(&[(Good::Wood, 1)]));
    assert_eq!(fact.result.as_ref().unwrap().after.fences().len(), 4);
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    game.validate().unwrap();
}

#[test]
fn fence_contracts_real_mini_hedge_farmer_one_operation_save_retry_undo_and_record() {
    let mut game = (0..10_000)
        .map(|seed| Game::with_decks(seed, 0, vec![cards::Deck::E]).unwrap())
        .find(|game| {
            [CardId::MiniPasture, CardId::HedgeKeeper, CardId::Farmer]
                .iter()
                .all(|card| game.state.card_table.hand(0).unwrap().contains(card))
        })
        .expect("normal deal with Mini Pasture, Hedge Keeper and Farmer");
    play(&mut game, "occupation", CardId::HedgeKeeper);
    until_turn(&mut game, 1, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::Farmer);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    let food = before.players[0].inventory[&Good::Food];
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::MiniPasture,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 2);
    assert!(
        !game
            .state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
    assert!(
        !game
            .legal_actions()
            .contains(&Command::FinishAction { player: 0 })
    );
    let edges: BTreeSet<_> = [CellId::new(4, 2).unwrap(), CellId::new(3, 2).unwrap()]
        .into_iter()
        .flat_map(|cell| cell.edges())
        .collect();
    let choice = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        renovation_cost: None,
        player: 0,
        plan: FarmPlan::Fence {
            edges: edges.into_iter().collect(),
        },
        room_costs: vec![],
    };
    assert!(game.legal_actions().contains(&choice));
    let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    game.validate().unwrap();
    let hedge_activation = game
        .state
        .card_table
        .activation(CardId::HedgeKeeper)
        .unwrap()
        .event_id;
    let work_turn = game.state.pending.as_ref().unwrap().work_turn_event_id;
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("bot-mini-combined-plan", choice.clone())
        .unwrap();
    finish(&mut bot_game);
    let bot_completed = bot_game.clone();
    bot_game
        .apply_bot("bot-mini-combined-plan", choice.clone())
        .unwrap();
    assert_eq!(bot_game, bot_completed);
    assert!(
        bot_game
            .apply_bot("bot-mini-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert!(
        bot_game
            .apply("human-undo-bot-mini", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot_game, bot_completed);
    let usages = serde_json::to_value(&bot_game.state.source_ability_uses).unwrap();
    let hedge_usage = usages
        .as_array()
        .unwrap()
        .iter()
        .find(|usage| usage["use_key"]["activation_event_id"] == hedge_activation)
        .unwrap();
    assert_eq!(hedge_usage["count"], 1);
    assert!(bot_game.source_used_in_turn(
        crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: hedge_activation
        },
        Some(work_turn)
    ));
    let bot_saved = serde_json::to_string(&bot_game).unwrap();
    let bot_restored: Game = serde_json::from_str(&bot_saved).unwrap();
    bot_restored.validate().unwrap();
    assert_eq!(bot_restored, bot_game);
    let bot_record = bot_game.record();
    assert!(
        bot_record
            .commands
            .iter()
            .any(|entry| entry.source == CommandSource::Bot
                && matches!(&entry.command, RecordDecision::ChooseFarm {
            plan: FarmPlan::Fence { edges }, ..
        } if edges.len() == 7))
    );
    let bot_replay = bot_record.replay().unwrap();
    bot_replay.validate().unwrap();
    assert_eq!(bot_replay.game().state, bot_game.state);
    assert_eq!(bot_replay.record(), bot_record);
    game.apply("real-mini-combined-plan", choice.clone())
        .unwrap();
    let selected = game.clone();
    game.apply("real-mini-combined-plan", choice).unwrap();
    assert_eq!(game, selected);
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "fence-build");
    assert_eq!(timing.choices.len(), 1);
    assert_eq!(timing.choices[0].source_card, CardId::Farmer);
    let receipt = Command::ChooseEffect {
        player: 0,
        key: timing.choices[0].key,
    };
    assert!(
        !game
            .state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
    let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    game.validate().unwrap();
    game.apply("real-mini-farmer", receipt.clone()).unwrap();
    let received = game.clone();
    game.apply("real-mini-farmer", receipt).unwrap();
    assert_eq!(game, received);
    automatic(&mut game);
    assert!(game.housing_observation().is_some());
    assert!(
        !game
            .state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
    let housing_saved = serde_json::to_string(&game).unwrap();
    let housing_restored: Game = serde_json::from_str(&housing_saved).unwrap();
    housing_restored.validate().unwrap();
    assert_eq!(housing_restored, game);
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.fences().len(), 7);
    assert_eq!(game.state.players[0].farm.pastures().len(), 2);
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert!(!game.state.players[0].inventory.contains_key(&Good::Cattle));
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::MiniPasture)
    );
    let fence_events: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.stage == Stage::FarmAfter
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.target == "fence-build")
        })
        .collect();
    assert_eq!(fence_events.len(), 1);
    assert!(fence_events[0].farm.as_ref().unwrap().cost.is_empty());
    assert_eq!(
        fence_events[0]
            .farm
            .as_ref()
            .unwrap()
            .result
            .as_ref()
            .unwrap()
            .pasture_change
            .as_ref()
            .unwrap()
            .newly_enclosed
            .len(),
        2
    );
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    assert_eq!(bot_game.state, game.state);
    assert!(game.source_used_in_turn(
        crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: hedge_activation
        },
        Some(work_turn)
    ));
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    game.validate().unwrap();
}

#[test]
fn builders_trowel_real_e_hand_paid_renovation_save_retry_undo_and_record() {
    let mut game = (0..100)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![cards::Deck::E]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::BuildersTrowel)
                .then_some(game)
        })
        .expect("normal E hand includes Trowel");
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::BuildersTrowel);
    let before = game.state.clone();
    let claim = game
        .during_ability_choices()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseEffect { player: 0, .. }))
        .expect("paid claim between actions");
    let receipt = game.apply("real-trowel-claim", claim.clone()).unwrap();
    let saved = serde_json::to_string(&game).unwrap();
    game = serde_json::from_str(&saved).unwrap();
    game.validate().unwrap();
    assert_eq!(game.apply("real-trowel-claim", claim).unwrap(), receipt);
    let renovation = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        },
        room_costs: vec![],
        renovation_cost: None,
    };
    assert!(game.legal_actions().contains(&renovation));
    apply(&mut game, renovation);
    finish(&mut game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        before.players[0].inventory[&Good::Clay] - 2
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0),
        before.players[0].inventory[&Good::Reed] - 1
    );
    assert_eq!(game.state.players[0].workers, before.players[0].workers);
    assert_eq!(game.state.current_player, before.current_player);
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    game.apply("real-trowel-undo", Command::Undo { player: 0 })
        .unwrap();
    game.validate().unwrap();
    assert_eq!(game.state, before);
}

#[test]
fn chief_daughter_real_deal_save_retry_undo_and_private_decline_public_record() {
    let mut game = (0..20_000)
        .map(|seed| Game::new(seed, 0).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Chief)
                && game
                    .state
                    .card_table
                    .hand(1)
                    .unwrap()
                    .contains(&CardId::ChiefDaughter)
        })
        .expect("a normal deal includes Chief and another player's daughter");
    place(&mut game, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Chief,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    let timing = game
        .timing_observation()
        .expect("other player's hand reaction");
    assert_eq!(timing.player, 1);
    let before = game.state.clone();
    let before_record = game.record();
    assert!(
        !serde_json::to_string(&before_record)
            .unwrap()
            .contains("101173")
    );
    game.validate().unwrap();
    let snapshot = serde_json::to_value(&game).unwrap();
    for (field, value) in [
        ("owner", serde_json::json!(2)),
        ("card", serde_json::json!("101172")),
        ("ability_index", serde_json::json!(1)),
    ] {
        let mut altered = snapshot.clone();
        altered["state"]["timing_frames"][0]["hand_bindings"][0][field] = value;
        let altered: Game = serde_json::from_value(altered).unwrap();
        assert!(matches!(
            altered.validate(),
            Err(RuleError::InvalidSnapshot(_))
        ));
    }
    let mut game: Game = serde_json::from_value(snapshot).unwrap();
    game.validate().unwrap();
    let mut declined = game.clone();
    apply(&mut declined, Command::FinishTiming { player: 1 });
    finish(&mut declined);
    let declined_record = declined.record();
    assert!(
        !serde_json::to_string(&declined_record)
            .unwrap()
            .contains("101173")
    );
    let replayed_decline = declined_record.replay().unwrap();
    assert_eq!(replayed_decline.game().state, declined.state);
    for viewer in [0, 2, 3, 4] {
        assert!(
            !serde_json::to_string(&replayed_decline.observe(viewer).unwrap())
                .unwrap()
                .contains("101173")
        );
    }
    let command = Command::ChooseEffect {
        player: 1,
        key: timing.choices[0].key,
    };
    let mut bot_game = game.clone();
    bot_game
        .apply_bot("bot-daughter-claim", command.clone())
        .unwrap();
    game.apply("daughter-claim", command.clone()).unwrap();
    let mut game: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    game.validate().unwrap();
    let accepted = game.clone();
    game.apply("daughter-claim", command).unwrap();
    assert_eq!(game, accepted);
    let food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let choose = Command::ChooseCard {
        player: 1,
        card: CardId::ChiefDaughter,
        cost: CostChoice::Resources,
    };
    bot_game
        .apply_bot("bot-daughter-card", choose.clone())
        .unwrap();
    finish(&mut bot_game);
    let bot_saved: Game = serde_json::from_value(serde_json::to_value(&bot_game).unwrap()).unwrap();
    bot_saved.validate().unwrap();
    assert_eq!(bot_saved, bot_game);
    assert_eq!(
        bot_game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food
    );
    assert!(
        bot_game
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::ChiefDaughter)
    );
    let bot_record = bot_game.record();
    assert!(
        bot_record
            .commands
            .iter()
            .any(|entry| entry.source == CommandSource::Bot
                && matches!(
                    entry.command,
                    RecordDecision::ChooseEffect {
                        effect: record::EffectReference::HandAbility {
                            source_card: CardId::ChiefDaughter,
                            ..
                        },
                        ..
                    }
                ))
    );
    assert_eq!(bot_record.replay().unwrap().game().state, bot_game.state);
    game.apply("daughter-card", choose.clone()).unwrap();
    let mut game: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    game.validate().unwrap();
    let accepted = game.clone();
    game.apply("daughter-card", choose).unwrap();
    assert_eq!(game, accepted);
    for i in 0..100 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        let command = game
            .recommend()
            .expect("resume Chief after the daughter play");
        let mut resumed: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        resumed.validate().unwrap();
        let id = format!("daughter-resume-{i}");
        let receipt = game.apply(&id, command.clone()).unwrap();
        assert_eq!(resumed.apply(&id, command.clone()).unwrap(), receipt);
        assert_eq!(resumed, game);
        let once = game.clone();
        assert_eq!(game.apply(&id, command).unwrap(), receipt);
        assert_eq!(game, once);
        game.validate().unwrap();
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food
    );
    assert_eq!(game.decision_player(), Some(1));
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Chief)
    );
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::ChiefDaughter)
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffect {
            effect: record::EffectReference::HandAbility {
                source_card: CardId::ChiefDaughter,
                ..
            },
            ..
        }
    )));
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
    assert!(matches!(
        game.apply("chief-foreign-undo", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    ));
    apply(&mut game, Command::Undo { player: 1 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), before_record);
    game.validate().unwrap();
}

#[test]
fn keeper_stablemaster_normal_deal_housing_save_retry_undo_public_record() {
    use crate::farm::{Animal, AnimalPen, AnimalPlacement};
    let mut game = (0..2000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::AnimalKeeper)
                && hand.contains(&CardId::Stablemaster)
                && game.round_order[0] == "sheep")
                .then_some(game)
        })
        .expect("ordinary E deal with both housing occupations and early sheep");
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Stablemaster);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::AnimalKeeper);
    until_turn(&mut game, 2, 0);
    place(&mut game, "build_rooms_or_stables");
    let cells = [CellId::new(3, 2).unwrap(), CellId::new(4, 2).unwrap()];
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            renovation_cost: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![],
                stables: cells.to_vec(),
            },
            room_costs: vec![],
        },
    );
    finish(&mut game);
    let played = game
        .state
        .trace
        .iter()
        .filter_map(|event| event.card.as_ref())
        .filter(|fact| [CardId::Stablemaster, CardId::AnimalKeeper].contains(&fact.card))
        .collect::<Vec<_>>();
    assert!(
        played
            .iter()
            .any(|fact| fact.card == CardId::Stablemaster && fact.payment.is_empty())
    );
    assert!(
        played
            .iter()
            .any(|fact| fact.card == CardId::AnimalKeeper
                && fact.payment == goods(&[(Good::Food, 1)]))
    );
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    place(&mut game, "sheep");
    // Initial maximum housing retains all three acquired sheep. Choose the
    // bonus at the other stable, so the saved decision identifies its use.
    automatic(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
    let choice = Command::ChooseHousing {
        player: 0,
        plan: crate::livestock::HousingPlan {
            placements: vec![AnimalPlacement {
                pen: AnimalPen::UnfencedStable { cell: cells[1] },
                animal: Animal::Sheep,
                count: 3,
            }],
            released: Inventory::new(),
        },
    };
    assert!(game.legal_actions().contains(&choice));
    let mut at_choice: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    at_choice.validate().unwrap();
    assert_eq!(at_choice.legal_actions(), game.legal_actions());
    assert_eq!(at_choice.recommend(), game.recommend());
    let accepted = game
        .apply("stablemaster-normal-choice", choice.clone())
        .unwrap();
    assert_eq!(
        at_choice
            .apply("stablemaster-normal-choice", choice.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(at_choice, game);
    let after = game.clone();
    assert_eq!(
        game.apply("stablemaster-normal-choice", choice).unwrap(),
        accepted
    );
    assert_eq!(game, after);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&3));
    assert_eq!(game.state.players[0].housing.len(), 1);
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(&entry.command, RecordDecision::ChooseHousing { plan, .. }
        if plan.placements.iter().any(|p| p.pen == AnimalPen::UnfencedStable { cell: cells[1] } && p.count == 3))));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    // Undo is the enclosing animal-acquisition operation, including its first
    // accepted housing choice, rather than only the final placement body.
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), None);
    game.validate().unwrap();
}

#[test]
fn feed_pellets_normal_deal_conversion_save_retry_undo_and_public_record() {
    let card = CardId::try_from(101338).unwrap();
    let mut game = (0..3000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&card)
                && hand.contains(&CardId::MarketStall)
                && game.round_order[0] == "sheep"
                && game.round_order[..3].contains(&"major_or_minor".into()))
            .then_some(game)
        })
        .expect("normal E hand with Feed Pellets and Market Stall, early sheep and improvement");
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", card);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::MarketStall);
    until_turn(&mut game, 3, 0);
    play(&mut game, "major_or_minor", CardId::Fireplace2);
    until_turn(&mut game, 3, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "sheep");
    // Retain the existing house pet and cook the excess acquisition normally.
    let acquired = game.state.players[0].inventory[&Good::Sheep];
    if acquired > 1 {
        apply(
            &mut game,
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index: 1,
                units: acquired - 1,
            },
        );
        automatic(&mut game);
    }
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    for _ in 0..300 {
        if game
            .feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
        {
            break;
        }
        let command = game.recommend().expect("progress to feeding");
        apply(&mut game, command);
    }
    assert_eq!(game.state.players[0].inventory[&Good::Vegetable], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 1);
    assert!(
        game.state
            .trace
            .iter()
            .filter_map(|event| event.card.as_ref())
            .any(|fact| fact.card == card && fact.payment.is_empty())
    );
    let before = game.state.clone();
    let selected = Command::ConvertCard {
        player: 0,
        card,
        recipe_index: 0,
        units: 1,
    };
    assert!(game.legal_actions().contains(&selected));
    let accepted = game
        .apply("pellets-normal-selection", selected.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("pellets-normal-selection", selected.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    automatic(&mut game);
    automatic(&mut restored);
    assert_eq!(game, restored);
    assert!(game.housing_observation().is_some());
    let cook = Command::ConvertCard {
        player: 0,
        card: CardId::Fireplace2,
        recipe_index: 1,
        units: 1,
    };
    assert!(game.legal_actions().contains(&cook));
    apply(&mut game, cook);
    automatic(&mut game);
    let layout = game.recommend().expect("normal housing");
    apply(&mut game, layout);
    automatic(&mut game);
    assert!(game.feeding_observation().is_some());
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry|matches!(entry.command,RecordDecision::ConvertCard{card:source,recipe_index:0,units:1,..} if source==card)));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    let saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved, game);
    for recipe_index in 0..3 {
        assert!(
            game.card_conversion_quote(0, card, recipe_index, 1)
                .is_err()
        );
    }
    apply(&mut game, Command::Undo { player: 0 });
    // Nested cooking and housing belong to the conversion's single attempt.
    assert_eq!(game.state, before);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, selected);
    automatic(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Sheep], 2);
}

#[test]
fn tenant_brush_real_deal_nested_cooking_save_retry_undo_and_public_record() {
    let mut game = (0..10000)
        .find_map(|seed| {
            let game = Game::new(seed, 0).unwrap();
            let hand = game.state.card_table.hand(0).unwrap();
            (hand.contains(&CardId::TenantFarmer) && hand.contains(&CardId::BrushMaker))
                .then_some(game)
        })
        .expect("normal E/I/K deal includes both occupations");
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::BrushMaker);
    until_turn(&mut game, 4, 0);
    play(&mut game, "major_or_minor", CardId::Fireplace2);
    until_turn(&mut game, 4, 0);
    let before = game.state.clone();
    let record_before = game.record();
    place(&mut game, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::TenantFarmer,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    assert!(game.housing_observation().is_some());
    for good in [Good::Sheep, Good::Boar, Good::Cattle] {
        assert_eq!(game.state.players[0].inventory[&good], 1);
    }
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before.players[0].inventory[&Good::Food] - 1,
        "second occupation pays the ordinary fee"
    );
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|r| r.input_per_unit.contains_key(&Good::Boar))
        .unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 1,
        },
    );
    automatic(&mut game);
    let timing = game
        .timing_observation()
        .expect("Brush reacts inside the borrowed animals' housing");
    assert_eq!(timing.choices[0].source_card, CardId::BrushMaker);
    let key = timing.choices[0].key;
    let saved = serde_json::to_string(&game).unwrap();
    let mut restored: Game = serde_json::from_str(&saved).unwrap();
    restored.validate().unwrap();

    let command = Command::ChooseEffectOption {
        player: 0,
        key,
        option: EffectOption::StoreConvertedAnimals { amount: 1 },
    };
    let mut bot = game.clone();
    assert!(bot.legal_actions().contains(&command));
    bot.apply_bot("brush-bot-store-one", command.clone())
        .unwrap();
    finish(&mut bot);
    let completed_bot = bot.clone();
    bot.apply_bot("brush-bot-store-one", command.clone())
        .unwrap();
    assert_eq!(
        bot, completed_bot,
        "completed retry cannot store the same boar again"
    );
    assert_eq!(
        bot.apply_bot("brush-bot-undo", Command::Undo { player: 0 }),
        Err(RuleError::BotUndoForbidden)
    );
    assert_eq!(bot, completed_bot);
    assert!(
        bot.apply("human-brush-bot-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot, completed_bot);
    let saved_bot: Game = serde_json::from_str(&serde_json::to_string(&bot).unwrap()).unwrap();
    saved_bot.validate().unwrap();
    assert_eq!(saved_bot, bot);
    let bot_replay = bot.record().replay().unwrap();
    bot_replay.validate().unwrap();
    assert_eq!(bot_replay.record(), bot.record());
    assert_eq!(bot_replay.game().state, bot.state);
    let first = game.apply("brush-store-one", command.clone()).unwrap();
    let selected = game.clone();
    assert_eq!(
        game.apply("brush-store-one", command.clone()).unwrap(),
        first
    );
    assert_eq!(game, selected);
    restored.apply("brush-store-one", command).unwrap();
    let mut child: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    child.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    finish(&mut child);
    assert_eq!(
        bot.state, game.state,
        "Bot and Human store and finish housing identically"
    );
    assert_eq!(game, restored);
    assert_eq!(game, child);
    game.validate().unwrap();
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::TenantFarmer)
    );
    assert_eq!(
        game.state.card_animal_states[0].holding,
        crate::card_animals::CardAnimalHolding::StoredConverted {
            animals: goods(&[(Good::Boar, 1)])
        }
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), None);
    let mut early = game.clone();
    let before_return = early.state.clone();
    let repay = early
        .during_ability_choices()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::ReturnAnimals { .. },
                    ..
                }
            )
        })
        .expect("a retained borrowed animal can be returned during play");
    let first = early.apply("early-loan-return", repay.clone()).unwrap();
    let selected = early.clone();
    assert_eq!(early.apply("early-loan-return", repay).unwrap(), first);
    assert_eq!(early, selected);
    let mut early_restored: Game =
        serde_json::from_str(&serde_json::to_string(&early).unwrap()).unwrap();
    early_restored.validate().unwrap();
    finish(&mut early);
    finish(&mut early_restored);
    assert_eq!(early, early_restored);
    early.validate().unwrap();
    assert!(early.record().commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffectOption {
            option: EffectOption::ReturnAnimals { .. },
            ..
        }
    )));
    assert_eq!(early.record().replay().unwrap().game().state, early.state);
    apply(&mut early, Command::Undo { player: 0 });
    assert_eq!(early.state, before_return);
    early.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseEffectOption {
            option: EffectOption::StoreConvertedAnimals { amount: 1 },
            ..
        }
    )));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert_eq!(game.record(), record_before);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.validate().unwrap();
}

#[test]
fn gypsy_crock_real_e_hand_batch_save_retry_undo_and_record() {
    let mut game = (0..2000)
        .map(|seed| Game::with_decks(seed, 0, vec![Deck::E]).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::GypsyCrock)
                && game
                    .state
                    .spaces
                    .iter()
                    .any(|space| space.id == "major_or_minor")
                && game.round_order[1..3].iter().any(|space| space == "sheep")
        })
        .expect("normal E hand with the first-round improvement action");
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::GypsyCrock);
    for (round, equipment) in [(2, CardId::CookingHearth4), (3, CardId::Fireplace2)] {
        until_turn(&mut game, round, 0);
        place(&mut game, "p5_clay_3");
        finish(&mut game);
        until_turn(&mut game, round, 0);
        play(&mut game, "major_or_minor", equipment);
    }
    until_turn(&mut game, 4, 0);
    let before_sheep = game.state.clone();
    place(&mut game, "sheep");
    for _ in 0..100 {
        if game.housing_observation().is_some() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(
        game.state.players[0]
            .inventory
            .get(&Good::Sheep)
            .copied()
            .unwrap_or(0)
            >= 2
    );
    let food_before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let command = Command::ConvertCardBatch {
        player: 0,
        selections: vec![
            CardConversionSelection {
                card: CardId::Fireplace2,
                recipe_index: 1,
                units: 1,
            },
            CardConversionSelection {
                card: CardId::CookingHearth4,
                recipe_index: 1,
                units: 1,
            },
        ],
    };
    game.apply("real-e-crock-batch", command.clone()).unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = restored.clone();
    restored
        .apply("real-e-crock-batch", command.clone())
        .unwrap();
    assert_eq!(restored, accepted);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game.state, restored.state);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            - food_before,
        5
    );
    game.validate().unwrap();
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(&entry.command,
        RecordDecision::ConvertCardBatch { selections, .. } if selections.len() == 2)));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    // The conversion is nested in the sheep placement attempt.
    assert_eq!(game.state, before_sheep);
    assert!(
        !game
            .record()
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::ConvertCardBatch { .. }))
    );
    game.validate().unwrap();
}

#[test]
fn optional_continuation_decline_replays_the_worker_handoff() {
    let mut game = (0..1000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::ClassicStoneCarrier)
                .then_some(game)
        })
        .unwrap();
    play(&mut game, "occupation", CardId::ClassicStoneCarrier);
    until_turn(&mut game, 1, 0);
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker,
            space: "p5_reed_stone_wood".into(),
        },
    );
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(&mut game, Command::Advance);
    }
    assert!(game.state.pending.is_none());
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let replayed = game.record().replay().unwrap();
    let next_command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { .. }))
        .unwrap();
    let mut next = game.clone();
    next.apply("next-placement-after-decline", next_command)
        .unwrap();
    automatic(&mut next);
    assert_eq!(next.record().replay().unwrap().game().state, next.state);
    assert!(
        replayed.game().state.pending.is_none(),
        "declined Stone Carrier must replay through handoff"
    );
    assert_eq!(replayed.game().state, game.state);
}

#[test]
fn i_action_ploughs_real_borrowed_harrow_owner_punner_payment_save_replay_undo() {
    let seed = (0..2000)
        .find(|&seed| {
            let hand = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .clone();
            hand.contains(&CardId::Harrow) && hand.contains(&CardId::Punner)
        })
        .expect("normal I deal contains Harrow and Punner for the same owner");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::Harrow);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Punner);
    until_turn(&mut game, 2, 1);
    let before_borrow = game.state.clone();
    let record_before_borrow = game.record();
    let owner_food = game.state.players[0].inventory[&Good::Food];
    let borrower_food = game.state.players[1].inventory[&Good::Food];
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    automatic(&mut game);
    let borrow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 1,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Plow {
            source: PlowSource::Card {
                card: CardId::Harrow,
            },
            cells: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
        },
    };
    assert!(game.legal_actions().contains(&borrow));
    let receipt = game.apply("real-borrow-harrow", borrow.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("real-borrow-harrow", borrow.clone()).unwrap(),
        receipt
    );
    assert_eq!(game, once);
    let prepared: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    prepared.validate().unwrap();
    assert_eq!(prepared, game);
    for _ in 0..100 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Punner)
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let timing = game
        .timing_observation()
        .expect("borrowed Harrow triggers its owner's Punner");
    assert_eq!(game.decision_player(), Some(0));
    assert_eq!(game.state.players[1].farm.fields().len(), 2);
    assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food + 2);
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        borrower_food - 2
    );
    let source = game
        .state
        .trace
        .iter()
        .filter_map(|event| event.farm.as_ref())
        .find(|fact| {
            fact.result.is_some()
                && fact
                    .plow_source
                    .is_some_and(|source| source.card == CardId::Harrow)
        })
        .unwrap()
        .plow_source
        .unwrap();
    assert_eq!(source.owner, 0);
    assert_eq!(source.acting_player, 1);
    assert_eq!(source.food_fee, 2);
    assert_eq!(
        game.state.plow_uses[&source.activation_event_id].get(&1),
        Some(&1)
    );
    assert_eq!(
        game.state.plow_uses[&source.activation_event_id].get(&0),
        None
    );
    let mut at_reaction: Game =
        serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    at_reaction.validate().unwrap();
    assert_eq!(at_reaction, game);
    let record = game.record();
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
    at_reaction
        .apply("undo-before-owner-punner", Command::Undo { player: 1 })
        .expect("borrower can undo before another player accepts a choice");
    assert_eq!(at_reaction.state, before_borrow);
    assert_eq!(at_reaction.record(), record_before_borrow);
    at_reaction.validate().unwrap();

    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Punner)
        .unwrap()
        .key;
    let before_punner = game.state.clone();
    let record_before_punner = game.record();
    let mut declined = game.clone();
    apply(&mut declined, Command::FinishTiming { player: 0 });
    finish(&mut declined);
    declined.validate().unwrap();
    assert_eq!(declined.state.players[0].farm.fields().len(), 0);
    assert_eq!(declined.state.players[1].farm.fields().len(), 2);
    assert_eq!(
        declined.state.players[0].inventory[&Good::Food],
        owner_food + 2
    );
    assert_eq!(
        declined.record().replay().unwrap().game().state,
        declined.state
    );

    let choose_punner = Command::ChooseEffect { player: 0, key };
    let receipt = game
        .apply("real-owner-punner", choose_punner.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("real-owner-punner", choose_punner).unwrap(),
        receipt
    );
    assert_eq!(game, once);
    let field = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseFarm { player: 0, plan: FarmPlan::Plow { source: PlowSource::Ordinary, cells }, .. } if cells.len() == 1))
        .expect("Punner grants exactly one ordinary field to its owner");
    assert!(game.legal_actions().iter().all(|command| !matches!(
        command,
        Command::ChooseFarm {
            plan: FarmPlan::Plow {
                source: PlowSource::Card { .. },
                ..
            },
            ..
        }
    )));
    let receipt = game.apply("real-punner-field", field.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("real-punner-field", field).unwrap(), receipt);
    assert_eq!(game, once);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let mut owner_undo = saved.clone();
    for _ in 0..100 {
        if owner_undo.state.players[0].farm.fields().len() == 1 {
            break;
        }
        apply(&mut owner_undo, Command::Advance);
    }
    assert_eq!(owner_undo.state.players[0].farm.fields().len(), 1);
    owner_undo
        .apply(
            "undo-owner-punner-before-parent-resumes",
            Command::Undo { player: 0 },
        )
        .expect("Punner owner can undo their granted field before the borrower chooses again");
    assert_eq!(owner_undo.state, before_punner);
    assert_eq!(owner_undo.record(), record_before_punner);
    owner_undo.validate().unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(saved, game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
    assert_eq!(game.state.players[1].farm.fields().len(), 2);
    assert_eq!(
        game.state.players[0].workers,
        before_borrow.players[0].workers
    );
    assert_eq!(
        game.state.players[1].workers[0].as_deref(),
        Some("plow_field")
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], owner_food + 2);
    assert_eq!(
        game.state.plow_uses[&source.activation_event_id].get(&1),
        Some(&1)
    );
    let record = game.record();
    let replayed = record.replay().unwrap();
    assert_eq!(replayed.game().state, game.state);
    assert_eq!(replayed.record(), record);
    let completed = game.clone();
    assert!(
        game.apply(
            "borrower-undo-after-owner-choice",
            Command::Undo { player: 1 }
        )
        .is_err()
    );
    assert_eq!(game, completed);
    let mut completed_owner_undo = saved.clone();
    apply(&mut completed_owner_undo, Command::Undo { player: 0 });
    assert_eq!(completed_owner_undo.state, before_punner);
    assert_eq!(completed_owner_undo.record(), record_before_punner);
    completed_owner_undo.validate().unwrap();
    let next_foreign_choice = saved
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { player, .. } if *player != 0))
        .expect("the next worker placement belongs to another player");
    apply(&mut saved, next_foreign_choice);
    let completed = saved.clone();
    assert!(matches!(
        saved.apply(
            "owner-undo-after-next-foreign-choice",
            Command::Undo { player: 0 }
        ),
        Err(RuleError::UndoUnavailable)
    ));
    assert_eq!(saved, completed);
}

#[test]
fn i_action_ploughs_real_harrow_hand_save_retry_undo_and_public_record() {
    let seed = 1;
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Harrow);
    until_turn(&mut game, 2, 0);
    let before = game.clone();
    place(&mut game, "plow_field");
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Plow {
            source: PlowSource::Card {
                card: CardId::Harrow,
            },
            cells: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
        },
    };
    assert!(game.legal_actions().contains(&command));
    game.apply("normal-i-harrow", command.clone()).unwrap();
    let prepared = game.clone();
    game.apply("normal-i-harrow", command.clone()).unwrap();
    assert_eq!(game, prepared);
    let mut game: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    game.validate().unwrap();
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.fields().len(), 2);
    let completed = game.clone();
    game.apply("normal-i-harrow", command.clone()).unwrap();
    assert_eq!(game, completed);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    restored
        .apply("undo-i-harrow", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before.state);
    place(&mut restored, "plow_field");
    apply(&mut restored, command);
    finish(&mut restored);
    assert_eq!(restored.state.players, game.state.players);
    assert_eq!(restored.state.plow_uses, game.state.plow_uses);
}

#[test]
fn i_building_well_builder_normal_i_hand_save_retry_undo_and_record() {
    let builder = CardId::WellBuilder;
    let mut game = (0..100)
        .map(|seed| Game::with_decks(seed, 0, vec![Deck::I]).unwrap())
        .find(|game| game.state.card_table.hand(0).unwrap().contains(&builder))
        .expect("an ordinary I deal contains Well Builder");
    play(&mut game, "occupation", builder);
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let before = game.state.players[0].clone();
    place(&mut game, "starting_player");
    let command = game
        .card_choices_for_card_at(0, "starting_player", CardId::Well)
        .into_iter()
        .next()
        .expect("shared Well is legal through a minor opportunity");
    let accepted = game.apply("i-well-build", command.clone()).unwrap();
    assert_eq!(game.apply("i-well-build", command).unwrap(), accepted);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), None);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Well)
    );
    assert!(!game.state.card_table.major_supply().contains(&CardId::Well));
    let public = game.record();
    let replay = public.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), public);
    game.apply("i-well-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state.players[0], before);
    assert!(game.state.card_table.owned(0).unwrap().contains(&builder));
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Well)
    );
    assert!(game.state.card_table.major_supply().contains(&CardId::Well));
    game.validate().unwrap();
}

#[test]
fn i_cost_ladder_real_i_hand_payment_save_retry_undo_and_record() {
    let seed = (0..100)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Ladder)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::Ladder);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.state.clone();
    place(&mut game, "build_rooms_or_stables");
    let selected = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        },
        room_costs: vec![cards::RoomCostChoice::Ordinary],
        renovation_cost: None,
    };
    assert!(game.legal_actions().contains(&selected));
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let receipt = game.apply("i-ladder-room", selected.clone()).unwrap();
    assert_eq!(
        restored.apply("i-ladder-room", selected.clone()).unwrap(),
        receipt
    );
    assert_eq!(restored, game);
    let accepted = game.clone();
    assert_eq!(game.apply("i-ladder-room", selected).unwrap(), receipt);
    assert_eq!(game, accepted);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        before.players[0].inventory[&Good::Wood] - 5
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0),
        before.players[0].inventory[&Good::Reed] - 1
    );
    assert!(game.state.trace.iter().any(|e| {
        e.stage == Stage::PaymentBody
            && e.farm
                .as_ref()
                .is_some_and(|f| f.cost == goods(&[(Good::Wood, 5), (Good::Reed, 1)]))
    }));
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    game.apply("i-ladder-room-undo", Command::Undo { player: 0 })
        .unwrap();
    game.validate().unwrap();
    assert_eq!(game.state, before);
}

#[test]
fn i_guest_printed_pass_left_contract() {
    let guest = CardId::try_from(101073).unwrap();
    let definition = cards::card(guest).unwrap();
    assert_eq!(definition.kind, CardKind::MinorImprovement);
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Food, 2)])
        }
    );
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(
        definition.play_disposition,
        cards::PlayDisposition::PassLeft
    );
    assert!(
        serde_json::from_str::<Command>(
            r#"{"type":"place_guest","player":0,"guest":0,"space":"day_laborer"}"#
        )
        .is_ok()
    );
}

#[test]
fn i_guest_real_i_hand_next_round_save_retry_undo_and_public_record() {
    let guest = CardId::Guest;
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&guest)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "starting_player", guest);
    assert!(!game.state.card_table.owned(0).unwrap().contains(&guest));
    assert!(game.state.card_table.hand(1).unwrap().contains(&guest));
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(
        game.state.players[0].guest_workers,
        vec![GuestWorker {
            use_decision: crate::worker_availability::GuestUseDecision::Accepted,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            round: 2,
            space: None
        }]
    );
    assert!(!game.guest_availability(0, 0).unwrap().is_available());
    until_turn(&mut game, 2, 0);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert_eq!(i_guest_feeding_requirement(&game), 4);
    let before = game.state.clone();
    let command = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "day_laborer".into(),
    };
    assert!(game.legal_actions().contains(&command));
    assert!(!game.legal_actions().contains(&Command::Place {
        player: 0,
        worker: 2,
        space: "day_laborer".into()
    }));
    let accepted = game.apply("guest-place", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("guest-place", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        game.state.players[0].guest_workers[0].space, None,
        "preparation does not place or consume the guest"
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut corrupt = restored.clone();
    corrupt.state.players[0].guest_workers[0].round = 3;
    assert!(corrupt.validate().is_err());
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game.state, restored.state);
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("day_laborer")
    );
    assert_eq!(
        game.space_occupants("day_laborer"),
        vec![WorkerPlacement {
            player: 0,
            worker: WorkerRef::Guest { index: 0 }
        }]
    );
    assert_eq!(game.state.players[0].workers, before.players[0].workers);
    assert_eq!(i_guest_feeding_requirement(&game), 4);
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.apply("undo-guest", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    game.apply("guest-place-again", command).unwrap();
    finish(&mut game);
    let replayed = game.record().replay().unwrap();
    assert_eq!(replayed.game().state.players, game.state.players);
    assert_eq!(replayed.game().state.spaces, game.state.spaces);
    assert_eq!(replayed.record(), game.record());
    game.validate().unwrap();
    until_turn(&mut game, 3, 0);
    assert!(game.state.players[0].guest_workers.is_empty());
    assert_eq!(game.state.players[0].workers.len(), 2);
}

fn i_holiday_fixture() -> Game {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::HolidayHouse)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Reed, 2)]);
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::HolidayHouse,
            cost: CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            },
        },
    );
    finish(&mut game);
    game
}

#[test]
fn i_holiday_house_round14_restricts_family_guests_and_turn_progress_only() {
    let mut game = i_holiday_fixture();
    assert_eq!(game.calculate_outcome().scores[0].cards, 8);
    game.state.round = 13;
    assert!(game.worker_availability(0, 1).unwrap().is_available());
    game.state.round = 14;
    game.state.current_player = Some(0);
    game.state.players[0].workers.fill(None);
    game.state.players[0].guest_workers = vec![GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        round: 14,
        space: None,
    }];
    assert!(!game.has_unplaced_worker(0));
    assert!(!game.worker_availability(0, 0).unwrap().is_available());
    assert!(!game.guest_availability(0, 0).unwrap().is_available());
    let before = game.clone();
    assert!(
        game.apply(
            "holiday-family",
            Command::Place {
                player: 0,
                worker: 0,
                space: "day_laborer".into()
            }
        )
        .is_err()
    );
    assert!(
        game.apply(
            "holiday-guest",
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "day_laborer".into()
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    assert!(game.legal_actions().is_empty());
    assert_eq!(i_guest_feeding_requirement(&game), 4);
    assert_eq!(game.calculate_outcome().scores[0].cards, 8);
    game.state.current_player = Some(4);
    game.state.players[4].workers[0] = Some("forest".into());
    game.state.players[4].workers[1] = None;
    game.apply(
        "before-holiday-turn",
        Command::Place {
            player: 4,
            worker: 1,
            space: "day_laborer".into(),
        },
    )
    .unwrap();
    finish(&mut game);
    assert_eq!(
        game.state.current_player,
        Some(1),
        "normal handoff skips the holiday owner"
    );
    game.capture_work_phase_end();
    assert!(game.state.work_phase_facts.players[0].spaces.is_empty());
}

#[test]
fn i_guest_five_family_members_newborn_and_final_round_boundaries() {
    let mut game = Game::new(1, 0).unwrap();
    game.state.round = 14;
    game.state.players[0].workers = vec![None; 5];
    game.state.players[0].newborns.insert(4);
    game.state.players[0].guest_workers = vec![GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        round: 14,
        space: None,
    }];
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(!game.worker_availability(0, 4).unwrap().is_available());
    assert!(!game.can_grow_family(0, "family_growth_without_room"));
    assert_eq!(i_guest_feeding_requirement(&game), 9);
    assert_eq!(game.calculate_outcome().scores[0].family, 15);
    game.state.players[0].workers.fill(Some("forest".into()));
    game.state.players[0].guest_workers[0].space = Some("day_laborer".into());
    game.capture_work_phase_end();
    assert_eq!(game.state.work_phase_facts.players[0].spaces.len(), 5);
    game.state.players[0].newborns.clear();
    game.capture_work_phase_end();
    assert_eq!(game.state.work_phase_facts.players[0].spaces.len(), 6);
    assert_eq!(
        cards::on_play(CardId::Guest, 14).unwrap(),
        vec![cards::Effect::CreateGuest {
            source: CardId::Guest,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            round: 15
        }]
    );
}

fn i_guest_feeding_requirement(game: &Game) -> u32 {
    let mut feeding = game.clone();
    feeding.state.lifecycle.clear();
    feeding
        .state
        .lifecycle
        .push_back(rounds::LifecycleStep::new(
            Phase::Harvest,
            game.state.round,
            &OperationRef {
                event_id: game.state.round_context.work_id,
                parent_event_id: None,
                target: "feeding".into(),
            },
            None,
            Some(0),
            rounds::LifecycleEffect::AwaitFeed { player: 0 },
        ));
    feeding.observe(0).unwrap().feeding.unwrap().required
}

#[test]
fn i_holiday_house_normal_i_cost_save_retry_undo_and_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::HolidayHouse)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    place(&mut game, "starting_player");
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::HolidayHouse,
        cost: CostChoice::ResourceAlternative {
            goods: goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
        },
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game.apply("build-holiday-house", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("build-holiday-house", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game.state, restored.state);
    assert_eq!(game.calculate_outcome().scores[0].cards, 8);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        before.players[0].inventory[&Good::Wood] - 3
    );
    assert!(!game.state.players[0].inventory.contains_key(&Good::Reed));
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.apply("undo-holiday-house", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    let replayed = game.record().replay().unwrap();
    assert_eq!(replayed.game().state.players, before.players);
    assert_eq!(replayed.game().state.spaces, before.spaces);
    game.validate().unwrap();
}

#[test]
fn i_holiday_house_final_round_start_skips_owner_and_keeps_two_harvests() {
    let mut game = i_holiday_fixture();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 {
            vec![CardId::HolidayHouse, CardId::Dovecote]
        } else {
            vec![]
        }
    }))
    .unwrap();
    for (card, cost, round, activation) in [
        (
            CardId::HolidayHouse,
            CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            },
            1,
            90_000,
        ),
        (CardId::Dovecote, CostChoice::Resources, 13, 90_001),
    ] {
        let inventory = goods(&[(Good::Wood, 3), (Good::Reed, 2), (Good::Stone, 2)]);
        let prepared = game
            .state
            .card_table
            .prepare_play(0, card, &inventory, cost, None, round)
            .unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    game.state.round = 13;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(None);
    }
    game.state.players[0].guest_workers = vec![GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        round: 14,
        space: None,
    }];
    for _ in 0..500 {
        if game.state.round == 14
            && game.state.phase == Phase::Work
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|a| matches!(a, Command::Feed { food: 0, .. }))
            .cloned()
            .or_else(|| game.recommend())
            .unwrap();
        apply(&mut game, command);
    }
    assert_eq!(game.state.round, 14);
    assert_eq!(game.state.phase, Phase::Work);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&1),
        "Dovecote round14 start food is received despite no work participation"
    );
    assert_eq!(
        game.state.players[0].begging, 4,
        "round13 harvest still feeds two family members"
    );
    for _ in 0..1000 {
        if game.state.phase == Phase::GameComplete {
            break;
        }
        let actions = game.legal_actions();
        let command = actions
            .iter()
            .find(|a| matches!(a, Command::Feed { food: 0, .. }))
            .cloned()
            .or_else(|| game.recommend())
            .unwrap();
        apply(&mut game, command);
    }
    assert_eq!(game.state.phase, Phase::GameComplete);
    assert_eq!(
        game.state.players[0].begging, 8,
        "round14 harvest feeds the family again, with no guest food"
    );
    assert!(game.state.players[0].guest_workers.is_empty());
    assert!(game.state.work_phase_facts.players[0].spaces.is_empty());
    assert_eq!(game.state.outcome.as_ref().unwrap().scores[0].cards, 10);
}

#[test]
fn i_holiday_house_actual_quotes_preserve_card_cost_alternatives_and_deadline() {
    let inventory = goods(&[(Good::Wood, 3), (Good::Clay, 3), (Good::Reed, 2)]);
    let mut context = cards::PlayContext {
        inventory: &inventory,
        owned_cards: &[],
        occupations: 0,
        other_player_occupations: &[],
        farm: cards::FarmFacts::default(),
        occupation_food_cost: None,
        round: 13,
    };
    for material in [Good::Wood, Good::Clay] {
        let payment = goods(&[(material, 3), (Good::Reed, 2)]);
        assert_eq!(
            cards::quote_play(
                CardId::HolidayHouse,
                &context,
                CostChoice::ResourceAlternative {
                    goods: payment.clone()
                }
            )
            .unwrap()
            .pay,
            payment
        );
    }
    context.round = 14;
    assert_eq!(
        cards::quote_play(
            CardId::HolidayHouse,
            &context,
            CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 3), (Good::Reed, 2)])
            }
        ),
        Err(cards::CardError::PrerequisiteNotMet)
    );
    assert_eq!(
        cards::on_play(CardId::Guest, 0),
        Err(cards::CardError::InvalidRound)
    );
}

#[test]
fn i_lasso_printed_contract() {
    let id = CardId::try_from(101088).unwrap();
    let definition = cards::card(id).unwrap();
    assert_eq!(definition.kind, CardKind::MinorImprovement);
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Reed, 1)])
        }
    );
    assert_eq!(definition.printed_points, 0);
}

fn i_lasso_to_handoff(game: &mut Game) {
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::Handoff)
        {
            return;
        }
        let command = if game.housing_observation().is_some() {
            game.recommend().unwrap()
        } else {
            game.legal_actions()
                .into_iter()
                .find(|a| matches!(a, Command::Advance))
                .unwrap_or_else(|| panic!("handoff needs explicit resolution: round={} phase={:?} pending={:?} timing={:?} actions={:?}", game.state.round, game.state.phase, game.state.pending.as_ref().map(|p| (&p.space, p.stage)), game.timing_observation(), game.legal_actions()))
        };
        apply(game, command);
    }
    panic!("handoff not reached");
}

#[test]
fn i_lasso_either_person_qualifies_guests_and_excludes_five_player_animal_action() {
    let owned = [CardId::Lasso].into_iter().collect();
    assert!(
        cards::person_pair_card(
            &owned,
            cards::PersonPlacementDestination::ActionSpace("sheep"),
            cards::PersonPlacementDestination::ActionSpace("day_laborer"),
            &[],
            None
        )
        .is_some()
    );
    assert!(
        cards::person_pair_card(
            &owned,
            cards::PersonPlacementDestination::ActionSpace("day_laborer"),
            cards::PersonPlacementDestination::ActionSpace("cattle"),
            &[],
            None
        )
        .is_some()
    );
    assert!(
        cards::person_pair_card(
            &owned,
            cards::PersonPlacementDestination::ActionSpace("p5_take_animals"),
            cards::PersonPlacementDestination::ActionSpace("day_laborer"),
            &[],
            None
        )
        .is_none()
    );
    let mut game = i_lasso_real_played();
    game.state.players[0].workers.resize(4, None);
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: crate::worker_availability::GuestPlacementTiming::Ordinary,
        round: game.state.round,
        space: None,
    });
    let mut guest_first = game.clone();
    apply(
        &mut guest_first,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "sheep".into(),
        },
    );
    i_lasso_to_handoff(&mut guest_first);
    assert!(guest_first.legal_actions().contains(&Command::Place {
        player: 0,
        worker: 0,
        space: "day_laborer".into()
    }));
    let mut newborn = game.clone();
    newborn.state.players[0].newborns.extend([1, 2, 3]);
    apply(
        &mut newborn,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sheep".into(),
        },
    );
    i_lasso_to_handoff(&mut newborn);
    assert!(
        newborn
            .legal_actions()
            .iter()
            .all(|command| !matches!(command, Command::Place { .. }))
    );
    assert!(newborn.legal_actions().contains(&Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "day_laborer".into()
    }));

    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    i_lasso_to_handoff(&mut game);
    let actions = game.legal_actions();
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, Command::Place { space, .. } if space == "sheep"))
    );
    assert!(
        actions
            .iter()
            .all(|a| !matches!(a, Command::Place { space, .. } | Command::PlaceGuest { space, .. } if space == "p5_take_animals"))
    );
    assert!(!actions.contains(&Command::Place {
        player: 0,
        worker: 1,
        space: "grain_seeds".into()
    }));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "sheep".into(),
        },
    );
    i_lasso_to_handoff(&mut game);
    assert_eq!(
        game.legal_actions(),
        vec![Command::Advance],
        "two family turns cannot chain a third"
    );
    apply(&mut game, Command::Advance);
    assert_eq!(game.state.current_player, Some(1));
    game.state.current_player = Some(0);
    crate::schedule_round_space_for_test(&mut game, "wild_boar");
    game.state.spaces.push(round_space("wild_boar"));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 2,
            space: "wild_boar".into(),
        },
    );
    i_lasso_to_handoff(&mut game);
    assert!(game.legal_actions().contains(&Command::Place {
        player: 0,
        worker: 3,
        space: "grain_seeds".into()
    }));
}

fn i_lasso_real_played() -> Game {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Lasso)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Lasso);
    until_turn(&mut game, 3, 0);
    game
}

#[test]
fn i_lasso_normal_i_save_retry_undo_and_public_record() {
    let mut game = i_lasso_real_played();
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    i_lasso_to_handoff(&mut game);
    assert_eq!(game.optional_continuation_player(), Some(0));
    let command = Command::Place {
        player: 0,
        worker: 1,
        space: "sheep".into(),
    };
    let accepted = game.apply("lasso-second", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("lasso-second", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        game.state.players[0].workers[1], None,
        "preparation alone does not place the second person"
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game.state, restored.state);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    game.apply("undo-lasso", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    i_lasso_to_handoff(&mut game);
    game.apply("lasso-second-again", command).unwrap();
    finish(&mut game);
    let replayed = game.record().replay().unwrap();
    assert_eq!(replayed.game().state.players, game.state.players);
    assert_eq!(replayed.game().state.spaces, game.state.spaces);
    assert_eq!(replayed.record(), game.record());
}

#[test]
fn i_lasso_can_pair_the_turn_that_plays_it_and_decline_is_recorded() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Lasso)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Lasso,
            cost: CostChoice::Resources,
        },
    );
    i_lasso_to_handoff(&mut game);
    assert!(game.legal_actions().contains(&Command::Place {
        player: 0,
        worker: 1,
        space: "sheep".into()
    }));
    apply(&mut game, Command::Advance);
    assert_eq!(game.state.current_player, Some(1));
    assert!(matches!(
        game.record().commands.last().unwrap().command,
        RecordDecision::Continue { player: 0 }
    ));
}

#[test]
fn i_taster_printed_contract() {
    let id = CardId::try_from(101260).unwrap();
    let d = cards::card(id).unwrap();
    assert_eq!(d.kind, CardKind::Occupation);
    assert_eq!(cards::metadata(id).min_players, Some(4));
    assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(d.printed_points, 0);
}

fn i_taster_until_offer(game: &mut Game) {
    for _ in 0..1000 {
        if game
            .timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::Taster))
        {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "forest",
                "p5_wood_4",
                "p5_clay_3",
                "clay_pit",
                "reed_bank",
                "fishing",
                "day_laborer",
                "grain_seeds",
                "p5_reed_stone_wood",
                "p5_build_room_or_traveling_players",
            ]
            .iter()
            .find_map(|id| {
                actions
                    .iter()
                    .find(|a| matches!(a,Command::Place {space,..} if space==id))
            })
            .cloned()
            .unwrap()
        } else {
            actions
                .iter()
                .filter(|a| matches!(a, Command::Feed { .. }))
                .max_by_key(|a| match a {
                    Command::Feed { food, .. } => *food,
                    _ => 0,
                })
                .or_else(|| {
                    actions.iter().find(|a| {
                        matches!(
                            a,
                            Command::Advance
                                | Command::ChooseTravelingPlayers { .. }
                                | Command::FinishTiming { .. }
                                | Command::ChooseEffect { .. }
                        )
                    })
                })
                .cloned()
                .unwrap()
        };
        apply(game, command);
    }
    panic!("Taster round-start offer not reached");
}

#[test]
fn i_taster_normal_i_round_start_save_retry_undo_and_public_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Taster)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 1, vec![Deck::I]).unwrap();
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Taster);
    i_taster_until_offer(&mut game);
    assert_eq!(game.state.round, 2);
    assert_eq!(game.state.round_starting_player, 1);
    let before = game.state.clone();
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Taster)
        .unwrap()
        .key;
    let command = Command::ChooseEffect { player: 0, key };
    let accepted = game.apply("taster-choose", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("taster-choose", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(game.early_work_turn_player(), None);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for _ in 0..100 {
        if game.early_work_turn_player() == Some(0) {
            break;
        }
        apply(&mut game, Command::Advance);
        apply(&mut restored, Command::Advance);
    }
    assert_eq!(game.state, restored.state);
    assert_eq!(game.early_work_turn_player(), Some(0));
    let paid: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    paid.validate().unwrap();
    assert_eq!(paid.state, game.state);
    let mut corrupt = paid;
    corrupt.state.round_context.early_work_turns =
        std::collections::VecDeque::from([crate::early_work_turns::EarlyWorkTurn::Taster {
            player: 1,
        }]);
    assert!(corrupt.validate().is_err());
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            + 1,
        before.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
    );
    game.apply("taster-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(game.state, before);
    game.apply("taster-again", command).unwrap();
    until_turn(&mut game, 2, 0);
    assert_eq!(game.early_work_turn_player(), Some(0));
    place(&mut game, "day_laborer");
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.early_work_turn_player(), None);
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.spaces, game.state.spaces);
    assert_eq!(replay.record(), game.record());
    game.validate().unwrap();
}

#[test]
fn net_fisherman_normal_i_home_claim_save_retry_undo_and_record() {
    let mut game = (0..1000)
        .map(|seed| Game::with_decks(seed, 0, vec![Deck::I]).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::NetFisherman)
        })
        .unwrap();
    play(&mut game, "occupation", CardId::NetFisherman);
    // Complete one real work phase, leaving Fishing for the delayed card claim.
    for _ in 0..500 {
        if game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|c| c.source_card == CardId::NetFisherman)
        }) {
            break;
        }
        let actions = game.legal_actions();
        let command = if game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            let preferences: &[&str] = if game.state.current_player == Some(0) {
                &["p5_reed_stone_wood"]
            } else {
                &[
                    "p5_wood_4",
                    "p5_clay_3",
                    "reed_bank",
                    "clay_pit",
                    "forest",
                    "day_laborer",
                    "grain_seeds",
                    "starting_player",
                ]
            };
            preferences.iter().find_map(|space| actions.iter().find(|a| matches!(a, Command::Place { space: candidate, .. } if candidate == space))).cloned().unwrap()
        } else {
            actions
                .iter()
                .find(|a| {
                    matches!(
                        a,
                        Command::FinishAction { .. } | Command::FinishTiming { .. }
                    )
                })
                .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
                .cloned()
                .unwrap()
        };
        apply(&mut game, command);
    }
    let timing = game.timing_observation().expect("return-home card claim");
    assert_eq!(timing.operation.target, "return-home-phase");
    assert_eq!(game.state.round, 1);
    assert!(
        game.state
            .players
            .iter()
            .all(|p| p.workers.iter().all(Option::is_none))
    );
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::NetFisherman)
        .unwrap()
        .clone();
    assert_eq!(choice.effect, TimingEffect::ClaimFishingFood { food: 1 });
    let mut before_play_take = game.clone();
    let mut take = before_play_take
        .state
        .trace
        .iter()
        .find(|entry| entry.stage == Stage::GoodsTakeBody && entry.actor == 0)
        .unwrap()
        .clone();
    before_play_take
        .state
        .trace
        .retain(|entry| !(entry.stage == Stage::GoodsTakeBody && entry.actor == 0));
    let card_body = before_play_take
        .state
        .trace
        .iter()
        .position(|entry| entry.stage == Stage::CardBody && entry.actor == 0)
        .unwrap();
    take.operation.as_mut().unwrap().event_id = u64::MAX;
    before_play_take.state.trace.insert(card_body, take);
    assert_eq!(
        before_play_take.fishing_claim_food(
            0,
            CardId::NetFisherman,
            choice.source_activation_event_id
        ),
        None,
        "eligibility uses actual trace order rather than allocated event IDs"
    );
    let before = game.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let accepted = game.apply("normal-net-claim", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-net-claim", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    // Stop before the next full phase; the claim itself is the undoable choice.
    for candidate in [&mut game, &mut restored] {
        for _ in 0..30 {
            if candidate.state.players[0].inventory[&Good::Food] == food + 1 {
                break;
            }
            apply(candidate, Command::Advance);
        }
    }
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
    game.validate().unwrap();
    let mut settled = game.clone();
    for _ in 0..100 {
        if !settled.automatic_advance_available() {
            break;
        }
        apply(&mut settled, Command::Advance);
    }
    let record = settled.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == settled.state,
        "semantic replay reproduces the stable next decision"
    );
    assert_eq!(replay.record(), record);
    game.apply("normal-net-undo", Command::Undo { player: 0 })
        .unwrap();
    game.validate().unwrap();
    assert!(
        game.state == before.state,
        "claim Undo restores its return-home choice"
    );
}

#[test]
fn i_resource_buyers_normal_i_foreign_purchase_save_retry_undo_and_record() {
    let mut game = (0..1000)
        .map(|seed| Game::with_decks(seed, 0, vec![Deck::I]).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::WoodBuyer)
        })
        .unwrap();
    play(&mut game, "occupation", CardId::WoodBuyer);
    assert_eq!(game.state.current_player, Some(1));
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    automatic(&mut game);
    let choice = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|c| c.source_card == CardId::WoodBuyer)
        .unwrap();
    let before = game.state.clone();
    let buyer_food = game.state.players[0].inventory[&Good::Food];
    let seller_food = game.state.players[1].inventory[&Good::Food];
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let accepted = game.apply("normal-wood-purchase", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-wood-purchase", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Food], buyer_food - 1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        seller_food + 1
    );
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&2));
    game.validate().unwrap();
    let record = game.record();
    let public = serde_json::to_string(&record).unwrap();
    assert!(public.contains("101234"));
    assert!(!public.contains("activation_event_id"));
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert!(
        replay.game().state == game.state,
        "public buyer reference reproduces interrupted seller action"
    );
    assert_eq!(replay.record(), record);
    game.apply("normal-purchase-undo", Command::Undo { player: 0 })
        .unwrap();
    game.validate().unwrap();
    assert!(
        game.state == before,
        "buyer Undo restores seller's original receive.before opportunity"
    );
}

#[test]
fn net_fisherman_scholar_round_start_play_qualifies_after_real_work_reed() {
    let mut game = (0..30_000)
        .map(|seed| Game::with_decks(seed, 0, vec![Deck::I, Deck::K]).unwrap())
        .find(|game| {
            let hand = game.state.card_table.hand(0).unwrap();
            hand.contains(&CardId::Scholar) && hand.contains(&CardId::NetFisherman)
        })
        .expect("a real dealt Scholar and Net Fisherman hand");
    for _ in 0..2 {
        game.state.players[0].farm = game.state.players[0]
            .farm
            .clone()
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
    }
    play(&mut game, "occupation", CardId::Scholar);
    until_hand_state(&mut game, |game| {
        game.state.round == 2
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Scholar)
            })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "round");
    assert_eq!(timing.boundary, Boundary::Start);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Scholar)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    automatic(&mut game);
    let play_net = Command::ChooseCard {
        player: 0,
        card: CardId::NetFisherman,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&play_net));
    apply(&mut game, play_net);
    for _ in 0..600 {
        if game.state.lifecycle_trace.iter().any(|event| {
            event.round == 2
                && event.operation.target == "return-home-phase"
                && event.boundary == Some(Boundary::End)
        }) {
            break;
        }
        let actions = game.legal_actions();
        let command = if game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            let reed = (game.state.current_player == Some(0)).then(|| {
                actions.iter().find(|command| matches!(command, Command::Place { space, .. } if space == "p5_reed_stone_wood"))
            }).flatten();
            reed.or_else(|| {
                ["p5_wood_4", "p5_clay_3", "forest", "reed_bank", "clay_pit", "day_laborer", "grain_seeds", "starting_player", "p5_build_room_or_traveling_players"]
                    .iter().find_map(|space| actions.iter().find(|command| matches!(command, Command::Place { space: candidate, .. } if candidate == space)))
            }).cloned().expect("a filler action leaving Fishing untouched")
        } else {
            actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::FinishAction { .. }
                            | Command::FinishTiming { .. }
                            | Command::ChooseTravelingPlayers { .. }
                    )
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|command| matches!(command, Command::Advance))
                })
                .cloned()
                .expect("automatic round continuation")
        };
        apply(&mut game, command);
    }
    let activation = game
        .state
        .card_table
        .activation(CardId::NetFisherman)
        .unwrap();
    assert_eq!(activation.round, 2);
    let played =
        game.state
            .trace
            .iter()
            .position(|entry| {
                entry.stage == Stage::CardBody
                    && entry
                        .operation
                        .as_ref()
                        .is_some_and(|operation| operation.event_id == activation.event_id)
                    && entry.card.as_ref().is_some_and(|card| {
                        card.card == CardId::NetFisherman && card.result.is_some()
                    })
            })
            .unwrap();
    assert!(
        played < game.state.round_context.work_trace_start,
        "Scholar's successful play precedes work-phase start"
    );
    assert!(
        game.state.trace[game.state.round_context.work_trace_start..]
            .iter()
            .any(|entry| {
                entry.stage == Stage::GoodsTakeBody
                    && entry.actor == 0
                    && entry.goods.iter().any(|bundle| {
                        bundle.base && bundle.goods.get(&Good::Reed).copied().unwrap_or(0) > 0
                    })
            })
    );
    assert!(
        game.state
            .players
            .iter()
            .all(|player| player.workers.iter().all(Option::is_none))
    );
    let food = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "fishing")
        .unwrap()
        .accumulation
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert!(food > 0, "the real work phase leaves residual Fishing food");
    assert!(
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "return-home-phase"
                && timing.boundary == Boundary::End
                && timing.choices.iter().any(|choice| {
                    choice.source_card == CardId::NetFisherman
                        && choice.effect == TimingEffect::ClaimFishingFood { food }
                })
        }),
        "Scholar's round-start play qualifies for the later real reed action"
    );
}

#[test]
fn fence_deliveryman_normal_i_deal_save_retry_undo_and_public_record() {
    let seed = (0..10_000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::FenceDeliveryman)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    let before = game.state.clone();
    place(&mut game, "occupation");
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::FenceDeliveryman,
        cost: CostChoice::Resources,
    };
    let result = game.apply("fence-delivery-play", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("fence-delivery-play", command).unwrap(), result);
    assert_eq!(game, once);
    automatic(&mut game);
    finish(&mut game);
    assert_eq!(game.state.card_table.reservations().count(), 2);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    apply(&mut restored, Command::Undo { player: 0 });
    restored.validate().unwrap();
    assert_eq!(restored.state.players[0], before.players[0]);
    assert!(restored.state.card_table.reservations().next().is_none());
    let record = restored.record();
    assert_eq!(record.replay().unwrap().record(), record);
}

#[test]
fn fence_placer_normal_i_hand_marker_and_fences_save_retry_undo_public_record() {
    let seed = (0..10_000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::FencePlacer)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "occupation");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FencePlacer,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    assert!(game.fence_marker_choice_observation().is_some());
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let marker = Command::ChooseFenceMarker {
        player: 0,
        source_card: CardId::FencePlacer,
        space: "day_laborer".into(),
    };
    let result = restored
        .apply("fence-placer-marker", marker.clone())
        .unwrap();
    let once = restored.clone();
    assert_eq!(
        restored.apply("fence-placer-marker", marker).unwrap(),
        result
    );
    assert_eq!(restored, once);
    finish(&mut restored);
    assert_eq!(
        restored.observe(1).unwrap().cards.fence_markers[0].as_deref(),
        Some("day_laborer")
    );
    until_turn(&mut restored, 2, 0);
    let before = restored.state.clone();
    place(&mut restored, "day_laborer");
    let timing = restored.timing_observation().unwrap();
    assert_eq!(timing.boundary, Boundary::End);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::FencePlacer)
        .unwrap()
        .key;
    apply(&mut restored, Command::ChooseEffect { player: 0, key });
    let command = restored.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Fence { edges }, .. } if edges.len() == 4)).unwrap();
    let result = restored
        .apply("fence-placer-build", command.clone())
        .unwrap();
    let once = restored.clone();
    assert_eq!(
        restored.apply("fence-placer-build", command).unwrap(),
        result
    );
    assert_eq!(restored, once);
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&restored).unwrap()).unwrap();
    saved.validate().unwrap();
    finish(&mut saved);
    assert_eq!(saved.state.players[0].farm.fences().len(), 4);
    let record = saved.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, saved.state);
    assert!(
        record
            .commands
            .iter()
            .any(|entry| matches!(entry.command, RecordDecision::ChooseFenceMarker { .. }))
    );
    apply(&mut saved, Command::Undo { player: 0 });
    saved.validate().unwrap();
    assert_eq!(saved.state, before);
    let record = saved.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.record(), record);
    assert_eq!(replay.game().state.players, saved.state.players);
    assert_eq!(
        replay.game().state.card_table.fence_marker(0),
        Some("day_laborer")
    );
}

fn until_turn_on_spaces(game: &mut Game, round: u8, player: usize, spaces: &[&str]) {
    for _ in 0..1000 {
        if game.state.round == round
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(player)
        {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            spaces
                .iter()
                .find_map(|id| {
                    actions
                        .iter()
                        .find(|a| matches!(a, Command::Place {space, ..} if space==id))
                })
                .cloned()
                .expect("filler action exists")
        } else {
            actions
                .iter()
                .find(|a| {
                    matches!(
                        a,
                        Command::ChooseImmediateCardEffect { .. }
                            | Command::ChooseEffect { .. }
                            | Command::ChooseEffectOption { .. }
                            | Command::FinishAction { .. }
                            | Command::ChooseTravelingPlayers { .. }
                    )
                })
                .or_else(|| {
                    actions
                        .iter()
                        .filter(|a| matches!(a, Command::Feed { .. }))
                        .max_by_key(|a| match a {
                            Command::Feed { food, .. } => *food,
                            _ => 0,
                        })
                })
                .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
                .cloned()
                .unwrap_or_else(|| panic!("unexpected lifecycle choice: {actions:?}"))
        };
        apply(game, command);
    }
    panic!("did not reach requested work turn");
}

#[test]
fn i_watermill_normal_i_hand_partial_fee_save_retry_undo_and_semantic_record() {
    fn water_turn(game: &mut Game, round: u8, player: usize) {
        until_turn_on_spaces(
            game,
            round,
            player,
            &[
                "p5_wood_4",
                "grain_seeds",
                "forest",
                "reed_bank",
                "clay_pit",
                "fishing",
                "day_laborer",
                "p5_build_room_or_traveling_players",
                "starting_player",
            ],
        );
    }
    use crate::rounds::LifecycleEffect;
    let seed = (0..10_000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::WaterMill)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    water_turn(&mut game, 1, 0);
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    water_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    water_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::WaterMill);
    water_turn(&mut game, 3, 1);
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c,Command::Place {player:1,space,..} if space=="grain_seeds"))
        .unwrap();
    apply(&mut game, command);
    finish(&mut game);
    for _ in 0..1500 {
        if game.timing_observation().is_some_and(|timing| {
            timing.player == 1
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::WaterMill)
        }) {
            break;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::Advance)).or_else(||actions.iter().find(|c|matches!(c,Command::Place {space,..} if matches!(space.as_str(),"p5_wood_4"|"p5_clay_3"|"fishing"|"reed_bank"|"clay_pit"|"day_laborer"|"p5_reed_stone_wood"|"forest"|"grain_seeds"|"starting_player")))).or_else(||actions.iter().find(|c|matches!(c,Command::ChooseEffect {..}|Command::FinishTiming {..}|Command::FinishAction {..}|Command::ChooseTravelingPlayers {..}))).cloned().unwrap_or_else(||panic!("unhandled water route: {actions:?}"));
        apply(&mut game, command);
    }
    let timing = game
        .timing_observation()
        .expect("first full harvest shared water opportunity");
    assert_eq!(timing.player, 1);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::WaterMill)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::WaterMill)
    );
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WaterMill)
        .unwrap()
        .key;
    let before = game.state.clone();
    let grain = game.state.players[1].inventory[&Good::Grain];
    let food = game.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let owner_food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let command = Command::ChooseEffect { player: 1, key };
    let accepted = game.apply("normal-water-use", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-water-use", command).unwrap(), accepted);
    assert_eq!(game, once);
    for _ in 0..100 {
        if game.state.players[1]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0)
            == grain - 1
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.players[1].inventory[&Good::Food], food + 3);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        owner_food
    );
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        for _ in 0..100 {
            if current.state.lifecycle.iter().all(|step| {
                !matches!(
                    step.effect,
                    LifecycleEffect::TransferSharedConversionFee { player: 1, .. }
                        | LifecycleEffect::CompleteTimingEffect {
                            key: BoundaryKey::SharedConversion { player: 1, .. },
                            ..
                        }
                )
            }) {
                break;
            }
            apply(current, Command::Advance);
        }
        assert_eq!(current.state.players[1].inventory[&Good::Food], food + 2);
        assert_eq!(
            current.state.players[0].inventory[&Good::Food],
            owner_food + 1
        );
        automatic(current);
    }
    assert_eq!(game, restored);
    let record = game.record();
    assert!(record.commands.iter().any(|entry|matches!(&entry.command,RecordDecision::ChooseEffect {player:1,effect:EffectReference::SharedConversion {source_card}} if *source_card==CardId::WaterMill)));
    let replay = record.replay().unwrap();

    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        let mut reconstructed = replay.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        reconstructed.undo_available_for = None;
        reconstructed.undo_barrier_warning = None;
        assert!(
            reconstructed == live,
            "viewer {viewer}: completed Water Mill replay changed the full observation"
        );
    }
    apply(&mut game, Command::Undo { player: 1 });
    assert_eq!(game.state, before);
    assert_eq!(
        game.record().commands,
        record.commands[..record.commands.len() - 1]
    );
}

#[test]
fn i_layabout_real_manure_fields_before_and_after_skipped_full_harvest() {
    fn until_manure(game: &mut Game, round: u8) {
        until_hand_state(game, |game| {
            assert!(
                game.state.round <= round,
                "Manure route overshot round {round}"
            );
            game.state.round == round
                && game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Manure)
                })
        });
    }
    let seed = (0..10_000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0];
            hand.contains(&CardId::Manure) && hand.contains(&CardId::Layabout)
        })
        .expect("real I hands contain Manure and Layabout together");
    let mut game = manure_natural_i_deal_with_two_animals_from_seed(seed);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "plow_field");
    let cell = CellId::try_from(2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    play(&mut game, "starting_player", CardId::Manure);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Manure)
    );
    until_turn(&mut game, 5, 0);
    play(&mut game, "occupation", CardId::Layabout);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Layabout)
    );
    let activation = game
        .state
        .card_table
        .activation(CardId::Layabout)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );

    for (round, uses, remaining) in [(5, 0, 1), (8, 1, 0)] {
        if round == 8 {
            until_manure(&mut game, 6);
            apply(&mut game, Command::FinishTiming { player: 0 });
            until_hand_state(&mut game, |game| {
                assert!(game.state.round <= 7);
                game.state.round == 7 && game.feeding_observation().is_some()
            });
            assert_ne!(game.feeding_observation().unwrap().player, 0);
            assert_eq!(
                game.state.players[0].farm.crops().get(&Good::Grain),
                Some(&1)
            );
            assert_eq!(
                game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                    activation_event_id: activation
                }),
                1
            );
        }
        until_manure(&mut game, round);
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.player, 0);
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Manure)
            .unwrap()
            .key;
        let grain = game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0);
        let trace_start = game.state.lifecycle_trace.len();
        apply(&mut game, Command::ChooseEffect { player: 0, key });
        for _ in 0..50 {
            if !game.has_in_flight_extra_field_harvest(0) {
                break;
            }
            assert!(game.legal_actions().contains(&Command::Advance));
            apply(&mut game, Command::Advance);
        }
        assert!(!game.has_in_flight_extra_field_harvest(0));
        assert_eq!(game.state.round, round);
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: activation
            }),
            uses
        );
        assert_eq!(game.state.players[0].inventory[&Good::Grain], grain + 1);
        assert_eq!(
            game.state.players[0]
                .farm
                .crops()
                .get(&Good::Grain)
                .copied()
                .unwrap_or(0),
            remaining
        );
        assert!(game.state.lifecycle_trace[trace_start..].iter().any(
            |event| event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::End)
                && event.actor == Some(0)
        ));
    }
    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved, game);
    let mut settled = game.clone();
    for _ in 0..100 {
        if !settled.automatic_advance_available() {
            break;
        }
        apply(&mut settled, Command::Advance);
    }
    let record = settled.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == settled.state,
        "replay preserves personal Fields around the skipped full harvest"
    );
    assert_eq!(replay.record(), record);
}

#[test]
fn i_layabout_normal_i_hand_next_harvest_save_retry_undo_and_record() {
    let seed = (0..2000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Layabout)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    let before = game.state.clone();
    place(&mut game, "occupation");
    let play = game
        .card_choices_for_card_at(0, "occupation", CardId::Layabout)
        .into_iter()
        .next()
        .unwrap();
    let result = game.apply("normal-lay-play", play.clone()).unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored.apply("normal-lay-play", play).unwrap(), result);
    assert_eq!(restored, game);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored, game);
    let played = game.clone();
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert!(game.record().commands.is_empty());
    game = played;
    let activation = game
        .state
        .card_table
        .activation(CardId::Layabout)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    until_turn(&mut game, 4, 0);
    for _ in 0..500 {
        if game.feeding_observation().is_some() {
            break;
        }
        let actions = game.legal_actions();
        let command=actions.iter().find(|c|matches!(c,Command::Advance|Command::FinishAction {..}|Command::ChooseTravelingPlayers {..})).or_else(||actions.iter().find(|c|matches!(c,Command::Place {space,..} if ["p5_wood_4","p5_clay_3","reed_bank","clay_pit","fishing","day_laborer","grain_seeds","p5_reed_stone_wood","forest","p5_build_room_or_traveling_players","starting_player"].contains(&space.as_str())))).cloned().unwrap_or_else(||panic!("unhandled Layabout route: {actions:?}"));
        apply(&mut game, command);
    }
    assert_eq!(game.state.round, 4);
    assert_ne!(game.feeding_observation().unwrap().player, 0);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn i_watermill_real_manure_actor_uses_foreign_mill_and_undoes_whole_field_phase() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Manure) && hands[1].contains(&CardId::WaterMill)
        })
        .expect("real I hands deal Manure to the actor and Water Mill to another owner");
    let mut game = manure_natural_i_deal_with_two_animals_from_seed(seed);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 3, 1);
    let take = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "p5_clay_3")).unwrap();
    apply(&mut game, take);
    finish(&mut game);
    assert!(
        game.state.players[1]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0)
            >= 2
    );
    until_turn(&mut game, 3, 0);
    place(&mut game, "plow_field");
    let cell = CellId::try_from(2).unwrap();
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![cell],
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 3, 1);
    let take = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "p5_reed_stone_wood")).unwrap();
    apply(&mut game, take);
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "sow_and_bake");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Sow {
                plantings: vec![Planting {
                    site: cell.into(),
                    crop: Crop::Grain,
                }],
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 4, 1);
    let take = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "p5_reed_stone_wood")).unwrap();
    apply(&mut game, take);
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 4, 1);
    let place_mill = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "starting_player")).unwrap();
    apply(&mut game, place_mill);
    automatic(&mut game);
    for (good, required) in [
        (Good::Wood, 1),
        (Good::Clay, 2),
        (Good::Reed, 1),
        (Good::Stone, 2),
    ] {
        assert!(
            game.state.players[1]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0)
                >= required,
            "the real receipts pay Water Mill's printed {good:?} cost"
        );
    }
    let mill_choice = Command::ChooseCard {
        player: 1,
        card: CardId::WaterMill,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&mill_choice));
    apply(&mut game, mill_choice);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::WaterMill),
        "the real printed payment places Water Mill with player 1",
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::WaterMill)
            .is_some()
    );
    until_turn(&mut game, 4, 2);
    let take = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 2, space, .. } if space == "grain_seeds")).unwrap();
    apply(&mut game, take);
    finish(&mut game);
    // Retain the other players' grain through the ordinary harvest to distinguish actor scope.
    for _ in 0..1000 {
        if game.state.round == 5
            && game.state.current_player == Some(1)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        let actions = game.legal_actions();
        let command = game
            .timing_observation()
            .filter(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::WaterMill)
            })
            .map(|timing| Command::FinishTiming {
                player: timing.player,
            })
            .or_else(|| {
                actions
                    .iter()
                    .filter(|command| matches!(command, Command::Feed { .. }))
                    .max_by_key(|command| match command {
                        Command::Feed { food, .. } => *food,
                        _ => 0,
                    })
                    .cloned()
            })
            .or_else(|| game.recommend())
            .unwrap();
        apply(&mut game, command);
    }
    let take = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "grain_seeds")).expect("the round-five starter can take grain before Manure is played");
    apply(&mut game, take);
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    play(&mut game, "starting_player", CardId::Manure);
    until_hand_state(&mut game, |game| {
        game.state.round == 5
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Manure)
            })
    });
    assert!(
        game.state.players[1]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0)
            > 0
    );
    assert!(
        game.state.players[2]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0)
            > 0
    );
    let before_manure = game.clone();
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Manure)
        .unwrap()
        .key;
    let field_trace_start = game.state.lifecycle_trace.len();
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    for _ in 0..50 {
        if game.state.lifecycle_trace[field_trace_start..]
            .iter()
            .any(|event| {
                event.operation.target == "harvest-field"
                    && event.boundary == Some(Boundary::End)
                    && event.actor == Some(0)
            })
        {
            break;
        }
        assert_eq!(
            game.state.round, 5,
            "Manure's child field phase stays in its round"
        );
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(&mut game, Command::Advance);
    }
    let timing = game
        .timing_observation()
        .expect("the actual Manure Fields End offers the physically owned foreign Water Mill");
    assert_eq!(timing.player, 0);
    assert_eq!(timing.operation.target, "harvest-field");
    assert_eq!(timing.boundary, Boundary::End);
    let field_end = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.operation.event_id == timing.operation.event_id
                && event.boundary == Some(Boundary::End)
        })
        .expect("the actual Manure field-phase completion was emitted");
    assert_eq!(field_end.actor, Some(0));
    assert!(
        timing
            .choices
            .iter()
            .filter(|choice| choice.source_card == CardId::WaterMill)
            .all(|choice| matches!(choice.key, BoundaryKey::SharedConversion { player: 0, .. }))
    );
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::WaterMill)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::WaterMill)
    );
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::WaterMill)
        .unwrap();
    assert!(
        matches!(&choice.effect, TimingEffect::SharedConversion { owner: 1, fee, .. } if fee == &goods(&[(Good::Food, 1)]))
    );
    let before_conversion = game.state.players.clone();
    let trace_start = game.state.lifecycle_trace.len();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    for _ in 0..200 {
        if !game.has_in_flight_extra_field_harvest(0) {
            break;
        }
        if let Some(timing) = game.timing_observation() {
            assert!(
                timing
                    .choices
                    .iter()
                    .filter(|choice| choice.source_card == CardId::WaterMill)
                    .all(|choice| matches!(
                        choice.key,
                        BoundaryKey::SharedConversion { player: 0, .. }
                    )),
                "nonactors cannot use Water Mill during Manure's field phase"
            );
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::FinishTiming { .. }))
            .unwrap_or(Command::Advance);
        apply(&mut game, command);
    }
    assert!(!game.has_in_flight_extra_field_harvest(0));
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before_conversion[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            + 2
    );
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        before_conversion[1]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            + 1
    );
    for (player, before) in before_conversion.iter().enumerate().skip(1) {
        assert_eq!(
            game.state.players[player].inventory.get(&Good::Grain),
            before.inventory.get(&Good::Grain)
        );
    }
    assert!(game.state.lifecycle_trace[trace_start..].iter().any(|event| matches!(&event.result, Some(LifecycleResult::PlayerTransfer { recipient: 1, goods }) if goods == &crate::goods(&[(Good::Food, 1)]))));
    assert!(
        game.state.lifecycle_trace[trace_start..]
            .iter()
            .all(|event| !matches!(event.result, Some(LifecycleResult::Baking { .. })))
    );
    let mut settled = game.clone();
    for _ in 0..100 {
        if !settled.automatic_advance_available() {
            break;
        }
        apply(&mut settled, Command::Advance);
    }
    let completed_record = settled.record();
    let completed_replay = completed_record.replay().unwrap();
    completed_replay.validate().unwrap();
    assert!(
        completed_replay.game().state == settled.state,
        "semantic replay reproduces the completed foreign Water Mill conversion at the next decision"
    );
    assert_eq!(completed_replay.record(), completed_record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = settled.observe(viewer).unwrap();
        let mut reconstructed = completed_replay.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        reconstructed.undo_available_for = None;
        reconstructed.undo_barrier_warning = None;
        assert!(
            reconstructed == live,
            "viewer {viewer}: completed Manure Water Mill replay changed the full observation"
        );
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(
        game.state.players[0].farm.crops(),
        before_manure.state.players[0].farm.crops(),
        "Undo restores the crop stack from before the whole Manure field phase"
    );
    assert!(
        game.state == before_manure.state,
        "Water Mill is a child of the whole Manure field-phase attempt"
    );
    assert_eq!(
        game.record(),
        before_manure.record(),
        "Undo removes Manure and its shared conversion from the public record together"
    );
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state, before_manure.state);
    assert_eq!(replay.record(), before_manure.record());
}

#[test]
fn i_resource_buyers_interaction_real_net_uses_sellers_take_and_excludes_buyers_receipt() {
    fn drive(game: &mut Game, round: u8, reached: impl Fn(&Game) -> bool) {
        let safe = [
            "p5_wood_4",
            "p5_clay_3",
            "forest",
            "clay_pit",
            "day_laborer",
            "grain_seeds",
            "starting_player",
            "plow_field",
            "build_rooms_or_stables",
            "p5_build_room_or_traveling_players",
        ];
        for _ in 0..600 {
            assert!(
                game.state.round <= round,
                "Net route overshot round {round}"
            );
            if reached(game) {
                return;
            }
            let actions = game.legal_actions();
            let command = if game.state.phase == Phase::Work && game.state.pending.is_none() && game.state.lifecycle.is_empty() {
                safe.iter().find_map(|space| actions.iter().find(|command| matches!(command, Command::Place { space: selected, .. } if selected == space))).cloned()
            } else {
                actions.iter().find(|command| matches!(command, Command::FinishTiming { .. } | Command::FinishAction { .. } | Command::Advance | Command::ChooseFarm { .. } | Command::ChooseTravelingPlayers { .. })).cloned()
            }.unwrap_or_else(|| panic!("unresolved Net route: round={} actions={actions:?}", game.state.round));
            apply(game, command);
        }
        panic!("Net route did not reach its bounded target");
    }
    fn work_turn(game: &Game, round: u8, player: usize) -> bool {
        game.state.round == round
            && game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(player)
    }
    for net_owner in [1, 0] {
        let seed = (0..10_000)
            .find(|&seed| {
                let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                    .unwrap()
                    .hands;
                hands[0].contains(&CardId::ReedBuyer)
                    && hands[net_owner].contains(&CardId::NetFisherman)
            })
            .expect("real I hands contain the buyer and the selected Net owner");
        let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
        play(&mut game, "occupation", CardId::ReedBuyer);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::ReedBuyer)
        );
        if net_owner == 1 {
            let place_net = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "p5_occupation_or_family_growth")).unwrap();
            apply(&mut game, place_net);
            automatic(&mut game);
            let play_net = game
                .card_choices_for_card_at(1, "p5_occupation_or_family_growth", CardId::NetFisherman)
                .into_iter()
                .next()
                .unwrap();
            apply(&mut game, play_net);
            finish(&mut game);
            assert!(
                game.state
                    .card_table
                    .owned(1)
                    .unwrap()
                    .contains(&CardId::NetFisherman)
            );
        }
        drive(&mut game, 1, |game| work_turn(game, 1, 0));
        place(&mut game, "day_laborer");
        finish(&mut game);
        let round = if net_owner == 1 { 1 } else { 2 };
        if net_owner == 0 {
            drive(&mut game, 2, |game| work_turn(game, 2, 0));
            assert!(game.state.players[0].inventory[&Good::Food] >= 2);
            play(&mut game, "occupation", CardId::NetFisherman);
            assert!(
                game.state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&CardId::NetFisherman)
            );
        }
        drive(&mut game, round, |game| work_turn(game, round, 1));
        let reed = game
            .state
            .spaces
            .iter()
            .find(|space| space.id == "reed_bank")
            .unwrap()
            .accumulation[&Good::Reed];
        if net_owner == 1 {
            assert_eq!(reed, 1);
        }
        let take = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "reed_bank")).unwrap();
        apply(&mut game, take);
        automatic(&mut game);
        let timing = game.timing_observation().unwrap();
        assert_eq!(timing.operation.target, "goods-receive");
        assert_eq!(timing.boundary, Boundary::Before);
        let choice = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::ReedBuyer)
            .unwrap();
        let choose = Command::ChooseEffect {
            player: 0,
            key: choice.key,
        };
        assert!(game.legal_actions().contains(&choose));
        apply(&mut game, choose);
        finish(&mut game);
        assert_eq!(game.state.players[0].inventory.get(&Good::Reed), Some(&1));
        assert_eq!(
            game.state.players[1]
                .inventory
                .get(&Good::Reed)
                .copied()
                .unwrap_or(0),
            reed - 1
        );
        let activation = game
            .state
            .card_table
            .activation(CardId::NetFisherman)
            .unwrap()
            .event_id;
        assert_eq!(
            game.fishing_claim_food(net_owner, CardId::NetFisherman, Some(activation)),
            (net_owner == 1).then_some(1)
        );
        if net_owner == 1 {
            drive(&mut game, 1, |game| {
                game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::NetFisherman)
                })
            });
            let timing = game.timing_observation().unwrap();
            assert_eq!(timing.player, 1);
            let choose = Command::ChooseEffect {
                player: 1,
                key: timing
                    .choices
                    .iter()
                    .find(|choice| choice.source_card == CardId::NetFisherman)
                    .unwrap()
                    .key,
            };
            let food = game.state.players[1]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0);
            let accepted = game.apply("buyer-seller-net", choose.clone()).unwrap();
            let mut saved: Game =
                serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
            saved.validate().unwrap();
            assert_eq!(saved.apply("buyer-seller-net", choose).unwrap(), accepted);
            automatic(&mut game);
            automatic(&mut saved);
            assert_eq!(saved, game);
            assert_eq!(game.state.players[1].inventory[&Good::Food], food + 1);
        } else {
            drive(&mut game, 2, |game| {
                game.state.lifecycle_trace.last().is_some_and(|event| {
                    event.round == 2
                        && event.operation.target == "return-home-phase"
                        && event.boundary == Some(Boundary::End)
                })
            });
            assert!(game.timing_observation().is_none_or(|timing| {
                timing
                    .choices
                    .iter()
                    .all(|choice| choice.source_card != CardId::NetFisherman)
            }));
            assert_eq!(
                game.fishing_claim_food(0, CardId::NetFisherman, Some(activation)),
                None
            );
            automatic(&mut game);
        }
        let record = game.record();
        let replay = record.replay().unwrap();
        assert_eq!(replay.game().state, game.state);
        assert_eq!(replay.record(), record);
    }
}

#[test]
fn i_resource_buyers_interaction_real_copse_and_manure_receipts_are_not_action_takes() {
    fn drive(game: &mut Game, round: u8, reached: impl Fn(&Game) -> bool) {
        for _ in 0..800 {
            assert!(
                game.state.round <= round,
                "Copse route overshot round {round}"
            );
            let timing = game.timing_observation();
            let buyer = timing.as_ref().filter(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::WoodBuyer)
            });
            if game.state.phase == Phase::Harvest {
                assert!(
                    buyer.is_none(),
                    "crop harvesting cannot offer an action-good purchase"
                );
            }
            if reached(game) {
                return;
            }
            let actions = game.legal_actions();
            let command = if let Some(timing) = buyer {
                // Preserve the buyer's Food for the crop-receipt exclusion checks.
                Command::FinishTiming {
                    player: timing.player,
                }
            } else if game.state.phase == Phase::Work
                && game.state.pending.is_none()
                && game.state.lifecycle.is_empty()
            {
                ["p5_wood_4", "p5_clay_3", "reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "p5_build_room_or_traveling_players", "starting_player", "forest"]
                    .iter().find_map(|space| actions.iter().find(|command| matches!(command, Command::Place { space: selected, .. } if selected == space))).cloned()
                    .expect("a legal filler action remains")
            } else {
                game.recommend().unwrap_or_else(|| {
                    panic!(
                        "unresolved Copse route: round={} actions={actions:?}",
                        game.state.round
                    )
                })
            };
            assert!(actions.contains(&command));
            apply(game, command);
        }
        panic!("Copse route did not reach its bounded target");
    }
    fn work_turn(game: &Game, round: u8, player: usize) -> bool {
        game.state.round == round
            && game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.current_player == Some(player)
    }
    fn receipts(game: &Game, start: usize) -> usize {
        game.state.lifecycle_trace[start..].iter().filter(|event| {
            event.boundary.is_none() && matches!(&event.result,
                Some(LifecycleResult::FieldReceipt { source: CropStackRef::Card { card: CardId::Copse, .. }, goods: received, .. })
                    if received == &goods(&[(Good::Wood, 1)]))
        }).count()
    }
    let seed = (0..20_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            [CardId::Copse, CardId::Fieldsman, CardId::Manure]
                .iter()
                .all(|card| hands[0].contains(card))
                && hands[1].contains(&CardId::WoodBuyer)
        })
        .expect("real I hands contain Copse, Fieldsman, Manure, and a foreign Wood Buyer");
    let mut game = manure_natural_i_deal_with_two_animals_from_seed(seed);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    assert!(work_turn(&game, 3, 1));
    let place_buyer = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "occupation")).unwrap();
    apply(&mut game, place_buyer);
    automatic(&mut game);
    let buyer = game
        .card_choices_for_card_at(1, "occupation", CardId::WoodBuyer)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, buyer);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::WoodBuyer)
    );
    drive(&mut game, 3, |game| work_turn(game, 3, 0));
    assert!(game.state.players[0].inventory[&Good::Food] >= 2);
    play(
        &mut game,
        "p5_occupation_or_family_growth",
        CardId::Fieldsman,
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fieldsman)
    );
    drive(&mut game, 4, |game| work_turn(game, 4, 0));
    assert!(game.state.players[0].inventory[&Good::Wood] >= 4);
    play(&mut game, "starting_player", CardId::Copse);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Copse)
    );
    assert!(work_turn(&game, 4, 1));
    let food = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "day_laborer")).unwrap();
    apply(&mut game, food);
    finish(&mut game);
    drive(&mut game, 4, |game| work_turn(game, 4, 0));
    wood_crops_sow_copse(&mut game);
    assert!(game.state.players[1].inventory[&Good::Food] >= 1);
    let trace_start = game.state.lifecycle_trace.len();
    drive(&mut game, 4, |game| {
        game.state.lifecycle_trace.last().is_some_and(|event| {
            event.round == 4
                && event.operation.target == "harvest-field"
                && event.boundary == Some(Boundary::End)
        })
    });
    assert_eq!(receipts(&game, trace_start), 2);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 6)])
    );
    assert!(game.state.players[1].inventory[&Good::Food] >= 1);
    drive(&mut game, 5, |game| work_turn(game, 5, 0));
    assert!(game.card_farm_facts(0).total_animals >= 2);
    play(&mut game, "starting_player", CardId::Manure);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Manure)
    );
    assert!(work_turn(&game, 5, 1));
    let food = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 1, space, .. } if space == "day_laborer")).unwrap();
    apply(&mut game, food);
    finish(&mut game);
    drive(&mut game, 5, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Manure)
        })
    });
    assert!(game.state.players[1].inventory[&Good::Food] >= 1);
    let timing = game.timing_observation().unwrap();
    let manure = Command::ChooseEffect {
        player: 0,
        key: timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Manure)
            .unwrap()
            .key,
    };
    let before = game.clone();
    let trace_start = game.state.lifecycle_trace.len();
    let accepted = game.apply("copse-not-buyer", manure.clone()).unwrap();
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved.apply("copse-not-buyer", manure).unwrap(), accepted);
    for _ in 0..80 {
        if !game.has_in_flight_extra_field_harvest(0) {
            break;
        }
        assert!(game.timing_observation().is_none_or(|timing| {
            timing
                .choices
                .iter()
                .all(|choice| choice.source_card != CardId::WoodBuyer)
        }));
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(&mut game, Command::Advance);
        apply(&mut saved, Command::Advance);
    }
    assert!(!game.has_in_flight_extra_field_harvest(0));
    assert_eq!(saved, game);
    assert_eq!(receipts(&game, trace_start), 2);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Wood, 4)])
    );
    assert_eq!(
        game.state.players[1].inventory,
        before.state.players[1].inventory
    );
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before.state);
    assert_eq!(saved.record(), before.record());
    automatic(&mut game);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

fn i_lasso_real_tavern_ready() -> Game {
    let seed = (0..10_000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0];
            hand.contains(&CardId::Lasso)
                && hand.contains(&CardId::Tavern)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .expect("real I hand contains Lasso and Tavern with an available Sheep action");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    assert!(game.state.players[0].inventory[&Good::Reed] >= 1);
    play(&mut game, "starting_player", CardId::Lasso);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Lasso)
    );
    until_turn(&mut game, 3, 0);
    assert!(game.state.players[0].inventory[&Good::Wood] >= 2);
    assert!(game.state.players[0].inventory[&Good::Stone] >= 2);
    play(&mut game, "starting_player", CardId::Tavern);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Tavern)
    );
    until_turn(&mut game, 3, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    game
}

#[test]
fn i_lasso_real_tavern_second_family_owner_reward_save_retry_undo_and_replay() {
    for choice in [
        CardActionSpaceChoice::Goods,
        CardActionSpaceChoice::BonusPoints,
    ] {
        let mut game = i_lasso_real_tavern_ready();
        let before = game.clone();
        let food = game.state.players[0].inventory[&Good::Food];
        let points = game.calculate_outcome().scores[0].cards;
        place(&mut game, "sheep");
        i_lasso_to_handoff(&mut game);
        assert_eq!(
            game.state.players[0].inventory[&Good::Sheep],
            1,
            "the first action settles its accumulated Sheep before the second placement"
        );
        let second = Command::Place {
            player: 0,
            worker: 1,
            space: "tavern".into(),
        };
        assert!(game.legal_actions().contains(&second));
        apply(&mut game, second);
        automatic(&mut game);
        let reward = Command::ChooseCardActionSpace { player: 0, choice };
        assert!(game.legal_actions().contains(&reward));
        let accepted = game
            .apply("lasso-tavern-reward", reward.clone())
            .expect("the offered owner reward is valid for the second family action");
        let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        saved.validate().unwrap();
        assert_eq!(
            saved.apply("lasso-tavern-reward", reward).unwrap(),
            accepted
        );
        finish(&mut game);
        finish(&mut saved);
        assert_eq!(saved, game);
        assert_eq!(
            game.state.players[0].inventory[&Good::Food],
            food + if choice == CardActionSpaceChoice::Goods {
                3
            } else {
                0
            }
        );
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            points
                + if choice == CardActionSpaceChoice::BonusPoints {
                    2
                } else {
                    0
                }
        );
        assert_eq!(game.state.current_player, Some(1));
        let record = game.record();
        let replay = record.replay().unwrap();
        assert_eq!(replay.game().state, game.state);
        assert_eq!(replay.record(), record);
        apply(&mut saved, Command::Undo { player: 0 });
        assert_eq!(saved.state, before.state);
        assert_eq!(saved.record(), before.record());
    }
}

#[test]
fn i_lasso_ownership_fixture_clay_deposit_second_family_owner_rewards() {
    for choice in [
        CardActionSpaceChoice::Goods,
        CardActionSpaceChoice::BonusPoints,
    ] {
        let seed = (0..100)
            .find(|&seed| shuffled_round_order(seed)[0] == "sheep")
            .unwrap();
        let mut game = Game::new(seed, 0).unwrap();
        let cards = [
            CardId::Carpenter,
            CardId::Woodcutter,
            CardId::ReedCollector,
            CardId::ClayDeposit,
            CardId::Lasso,
        ];
        game.state.card_table =
            CardTable::new([cards.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
        for card in cards {
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    0,
                    card,
                    &goods(&[(Good::Food, 10), (Good::Reed, 1)]),
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
            game.create_card_action_space(0, card, activation).unwrap();
        }
        let points = game.calculate_outcome().scores[0].cards;
        let clay = game.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0);
        place(&mut game, "sheep");
        i_lasso_to_handoff(&mut game);
        let second = Command::Place {
            player: 0,
            worker: 1,
            space: "clay_deposit".into(),
        };
        assert!(game.legal_actions().contains(&second));
        apply(&mut game, second);
        automatic(&mut game);
        let reward = Command::ChooseCardActionSpace { player: 0, choice };
        assert!(game.legal_actions().contains(&reward));
        apply(&mut game, reward);
        finish(&mut game);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Clay)
                .copied()
                .unwrap_or(0),
            clay + if choice == CardActionSpaceChoice::Goods {
                5
            } else {
                0
            }
        );
        assert_eq!(
            game.calculate_outcome().scores[0].cards,
            points
                + if choice == CardActionSpaceChoice::BonusPoints {
                    2
                } else {
                    0
                }
        );
    }
}

#[test]
fn i_lasso_real_guest_is_either_person_pair_member() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0];
            hand.contains(&CardId::Lasso)
                && hand.contains(&CardId::Guest)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .expect("real I hand contains Lasso and Guest with a Sheep action");
    let mut ready = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut ready, "reed_bank");
    finish(&mut ready);
    until_turn(&mut ready, 1, 0);
    place(&mut ready, "day_laborer");
    finish(&mut ready);
    until_turn(&mut ready, 2, 0);
    play(&mut ready, "starting_player", CardId::Lasso);
    assert!(
        ready
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Lasso)
    );
    until_turn(&mut ready, 2, 0);
    place(&mut ready, "day_laborer");
    finish(&mut ready);
    until_turn(&mut ready, 3, 0);
    assert!(ready.state.players[0].inventory[&Good::Food] >= 2);
    play(&mut ready, "starting_player", CardId::Guest);
    assert!(
        ready
            .state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Guest)
    );
    until_turn(&mut ready, 4, 0);
    assert!(ready.guest_availability(0, 0).unwrap().is_available());
    let mut guest_first = ready.clone();
    let command = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "sheep".into(),
    };
    assert!(guest_first.legal_actions().contains(&command));
    apply(&mut guest_first, command);
    i_lasso_to_handoff(&mut guest_first);
    assert_eq!(guest_first.state.players[0].workers, vec![None, None]);
    let second = Command::Place {
        player: 0,
        worker: 0,
        space: "grain_seeds".into(),
    };
    assert!(guest_first.legal_actions().contains(&second));
    apply(&mut guest_first, second);
    i_lasso_to_handoff(&mut guest_first);
    assert_eq!(guest_first.legal_actions(), vec![Command::Advance]);
    apply(&mut guest_first, Command::Advance);
    assert_eq!(guest_first.state.current_player, Some(1));
    assert_eq!(
        guest_first.record().replay().unwrap().game().state,
        guest_first.state
    );
    let mut family_first = ready;
    apply(
        &mut family_first,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    i_lasso_to_handoff(&mut family_first);
    let actions = family_first.legal_actions();
    assert!(actions.contains(&Command::Place {
        player: 0,
        worker: 1,
        space: "sheep".into()
    }));
    let second = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "sheep".into(),
    };
    assert!(actions.contains(&second));
    let checkpoint = family_first.undo.as_ref().unwrap().state.clone();
    let accepted = family_first.apply("guest-second", second.clone()).unwrap();
    assert_eq!(
        family_first.apply("guest-second", second).unwrap(),
        accepted
    );
    let mut restored: Game =
        serde_json::from_value(serde_json::to_value(&family_first).unwrap()).unwrap();
    finish(&mut family_first);
    finish(&mut restored);
    assert!(
        family_first == restored,
        "saved Lasso Guest pair changed continuation"
    );
    assert_eq!(family_first.state.current_player, Some(1));
    family_first.validate().unwrap();
    assert!(
        family_first.record().replay().unwrap().game().state == family_first.state,
        "Lasso Guest public replay differs"
    );
    apply(&mut family_first, Command::Undo { player: 0 });
    assert!(
        family_first.state == checkpoint,
        "Lasso Guest pair Undo did not restore both people"
    );
}

#[test]
fn i_lasso_real_family_growth_excludes_newborn_and_keeps_whole_pair_undo() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Lasso)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    for (round, space) in [
        (1, "forest"),
        (1, "p5_reed_stone_wood"),
        (2, "forest"),
        (2, "p5_reed_stone_wood"),
        (3, "reed_bank"),
    ] {
        until_turn(&mut game, round, 0);
        place(&mut game, space);
        finish(&mut game);
    }
    until_turn(&mut game, 3, 0);
    assert!(game.state.players[0].inventory[&Good::Wood] >= 5);
    assert!(game.state.players[0].inventory[&Good::Reed] >= 3);
    place(&mut game, "p5_build_room_or_traveling_players");
    let room = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        renovation_cost: None,
        room_costs: vec![cards::RoomCostChoice::Ordinary],
        plan: FarmPlan::Build {
            rooms: vec![CellId::new(2, 0).unwrap()],
            stables: vec![],
        },
    };
    assert!(game.legal_actions().contains(&room));
    apply(&mut game, room);
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    play(&mut game, "starting_player", CardId::Lasso);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Lasso)
    );
    until_turn(&mut game, 4, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    let before = game.clone();
    place(&mut game, "p5_occupation_or_family_growth");
    let growth = Command::ChooseFamilyGrowth { player: 0 };
    assert!(game.legal_actions().contains(&growth));
    apply(&mut game, growth);
    i_lasso_to_handoff(&mut game);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(game.state.players[0].workers.len(), 3);
    let actions = game.legal_actions();
    assert!(actions.iter().any(
        |command| matches!(command, Command::Place { worker: 1, space, .. } if space == "sheep")
    ));
    assert!(
        actions
            .iter()
            .all(|command| !matches!(command, Command::Place { worker: 2, .. }))
    );
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "sheep".into(),
    };
    let accepted = game.apply("lasso-after-growth", second.clone()).unwrap();
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved.apply("lasso-after-growth", second).unwrap(), accepted);
    i_lasso_to_handoff(&mut game);
    assert_eq!(game.legal_actions(), vec![Command::Advance]);
    apply(&mut game, Command::Advance);
    finish(&mut saved);
    assert_eq!(saved, game);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(game.state.current_player, Some(1));
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before.state);
    assert_eq!(saved.record(), before.record());
}

#[test]
fn i_sycophant_normal_i_hand_save_retry_undo_and_public_record() {
    let seed = (0..100)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Sycophant)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::Sycophant);
    let own_before = game.state.players[0].inventory.clone();
    until_turn(&mut game, 1, 1);
    let command = Command::Place {
        player: 1,
        worker: 0,
        space: "grain_seeds".into(),
    };
    let before = game.state.clone();
    let payer_food = game.state.players[1].inventory[&Good::Food];
    let receipt = game.apply("syc-use", command.clone()).unwrap();
    assert_eq!(game.apply("syc-use", command).unwrap(), receipt);
    for _ in 0..40 {
        if game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result, Some(LifecycleResult::PlayerTransfer { .. })))
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), None);
    assert_eq!(game.state.players[1].inventory[&Good::Food], payer_food - 1);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut undone = game.clone();
    undone
        .apply("syc-undo", Command::Undo { player: 1 })
        .unwrap();
    assert_eq!(undone.state, before);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food),
        Some(&(payer_food - 1))
    );
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&1));
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        own_before[&Good::Food] + 2
    );
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result, Some(LifecycleResult::PlayerTransfer { .. })))
    );
    let public = game.record();
    let replay = public.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    game = undone;
    until_turn(&mut game, 1, 0);
    let food = game.state.players[0].inventory[&Good::Food];
    place(&mut game, "grain_seeds");
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
}

fn i_sycophant_assert_fee_and_stock_bonus(
    game: &Game,
    start: usize,
    owner: usize,
    activation: u64,
    action: u64,
) {
    let events = &game.state.lifecycle_trace[start..];
    let transfers: Vec<_> = events.iter().filter(|event| event.boundary.is_none()
        && matches!(&event.result, Some(LifecycleResult::PlayerTransfer { recipient, goods: received })
            if *recipient == owner && received == &goods(&[(Good::Food, 1)]))).collect();
    assert_eq!(transfers.len(), 1);
    let fee = match &transfers[0].subject {
        Some(LifecycleSubject::ActionSpaceFee { fee }) => fee,
        other => panic!("fee transfer has the actual action-space contract: {other:?}"),
    };
    assert_eq!(fee.space, "grain_seeds");
    assert_eq!(fee.source.card, CardId::Sycophant);
    assert_eq!(fee.source.owner, owner);
    assert_eq!(fee.source.activation_event_id, activation);
    assert_eq!(transfers[0].operation.parent_event_id, Some(action));
    let bonuses: Vec<_> = events
        .iter()
        .filter(|event| match &event.result {
            Some(LifecycleResult::AbilityReceipt {
                source,
                from,
                goods: received,
                ..
            }) if event.boundary.is_none() && source.card() == CardId::Sycophant => {
                assert_eq!(event.actor, Some(owner));
                assert_eq!(source.activation_event_id(), activation);
                assert_eq!(source.trigger_event_id, action);
                assert_eq!(*from, GoodsSource::GeneralStock);
                assert_eq!(*received, goods(&[(Good::Food, 1)]));
                true
            }
            _ => false,
        })
        .collect();
    assert_eq!(bonuses.len(), 1);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == "grain_seeds")
            .unwrap()
            .source,
        crate::action_spaces::ActionSpaceSource::Board
    );
}

#[test]
fn i_sycophant_interaction_real_lasso_second_grain_fee_bonus_undo_boundary_and_replay() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Lasso)
                && hands[1].contains(&CardId::Sycophant)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    let occupation = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 1, space, .. } if space == "occupation")
        })
        .unwrap();
    apply(&mut game, occupation);
    automatic(&mut game);
    let play_sycophant = game
        .card_choices_for_card_at(1, "occupation", CardId::Sycophant)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play_sycophant);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Sycophant)
    );
    until_turn(&mut game, 1, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::Lasso);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Lasso)
    );
    until_turn(&mut game, 3, 0);
    let before = game.clone();
    let payer_food = game.state.players[0].inventory[&Good::Food];
    let owner_food = game.state.players[1].inventory[&Good::Food];
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "sheep".into(),
        },
    );
    i_lasso_to_handoff(&mut game);
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "grain_seeds".into(),
    };
    assert!(game.legal_actions().contains(&second));
    let start = game.state.lifecycle_trace.len();
    let accepted = game.apply("sycophant-lasso-grain", second.clone()).unwrap();
    let action = game.state.pending.as_ref().unwrap().action_event_id;
    let activation = game
        .state
        .card_table
        .activation(CardId::Sycophant)
        .unwrap()
        .event_id;
    for _ in 0..80 {
        if game.state.lifecycle_trace[start..].iter().any(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::PlayerTransfer { recipient: 1, .. })
                )
        }) {
            break;
        }
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(&mut game, Command::Advance);
    }
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        grain
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], payer_food - 1);
    assert_eq!(game.state.players[1].inventory[&Good::Food], owner_food + 1);
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let mut before_confirmation = saved.clone();
    apply(&mut before_confirmation, Command::Undo { player: 0 });
    assert_eq!(before_confirmation.state, before.state);
    assert_eq!(before_confirmation.record(), before.record());
    assert_eq!(
        saved.apply("sycophant-lasso-grain", second).unwrap(),
        accepted
    );
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(saved, game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], payer_food - 1);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], grain + 1);
    assert_eq!(game.state.players[1].inventory[&Good::Food], owner_food + 2);
    i_sycophant_assert_fee_and_stock_bonus(&game, start, 1, activation, action);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    let before_refusal = saved.clone();
    assert_eq!(
        saved.apply("undo-after-foreign-bonus", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(saved, before_refusal);
}

#[test]
fn i_sycophant_interaction_real_corn_sheaf_grain_receipt_has_no_fee_or_bonus() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I, Deck::K], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Sycophant) && hands[1].contains(&CardId::CornSheaf)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I, Deck::K]).unwrap();
    play(&mut game, "occupation", CardId::Sycophant);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Sycophant)
    );
    let before = game.clone();
    let start = game.state.lifecycle_trace.len();
    let space = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 1, space, .. } if space == "starting_player")
        })
        .unwrap();
    apply(&mut game, space);
    automatic(&mut game);
    let card = game
        .card_choices_for_card_at(1, "starting_player", CardId::CornSheaf)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card);
    finish(&mut game);
    assert_eq!(game.state.players[1].inventory[&Good::Grain], 1);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before.state.players[0].inventory[&Good::Food]
    );
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        before.state.players[1].inventory[&Good::Food]
    );
    assert!(
        game.state
            .card_table
            .hand(2)
            .unwrap()
            .contains(&CardId::CornSheaf)
    );
    assert!(game.state.lifecycle_trace[start..].iter().any(|event| event.boundary.is_none()
        && matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt { card: CardId::CornSheaf, from: GoodsSource::GeneralStock, goods: received, .. })
            if received == &goods(&[(Good::Grain, 1)]))));
    assert!(
        game.state.lifecycle_trace[start..]
            .iter()
            .all(|event| !matches!(
                &event.result,
                Some(LifecycleResult::PlayerTransfer { .. })
                    | Some(LifecycleResult::AbilityReceipt {
                        source: AbilityReceiptSource {
                            source: crate::occupation_sources::RuleSource::Physical {
                                source: crate::occupation_sources::PhysicalRuleSource {
                                    card: CardId::Sycophant,
                                    ..
                                }
                            },
                            ..
                        },
                        ..
                    })
            ))
    );
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn i_sycophant_interaction_real_field_watchman_grant_and_unfunded_second_use() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::FieldWatchman)
                && hands[0].contains(&CardId::FieldWorker)
                && hands[1].contains(&CardId::Sycophant)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::FieldWatchman);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FieldWatchman)
    );
    let occupation = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 1, space, .. } if space == "p5_occupation_or_family_growth")
        })
        .unwrap();
    assert!(game.state.players[1].inventory[&Good::Food] >= 2);
    apply(&mut game, occupation);
    automatic(&mut game);
    let card = game
        .card_choices_for_card_at(1, "p5_occupation_or_family_growth", CardId::Sycophant)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::Sycophant)
    );
    until_turn(&mut game, 1, 0);
    let before = game.clone();
    let start = game.state.lifecycle_trace.len();
    let payer_food = game.state.players[0].inventory[&Good::Food];
    let owner_food = game.state.players[1].inventory[&Good::Food];
    place(&mut game, "grain_seeds");
    let action = game.state.pending.as_ref().unwrap().action_event_id;
    let activation = game
        .state
        .card_table
        .activation(CardId::Sycophant)
        .unwrap()
        .event_id;
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 0);
    let grant = Command::ChooseEffect {
        player: 0,
        key: timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::FieldWatchman)
            .unwrap()
            .key,
    };
    assert!(game.legal_actions().contains(&grant));
    apply(&mut game, grant);
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let mut before_confirmation = saved.clone();
    apply(&mut before_confirmation, Command::Undo { player: 0 });
    assert_eq!(before_confirmation.state, before.state);
    assert_eq!(before_confirmation.record(), before.record());
    let plow = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .unwrap();
    apply(&mut game, plow.clone());
    apply(&mut saved, plow);
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(saved, game);
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
    assert_eq!(game.state.players[0].inventory[&Good::Food], payer_food - 1);
    assert_eq!(game.state.players[1].inventory[&Good::Food], owner_food + 2);
    i_sycophant_assert_fee_and_stock_bonus(&game, start, 1, activation, action);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    let before_refusal = saved.clone();
    assert_eq!(
        saved.apply("undo-after-foreign-bonus", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(saved, before_refusal);
    until_turn(&mut game, 2, 0);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    play(&mut game, "occupation", CardId::FieldWorker);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FieldWorker)
    );
    assert!(!game.state.players[0].inventory.contains_key(&Good::Food));
    until_turn(&mut game, 2, 0);
    assert!(game.space_occupants("grain_seeds").is_empty());
    let worker = game.state.players[0]
        .workers
        .iter()
        .position(Option::is_none)
        .unwrap();
    let unfunded = Command::Place {
        player: 0,
        worker,
        space: "grain_seeds".into(),
    };
    assert!(!game.legal_actions().contains(&unfunded));
    let before = game.clone();
    assert!(game.apply("unfunded-grain", unfunded).is_err());
    assert_eq!(game, before);
}

#[test]
fn i_taster_interaction_real_round_start_conversion_can_fund_the_fee() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            [CardId::Taster, CardId::FieldWatchman]
                .iter()
                .all(|card| hands[0].contains(card))
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 1, vec![Deck::I]).unwrap();
    let first_round_fillers = [
        "forest",
        "p5_wood_4",
        "p5_clay_3",
        "clay_pit",
        "reed_bank",
        "fishing",
        "day_laborer",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
    ];
    until_turn_on_spaces(&mut game, 1, 0, &first_round_fillers);
    play(&mut game, "occupation", CardId::Taster);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Taster)
    );
    until_turn_on_spaces(&mut game, 1, 0, &first_round_fillers);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
    let fillers = [
        "p5_wood_4",
        "p5_clay_3",
        "reed_bank",
        "fishing",
        "day_laborer",
        "grain_seeds",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
    ];
    assert_eq!(game.state.round, 2);
    assert_eq!(game.state.current_player, Some(0));
    assert_eq!(game.early_work_turn_player(), Some(0));
    play(&mut game, "occupation", CardId::FieldWatchman);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FieldWatchman)
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    until_turn_on_spaces(&mut game, 2, 0, &fillers);
    place(&mut game, "forest");
    i_taster_until_offer(&mut game);
    assert_eq!(game.state.round, 3);
    let previous_key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: previous_key,
        },
    );
    until_turn(&mut game, 3, 0);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    place(&mut game, "forest");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 3, 0, &fillers);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "clay_pit".into(),
        },
    );
    until_hand_state(&mut game, |game| {
        assert!(
            game.state.round <= 4,
            "stop before the target round-start window"
        );
        game.state.round == 4
            && game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "round"
                    && step.event.boundary == Some(Boundary::Start)
            })
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[0].inventory[&Good::Grain], 1);
    assert_eq!(game.state.round_starting_player, 1);
    assert!(game.worker_availability(0, 0).unwrap().is_available());
    apply(&mut game, Command::Advance);
    let timing = game
        .timing_observation()
        .expect("the eligible Taster owner keeps a conversion decision before declining the fee");
    assert_eq!(timing.player, 0);
    assert!(
        timing
            .choices
            .iter()
            .all(|choice| choice.source_card != CardId::Taster)
    );
    let before = game.clone();
    assert!(
        game.apply(
            "unfunded-taster-choice",
            Command::ChooseEffect {
                player: 0,
                key: previous_key,
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let conversion = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    assert!(game.legal_actions().contains(&conversion));
    let accepted = game.apply("fund-taster-fee", conversion.clone()).unwrap();
    let once = game.clone();
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(
        saved.apply("fund-taster-fee", conversion).unwrap(),
        accepted
    );
    assert_eq!(saved, once);
    automatic(&mut game);
    automatic(&mut saved);
    assert_eq!(saved, game);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap()
        .key;
    assert_eq!(key, previous_key);
    let starting_food = game.state.players[1].inventory[&Good::Food];
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until_turn(&mut game, 4, 0);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        starting_food + 1
    );
    assert_eq!(game.early_work_turn_player(), Some(0));
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn i_taster_interaction_real_lasso_priority_pair_save_retry_undo_and_next_start() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Taster)
                && hands[0].contains(&CardId::Lasso)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 4, vec![Deck::I]).unwrap();
    let fillers = [
        "forest",
        "p5_wood_4",
        "p5_clay_3",
        "clay_pit",
        "fishing",
        "day_laborer",
        "grain_seeds",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
    ];
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    play(&mut game, "occupation", CardId::Taster);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Taster)
    );
    i_taster_until_offer(&mut game);
    assert_eq!(game.state.round, 2);
    assert_eq!(game.state.round_starting_player, 4);
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until_turn(&mut game, 2, 0);
    assert_eq!(game.early_work_turn_player(), Some(0));
    let before = game.state.clone();
    let before_record = game.record();
    place(&mut game, "starting_player");
    let play_lasso = game
        .card_choices_for_card_at(0, "starting_player", CardId::Lasso)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play_lasso);
    i_lasso_to_handoff(&mut game);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Lasso)
    );
    assert_eq!(game.state.starting_player, 0);
    assert_eq!(game.state.round_starting_player, 4);
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "sheep".into(),
    };
    assert!(game.legal_actions().contains(&second));
    let accepted = game.apply("taster-lasso-second", second.clone()).unwrap();
    let once = game.clone();
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(
        saved.apply("taster-lasso-second", second).unwrap(),
        accepted
    );
    assert_eq!(saved, once);
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(saved, game);
    assert_eq!(game.state.current_player, Some(4));
    assert_eq!(game.early_work_turn_player(), None);
    assert_eq!(
        game.state.players[0].workers,
        vec![Some("starting_player".into()), Some("sheep".into())]
    );
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before);
    assert_eq!(saved.record(), before_record);
    saved.validate().unwrap();
    let food = game.state.players[0].inventory[&Good::Food];
    until_turn(&mut game, 3, 0);
    assert_eq!(game.state.round_starting_player, 0);
    assert_eq!(game.early_work_turn_player(), None);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food);
}

#[test]
fn i_corn_profiteer_normal_i_hand_save_retry_undo_and_semantic_record() {
    let seed = (0..100)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::CornProfiteer)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::CornProfiteer);
    until_turn(&mut game, 1, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    let before = game.state.clone();
    let claim = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseEffect { player: 0, .. }))
        .unwrap();
    let receipt = game.apply("corn-claim", claim.clone()).unwrap();
    assert_eq!(game.apply("corn-claim", claim).unwrap(), receipt);
    for _ in 0..40 {
        if game.grain_sale().is_some() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let reference = game.grain_sale().unwrap().1;
    assert!(
        game.observe(1).unwrap().undo_barrier_warning.is_some(),
        "the first foreign grain offer must warn before it closes the seller's undo window"
    );
    let mut undone = game.clone();
    undone
        .apply("corn-undo", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(undone.state, before);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let inventories = game.state.players.clone();
    for player in 1..=4 {
        let command = Command::OfferGrain {
            player,
            sale: reference,
            buy: player == 1 || player == 2,
        };
        let id = format!("corn-offer-{player}");
        let receipt = game.apply(&id, command.clone()).unwrap();
        assert_eq!(game.apply(&id, command.clone()).unwrap(), receipt);
        restored.apply(&id, command).unwrap();
    }
    assert_eq!(game, restored);
    assert!(
        game.apply("corn-late-undo", Command::Undo { player: 0 })
            .is_err()
    );
    let command = Command::SelectGrainBuyer {
        player: 0,
        sale: reference,
        buyer: Some(2),
    };
    let receipt = game.apply("corn-select", command.clone()).unwrap();
    assert_eq!(game.apply("corn-select", command.clone()).unwrap(), receipt);
    restored.apply("corn-select", command).unwrap();
    for _ in 0..40 {
        if game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result, Some(LifecycleResult::GrainTrade { .. })))
        {
            break;
        }
        let command = Command::Advance;
        let id = format!("corn-debit-{}", game.ledger.len());
        game.apply(&id, command.clone()).unwrap();
        restored.apply(&id, command).unwrap();
    }
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
    assert_eq!(
        game.state.players[2].inventory[&Good::Food],
        inventories[2].inventory[&Good::Food] - 2
    );
    let mut partial: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    partial.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    finish(&mut partial);
    assert_eq!(game, restored);
    assert_eq!(game, partial);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        inventories[0].inventory[&Good::Food] + 2
    );
    assert_eq!(game.state.players[2].inventory.get(&Good::Grain), Some(&1));
    assert_eq!(game.state.players[1].inventory, inventories[1].inventory);
    let public = game.record();
    let json = serde_json::to_string(&public).unwrap();
    assert!(json.contains("offer_grain"));
    assert!(json.contains("select_grain_buyer"));
    assert!(!json.contains("attempt_event_id"));
    let replay = public.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), public);
}

#[test]
fn i_corn_profiteer_real_buyer_cooks_owned_sheep_before_funded_offer() {
    for (with_slaughterman, surplus_grain) in [(false, false), (true, false), (true, true)] {
        let safe_occupations = [
            CardId::Woodcutter,
            CardId::ClayDeliveryman,
            CardId::ReedCollector,
            CardId::Fieldsman,
            CardId::HedgeKeeper,
            CardId::Farmer,
            CardId::SmallFarmer,
            CardId::Stableman,
            CardId::Potter,
            CardId::ClayMixer,
            CardId::StoneCarver,
        ];
        let seed = (0..200_000).find(|&seed| {
        let hands = setup::deal_cards_from_pool(seed, &[Deck::E, Deck::I, Deck::K], None).unwrap().hands;
        hands[0].contains(&CardId::CornProfiteer)
            && hands[0].contains(&CardId::Slaughterman)
            && safe_occupations.iter().filter(|card| hands[1].contains(card)).count() >= 2
            && shuffled_round_order(seed)[..2].iter().any(|space| space == "major_or_minor")
            && shuffled_round_order(seed)[..3].iter().any(|space| space == "sheep")
    }).expect("ordinary mixed-deck hand with Corn, two non-Food occupations and early Fireplace/Sheep");
        let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::I, Deck::K]).unwrap();
        let occupations: Vec<_> = safe_occupations
            .into_iter()
            .filter(|card| game.state.card_table.hand(1).unwrap().contains(card))
            .take(2)
            .collect();
        let turn = |game: &mut Game, round, player| {
            until_turn_on_spaces(
                game,
                round,
                player,
                &[
                    "p5_wood_4",
                    "reed_bank",
                    "clay_pit",
                    "fishing",
                    "day_laborer",
                    "p5_reed_stone_wood",
                    "p5_build_room_or_traveling_players",
                    "forest",
                ],
            )
        };
        let place_for = |game: &mut Game, player, space: &str| {
            let command = game.legal_actions().into_iter().find(|command|
            matches!(command, Command::Place { player: actor, space: id, .. } if *actor == player && id == space))
            .unwrap_or_else(|| panic!("round {} player {player} cannot take {space}", game.state.round));
            apply(game, command);
            automatic(game);
        };
        let play_for = |game: &mut Game, player, space: &str, card| {
            place_for(game, player, space);
            let choice = game
                .card_choices_for_card_at(player, space, card)
                .into_iter()
                .next()
                .unwrap();
            assert!(game.legal_actions().contains(&choice));
            apply(game, choice);
            finish(game);
            assert!(
                game.state.card_table.owned(player).unwrap().contains(&card),
                "paid card must actually be activated"
            );
        };
        play(&mut game, "occupation", CardId::CornProfiteer);
        turn(&mut game, 1, 1);
        place_for(&mut game, 1, "p5_clay_3");
        finish(&mut game);
        assert!(game.state.players[1].inventory[&Good::Clay] >= 2);
        turn(&mut game, 1, 0);
        place(&mut game, "grain_seeds");
        finish(&mut game);
        turn(&mut game, 1, 1);
        play_for(
            &mut game,
            1,
            "p5_occupation_or_family_growth",
            occupations[0],
        );
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&2));
        turn(&mut game, 2, 0);
        if with_slaughterman {
            play_for(&mut game, 0, "occupation", CardId::Slaughterman);
        } else {
            place_for(&mut game, 0, "forest");
            finish(&mut game);
        }
        assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
        turn(&mut game, 2, 1);
        play_for(&mut game, 1, "major_or_minor", CardId::Fireplace2);
        if surplus_grain {
            turn(&mut game, 2, 0);
            place_for(&mut game, 0, "grain_seeds");
            finish(&mut game);
            assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&2));
        }
        turn(&mut game, 2, 1);
        play_for(
            &mut game,
            1,
            "p5_occupation_or_family_growth",
            occupations[1],
        );
        assert_eq!(
            game.state.players[1]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            1
        );
        turn(&mut game, 3, 1);
        place_for(&mut game, 1, "sheep");
        finish(&mut game);
        assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&1));
        let claim = game
            .legal_actions()
            .into_iter()
            .find(|command| matches!(command, Command::ChooseEffect { player: 0, .. }))
            .unwrap();
        apply(&mut game, claim);
        for _ in 0..40 {
            if game.grain_sale().is_some() {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let sale = game.grain_sale().unwrap().1;
        let bid = Command::OfferGrain {
            player: 1,
            sale,
            buy: true,
        };
        let before = game.clone();
        assert!(game.apply("corn-unfunded-bid", bid.clone()).is_err());
        assert_eq!(game, before);
        let cook = Command::ConvertCard {
            player: 1,
            card: CardId::Fireplace2,
            recipe_index: 1,
            units: 1,
        };
        assert!(game.observe(1).unwrap().undo_barrier_warning.is_some());
        let parent = game.state.pending.clone();
        let cook_offered = game.legal_actions().contains(&cook);
        let cooked = game.apply("corn-buyer-cook", cook);
        assert!(
            cooked.is_ok(),
            "the actual buyer may cook its owned Sheep before deciding the offer; offered={cook_offered}, result={cooked:?}"
        );
        assert!(cook_offered);
        automatic(&mut game);
        if with_slaughterman {
            let slaughter = game
                .timing_observation()
                .expect("the actual foreign Sheep cooking opens Slaughterman's reaction");
            assert_eq!(slaughter.player, 0);
            assert!(
                slaughter
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Slaughterman)
            );
            let consume = Command::ConvertRaw {
                player: 0,
                good: Good::Grain,
                amount: 1,
            };
            let offered = game.legal_actions().contains(&consume);
            let unchanged = game.clone();
            let result = game.apply("corn-seller-grain-during-slaughter", consume);
            if surplus_grain {
                assert!(offered);
                result.unwrap();
                automatic(&mut game);
                assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
            } else {
                assert!(
                    result.is_err(),
                    "the last offered Grain stays available to the sale during its seller's nested Slaughterman reaction; offered={offered}, result={result:?}"
                );
                assert!(!offered);
                assert_eq!(game, unchanged);
            }
            let food = game.state.players[0].inventory[&Good::Food];
            apply(
                &mut game,
                Command::ChooseEffect {
                    player: 0,
                    key: slaughter
                        .choices
                        .iter()
                        .find(|choice| choice.source_card == CardId::Slaughterman)
                        .unwrap()
                        .key,
                },
            );
            automatic(&mut game);
            assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
        }
        let housing = game
            .housing_observation()
            .expect("cooking the housed Sheep requires confirming its empty housing");
        assert_eq!(housing.player, 1);
        assert!(housing.owned.is_empty());
        apply(
            &mut game,
            Command::ChooseHousing {
                player: 1,
                plan: housing.recommended,
            },
        );
        automatic(&mut game);
        assert_eq!(game.grain_sale().unwrap().1, sale);
        assert_eq!(game.state.pending, parent);
        assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&3));
        let once = game.clone();
        assert!(
            game.apply("corn-seller-undo-after-cook", Command::Undo { player: 0 })
                .is_err()
        );
        assert_eq!(game, once);
        assert!(game.observe(1).unwrap().undo_barrier_warning.is_none());
        assert!(game.legal_actions().contains(&bid));
        apply(&mut game, bid);
        for player in 2..=4 {
            apply(
                &mut game,
                Command::OfferGrain {
                    player,
                    sale,
                    buy: false,
                },
            );
        }
        let once = game.clone();
        assert!(
            game.apply(
                "corn-seller-cannot-consume-offered-grain",
                Command::ConvertRaw {
                    player: 0,
                    good: Good::Grain,
                    amount: 1
                }
            )
            .is_err()
        );
        assert_eq!(game, once);
        assert!(
            game.apply(
                "corn-previous-buyer-cannot-convert",
                Command::ConvertCard {
                    player: 1,
                    card: CardId::Fireplace2,
                    recipe_index: 1,
                    units: 1
                }
            )
            .is_err()
        );
        assert_eq!(game, once);
        apply(
            &mut game,
            Command::SelectGrainBuyer {
                player: 0,
                sale,
                buyer: Some(1),
            },
        );
        automatic(&mut game);
        assert_eq!(
            game.state.players[1]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            1
        );
        assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&1));
        game.validate().unwrap();
        let replay = game.record().replay().unwrap();
        assert_eq!(replay.game().state, game.state);
        assert_eq!(replay.record(), game.record());
    }
}

fn i_corn_open_sale(game: &mut Game, seller: usize) -> crate::grain_sales::GrainSaleRef {
    let key = game
        .during_ability_sources()
        .into_iter()
        .find(|&(owner, card, _)| owner == seller && card == CardId::CornProfiteer)
        .expect("the actual seller owns an available Corn Profiteer source")
        .2;
    let choice = Command::ChooseEffect {
        player: seller,
        key,
    };
    assert!(game.legal_actions().contains(&choice));
    apply(game, choice);
    for _ in 0..40 {
        if let Some((sale, reference)) = game.grain_sale() {
            assert_eq!(sale.seller, seller);
            return reference;
        }
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(game, Command::Advance);
    }
    panic!("the actual grain offer must open before further decisions");
}

fn i_corn_select_offer(
    game: &mut Game,
    seller: usize,
    sale: crate::grain_sales::GrainSaleRef,
    buyer: Option<usize>,
) {
    for offset in 1..PLAYER_COUNT {
        let player = (seller + offset) % PLAYER_COUNT;
        let command = Command::OfferGrain {
            player,
            sale,
            buy: buyer == Some(player),
        };
        assert!(game.legal_actions().contains(&command));
        apply(game, command);
    }
    let selection = Command::SelectGrainBuyer {
        player: seller,
        sale,
        buyer,
    };
    assert!(game.legal_actions().contains(&selection));
    apply(game, selection);
}

#[test]
fn i_corn_profiteer_interaction_real_seed_seller_stock_trade_excludes_sycophant_action() {
    let seed = (0..100_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I, Deck::K], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::CornProfiteer)
                && hands[0].contains(&CardId::SeedSeller)
                && hands[1..]
                    .iter()
                    .any(|hand| hand.contains(&CardId::Sycophant))
        })
        .expect(
            "ordinary mixed-deck hands include both seller occupations and a foreign Sycophant",
        );
    let mut game = Game::with_decks(seed, 0, vec![Deck::I, Deck::K]).unwrap();
    let buyer = (1..PLAYER_COUNT)
        .find(|&player| {
            game.state
                .card_table
                .hand(player)
                .unwrap()
                .contains(&CardId::Sycophant)
        })
        .unwrap();
    let fillers = [
        "p5_wood_4",
        "reed_bank",
        "clay_pit",
        "fishing",
        "day_laborer",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
        "forest",
    ];
    play(&mut game, "occupation", CardId::CornProfiteer);
    until_turn_on_spaces(&mut game, 1, buyer, &fillers);
    let occupation = game.legal_actions().into_iter().find(|command|
        matches!(command, Command::Place {player, space, ..} if *player == buyer && space == "p5_occupation_or_family_growth")).unwrap();
    apply(&mut game, occupation);
    automatic(&mut game);
    let play_sycophant = game
        .card_choices_for_card_at(buyer, "p5_occupation_or_family_growth", CardId::Sycophant)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play_sycophant);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(buyer)
            .unwrap()
            .contains(&CardId::Sycophant)
    );
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 2, 0, &fillers);
    play(&mut game, "occupation", CardId::SeedSeller);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::SeedSeller)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert!(game.state.lifecycle_trace.iter().any(|event|
        matches!(&event.result, Some(LifecycleResult::ImmediateCardReceipt {card: CardId::SeedSeller, from: GoodsSource::GeneralStock, goods, ..})
            if goods.get(&Good::Grain) == Some(&1))));
    let before = game.state.players.clone();
    let start = game.state.lifecycle_trace.len();
    let sale = i_corn_open_sale(&mut game, 0);
    i_corn_select_offer(&mut game, 0, sale, Some(buyer));
    automatic(&mut game);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before[0].inventory[&Good::Food] + 2
    );
    assert_eq!(
        game.state.players[buyer]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        before[buyer].inventory[&Good::Food] - 2
    );
    assert_eq!(
        game.state.players[buyer].inventory.get(&Good::Grain),
        Some(&1)
    );
    let receipts: Vec<_> = game.state.lifecycle_trace[start..]
        .iter()
        .filter(|event| event.boundary.is_none())
        .filter_map(|event| match &event.result {
            Some(LifecycleResult::AbilityReceipt {
                source,
                from,
                goods,
                ..
            }) => Some((event, source, from, goods)),
            _ => None,
        })
        .collect();
    assert_eq!(receipts.len(), 2);
    for (event, source, from, goods) in receipts {
        assert_eq!(source.card(), CardId::CornProfiteer);
        assert!(matches!(from, GoodsSource::PlayerStock { .. }));
        assert!(
            matches!(&event.subject, Some(LifecycleSubject::AbilityReceipt {source: subject, from: origin, goods: received, ..})
            if subject == source && origin == from && received == goods)
        );
    }
    assert!(!game.state.lifecycle_trace[start..].iter().any(
        |event| matches!(&event.result, Some(LifecycleResult::AbilityReceipt {source, ..})
            if matches!(source.card(), CardId::Sycophant | CardId::SeedSeller))
    ));
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), game.record());
}

#[test]
fn i_corn_profiteer_interaction_real_lasso_sales_resume_first_and_second_pending() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::CornProfiteer)
                && hands[0].contains(&CardId::Lasso)
                && shuffled_round_order(seed)[0] == "sheep"
        })
        .expect("ordinary I hand includes Corn and Lasso with an available Sheep space");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    let fillers = [
        "p5_wood_4",
        "p5_clay_3",
        "clay_pit",
        "fishing",
        "day_laborer",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
        "forest",
    ];
    play(&mut game, "occupation", CardId::CornProfiteer);
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 2, 0, &fillers);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 2, 0, &fillers);
    play(&mut game, "starting_player", CardId::Lasso);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Lasso)
    );
    until_turn_on_spaces(&mut game, 3, 0, &fillers);
    let before = game.state.clone();
    let before_record = game.record();
    let first_placement = Command::Place {
        player: 0,
        worker: 0,
        space: "grain_seeds".into(),
    };
    assert!(game.legal_actions().contains(&first_placement));
    apply(&mut game, first_placement);
    i_lasso_to_handoff(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&2));
    let first_pending = game.state.pending.clone();
    let first = i_corn_open_sale(&mut game, 0);
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before);
    assert_eq!(saved.record(), before_record);
    i_corn_select_offer(&mut game, 0, first, None);
    for _ in 0..80 {
        if game.state.lifecycle.is_empty() && game.state.pending == first_pending {
            break;
        }
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.pending, first_pending);
    assert!(game.state.lifecycle.is_empty());
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "sheep".into(),
    };
    assert!(game.legal_actions().contains(&second));
    apply(&mut game, second);
    automatic(&mut game);
    let housing = game.housing_observation().unwrap();
    assert_eq!(housing.player, 0);
    let second_pending = game.state.pending.clone();
    let second_sale = i_corn_open_sale(&mut game, 0);
    assert_ne!(second_sale, first);
    i_corn_select_offer(&mut game, 0, second_sale, None);
    for _ in 0..80 {
        if game
            .housing_observation()
            .is_some_and(|current| current.cause == housing.cause)
        {
            break;
        }
        assert!(game.legal_actions().contains(&Command::Advance));
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.pending, second_pending);
    assert_eq!(game.housing_observation().unwrap().cause, housing.cause);
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(
        game.state.players[0].workers,
        vec![Some("grain_seeds".into()), Some("sheep".into())]
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), None);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before.players[0].inventory[&Good::Food] + 6
    );
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), game.record());
}

#[test]
fn i_corn_profiteer_interaction_real_foreign_sale_restores_taster_funding_window() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Taster) && hands[1].contains(&CardId::CornProfiteer)
        })
        .expect("ordinary I hands include a Taster buyer and a foreign Corn seller");
    let mut game = Game::with_decks(seed, 1, vec![Deck::I]).unwrap();
    let fillers = [
        "p5_wood_4",
        "p5_clay_3",
        "clay_pit",
        "reed_bank",
        "fishing",
        "day_laborer",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
    ];
    let occupation = game.legal_actions().into_iter().find(|command|
        matches!(command, Command::Place {player: 1, space, ..} if space == "occupation")).unwrap();
    apply(&mut game, occupation);
    automatic(&mut game);
    let corn = game
        .card_choices_for_card_at(1, "occupation", CardId::CornProfiteer)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, corn);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::CornProfiteer)
    );
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    play(&mut game, "p5_occupation_or_family_growth", CardId::Taster);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Taster)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    until_turn_on_spaces(&mut game, 1, 1, &fillers);
    let grain = game.legal_actions().into_iter().find(|command|
        matches!(command, Command::Place {player: 1, space, ..} if space == "grain_seeds")).unwrap();
    apply(&mut game, grain);
    finish(&mut game);
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    let last = Command::Place {
        player: 0,
        worker: 1,
        space: "forest".into(),
    };
    assert!(game.legal_actions().contains(&last));
    apply(&mut game, last);
    i_taster_until_offer(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(game.state.round, 2);
    assert_eq!(game.state.round_starting_player, 1);
    let parent = game.timing_observation().unwrap();
    assert_eq!(parent.player, 0);
    let taster_key = parent
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap()
        .key;
    let sale = i_corn_open_sale(&mut game, 1);
    i_corn_select_offer(&mut game, 1, sale, Some(0));
    automatic(&mut game);
    let resumed = game
        .timing_observation()
        .expect("the foreign Corn sale returns to the original Taster decision");
    assert_eq!(resumed.player, 0);
    assert_eq!(resumed.operation, parent.operation);
    assert!(
        resumed
            .choices
            .iter()
            .all(|choice| choice.source_card != CardId::Taster)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    let raw = Command::ConvertRaw {
        player: 0,
        good: Good::Grain,
        amount: 1,
    };
    assert!(game.legal_actions().contains(&raw));
    let accepted = game.apply("corn-fund-taster", raw.clone()).unwrap();
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(saved.apply("corn-fund-taster", raw).unwrap(), accepted);
    assert_eq!(saved, game);
    automatic(&mut game);
    automatic(&mut saved);
    assert_eq!(saved, game);
    let taster = Command::ChooseEffect {
        player: 0,
        key: taster_key,
    };
    assert!(game.legal_actions().contains(&taster));
    let seller_food = game.state.players[1].inventory[&Good::Food];
    apply(&mut game, taster);
    until_turn(&mut game, 2, 0);
    assert_eq!(game.early_work_turn_player(), Some(0));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), None);
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        seller_food + 1
    );
    place(&mut game, "forest");
    finish(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.early_work_turn_player(), None);
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), game.record());
}

#[test]
fn i_chamberlain_interaction_real_round_eleven_order_and_early_newborn_replay() {
    use crate::future_rounds::StageFiveOrder;
    let seed = (0..256)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::I], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Chamberlain)
        })
        .expect("ordinary I hand includes Chamberlain");
    let mut game = Game::with_decks(seed, 0, vec![Deck::I]).unwrap();
    play(&mut game, "occupation", CardId::Chamberlain);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Chamberlain)
    );
    assert_eq!(
        game.state
            .card_table
            .activation(CardId::Chamberlain)
            .unwrap()
            .round,
        1
    );
    for round in 2..=10 {
        until_turn(&mut game, round, 0);
    }
    until_hand_state(&mut game, |game| {
        assert!(
            game.state.round <= 11,
            "stop at the first future-round choice"
        );
        game.future_round_order_observation().is_some()
    });
    assert_eq!(game.state.round, 11);
    assert_eq!(game.future_round_order_observation().unwrap().player, 0);
    let before_order = game.state.clone();
    let before_record = game.record();
    let choice = Command::ChooseFutureRoundOrder {
        player: 0,
        order: StageFiveOrder::GrowthThenPlow,
    };
    assert!(game.legal_actions().contains(&choice));
    let receipt = game
        .apply("chamberlain-real-order", choice.clone())
        .unwrap();
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    assert_eq!(
        saved.apply("chamberlain-real-order", choice).unwrap(),
        receipt
    );
    assert_eq!(saved, game);
    let mut undone = saved.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before_order);
    assert_eq!(undone.record(), before_record);
    until_turn(&mut game, 11, 0);
    until_turn(&mut saved, 11, 0);
    assert_eq!(saved, game);
    for space in &game.round_order {
        assert_eq!(
            game.state
                .spaces
                .iter()
                .filter(|candidate| &candidate.id == space)
                .count(),
            1
        );
    }
    let early_growth = game.legal_actions().into_iter().find(|command|
        matches!(command, Command::Place { player: 0, space, .. } if space == "family_growth_without_room")).unwrap();
    let before_growth = game.state.clone();
    let before_growth_record = game.record();
    apply(&mut game, early_growth);
    finish(&mut game);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(game.state.players[0].newborns.contains(&2));
    assert!(!game.worker_availability(0, 2).unwrap().is_available());
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::FamilyGrowBody
            && event
                .family
                .as_ref()
                .is_some_and(|fact| fact.newborn_workers == vec![2] && !fact.requires_room)
    }));
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before_growth);
    assert_eq!(game.record(), before_growth_record);
}

#[test]
fn k_clay_hut_extension_improvement_discount_is_separate_from_free_room() {
    let mut game = Game::new(57, 0).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        })
        .unwrap()
        .0;
    game.state.card_table = CardTable::new([
        vec![
            CardId::ClayHutExtension,
            CardId::Bricklayer,
            CardId::Carpenter,
            CardId::Ladder,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory =
        goods(&[(Good::Wood, 100), (Good::Clay, 100), (Good::Reed, 100)]);
    for card in [CardId::Bricklayer, CardId::Carpenter, CardId::Ladder] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory = goods(&[(Good::Clay, 3), (Good::Reed, 1)]);
    play(&mut game, "starting_player", CardId::ClayHutExtension);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::ClayHutExtension)
    );
    let paid = game
        .state
        .trace
        .iter()
        .find_map(|e| {
            e.card
                .as_ref()
                .filter(|c| c.card == CardId::ClayHutExtension)
        })
        .unwrap();
    assert_eq!(paid.payment, goods(&[(Good::Clay, 3), (Good::Reed, 1)]));
    let room = game
        .state
        .trace
        .iter()
        .find(|e| {
            e.stage == Stage::FarmBody
                && e.operation
                    .as_ref()
                    .is_some_and(|op| op.target == "room-build")
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert!(room.cost.is_empty());
    assert_eq!(room.room_costs, vec![cards::RoomCostChoice::Ordinary]);
}

#[test]
fn k_clay_hut_extension_normal_k_deal_free_room_save_retry_undo_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::ClayHutExtension)
                && Game::with_decks(seed, 0, vec![Deck::K])
                    .unwrap()
                    .round_order[4]
                    == "renovate_then_improvement"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    for round in [2, 3] {
        until_turn(&mut game, round, 0);
        place(&mut game, "p5_clay_3");
        finish(&mut game);
        until_turn(&mut game, round, 0);
        place(&mut game, "forest");
        finish(&mut game);
    }
    until_turn(&mut game, 4, 0);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    let before = game.clone();
    place(&mut game, "renovate_then_improvement");
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    automatic(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    let command = Command::ChooseCard {
        player: 0,
        card: CardId::ClayHutExtension,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game
        .apply("clay-extension-normal", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("clay-extension-normal", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(saved, game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::ClayHutExtension)
    );
    let room = game
        .state
        .trace
        .iter()
        .find(|e| {
            e.stage == Stage::FarmBody
                && e.operation
                    .as_ref()
                    .is_some_and(|op| op.target == "room-build")
        })
        .unwrap()
        .farm
        .as_ref()
        .unwrap();
    assert!(room.cost.is_empty());
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut saved, Command::Undo { player: 0 });
    assert_eq!(saved.state, before.state);
    assert_eq!(saved.record(), before.record());
    saved.validate().unwrap();
}

#[test]
fn k_clay_hut_extension_house_reaction_precedes_passing() {
    let id = CardId::ClayHutExtension;
    let decks = vec![Deck::K, Deck::G];
    let seed = (0..30_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands;
            hands[0].contains(&id)
                && hands[0].contains(&CardId::Architect)
                && Game::with_decks(seed, 0, decks.clone())
                    .unwrap()
                    .round_order[4]
                    == "renovate_then_improvement"
        })
        .expect("normal deal contains the extension, Architect, and round-five renovation");
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Architect);
    for round in [2, 3] {
        until_turn(&mut game, round, 0);
        place(&mut game, "p5_clay_3");
        finish(&mut game);
        until_turn(&mut game, round, 0);
        place(&mut game, "forest");
        finish(&mut game);
    }
    until_turn(&mut game, 4, 0);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 4, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    let before = game.state.clone();
    place(&mut game, "renovate_then_improvement");
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    automatic(&mut game);
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: id,
            cost: CostChoice::Resources,
        },
    );
    automatic(&mut game);
    let room = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .unwrap();
    apply(&mut game, room);
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "house-extend");
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Architect)
        .unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    assert!(!game.state.card_table.hand(1).unwrap().contains(&id));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    let accepted = restored
        .apply("clay-house-reaction", command.clone())
        .unwrap();
    let once = restored.clone();
    assert_eq!(
        restored.apply("clay-house-reaction", command).unwrap(),
        accepted
    );
    assert_eq!(restored, once);
    finish(&mut restored);
    assert_eq!(restored.state.players[0].farm.room_count(), 3);
    assert_eq!(
        restored.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food + 2
    );
    assert!(restored.state.card_table.hand(1).unwrap().contains(&id));
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
}

#[test]
fn k_clay_hut_extension_blocked_or_other_material_pays_and_passes_without_building() {
    for (material, blocked) in [
        (HouseMaterial::Wood, false),
        (HouseMaterial::Stone, false),
        (HouseMaterial::Clay, true),
    ] {
        let id = CardId::ClayHutExtension;
        let mut game = Game::new(57, 0).unwrap();
        while game.state.players[0].farm.material() != material {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Renovate {
                    route: crate::farm::RenovationRoute::NextMaterial,
                })
                .unwrap()
                .0;
        }
        if blocked {
            game.state.players[0].farm = game.state.players[0]
                .farm
                .plan(FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: CellId::all().skip(2).collect(),
                })
                .unwrap()
                .0;
        }
        game.state.card_table = CardTable::new(std::array::from_fn(|player| {
            if player == 0 { vec![id] } else { vec![] }
        }))
        .unwrap();
        game.state.players[0].inventory = goods(&[(Good::Clay, 4), (Good::Reed, 1)]);
        let farm = game.state.players[0].farm.clone();
        play(&mut game, "starting_player", id);
        assert_eq!(game.state.players[0].farm, farm);
        assert!(game.state.players[0].inventory.is_empty());
        assert!(game.state.card_table.hand(1).unwrap().contains(&id));
        assert!(
            !game
                .state
                .trace
                .iter()
                .any(|event| event.space == "farm_grant")
        );
    }
}

#[test]
fn k_stone_breaker_definition_is_paid_clay_only_renovation() {
    let id = CardId::try_from(101303).unwrap();
    let d = cards::card(id).expect("classic Stone Breaker must execute");
    assert_eq!(d.kind, CardKind::Occupation);
    assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(cards::metadata(id).min_players, Some(4));
    assert_eq!(d.printed_points, 0);
    assert!(d.modifiers.is_empty());
    assert!(d.additional_play_cost.is_empty());
    assert_eq!(d.abilities.len(), 1);
    let a = &d.abilities[0];
    assert_eq!(
        a.trigger,
        cards::Trigger {
            target: cards::Target::Game,
            boundary: Boundary::During
        }
    );
    assert_eq!(a.execution, crate::abilities::Execution::Optional);
    assert_eq!(a.limit, cards::Limit::None);
    assert_eq!(
        a.condition,
        cards::Condition::OwnerHouseMaterialBetweenActions {
            material: HouseMaterial::Clay
        }
    );
    assert_eq!(
        a.effect,
        cards::AbilityEffect::GrantAction {
            action: cards::GrantedAction::RenovateAtOrdinaryCost {
                from: HouseMaterial::Clay
            }
        }
    );
}

#[test]
fn k_stone_breaker_normal_k_deal_paid_renovation_save_retry_undo_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::StoneBreaker)
                && Game::with_decks(seed, 0, vec![Deck::K])
                    .unwrap()
                    .round_order[4]
                    == "renovate_then_improvement"
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::StoneBreaker);
    assert!(game.during_ability_choices().is_empty());
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    place(&mut game, "renovate_then_improvement");
    let renovation = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        },
        room_costs: vec![],
        renovation_cost: None,
    };
    apply(&mut game, renovation.clone());
    finish(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    let before = game.clone();
    let claim = game
        .during_ability_choices()
        .into_iter()
        .next()
        .expect("paid clay-to-stone choice between actions");
    let accepted = game.apply("normal-stone-breaker", claim.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-stone-breaker", claim).unwrap(), accepted);
    assert_eq!(game, once);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    apply(&mut game, renovation.clone());
    apply(&mut saved, renovation);
    finish(&mut game);
    finish(&mut saved);
    assert_eq!(saved, game);
    game.validate().unwrap();
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Stone);
    assert_eq!(
        game.state.players[0].workers,
        before.state.players[0].workers
    );
    assert_eq!(game.state.current_player, before.state.current_player);
    for (good, amount) in [(Good::Stone, 2), (Good::Reed, 1)] {
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0),
            before.state.players[0].inventory[&good] - amount
        );
    }
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    apply(&mut saved, Command::Undo { player: 0 });
    saved.validate().unwrap();
    assert_eq!(saved.state, before.state);
    assert_eq!(saved.record(), before.record());
}

#[test]
fn k_forester_liquid_printed_costs_and_prerequisites() {
    let forester = cards::card(CardId::try_from(101278).unwrap()).expect("Forester is executable");
    assert_eq!(forester.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(forester.prerequisite, cards::Prerequisite::None);
    assert_eq!(forester.printed_points, 0);
    assert!(forester.modifiers.iter().any(|m| matches!(
        m,
        cards::Modifier::CardCropField {
            crop: Crop::Wood,
            slots: 3
        }
    )));
    let manure =
        cards::card(CardId::try_from(101118).unwrap()).expect("Liquid Manure is executable");
    assert_eq!(
        manure.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(
        manure.prerequisite,
        cards::Prerequisite::TotalAnimals { minimum: 4 }
    );
    assert_eq!(manure.printed_points, 0);
    for (animals, qualifies) in [(3, false), (4, true)] {
        let context = cards::PlayPlanContext {
            owned_cards: &[],
            occupations: 0,
            other_player_occupations: &[],
            farm: cards::FarmFacts {
                total_animals: animals,
                ..Default::default()
            },
            occupation_food_cost: None,
            round: 1,
        };
        assert_eq!(
            cards::plan_play(manure.id, &context, CostChoice::Resources).is_ok(),
            qualifies
        );
    }
}

#[test]
fn k_magician_normal_k_hand_last_person_save_retry_undo_public_record() {
    let mut game = Game::with_decks(15, 0, vec![Deck::K]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Magician)
    );
    play(&mut game, "occupation", CardId::Magician);
    until_turn(&mut game, 1, 0);
    let before = game.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    let amount = game
        .state
        .spaces
        .iter()
        .find(|s| s.id == "p5_build_room_or_traveling_players")
        .unwrap()
        .accumulation[&Good::Food];
    let command = Command::Place {
        player: 0,
        worker: 1,
        space: "p5_build_room_or_traveling_players".into(),
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game.apply("magician-last-person", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("magician-last-person", command).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    for _ in 0..12 {
        if game.state.pending.as_ref().unwrap().stage == Stage::ActionChoice {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let placement = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .action_use
        .placement
        .unwrap();
    assert!(placement.last_person);
    assert_eq!(placement.worker, WorkerRef::Family { index: 1 });
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut corrupt = restored.clone();
    corrupt
        .state
        .pending
        .as_mut()
        .unwrap()
        .action_use
        .placement
        .as_mut()
        .unwrap()
        .last_person = false;
    assert!(matches!(
        corrupt.validate(),
        Err(RuleError::InvalidSnapshot(_))
    ));
    apply(&mut game, Command::ChooseTravelingPlayers { player: 0 });
    apply(&mut restored, Command::ChooseTravelingPlayers { player: 0 });
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Grain], grain + 1);
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        food + amount + 1
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state.players, before.state.players);
    assert_eq!(restored.state.spaces, before.state.spaces);
    assert_eq!(restored.record(), before.record());
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn k_yoke_ox_normal_k_yoke_source_save_retry_undo_record() {
    let seed = (0..30_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands;
            [CardId::Yoke, CardId::CrookedPlough, CardId::OrganicFarmer]
                .iter()
                .all(|card| hands[0].contains(card))
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::OrganicFarmer);
    until_turn(&mut game, 2, 0);
    play(&mut game, "starting_player", CardId::CrookedPlough);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_take_animals");
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Cattle,
        },
    );
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    assert_eq!(game.state.players[0].inventory.get(&Good::Cattle), Some(&1));
    let before = game.state.clone();
    place(&mut game, "starting_player");
    let choice = game
        .card_choices_for_card_at(0, "starting_player", CardId::Yoke)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, choice);
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.granted_action.is_some())
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(matches!(
        game.state.pending.as_ref().unwrap().granted_action,
        Some(cards::GrantedAction::Plow {
            maximum_fields: 1,
            ..
        })
    ));
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Plow {
                        source: PlowSource::Ordinary,
                        ..
                    },
                    ..
                }
            )
        })
        .unwrap();
    let accepted = game.apply("k-yoke", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("k-yoke", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
    assert!(game.state.plow_uses.is_empty());
    assert!(!game.upgraded_plow_plans(0, "plow_field").is_empty());
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
}

#[test]
fn k_yoke_ox_free_grant_is_bounded_atomic_ordinary_ploughing() {
    let game = Game::new(1, 0).unwrap();
    for (card, round, count) in [
        (CardId::Yoke, 1, 2),
        (CardId::OxTeam, 11, 3),
        (CardId::OxTeam, 12, 2),
        (CardId::OxTeam, 13, 1),
    ] {
        let facts = cards::OnPlayFacts {
            active_ploughs: count,
            uniquely_fewest_occupations: false,
            timing: cards::CardPlayTiming::Ordinary,
            farm: cards::FarmFacts::default(),
        };
        let effects = cards::on_play_with_facts(card, round, facts).unwrap();
        let cards::Effect::ImmediateAction {
            action,
            optional: true,
            ..
        } = &effects[0]
        else {
            panic!("free optional plough grant");
        };
        assert!(
            matches!(action, cards::GrantedAction::Plow { maximum_fields, cost } if *maximum_fields == count && cost.is_empty())
        );
        let choices = game.granted_farm_choices(0, action);
        assert!(choices.iter().all(|choice| matches!(&choice.plan, FarmPlan::Plow { source: PlowSource::Ordinary, cells } if !cells.is_empty() && cells.len() <= count as usize)));
        assert!(choices.iter().any(|choice| matches!(&choice.plan, FarmPlan::Plow { cells, .. } if cells.len() == count as usize)));
        let short = choices
            .iter()
            .find(|choice| matches!(&choice.plan, FarmPlan::Plow { cells, .. } if cells.len() == 1))
            .unwrap();
        assert!(
            game.validate_plow_source(0, "card", true, &short.plan)
                .unwrap()
                .is_none()
        );
    }
    assert!(
        cards::on_play_with_facts(CardId::Yoke, 1, cards::OnPlayFacts::default())
            .unwrap()
            .is_empty()
    );
    let old = serde_json::json!({"kind":"plow","cost":{}});
    assert!(serde_json::from_value::<cards::GrantedAction>(old).is_err());
}

#[test]
fn k_yoke_ox_printed_costs_cattle_and_round_fourteen() {
    for (numeric, wood, cattle, points) in [(101124, 1, 1, 0), (101134, 3, 2, 1)] {
        let definition = cards::card(CardId::try_from(numeric).unwrap())
            .expect("K immediate plough is executable");
        assert_eq!(
            definition.cost,
            cards::CardCost::Resources {
                goods: goods(&[(Good::Wood, wood)])
            }
        );
        assert_eq!(
            definition.prerequisite,
            cards::Prerequisite::InventoryGood {
                good: Good::Cattle,
                minimum: cattle
            }
        );
        assert_eq!(definition.printed_points, points);
    }
    assert!(
        cards::on_play(CardId::try_from(101134).unwrap(), 14)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn k_yoke_ox_owned_fixture_two_fields_ignore_exhaustion_borrowing_and_punner() {
    let mut game = Game::new(1, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::OrganicFarmer, CardId::CrookedPlough, CardId::Yoke],
        vec![CardId::Harrow, CardId::Punner],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let stock = goods(&[(Good::Food, 10), (Good::Wood, 10), (Good::Cattle, 1)]);
    for (player, card) in [
        (0, CardId::OrganicFarmer),
        (0, CardId::CrookedPlough),
        (1, CardId::Harrow),
        (1, CardId::Punner),
    ] {
        let prepared = game
            .state
            .card_table
            .prepare_play(player, card, &stock, CostChoice::Resources, Some(0), 1)
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    game.state.players[0].inventory = stock;
    let exhausted = game
        .validate_plow_source(
            0,
            "plow_field",
            false,
            &FarmPlan::Plow {
                source: PlowSource::Card {
                    card: CardId::CrookedPlough,
                },
                cells: vec![CellId::try_from(2).unwrap()],
            },
        )
        .unwrap()
        .unwrap();
    game.commit_plow_use(exhausted).unwrap();
    let plow_uses = game.state.plow_uses.clone();
    let owner_food = game.state.players[1].inventory.get(&Good::Food).copied();
    let actor_food = game.state.players[0].inventory.get(&Good::Food).copied();
    place(&mut game, "starting_player");
    let choice = game
        .card_choices_for_card_at(0, "starting_player", CardId::Yoke)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, choice);
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.granted_action.is_some())
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let farm_command = |source, count: u8| Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Plow {
            source,
            cells: (2..2 + count)
                .map(|cell| CellId::try_from(cell).unwrap())
                .collect(),
        },
    };
    let one = farm_command(PlowSource::Ordinary, 1);
    let two = farm_command(PlowSource::Ordinary, 2);
    let actions = game.legal_actions();
    assert!(actions.contains(&one));
    assert!(actions.contains(&two));
    assert_eq!(actions.iter().filter(|command| *command == &one).count(), 1);
    assert_eq!(actions.iter().filter(|command| *command == &two).count(), 1);
    for invalid in [
        farm_command(PlowSource::Ordinary, 3),
        farm_command(
            PlowSource::Card {
                card: CardId::Harrow,
            },
            2,
        ),
        farm_command(
            PlowSource::Card {
                card: CardId::CrookedPlough,
            },
            2,
        ),
    ] {
        let before = game.clone();
        assert!(game.apply("invalid-yoke-fields", invalid).is_err());
        assert_eq!(game, before);
    }
    let accepted = game.apply("two-yoke-fields", two.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("two-yoke-fields", two).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            break;
        }
        assert!(!game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Punner)
        }));
        let command = if game.housing_observation().is_some() {
            game.recommend()
                .expect("keep the prerequisite cattle housed")
        } else {
            let actions = game.legal_actions();
            actions
                .iter()
                .find(|command| {
                    matches!(
                        command,
                        Command::Advance
                            | Command::FinishAction { .. }
                            | Command::FinishTiming { .. }
                    )
                })
                .cloned()
                .unwrap_or_else(|| panic!("unexpected plough follow-up: {actions:?}"))
        };
        apply(&mut game, command);
    }
    assert!(game.state.pending.is_none() && game.state.lifecycle.is_empty());
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].farm.fields().len(), 2);
    assert!(game.state.players[1].farm.fields().is_empty());
    assert_eq!(game.state.plow_uses, plow_uses);
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food).copied(),
        actor_food
    );
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Food).copied(),
        owner_food
    );
    let ploughs: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::FarmBody)
        .filter(|event| {
            event
                .operation
                .as_ref()
                .is_some_and(|op| op.target == "field-plow")
        })
        .collect();
    assert_eq!(ploughs.len(), 1);
    let farm = ploughs[0].farm.as_ref().unwrap();
    assert!(farm.cost.is_empty());
    assert!(farm.plow_source.is_none());
}

#[test]
fn k_broom_normal_k_deal_draw_body_privacy_save_retry_record_and_paid_minor() {
    let seed = (0..1000)
        .find(|&seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Broom)
                && !game
                    .state
                    .card_table
                    .hand(0)
                    .unwrap()
                    .contains(&CardId::WoodenStrongbox)
                && {
                    let pool = game.state.card_table.undealt_minors(&[Deck::K]);
                    let mut stream = game.state.card_random;
                    stream
                        .draw_indices(pool.len() as u32, 7)
                        .unwrap()
                        .into_iter()
                        .any(|index| pool[index as usize] == CardId::WoodenStrongbox)
                }
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    let before_hand = game.state.card_table.hand(0).unwrap().clone();
    let initial_pool = game.state.card_table.undealt_minors(&[Deck::K]);
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Broom,
            cost: CostChoice::Resources,
        },
    );
    for _ in 0..100 {
        if game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(
        game.undo_barrier_warning()
            .unwrap()
            .contains("draws randomly")
    );
    assert!(game.undo.is_some());
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let accepted = game.apply("normal-broom-draw", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-broom-draw", Command::Advance).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    saved.apply("normal-broom-draw", Command::Advance).unwrap();
    assert_eq!(saved, game);
    assert!(game.undo.is_none());
    assert!(!game.legal_actions().contains(&Command::Undo { player: 0 }));
    let result = game
        .state
        .lifecycle_trace
        .iter()
        .rev()
        .find_map(|event| match &event.result {
            Some(rounds::LifecycleResult::MinorHandRedraw {
                discarded, drawn, ..
            }) => Some((discarded.clone(), drawn.clone())),
            _ => None,
        })
        .unwrap();
    let expected_discarded: Vec<_> = before_hand
        .iter()
        .filter(|&&card| {
            card != CardId::Broom && cards::metadata(card).kind == CardKind::MinorImprovement
        })
        .copied()
        .collect();
    assert_eq!(result.0, expected_discarded);
    assert_eq!(result.1.len(), 7);
    assert!(
        result
            .1
            .iter()
            .all(|card| initial_pool.contains(card) && !before_hand.contains(card))
    );
    assert_eq!(game.state.card_table.hand(0).unwrap().len(), 14);
    for viewer in 1..PLAYER_COUNT {
        let observation = game.observe(viewer).unwrap();
        assert!(observation.lifecycle_trace.iter().all(|event| !matches!(
            event.result,
            Some(rounds::LifecycleResult::MinorHandRedraw { .. })
        )));
        let public = serde_json::to_string(&observation).unwrap();
        assert!(
            result
                .1
                .iter()
                .all(|card| !public.contains(&format!("\"{}\"", card)))
        );
    }
    assert!(
        game.observe(0)
            .unwrap()
            .lifecycle_trace
            .iter()
            .any(|event| matches!(
                event.result,
                Some(rounds::LifecycleResult::MinorHandRedraw { .. })
            ))
    );
    automatic(&mut game);
    assert_eq!(
        game.state.pending.as_ref().unwrap().granted_action,
        Some(cards::GrantedAction::PlayCard {
            occupation_food_cost: 0,
            allow_occupation: false,
            allow_minor: true
        })
    );
    let mut declined = game.clone();
    apply(&mut declined, Command::FinishAction { player: 0 });
    finish(&mut declined);
    declined.validate().unwrap();
    assert_eq!(declined.state.card_random, game.state.card_random);
    assert_eq!(declined.state.card_table.hand(0).unwrap().len(), 14);
    assert_eq!(
        declined.record().replay().unwrap().game().state,
        declined.state
    );
    let additional = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::WoodenStrongbox,
                    ..
                }
            )
        })
        .expect("new hand permits a paid minor");
    apply(&mut game, additional);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::WoodenStrongbox)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&1));
    game.validate().unwrap();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let replay = record.replay().unwrap();
    replay.validate().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    let completed = game.clone();
    assert_eq!(
        game.apply("broom-after-draw-undo", Command::Undo { player: 0 }),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(game, completed);
}

#[test]
fn k_broom_drawn_ox_team_pays_and_ploughs_three_fields_with_nested_restore_and_replay() {
    let seed = (0..1000)
        .find(|&seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
            if !game
                .state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Broom)
            {
                return false;
            }
            let pool = game.state.card_table.undealt_minors(&[Deck::K]);
            let mut stream = game.state.card_random;
            stream
                .draw_indices(pool.len() as u32, 7)
                .unwrap()
                .into_iter()
                .any(|index| pool[index as usize] == CardId::OxTeam)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    let fillers = [
        "p5_clay_3",
        "clay_pit",
        "reed_bank",
        "fishing",
        "day_laborer",
        "grain_seeds",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
    ];
    place(&mut game, "forest");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 2, 0, &fillers);
    place(&mut game, "fences");
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            renovation_cost: None,
            room_costs: vec![],
            plan: FarmPlan::Fence {
                edges: CellId::new(4, 2).unwrap().edges().to_vec(),
            },
        },
    );
    finish(&mut game);
    for round in [2, 3] {
        until_turn_on_spaces(&mut game, round, 0, &fillers);
        if round == 3 {
            place(&mut game, "forest");
            finish(&mut game);
            until_turn_on_spaces(&mut game, round, 0, &fillers);
        }
        place(&mut game, "p5_take_animals");
        apply(
            &mut game,
            Command::ChooseAnimal {
                player: 0,
                choice: AnimalChoice::Cattle,
            },
        );
        finish(&mut game);
    }
    until_turn_on_spaces(&mut game, 4, 0, &fillers);
    assert_eq!(game.state.players[0].inventory[&Good::Cattle], 2);
    let wood = game.state.players[0].inventory[&Good::Wood];
    let uses = game.state.plow_uses.clone();
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Broom,
            cost: CostChoice::Resources,
        },
    );
    for _ in 0..100 {
        if game.state.pending.as_ref().is_some_and(|pending| {
            pending.space == "card_grant" && pending.stage == Stage::ActionChoice
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.undo.is_none());
    let ox = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::OxTeam,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, ox);
    for _ in 0..100 {
        if game.state.pending.as_ref().is_some_and(|pending| {
            matches!(
                pending.granted_action,
                Some(cards::GrantedAction::Plow {
                    maximum_fields: 3,
                    ..
                })
            )
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let plough = game.legal_actions().into_iter().find(|command|
        matches!(command, Command::ChooseFarm { plan: FarmPlan::Plow { source: PlowSource::Ordinary, cells }, .. } if cells.len() == 3)).unwrap();
    let accepted = game.apply("broom-ox-three-fields", plough.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("broom-ox-three-fields", plough.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored.apply("broom-ox-three-fields", plough).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].farm.fields().len(), 3);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood - 4);
    assert_eq!(game.state.players[0].inventory[&Good::Cattle], 2);
    assert_eq!(game.state.plow_uses, uses);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Broom)
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::OxTeam)
    );
    assert!(game.state.pending.is_none());
    assert!(game.undo.is_none());
    game.validate().unwrap();
    let record = game.record();
    assert_eq!(record.replay().unwrap().game().state, game.state);
}

#[test]
fn k_smallholder_printed_occupation_fee_and_points() {
    let definition =
        cards::card(CardId::try_from(101286).unwrap()).expect("Smallholder executable");
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    // The sowing bonus adds one crop; the pasture bonus raises the score from 2 to 3.
    assert!(
        definition
            .modifiers
            .contains(&cards::Modifier::FewOwnedFieldsSowBonus {
                maximum_fields: 2,
                extra_crops: 1
            })
    );
    assert!(
        definition
            .modifiers
            .contains(&cards::Modifier::SmallPastureCapacity {
                ordinary_capacity: 2,
                extra_capacity: 1
            })
    );
    assert_eq!(cards::metadata(definition.id).min_players, Some(1));
}

#[test]
fn k_smallholder_normal_k_physical_whole_sow_save_retry_undo_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Smallholder)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    let fillers = [
        "forest",
        "p5_wood_4",
        "p5_clay_3",
        "clay_pit",
        "reed_bank",
        "fishing",
        "day_laborer",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
    ];
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn_on_spaces(&mut game, 1, 0, &fillers);
    play(&mut game, "occupation", CardId::Smallholder);
    for (round, cell) in [(2, 2), (3, 3)] {
        until_turn_on_spaces(&mut game, round, 0, &fillers);
        place(&mut game, "plow_field");
        apply(
            &mut game,
            Command::ChooseFarm {
                wood_substitution: None,
                construction_payment: None,
                decline_hedge_keeper: false,
                wood_carver: None,
                player: 0,
                renovation_cost: None,
                room_costs: vec![],
                plan: FarmPlan::Plow {
                    source: PlowSource::Ordinary,
                    cells: vec![CellId::try_from(cell).unwrap()],
                },
            },
        );
        finish(&mut game);
        if round == 2 {
            until_turn_on_spaces(&mut game, round, 0, &fillers);
            place(&mut game, "grain_seeds");
            finish(&mut game);
        }
    }
    until_turn_on_spaces(&mut game, 4, 0, &fillers);
    let before = game.state.clone();
    place(&mut game, "sow_and_bake");
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::SowWithSmallholder {
            plantings: [2, 3]
                .into_iter()
                .map(|cell| Planting {
                    site: CellId::try_from(cell).unwrap().into(),
                    crop: Crop::Grain,
                })
                .collect(),
        },
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game.apply("k-smallholder", command.clone()).unwrap();
    assert!(
        game.state
            .pending
            .as_ref()
            .unwrap()
            .farm_fact()
            .unwrap()
            .sow_sources
            .iter()
            .any(|source| source.source.card() == CardId::Smallholder)
    );
    let once = game.clone();
    assert_eq!(game.apply("k-smallholder", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Grain, 8)])
    );
    assert!(game.state.players[0].card_crops.goods().is_empty());
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, before);
    restored.validate().unwrap();
}

#[test]
fn k_family_growth_normal_k_hand_lover_adoption_save_retry_undo_public_record() {
    let seed = 7;
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    play(&mut game, "occupation", CardId::AdoptiveParents);
    until_turn(&mut game, 1, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let before = game.clone();
    place(&mut game, "occupation");
    let command = game
        .card_choices_for_card_at(0, "occupation", CardId::Lover)
        .into_iter()
        .next()
        .unwrap();
    let accepted = game.apply("lover-normal", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("lover-normal", command).unwrap(), accepted);
    assert_eq!(game, once);
    for _ in 0..200 {
        if game.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::AdoptiveParents)
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.state.players[0].newborns.contains(&2));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::AdoptNewborns { .. },
                    ..
                }
            )
        })
        .unwrap();
    let accepted = game.apply("adopt-normal", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("adopt-normal", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    apply(&mut restored, command);
    assert!(game.state.players[0].newborns.contains(&2));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game.state, restored.state);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(game.state.players[0].workers[2].is_none());
    assert!(game.state.players[0].newborns.is_empty());
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state.players, before.state.players);
    assert_eq!(restored.state.spaces, before.state.spaces);
    assert_eq!(restored.record(), before.record());
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn k_perpetual_student_printed_definition_and_occupation_identity() {
    let id = CardId::try_from(101275).unwrap();
    let definition = cards::card(id).expect("classic Perpetual Student must execute");
    assert_eq!(definition.kind, CardKind::Occupation);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.play_disposition, cards::PlayDisposition::Keep);
    assert_eq!(cards::metadata(id).min_players, Some(4));
    assert!(CardId::IMPLEMENTED.contains(&id));
}

#[test]
fn k_perpetual_student_semantic_request_has_no_chosen_card_or_fake_payment() {
    let request = serde_json::json!({"type":"choose_random_occupation","player":0,"cost":{"kind":"resources"}});
    let command: Command =
        serde_json::from_value(request.clone()).expect("random occupation request");
    assert_eq!(serde_json::to_value(&command).unwrap(), request);
    let decision: RecordDecision = serde_json::from_value(request.clone()).unwrap();
    assert_eq!(serde_json::to_value(&decision).unwrap(), request);
    let missing_cost = serde_json::json!({"type":"choose_random_occupation","player":0});
    assert!(serde_json::from_value::<Command>(missing_cost.clone()).is_err());
    assert!(serde_json::from_value::<RecordDecision>(missing_cost).is_err());
    for extra in ["card", "activation_event_id", "payment", "begging", "drawn"] {
        let mut invalid = request.clone();
        invalid[extra] = serde_json::json!(1);
        assert!(serde_json::from_value::<Command>(invalid.clone()).is_err());
        assert!(serde_json::from_value::<RecordDecision>(invalid).is_err());
    }
}

#[test]
fn k_perpetual_student_normal_k_deal_receipt_before_payment_save_retry_undo_record() {
    let seed = 608;
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    assert!(
        game.state.card_table.hand(0).unwrap().iter().all(|&card| {
            cards::metadata(card).kind != CardKind::Occupation || Game::supported_card(card)
        }),
        "the random occupation pool includes every physical occupation in the dealt hand"
    );
    play(&mut game, "occupation", CardId::PerpetualStudent);
    let student_activation = game
        .state
        .card_table
        .activation(CardId::PerpetualStudent)
        .unwrap()
        .event_id;
    until_turn(&mut game, 1, 0);
    let before = game.clone();
    place(&mut game, "p5_occupation_or_family_growth");
    let request = Command::ChooseRandomOccupation {
        player: 0,
        cost: cards::CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&request));
    apply(&mut game, request.clone());
    for _ in 0..100 {
        if game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "card-random-draw" && step.event.boundary.is_none()
        }) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(game.undo_barrier_warning().is_some());
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before.state);
    assert_eq!(undone.record(), before.record());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game.apply("normal-student-draw", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-student-draw", Command::Advance).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored
        .apply("normal-student-draw", Command::Advance)
        .unwrap();
    assert_eq!(restored, game);
    assert_eq!(
        game.state.players[0].inventory, before.state.players[0].inventory,
        "the revealing draw queues the receipt without crediting food"
    );
    let drawn = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .card_play
        .as_ref()
        .unwrap()
        .card();
    assert!(!game.legal_actions().iter().any(|command| matches!(
        command,
        Command::ChooseCard { .. } | Command::FinishAction { .. }
    )));
    for _ in 0..100 {
        if game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::CardPaymentBody)
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(before.state.players[0].inventory[&Good::Food] + 3))
    );
    let draw_event = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::RandomOccupation { .. }))
        })
        .unwrap();
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    &event.result,
                    Some(LifecycleResult::ImmediateCardReceipt {
                        card: CardId::PerpetualStudent,
                        activation_event_id,
                        from: GoodsSource::GeneralStock,
                        goods,
                        ..
                    }) if *activation_event_id == student_activation
                        && goods == &crate::goods(&[(Good::Food, 3)])
                )
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(
        receipts[0].operation.parent_event_id,
        Some(draw_event.operation.event_id)
    );
    assert!(
        game.state
            .pending
            .as_ref()
            .unwrap()
            .card_fact()
            .unwrap()
            .result
            .is_none()
    );
    finish(&mut game);
    assert!(game.state.card_table.owned(0).unwrap().contains(&drawn));
    assert!(!game.state.card_table.hand(0).unwrap().contains(&drawn));
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|entry| {
            entry
                .card
                .as_ref()
                .filter(|fact| fact.card == drawn && fact.result.is_some())
        })
        .unwrap();
    assert_eq!(fact.begging, 0);
    assert_eq!(
        fact.payment.get(&Good::Food),
        Some(
            &(1 + cards::card(drawn)
                .unwrap()
                .additional_play_cost
                .get(&Good::Food)
                .copied()
                .unwrap_or(0))
        )
    );
    game.validate().unwrap();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseRandomOccupation {
            player: 0,
            cost: RecordCostChoice::Resources
        }
    )));
    let public: serde_json::Value = serde_json::to_value(&record).unwrap();
    let requests: Vec<_> = public["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["command"]["type"] == "choose_random_occupation")
        .collect();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0]["command"],
        serde_json::json!({"type": "choose_random_occupation", "player": 0, "cost":{"kind":"resources"}})
    );
    let public = serde_json::to_string(&record).unwrap();
    for administrative_field in ["activation_event_id", "payment", "begging", "drawn"] {
        assert!(!public.contains(administrative_field));
    }
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    let before = game.clone();
    assert_eq!(
        game.apply(
            "normal-student-undo-after-draw",
            Command::Undo { player: 0 }
        ),
        Err(RuleError::UndoUnavailable)
    );
    assert_eq!(game, before);
}

#[test]
fn k_wet_nurse_normal_k_hand_room_build_save_retry_undo_public_record() {
    let seed = 2;
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    play(&mut game, "occupation", CardId::WetNurse);
    until_turn(&mut game, 1, 0);
    place(&mut game, "forest");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    place(&mut game, "reed_bank");
    finish(&mut game);
    until_turn(&mut game, 3, 0);
    let before = game.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "build_rooms_or_stables".into(),
        },
    );
    for _ in 0..30 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let command = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap()],
            stables: vec![],
        },
        room_costs: vec![cards::RoomCostChoice::Ordinary],
        renovation_cost: None,
    };
    apply(&mut game, command);
    for _ in 0..100 {
        if game
            .timing_observation()
            .is_some_and(|t| t.choices.iter().any(|c| c.source_card == CardId::WetNurse))
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].workers.len(), 2);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(
                c,
                Command::ChooseEffectOption {
                    option: EffectOption::GrowFamily { count: 1 },
                    ..
                }
            )
        })
        .unwrap();
    let accepted = game.apply("wet-nurse-growth", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("wet-nurse-growth", command.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    apply(&mut restored, command);
    assert_eq!(game.state.players[0].workers.len(), 2);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game.state, restored.state);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(
        game.state.players[0].newborns,
        std::collections::BTreeSet::from([2])
    );
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("build_rooms_or_stables")
    );
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state.players, before.state.players);
    assert_eq!(restored.state.spaces, before.state.spaces);
    assert_eq!(restored.record(), before.record());
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
}

#[test]
fn k_manufacturer_printed_definition() {
    let id = CardId::try_from(101277).unwrap();
    let definition = cards::card(id).expect("classic Manufacturer must execute");
    assert_eq!(definition.kind, CardKind::Occupation);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(3));
}

#[test]
fn k_manufacturer_resource_reduction_requests_support_mixed_units() {
    let request = serde_json::json!({"kind":"resource_reduction","base":{"kind":"resources"},"goods":{"wood":1,"stone":1}});
    let choice: CostChoice =
        serde_json::from_value(request.clone()).expect("mixed resource reduction");
    assert_eq!(serde_json::to_value(choice).unwrap(), request);
    for invalid in [
        serde_json::json!({"kind":"resource_reduction","good":"wood"}),
        serde_json::json!({"kind":"resource_reduction","goods":{"wood":1},"good":"wood"}),
    ] {
        assert!(serde_json::from_value::<CostChoice>(invalid).is_err());
    }
}

#[test]
fn k_manufacturer_material_gated_mixed_quotes_and_single_unit_oven_discount() {
    use cards::{CardError, FarmFacts, PlayPlanContext};
    let owner = [CardId::Manufacturer];
    for material in [
        HouseMaterial::Wood,
        HouseMaterial::Clay,
        HouseMaterial::Stone,
    ] {
        let farm = FarmFacts {
            house_material: material,
            ..FarmFacts::default()
        };
        for (workshop, good) in [
            (CardId::Joinery, Good::Wood),
            (CardId::Pottery, Good::Clay),
            (CardId::BasketmakersWorkshop, Good::Reed),
        ] {
            assert_eq!(cards::metadata(workshop).kind, CardKind::MajorImprovement);
            assert_eq!(
                cards::is_minor_improvement_for(workshop, &owner, farm),
                material != HouseMaterial::Wood
            );
            let ctx = PlayPlanContext {
                owned_cards: &owner,
                occupations: 1,
                other_player_occupations: &[],
                farm,
                occupation_food_cost: None,
                round: 1,
            };
            let choices = cards::play_cost_choices(workshop, &owner, farm).unwrap();
            if material == HouseMaterial::Wood {
                assert_eq!(choices, vec![CostChoice::Resources]);
                assert_eq!(
                    cards::plan_play(workshop, &ctx, CostChoice::Resources)
                        .unwrap()
                        .pay,
                    goods(&[(good, 2), (Good::Stone, 2)])
                );
                continue;
            }
            assert_eq!(choices.len(), 3);
            for selected in [
                goods(&[(good, 2)]),
                goods(&[(good, 1), (Good::Stone, 1)]),
                goods(&[(Good::Stone, 2)]),
            ] {
                let choice = CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: selected.clone(),
                };
                assert!(choices.contains(&choice));
                let quote = cards::plan_play(workshop, &ctx, choice).unwrap();
                assert_eq!(quote.pay.values().sum::<u32>(), 2);
                for (&kind, &amount) in &quote.pay {
                    assert_eq!(amount, 2 - selected.get(&kind).copied().unwrap_or(0));
                }
            }
            for selected in [
                Inventory::new(),
                goods(&[(good, 1)]),
                goods(&[(good, 3)]),
                goods(&[(Good::Food, 2)]),
                [(Good::Wood, 0), (Good::Stone, 2)].into_iter().collect(),
            ] {
                assert_eq!(
                    cards::plan_play(
                        workshop,
                        &ctx,
                        CostChoice::ResourceReduction {
                            base: Box::new(CostChoice::Resources),
                            goods: selected
                        }
                    ),
                    Err(CardError::InvalidCostChoice)
                );
            }
            assert_eq!(
                cards::plan_play(workshop, &ctx, CostChoice::Resources),
                Err(CardError::InvalidCostChoice)
            );
        }
        assert!(!cards::is_minor_improvement_for(CardId::Well, &owner, farm));
    }
    let owner = [CardId::Manufacturer, CardId::Stonecutter];
    let farm = FarmFacts {
        house_material: HouseMaterial::Clay,
        ..FarmFacts::default()
    };
    let ctx = PlayPlanContext {
        owned_cards: &owner,
        occupations: 2,
        other_player_occupations: &[],
        farm,
        occupation_food_cost: None,
        round: 1,
    };
    assert_eq!(
        cards::plan_play(
            CardId::Joinery,
            &ctx,
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)])
            }
        )
        .unwrap()
        .pay,
        goods(&[(Good::Wood, 1)])
    );
    let oven_owner = [CardId::BakingTray];
    let choices =
        cards::play_cost_choices(CardId::ClayOven, &oven_owner, FarmFacts::default()).unwrap();
    assert_eq!(
        choices,
        vec![
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Clay, 1)])
            },
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Stone, 1)])
            }
        ]
    );
    assert!(cards::is_minor_improvement_for(
        CardId::ClayOven,
        &oven_owner,
        FarmFacts::default()
    ));
}

#[test]
fn k_manufacturer_normal_k_renovation_minor_workshop_save_retry_undo_record() {
    let seed = 10;
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Manufacturer),
        "original seed10 must actually deal Manufacturer: {:?}",
        game.state.card_table.hand(0).unwrap()
    );
    play(&mut game, "occupation", CardId::Manufacturer);
    until_turn(&mut game, 1, 0);
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    place(&mut game, "clay_pit");
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    place(&mut game, "renovate_then_improvement");
    let renovate = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, renovate);
    automatic(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    apply(&mut game, Command::FinishAction { player: 0 });
    finish(&mut game);
    until_turn(&mut game, 5, 0);
    let before = game.clone();
    place(&mut game, "starting_player");
    let choice = CostChoice::ResourceReduction {
        base: Box::new(CostChoice::Resources),
        goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)]),
    };
    let buy = Command::ChooseCard {
        player: 0,
        card: CardId::Joinery,
        cost: choice,
    };
    assert!(game.legal_actions().contains(&buy));
    let stock_before = game.state.players[0].inventory.clone();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game
        .apply("normal-manufacturer-workshop", buy.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-manufacturer-workshop", buy.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored.apply("normal-manufacturer-workshop", buy).unwrap();
    assert_eq!(restored, game);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Joinery)
    );
    assert!(
        !game
            .state
            .card_table
            .major_supply()
            .contains(&CardId::Joinery)
    );
    for good in [Good::Wood, Good::Stone] {
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&good)
                .copied()
                .unwrap_or(0),
            stock_before.get(&good).copied().unwrap_or(0) - 1
        );
    }
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|entry| {
            entry
                .card
                .as_ref()
                .filter(|fact| fact.card == CardId::Joinery && fact.result.is_some())
        })
        .unwrap();
    assert_eq!(fact.payment, goods(&[(Good::Wood, 1), (Good::Stone, 1)]));
    game.validate().unwrap();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before.state);
    assert_eq!(game.record(), before.record());
    game.validate().unwrap();
}

fn k_manufacturer_fixture(owned: &[CardId], material: HouseMaterial) -> Game {
    let mut game = Game::new(17, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 {
            owned
                .iter()
                .copied()
                .filter(|card| cards::metadata(*card).kind != CardKind::MajorImprovement)
                .collect()
        } else {
            vec![]
        }
    }))
    .unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 30),
        (Good::Clay, 30),
        (Good::Reed, 30),
        (Good::Stone, 30),
        (Good::Food, 30),
    ]);
    for &card in owned {
        let fee = (cards::metadata(card).kind == CardKind::Occupation).then_some(0);
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                fee,
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    while game.state.players[0].farm.material() != material {
        game.state.players[0].farm = game.state.players[0]
            .farm
            .plan(FarmPlan::Renovate {
                route: crate::farm::RenovationRoute::NextMaterial,
            })
            .unwrap()
            .0;
    }
    game
}

#[test]
fn k_manufacturer_actual_workshops_remove_shared_supply_and_keep_major_identity() {
    for material in [HouseMaterial::Clay, HouseMaterial::Stone] {
        for (workshop, resource) in [
            (CardId::Joinery, Good::Wood),
            (CardId::Pottery, Good::Clay),
            (CardId::BasketmakersWorkshop, Good::Reed),
        ] {
            let mut game = k_manufacturer_fixture(&[CardId::Manufacturer], material);
            game.state.players[0].inventory = goods(&[(resource, 1), (Good::Stone, 1)]);
            place(&mut game, "starting_player");
            let command = Command::ChooseCard {
                player: 0,
                card: workshop,
                cost: CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: goods(&[(resource, 1), (Good::Stone, 1)]),
                },
            };
            assert!(game.legal_actions().contains(&command));
            apply(&mut game, command);
            finish(&mut game);
            assert!(game.state.card_table.owned(0).unwrap().contains(&workshop));
            assert!(!game.state.card_table.major_supply().contains(&workshop));
            assert!(game.state.players[0].inventory.is_empty());
            assert_eq!(cards::metadata(workshop).kind, CardKind::MajorImprovement);
            let payment = game
                .state
                .trace
                .iter()
                .find_map(|entry| {
                    entry
                        .card
                        .as_ref()
                        .filter(|fact| fact.card == workshop && fact.result.is_some())
                })
                .unwrap();
            assert_eq!(payment.payment, goods(&[(resource, 1), (Good::Stone, 1)]));
        }
    }
    let mut claimed = k_manufacturer_fixture(&[CardId::Manufacturer], HouseMaterial::Clay);
    let prepared = claimed
        .state
        .card_table
        .prepare_play(
            1,
            CardId::Joinery,
            &goods(&[(Good::Wood, 2), (Good::Stone, 2)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let event = claimed.allocate_id().unwrap();
    claimed
        .state
        .card_table
        .commit_play(prepared, event)
        .unwrap();
    assert!(
        claimed
            .card_choices_for_card_at(0, "starting_player", CardId::Joinery)
            .is_empty()
    );
    place(&mut claimed, "starting_player");
    let before = claimed.clone();
    assert!(
        claimed
            .apply(
                "claimed-workshop",
                Command::ChooseCard {
                    player: 0,
                    card: CardId::Joinery,
                    cost: CostChoice::ResourceReduction {
                        base: Box::new(CostChoice::Resources),
                        goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)])
                    }
                }
            )
            .is_err()
    );
    assert_eq!(claimed, before);
}

#[test]
fn k_manufacturer_live_source_material_and_stock_are_rechecked_at_payment_and_commit() {
    for at_commit in [false, true] {
        let mut checkpoint = k_manufacturer_fixture(&[CardId::Manufacturer], HouseMaterial::Clay);
        place(&mut checkpoint, "starting_player");
        apply(
            &mut checkpoint,
            Command::ChooseCard {
                player: 0,
                card: CardId::Joinery,
                cost: CostChoice::ResourceReduction {
                    base: Box::new(CostChoice::Resources),
                    goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)]),
                },
            },
        );
        let stage = if at_commit {
            Stage::CardBody
        } else {
            Stage::CardPaymentBody
        };
        crate::e_crop_tests::drive(&mut checkpoint, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == stage)
        });
        for fault in 0..if at_commit { 2 } else { 3 } {
            let mut stale = checkpoint.clone();
            match fault {
                0 => {
                    stale.state.card_table =
                        CardTable::new(std::array::from_fn(|_| vec![])).unwrap()
                }
                1 => stale.state.players[0].farm = crate::farm::Farm::new(),
                2 => {
                    stale.state.players[0].inventory.remove(&Good::Wood);
                }
                _ => unreachable!(),
            }
            let before = stale.clone();
            if at_commit || fault < 2 {
                assert!(
                    stale
                        .apply("expired-manufacturer-commit", Command::Advance)
                        .is_err(),
                    "fault={fault}"
                );
                assert_eq!(stale, before);
            } else {
                apply(&mut stale, Command::Advance);
                let pending = stale.state.pending.as_ref().unwrap();
                assert_eq!(pending.stage, Stage::ActionChoice);
                assert!(pending.card_play.is_none());
                assert_eq!(
                    stale.state.players[0].inventory,
                    before.state.players[0].inventory
                );
            }
            assert!(
                !stale
                    .state
                    .card_table
                    .owned(0)
                    .unwrap()
                    .contains(&CardId::Joinery)
            );
            assert!(
                stale
                    .state
                    .card_table
                    .major_supply()
                    .contains(&CardId::Joinery)
            );
        }
    }
}

#[test]
fn k_manufacturer_renovation_enables_the_same_action_improvement() {
    let mut game = k_manufacturer_fixture(&[CardId::Manufacturer], HouseMaterial::Wood);
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::Joinery)
            .is_empty()
    );
    game.state.players[0].inventory = goods(&[
        (Good::Clay, 2),
        (Good::Reed, 1),
        (Good::Wood, 1),
        (Good::Stone, 1),
    ]);
    crate::set_current_round_space_for_test(&mut game, "renovate_then_improvement");
    place(&mut game, "renovate_then_improvement");
    let renovate = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseFarm {
                    plan: FarmPlan::Renovate { .. },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, renovate);
    automatic(&mut game);
    assert_eq!(game.state.players[0].farm.material(), HouseMaterial::Clay);
    let workshop = Command::ChooseCard {
        player: 0,
        card: CardId::Joinery,
        cost: CostChoice::ResourceReduction {
            base: Box::new(CostChoice::Resources),
            goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)]),
        },
    };
    assert!(game.legal_actions().contains(&workshop));
    apply(&mut game, workshop);
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Joinery)
    );
    assert!(game.state.players[0].inventory.is_empty());
}

#[test]
fn k_manufacturer_ceramics_free_pottery_and_contextual_minor_grants_skip_major_fee() {
    let mut free = k_manufacturer_fixture(
        &[CardId::Manufacturer, CardId::ClayOven, CardId::Ceramics],
        HouseMaterial::Clay,
    );
    free.state.players[0].inventory.clear();
    place(&mut free, "starting_player");
    let pottery = Command::ChooseCard {
        player: 0,
        card: CardId::Pottery,
        cost: CostChoice::Resources,
    };
    assert!(free.legal_actions().contains(&pottery));
    apply(&mut free, pottery);
    finish(&mut free);
    assert!(
        free.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Pottery)
    );
    assert!(free.state.players[0].inventory.is_empty());
    assert!(
        free.state
            .trace
            .iter()
            .filter_map(|entry| entry.card.as_ref())
            .filter(|fact| fact.card == CardId::Pottery && fact.result.is_some())
            .all(|fact| fact.payment.is_empty())
    );

    let minor = cards::GrantedAction::PlayCard {
        occupation_food_cost: 0,
        allow_occupation: false,
        allow_minor: true,
    };
    let improvement = cards::GrantedAction::PlayImprovement {
        opportunity: cards::ImprovementOpportunity::MajorOrMinor { major_food_cost: 2 },
        required_printed_resource: None,
    };
    for material in [
        HouseMaterial::Wood,
        HouseMaterial::Clay,
        HouseMaterial::Stone,
    ] {
        let mut game = k_manufacturer_fixture(&[CardId::Manufacturer], material);
        game.state.players[0].inventory = goods(&[(Good::Wood, 2), (Good::Stone, 2)]);
        let has_joinery = |choices: Vec<Command>| {
            choices.iter().any(|command| {
                matches!(
                    command,
                    Command::ChooseCard {
                        card: CardId::Joinery,
                        ..
                    }
                )
            })
        };
        assert_eq!(
            has_joinery(game.granted_card_choices(0, &minor)),
            material != HouseMaterial::Wood
        );
        assert_eq!(
            has_joinery(game.granted_card_choices(0, &improvement)),
            material != HouseMaterial::Wood
        );
        game.state.players[0].inventory.insert(Good::Food, 2);
        assert!(has_joinery(game.granted_card_choices(0, &improvement)));
    }
}

#[test]
fn k_manufacturer_existing_permissions_and_stonecutter_keep_their_order() {
    let game = k_manufacturer_fixture(
        &[
            CardId::Manufacturer,
            CardId::WellBuilder,
            CardId::BakingTray,
        ],
        HouseMaterial::Wood,
    );
    assert!(
        !game
            .card_choices_for_card_at(0, "starting_player", CardId::Well)
            .is_empty()
    );
    assert_eq!(
        game.card_choices_for_card_at(0, "starting_player", CardId::ClayOven)
            .len(),
        2
    );
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::Joinery)
            .is_empty()
    );
    let owned = [CardId::Manufacturer, CardId::Stonecutter];
    let context = cards::PlayPlanContext {
        owned_cards: &owned,
        occupations: 2,
        other_player_occupations: &[],
        farm: cards::FarmFacts {
            house_material: HouseMaterial::Clay,
            ..cards::FarmFacts::default()
        },
        occupation_food_cost: None,
        round: 1,
    };
    assert_eq!(
        cards::plan_play(
            CardId::Joinery,
            &context,
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Stone, 2)]),
            }
        )
        .unwrap()
        .pay,
        goods(&[(Good::Wood, 2)])
    );
    assert_eq!(
        cards::plan_play(
            CardId::Joinery,
            &context,
            CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Wood, 2)]),
            }
        )
        .unwrap()
        .pay,
        goods(&[(Good::Stone, 1)])
    );
}

#[test]
fn k_manufacturer_workshop_is_a_minor_opportunity_for_businessman_and_corn_sheaf() {
    let mut game = k_manufacturer_fixture(
        &[
            CardId::Manufacturer,
            CardId::Businessman,
            CardId::NlCornSheaf,
        ],
        HouseMaterial::Clay,
    );
    place(&mut game, "starting_player");
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Joinery,
            cost: CostChoice::ResourceReduction {
                base: Box::new(CostChoice::Resources),
                goods: goods(&[(Good::Wood, 1), (Good::Stone, 1)]),
            },
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Businessman)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert!(
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == CardId::NlCornSheaf)
    );
    assert_eq!(
        cards::metadata(CardId::Joinery).kind,
        CardKind::MajorImprovement
    );
    let grain = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::NlCornSheaf)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: grain,
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Grain) == Some(&1)
            && g.timing_observation().is_some()
    });
    let timing = game.timing_observation().unwrap();
    let businessman = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Businessman)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: businessman,
        },
    );
    assert_eq!(game.state.pending.as_ref().unwrap().space, "card_grant");
    assert!(game.legal_actions().iter().any(|command| matches!(
        command,
        Command::ChooseCard {
            card: CardId::Fireplace2,
            ..
        }
    )));
    apply(&mut game, Command::FinishAction { player: 0 });
    finish(&mut game);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Joinery)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
}

#[test]
fn k_mixed_house_cost_normal_hand_build_save_retry_undo_public_record() {
    let seed = 173;
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    assert!(
        [
            CardId::BrushwoodRoof,
            CardId::BrushwoodCollector,
            CardId::FrameBuilder
        ]
        .iter()
        .all(|id| game.state.card_table.hand(0).unwrap().contains(id))
    );
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::FrameBuilder);
    until_turn(&mut game, 2, 0);
    place(&mut game, "p5_wood_4");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    play(&mut game, "occupation", CardId::BrushwoodCollector);
    until_turn(&mut game, 3, 0);
    play(&mut game, "starting_player", CardId::BrushwoodRoof);
    until_turn(&mut game, 3, 0);
    let before = game.state.players[0].clone();
    place(&mut game, "build_rooms_or_stables");
    let command = game.legal_actions().into_iter().find(|command| matches!(command,
        Command::ChooseFarm { plan: FarmPlan::Build { rooms, stables }, room_costs, renovation_cost: None, .. }
        if rooms.len() == 1 && stables.is_empty() && room_costs == &[cards::RoomCostChoice::Modified {
            base_card: None, substitutions: cards::HouseCostPlan { designer: None, construction_discount: None, contractor_resource: None, reed: cards::ReedCostPlan::Roofs { clay: 0, wood: 2 }, frame: None }
        }]
    )).expect("actual affordable brushwood roof choice");
    let receipt = game.apply("k-house-build", command.clone()).unwrap();
    assert_eq!(game.apply("k-house-build", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].farm.room_count(),
        before.farm.room_count() + 1
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        before.inventory[&Good::Wood] - 7
    );
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state.players[0], before);
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.card_table, game.state.card_table);
}

#[test]
fn k_mixed_house_cost_actual_room_batch_uses_each_rooms_reduction_budget() {
    let mut game = k_manufacturer_fixture(
        &[
            CardId::FrameBuilder,
            CardId::BrushwoodCollector,
            CardId::Bricklayer,
            CardId::ClayRoof,
            CardId::BrushwoodRoof,
        ],
        HouseMaterial::Clay,
    );
    game.state.players[0].inventory = goods(&[(Good::Clay, 3), (Good::Wood, 6)]);
    let before = game.state.players[0].clone();
    place(&mut game, "build_rooms_or_stables");
    let choices = vec![
        cards::RoomCostChoice::Modified {
            base_card: None,
            substitutions: cards::HouseCostPlan {
                designer: None,
                construction_discount: None,
                contractor_resource: None,
                reed: cards::ReedCostPlan::Roofs { clay: 1, wood: 1 },
                frame: Some(cards::FrameMaterial::Clay),
            },
        },
        cards::RoomCostChoice::Modified {
            base_card: None,
            substitutions: cards::HouseCostPlan {
                designer: None,
                construction_discount: None,
                contractor_resource: None,
                reed: cards::ReedCostPlan::Collector,
                frame: Some(cards::FrameMaterial::Clay),
            },
        },
    ];
    let command = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        decline_hedge_keeper: false,
        wood_carver: None,
        player: 0,
        plan: FarmPlan::Build {
            rooms: vec![CellId::try_from(2).unwrap(), CellId::try_from(3).unwrap()],
            stables: vec![CellId::try_from(4).unwrap()],
        },
        room_costs: choices.clone(),
        renovation_cost: None,
    };
    assert!(game.legal_actions().contains(&command));
    let receipt = game
        .apply("mixed-house-room-batch", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("mixed-house-room-batch", command).unwrap(),
        receipt
    );
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert!(game.state.players[0].inventory.is_empty());
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert_eq!(game.state.players[0].farm.stables().len(), 1);
    let payments: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::PaymentBody)
        .map(|event| event.farm.as_ref().unwrap().cost.clone())
        .collect();
    assert_eq!(
        payments,
        vec![
            goods(&[(Good::Clay, 2), (Good::Wood, 2)]),
            goods(&[(Good::Clay, 1), (Good::Wood, 2)]),
            goods(&[(Good::Wood, 2)])
        ]
    );
    let room_facts: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.stage == Stage::FarmAfter
                && event
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.target == "room-build")
        })
        .map(|event| event.farm.as_ref().unwrap().room_costs[0])
        .collect();
    assert_eq!(room_facts, choices);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state.players[0], before);
}

#[test]
fn k_mixed_house_cost_live_sources_material_and_stock_are_checked_at_both_bodies() {
    let owned = [
        CardId::FrameBuilder,
        CardId::BrushwoodCollector,
        CardId::Bricklayer,
        CardId::ClayRoof,
        CardId::BrushwoodRoof,
    ];
    for stage in [Stage::PaymentBody, Stage::FarmBody] {
        let mut checkpoint = k_manufacturer_fixture(&owned, HouseMaterial::Clay);
        checkpoint.state.players[0].inventory = goods(&[(Good::Clay, 2), (Good::Wood, 2)]);
        place(&mut checkpoint, "build_rooms_or_stables");
        let command = Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Build {
                rooms: vec![CellId::try_from(2).unwrap()],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Modified {
                base_card: None,
                substitutions: cards::HouseCostPlan {
                    designer: None,
                    construction_discount: None,
                    contractor_resource: None,
                    reed: cards::ReedCostPlan::Roofs { clay: 1, wood: 1 },
                    frame: Some(cards::FrameMaterial::Clay),
                },
            }],
            renovation_cost: None,
        };
        assert!(checkpoint.legal_actions().contains(&command));
        apply(&mut checkpoint, command);
        crate::e_crop_tests::drive(&mut checkpoint, |g| {
            g.state.lifecycle.is_empty()
                && g.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == stage)
        });
        for removed in [
            CardId::FrameBuilder,
            CardId::ClayRoof,
            CardId::BrushwoodRoof,
        ] {
            let mut stale = checkpoint.clone();
            let remaining: Vec<_> = owned.iter().copied().filter(|id| *id != removed).collect();
            stale.state.card_table = k_manufacturer_fixture(&remaining, HouseMaterial::Clay)
                .state
                .card_table;
            let before = stale.clone();
            assert!(
                stale
                    .apply("lost-mixed-house-source", Command::Advance)
                    .is_err(),
                "{stage:?}, {removed:?}"
            );
            assert_eq!(stale, before);
        }
        let mut wrong_material = checkpoint.clone();
        wrong_material.state.players[0].farm = crate::farm::Farm::new();
        let before = wrong_material.clone();
        assert!(
            wrong_material
                .apply("lost-mixed-house-material", Command::Advance)
                .is_err()
        );
        assert_eq!(wrong_material, before);
        if stage == Stage::PaymentBody {
            let mut no_wood = checkpoint.clone();
            no_wood.state.players[0].inventory.remove(&Good::Wood);
            let before = no_wood.clone();
            assert!(
                no_wood
                    .apply("lost-mixed-house-stock", Command::Advance)
                    .is_err()
            );
            assert_eq!(no_wood, before);
        } else {
            let mut no_discount = checkpoint.clone();
            let remaining: Vec<_> = owned
                .iter()
                .copied()
                .filter(|id| *id != CardId::Bricklayer)
                .collect();
            no_discount.state.card_table = k_manufacturer_fixture(&remaining, HouseMaterial::Clay)
                .state
                .card_table;
            let before = no_discount.clone();
            assert!(
                no_discount
                    .apply("lost-paid-house-discount", Command::Advance)
                    .is_err()
            );
            assert_eq!(no_discount, before);
        }
    }
}

#[test]
fn k_educator_printed_definition_is_optional_foreign_occupation_reaction() {
    let id = CardId::try_from(101271).unwrap();
    let definition = cards::card(id).expect("classic Educator must execute");
    assert_eq!(definition.kind, CardKind::Occupation);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(4));
    assert_eq!(definition.abilities.len(), 1);
    assert_eq!(
        definition.abilities[0].trigger.target,
        cards::Target::CardPlay
    );
    assert_eq!(definition.abilities[0].trigger.boundary, Boundary::After);
    assert_eq!(
        definition.abilities[0].execution,
        abilities::Execution::Optional
    );
    assert_eq!(definition.abilities[0].limit, cards::Limit::None);
}

#[test]
fn k_educator_normal_k_deal_foreign_child_payment_save_retry_undo_and_record() {
    let suitable = |card: CardId| {
        cards::card(card).is_ok_and(|d| {
            d.kind == CardKind::Occupation
                && d.additional_play_cost.is_empty()
                && d.prerequisite == cards::Prerequisite::None
                && d.abilities.is_empty()
                && cards::on_play(card, 1).unwrap().is_empty()
        })
    };
    let (mut game, own_card, foreign_card) = (0..5000)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
            let own = game.state.card_table.hand(0).unwrap();
            if !own.contains(&CardId::Educator) {
                return None;
            }
            let own_card = own
                .iter()
                .copied()
                .find(|&card| card != CardId::Educator && suitable(card))?;
            let foreign_card = game
                .state
                .card_table
                .hand(1)
                .unwrap()
                .iter()
                .copied()
                .find(|&card| suitable(card))?;
            Some((game, own_card, foreign_card))
        })
        .expect("normal K deal with an executable foreign occupation");
    play(&mut game, "occupation", CardId::Educator);
    until_turn(&mut game, 1, 0);
    place(&mut game, "day_laborer");
    finish(&mut game);
    until_turn(&mut game, 2, 1);
    let placement = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 1, space, .. } if space == "occupation")
        })
        .unwrap();
    apply(&mut game, placement);
    automatic(&mut game);
    let foreign_play = game
        .card_choices_for_card_at(1, "occupation", foreign_card)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, foreign_play);
    automatic(&mut game);
    let timing = game
        .timing_observation()
        .expect("Educator is the foreign reaction");
    assert_eq!(timing.player, 0);
    assert_eq!(timing.operation.target, "card-play");
    assert_eq!(timing.boundary, Boundary::After);
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Educator)
        .unwrap()
        .key;
    let checkpoint = game.clone();
    assert_eq!(checkpoint.undo.as_ref().map(|undo| undo.actor), Some(1));
    let before = game.clone();
    assert!(
        game.apply(
            "educator-owner-cannot-undo-foreign-play",
            Command::Undo { player: 0 }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let mut foreign_undo = game.clone();
    apply(&mut foreign_undo, Command::Undo { player: 1 });
    assert!(
        !foreign_undo
            .state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&foreign_card)
    );
    assert!(
        foreign_undo
            .state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&foreign_card)
    );
    k_educator_assert_private_choices(&game);
    let stock = game.state.players[0].inventory.clone();
    let request = Command::ChooseEffect { player: 0, key };
    let accepted_reaction = game
        .apply("educator-foreign-reaction", request.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("educator-foreign-reaction", request.clone())
            .unwrap(),
        accepted_reaction
    );
    assert_eq!(game, once);
    automatic(&mut game);
    assert_eq!(game.undo.as_ref().map(|undo| undo.actor), Some(0));
    let before = game.clone();
    assert!(
        game.apply(
            "educator-foreign-undo-after-owner-acts",
            Command::Undo { player: 1 }
        )
        .is_err()
    );
    assert_eq!(game, before);
    k_educator_assert_private_choices(&game);
    let child = game
        .card_choices_for_card_at(0, "card_grant", own_card)
        .into_iter()
        .next()
        .unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game.apply("educator-child-card", child.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("educator-child-card", child.clone()).unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored.apply("educator-child-card", child).unwrap();
    assert_eq!(game, restored);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    let once = game.clone();
    assert_eq!(
        game.apply("educator-foreign-reaction", request).unwrap(),
        accepted_reaction
    );
    assert_eq!(game, once);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::CardAfter
                && event.actor == 0
                && event
                    .card
                    .as_ref()
                    .is_some_and(|fact| fact.card == own_card))
            .count(),
        1
    );
    assert!(game.state.card_table.owned(0).unwrap().contains(&own_card));
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&foreign_card)
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        stock.get(&Good::Food).copied().unwrap_or(0) - 3
    );
    let child_fact = game
        .state
        .trace
        .iter()
        .find(|entry| {
            entry.stage == Stage::CardAfter
                && entry.actor == 0
                && entry
                    .card
                    .as_ref()
                    .is_some_and(|fact| fact.card == own_card)
        })
        .unwrap();
    assert_eq!(child_fact.space, "card_grant");
    assert_eq!(
        child_fact.card.as_ref().unwrap().payment.get(&Good::Food),
        Some(&3)
    );
    assert!(game.timing_observation().is_none());
    game.validate().unwrap();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, checkpoint.state);
    assert_eq!(game.record(), checkpoint.record());
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&foreign_card)
    );
}

fn k_educator_assert_private_choices(game: &Game) {
    let owner = game.observe(0).unwrap();
    assert_eq!(owner.decision_player, Some(0));
    assert!(owner.legal_actions.iter().any(|command| matches!(
        command,
        Command::ChooseCard { player: 0, .. } | Command::ChooseEffect { player: 0, .. }
    )));
    let private_hand = game.state.card_table.hand(0).unwrap();
    assert!(!private_hand.is_empty());
    for viewer in 1..5 {
        let other = game.observe(viewer).unwrap();
        assert_eq!(other.decision_player, Some(0));
        assert!(!other.legal_actions.iter().any(|command| matches!(
            command,
            Command::ChooseCard { player: 0, .. }
                | Command::ChooseEffect { player: 0, .. }
                | Command::FinishTiming { player: 0 }
        )));
        let serialized = serde_json::to_string(&other).unwrap();
        for card in private_hand {
            assert!(
                !serialized.contains(card.source_id()),
                "viewer {viewer} sees private {card:?}"
            );
        }
        let policy = serde_json::to_string(&game.observe_bot(viewer).unwrap()).unwrap();
        for card in private_hand {
            assert!(!policy.contains(card.source_id()));
        }
    }
}

#[test]
fn k_reed_hut_normal_k_hand_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(2, 0, vec![Deck::K]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::ReedHut)
    );
    for round in 1..=2 {
        k_reed_hut_until_turn(&mut game, round, 0);
        place(&mut game, "reed_bank");
        finish(&mut game);
        k_reed_hut_until_turn(&mut game, round, 0);
        place(&mut game, "p5_reed_stone_wood");
        finish(&mut game);
    }
    k_reed_hut_until_turn(&mut game, 3, 0);
    let before = game.clone();
    place(&mut game, "starting_player");
    let command = game
        .card_choices_for_card_at(0, "starting_player", CardId::ReedHut)
        .into_iter()
        .next()
        .unwrap();
    let accepted = game.apply("reed-hut-normal", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("reed-hut-normal", command).unwrap(), accepted);
    assert_eq!(game, once);
    finish(&mut game);
    assert!(game.state.players[0].reed_hut_resident.is_some());
    assert_eq!(game.state.players[0].workers.len(), 2);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut undone = restored.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state.players, before.state.players);
    assert_eq!(undone.record(), before.record());
    undone.validate().unwrap();
    k_reed_hut_until_turn(&mut game, 3, 0);
    place(&mut game, "forest");
    finish(&mut game);
    k_reed_hut_until_turn(&mut game, 3, 0);
    let before_resident = game.clone();
    let command = Command::PlaceReedHut {
        player: 0,
        space: "plow_field".into(),
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game.apply("reed-hut-place", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("reed-hut-place", command).unwrap(), accepted);
    assert_eq!(game, once);
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    apply(
        &mut game,
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 0,
            plan: FarmPlan::Plow {
                source: PlowSource::Ordinary,
                cells: vec![CellId::try_from(2).unwrap()],
            },
            room_costs: vec![],
            renovation_cost: None,
        },
    );
    finish(&mut game);
    assert_eq!(
        game.state.players[0]
            .reed_hut_resident
            .as_ref()
            .unwrap()
            .space
            .as_deref(),
        Some("plow_field")
    );
    game.validate().unwrap();
    let replayed = game.record().replay().unwrap();
    let mut canonical = game.clone();
    k_reed_hut_until_turn(&mut canonical, 4, 0);
    assert!(
        replayed.game().state == canonical.state,
        "canonical public replay diverged"
    );
    restored = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.record(), before_resident.record());
    assert_eq!(restored.state.players, before_resident.state.players);
    restored.validate().unwrap();
}

fn k_reed_hut_until_turn(game: &mut Game, round: u8, player: usize) {
    until_turn_on_spaces(
        game,
        round,
        player,
        &[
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
        ],
    );
}

#[test]
fn k_traveling_salesman_normal_k_major_save_retry_undo_public_record() {
    let seed = 4;
    assert!(
        setup::deal_cards_from_pool(seed, &[Deck::K], None)
            .unwrap()
            .hands[0]
            .contains(&CardId::TravelingSalesman)
    );
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    place(&mut game, "p5_clay_3");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::TravelingSalesman);
    until_turn(&mut game, 2, 0);
    let before = game.state.players[0].clone();
    place(&mut game, "starting_player");
    let command = Command::ChooseImprovementReplacement {
        player: 0,
        opportunity_index: 0,
    };
    assert!(game.legal_actions().contains(&command));
    let receipt = game.apply("travel-plan", command.clone()).unwrap();
    assert_eq!(game.apply("travel-plan", command).unwrap(), receipt);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let purchase = Command::ChooseCard {
        player: 0,
        card: CardId::Fireplace2,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions().contains(&purchase));
    apply(&mut game, purchase.clone());
    apply(&mut restored, purchase);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Clay)
            .copied()
            .unwrap_or(0),
        before.inventory[&Good::Clay] - 2
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Fireplace2)
    );
    let record = game.record();
    assert!(record.commands.iter().any(|entry| matches!(
        entry.command,
        RecordDecision::ChooseImprovementReplacement {
            player: 0,
            opportunity_index: 0
        }
    )));
    assert_eq!(record.replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state.players[0], before);
    let replay = game.record().replay().unwrap();
    assert_eq!(replay.game().state.players, game.state.players);
    assert_eq!(replay.game().state.card_table, game.state.card_table);
}

#[test]
fn k_pieceworker_printed_rule_and_single_simultaneous_purchase_boundary() {
    let card = cards::card(CardId::try_from(101268).unwrap()).expect("Pieceworker executes");
    assert_eq!(card.kind, CardKind::Occupation);
    assert_eq!(card.printed_points, 0);
    assert_eq!(cards::metadata(card.id).min_players, Some(1));
    assert_eq!(card.abilities.len(), 1);
    assert_eq!(card.abilities[0].trigger.target, cards::Target::GoodsTake);
    assert_eq!(card.abilities[0].trigger.boundary, Boundary::During);
    assert_eq!(card.abilities[0].execution, abilities::Execution::Optional);
}

#[test]
fn k_pieceworker_normal_k_deal_original_conversion_payment_save_retry_undo_record() {
    let seed = (0..1000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Pieceworker)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    play(&mut game, "occupation", CardId::Pieceworker);
    until_turn(&mut game, 1, 0);
    let checkpoint = game.clone();
    place(&mut game, "grain_seeds");
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Pieceworker)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ConvertRaw {
            player: 0,
            good: Good::Grain,
            amount: 1,
        },
    );
    automatic(&mut game);
    let request = Command::ChooseEffectOption {
        player: 0,
        key,
        option: crate::rule_actions::EffectOption::PayThenReceive {
            cost: goods(&[(Good::Food, 1)]),
            goods: goods(&[(Good::Grain, 1)]),
        },
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game
        .apply("normal-piece-purchase", request.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-piece-purchase", request.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    restored.apply("normal-piece-purchase", request).unwrap();
    assert_eq!(restored, game);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(restored, game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        checkpoint.state.players[0].inventory.get(&Good::Food)
    );
    game.validate().unwrap();
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, checkpoint.state);
    assert_eq!(game.record(), checkpoint.record());
}

#[test]
fn z_sower_normal_deal_full_sow_save_retry_undo_public_record() {
    let seed = (0..10_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::E, Deck::Z], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Sower) && hands[0].contains(&CardId::HobbyFarmer)
        })
        .expect("bounded normal E/Z deal includes Sower and Hobby Farmer");
    let mut game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Z]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Sower)
    );
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::HobbyFarmer)
    );
    place(&mut game, "plow_field");
    let plow = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseFarm { .. }))
        .unwrap();
    apply(&mut game, plow);
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "occupation", CardId::Sower);
    until_turn(&mut game, 2, 0);
    place(&mut game, "grain_seeds");
    finish(&mut game);
    until_turn(&mut game, 2, 0);
    let checkpoint = game.clone();
    place(&mut game, "occupation");
    let play = game
        .card_choices_for_card_at(0, "occupation", CardId::HobbyFarmer)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play);
    automatic(&mut game);
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.target, "goods-receive");
    let receipt = timing.operation.event_id;
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Sower)
        .unwrap();
    assert_eq!(
        choice.effect,
        TimingEffect::GrantAction {
            action: cards::GrantedAction::Sow {
                maximum_plantings: Some(1),
                crop: Some(Crop::Vegetable)
            }
        }
    );
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game.apply("sower-grant", command.clone()).unwrap();
    restored.apply("sower-grant", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("sower-grant", command).unwrap(), accepted);
    assert_eq!(game, once);
    let granted_action = game.state.pending.as_ref().unwrap().action_operation();
    assert_eq!(granted_action.parent_event_id, Some(receipt));
    assert_ne!(granted_action.event_id, receipt);
    automatic(&mut game);
    automatic(&mut restored);
    let grain_attempt = Command::ChooseFarm {
        construction_payment: None,
        decline_hedge_keeper: false,
        player: 0,
        room_costs: Default::default(),
        renovation_cost: None,
        wood_substitution: None,
        wood_carver: None,
        plan: FarmPlan::Sow {
            plantings: vec![crate::farm::Planting {
                site: game.state.players[0].farm.fields()[0].into(),
                crop: Crop::Grain,
            }],
        },
    };
    let before_rejection = game.clone();
    assert!(game.apply("sower-reject-grain", grain_attempt).is_err());
    assert_eq!(game, before_rejection);
    let sow = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm { plan: FarmPlan::Sow { plantings }, .. } if plantings.len() == 1 && plantings[0].crop == Crop::Vegetable)).unwrap();
    apply(&mut game, sow.clone());
    apply(&mut restored, sow);
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(
        game.state.players[0].farm.crops(),
        goods(&[(Good::Vegetable, 2)])
    );
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Grain), Some(&1));
    assert!(
        game.state
            .trace
            .iter()
            .filter_map(|event| event.operation.as_ref())
            .any(
                |operation| operation.parent_event_id == Some(granted_action.event_id)
                    && operation.target == "crop-sow"
            )
    );
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    apply(&mut restored, Command::Undo { player: 0 });
    assert_eq!(restored.state, checkpoint.state);
    assert_eq!(restored.record(), checkpoint.record());
}

#[test]
fn o_vineyard_normal_e_o_hand_save_retry_undo_public_record_and_harvest() {
    let mut game = Game::with_decks(85, 0, vec![Deck::E, Deck::O]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Vineyard)
    );
    assert_eq!(game.round_order[1], "sow_and_bake");
    place(&mut game, "p5_reed_stone_wood");
    finish(&mut game);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::Vineyard);
    until_turn(&mut game, 2, 0);
    let before = game.state.clone();
    let record_before = game.record();
    let food = game.state.players[0].inventory[&Good::Food];
    place(&mut game, "sow_and_bake");
    let command = Command::ChooseFarm {
        construction_payment: None,
        player: 0,
        decline_hedge_keeper: false,
        wood_substitution: None,
        wood_carver: None,
        renovation_cost: None,
        room_costs: vec![],
        plan: FarmPlan::Sow {
            plantings: vec![Planting {
                site: SowSite::Card {
                    card: CardId::Vineyard,
                    slot: 0,
                },
                crop: Crop::Food,
            }],
        },
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game.apply("vineyard-sow", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("vineyard-sow", command).unwrap(), accepted);
    assert!(game == once, "retry must preserve complete game");
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(game == restored, "saved continuation must match");
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Food, 3)])
    );
    assert_eq!(game.card_farm_facts(0).planted_fields, 0);
    assert_eq!(game.card_farm_facts(0).card_vegetable_fields, 0);
    assert!(game.state.players[0].farm.fields().is_empty());
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public record replay must match"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == before,
        "Undo must restore action checkpoint"
    );
    assert!(
        restored.record() == record_before,
        "Undo must restore public record"
    );
    until_turn(&mut game, 5, 0);
    assert_eq!(
        game.state.players[0].card_crops.goods(),
        goods(&[(Good::Food, 2)])
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result, Some(LifecycleResult::FieldReceipt { source: CropStackRef::Card { card: CardId::Vineyard, .. }, goods: received, .. }) if received == &goods(&[(Good::Food, 1)]))));
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "public record replay must match"
    );
}

fn finish_oak_setup_action(game: &mut Game, active: u64) {
    let purchase_key = BoundaryKey::Ability {
        instance_id: active,
        ability_index: 1,
    };
    for _ in 0..200 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        let actions = game.legal_actions();
        let command = actions.iter()
            .find(|command| matches!(command, Command::ChooseEffect { key, .. } if *key != purchase_key))
            .or_else(|| actions.iter().find(|command| matches!(command, Command::FinishAction { .. })))
            .or_else(|| actions.iter().find(|command| matches!(command, Command::FinishTiming { .. })))
            .or_else(|| actions.iter().find(|command| matches!(command, Command::ChooseFarm { .. })))
            .or_else(|| actions.iter().find(|command| matches!(command, Command::Advance)))
            .cloned().expect("the Oak setup can finish without buying wood");
        apply(game, command);
    }
    panic!("Oak setup action did not finish");
}

fn finish_oak_setup_opponents(game: &mut Game, active: u64) {
    for _ in 0..PLAYER_COUNT {
        if game.state.current_player == Some(0) {
            return;
        }
        let actions = game.legal_actions();
        let command = ["p5_wood_4", "p5_clay_3", "reed_bank", "clay_pit", "fishing", "day_laborer", "grain_seeds", "p5_reed_stone_wood", "forest"]
            .iter().find_map(|space| actions.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space)))
            .cloned().expect("an opponent has a normal filler placement");
        apply(game, command);
        finish_oak_setup_action(game, active);
    }
    panic!("Oak setup did not return to its owner");
}

fn normal_dealt_oak_ready_to_buy() -> (Game, u64) {
    let mut game = (0..1000)
        .map(|seed| Game::with_decks(seed, 0, vec![Deck::E, Deck::O]).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::StyrianOak)
        })
        .expect("a real dealt Oak hand");
    let occupation = game
        .state
        .card_table
        .hand(0)
        .unwrap()
        .iter()
        .copied()
        .find(|&id| {
            let d = cards::card(id).unwrap();
            d.kind == CardKind::Occupation
                && d.prerequisite == cards::Prerequisite::None
                && d.abilities
                    .iter()
                    .all(|ability| ability.trigger.target != cards::Target::CardPlay)
        })
        .expect("ordinary dealt occupation prerequisite");
    play(&mut game, "occupation", occupation);
    until_turn(&mut game, 1, 0);
    play(&mut game, "starting_player", CardId::StyrianOak);
    let active = game
        .state
        .card_table
        .activation(CardId::StyrianOak)
        .unwrap()
        .event_id;
    assert_eq!(
        game.price_marker_facts(0, CardId::StyrianOak, Some(active))
            .unwrap()
            .remaining,
        5
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        2
    );
    until_turn(&mut game, 2, 0);
    assert_eq!(
        game.price_marker_facts(0, CardId::StyrianOak, Some(active))
            .unwrap()
            .remaining,
        4
    );
    place(&mut game, "day_laborer");
    finish_oak_setup_action(&mut game, active);
    finish_oak_setup_opponents(&mut game, active);
    (game, active)
}

#[test]
fn o_oak_normal_deal_foreign_actor_purchase_save_retry_undo_and_public_record() {
    let (mut game, active) = normal_dealt_oak_ready_to_buy();
    place(&mut game, "grain_seeds");
    finish_oak_setup_action(&mut game, active);
    assert_eq!(game.state.current_player, Some(1));
    let before = game.state.clone();
    let before_record = game.record();
    let wood = game.state.players[0]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    let food = game.state.players[0].inventory[&Good::Food];
    let other_inventory = game.state.players[1].inventory.clone();
    let command = Command::ChooseEffect {
        player: 0,
        key: BoundaryKey::Ability {
            instance_id: active,
            ability_index: 1,
        },
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game
        .apply("oak-foreign-normal-purchase", command.clone())
        .unwrap();
    let selected = game.clone();
    assert_eq!(
        game.apply("oak-foreign-normal-purchase", command).unwrap(),
        accepted
    );
    assert!(
        game == selected,
        "retry must retain the selected foreign purchase"
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    automatic(&mut game);
    automatic(&mut restored);
    assert!(
        game == restored,
        "restored foreign purchase must finish identically"
    );
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood + 6);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        food - 4
    );
    assert_eq!(game.state.players[1].inventory, other_inventory);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        1
    );
    assert_eq!(game.undo.as_ref().unwrap().actor, 0);
    game.validate().unwrap();
    assert!(
        game.record().replay().unwrap().game().state == game.state,
        "foreign purchase replay must match"
    );
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == before,
        "Undo must restore the foreign actor checkpoint"
    );
    assert!(
        restored.record() == before_record,
        "Undo must restore the public record"
    );
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        0
    );
    restored.validate().unwrap();
    assert!(
        restored.record().replay().unwrap().game().state == restored.state,
        "Undo replay must match"
    );
}

#[test]
fn g_deck_all_classic_cards_have_matching_executable_definitions() {
    let expected: BTreeSet<_> = (108001..=108119)
        .map(|number| CardId::try_from(number).expect("classic G card ID"))
        .collect();
    let metadata: BTreeSet<_> = cards::all_metadata()
        .iter()
        .filter(|entry| entry.deck == Some(cards::Deck::G))
        .map(|entry| entry.id)
        .collect();
    let implemented: Vec<_> = CardId::IMPLEMENTED
        .iter()
        .copied()
        .filter(|&id| cards::metadata(id).deck == Some(cards::Deck::G))
        .collect();
    assert_eq!(metadata, expected);
    assert_eq!(
        implemented.len(),
        expected.len(),
        "duplicate or missing G cards"
    );
    assert_eq!(
        implemented.iter().copied().collect::<BTreeSet<_>>(),
        expected
    );
    assert_eq!(
        implemented
            .iter()
            .filter(|&&id| cards::metadata(id).kind == CardKind::Occupation)
            .count(),
        60
    );
    assert_eq!(
        implemented
            .iter()
            .filter(|&&id| cards::metadata(id).kind == CardKind::MinorImprovement)
            .count(),
        59
    );
    for id in implemented {
        let definition = cards::card(id).expect("G card definition");
        assert_eq!(definition.kind, cards::metadata(id).kind, "{id:?}");
    }
}
