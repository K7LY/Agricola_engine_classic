//! Stored vegetables retain ordinary conversion opportunities and boundaries.
use super::*;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("giant-window-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settle(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if stop(game) {
            return;
        }
        let command = if let Some(window) = game.timing_observation() {
            window
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map(|choice| Command::ChooseEffect {
                    player: window.player,
                    key: choice.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: window.player,
                })
        } else if let Some(feed) = game.feeding_observation() {
            Command::Feed {
                player: feed.player,
                food: feed.required.min(feed.available_food),
            }
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded Giant Pumpkin continuation");
}

fn fixture(equipment: bool, extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hand = vec![CardId::GiantPumpkin];
    hand.extend_from_slice(extra);
    game.state.card_table =
        card_table::CardTable::new([hand, vec![], vec![], vec![], vec![]]).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 20)]);
    }
    game.state.players[0].inventory.extend([
        (Good::Vegetable, 1),
        (Good::Clay, 10),
        (Good::Wood, 10),
        (Good::Stone, 10),
    ]);
    for card in extra
        .iter()
        .copied()
        .chain(equipment.then_some(CardId::Fireplace2))
    {
        let conditions = game.card_play_conditions(
            0,
            (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0),
        );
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
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        let facts = game.card_farm_facts(0);
        game.state
            .card_table
            .commit_play_with_farm(prepared, activation, facts, cards::CardPlayTiming::Ordinary)
            .unwrap();
    }
    settle(&mut game, |g| {
        g.state.phase == Phase::Work
            && g.state.current_player == Some(0)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
            && g.state.timing_frames.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    settle(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let command = game
        .card_choices_for_card_at(0, "starting_player", CardId::GiantPumpkin)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
            && g.state.timing_frames.is_empty()
    });
    assert_eq!(
        game.stored_crop_for(0, CardId::GiantPumpkin),
        goods(&[(Good::Vegetable, 1)])
    );
    game.state.current_player = Some(0);
    game
}

fn work_end(round: u8, extra: &[CardId]) -> Game {
    let mut game = fixture(true, extra);
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    game.state.round = round;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    game
}

fn cook(game: &mut Game) {
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let command = game
        .during_ability_choices()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::ConvertStoredCrop {
                        method: crop_storage::StoredCropConversionMethod::Equipment {
                            equipment_source,
                            ..
                        }
                    },
                    ..
                } if equipment_source.card() == CardId::Fireplace2)
        })
        .expect("a settled current-round boundary must offer stored-pumpkin cooking");
    assert!(game.legal_actions().contains(&command));
    apply(game, command);
    settle(game, |g| {
        g.stored_crop_for(0, CardId::GiantPumpkin).is_empty()
    });
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food + 2))
    );
}

#[test]
fn z_giant_pumpkin_without_equipment_can_convert_to_one_food_without_spices() {
    let mut game = fixture(false, &[CardId::Spices]);
    let quotes = game.stored_crop_conversion_quotes(0, CardId::GiantPumpkin);
    assert_eq!(
        quotes.len(),
        1,
        "ordinary vegetables can become one food without equipment"
    );
    assert_eq!(quotes[0].input, goods(&[(Good::Vegetable, 1)]));
    assert_eq!(quotes[0].output, goods(&[(Good::Food, 1)]));
    let food = game.state.players[0].inventory[&Good::Food];
    let command = game
        .during_ability_choices()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::ConvertStoredCrop {
                        method: crop_storage::StoredCropConversionMethod::Raw
                    },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.stored_crop_for(0, CardId::GiantPumpkin).is_empty()
            && g.state.lifecycle.is_empty()
            && g.state.timing_frames.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(&event.result,
        Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::Spices))
    );
}

#[test]
fn z_giant_pumpkin_steamer_uses_real_grain_with_the_stored_vegetable() {
    let mut game = fixture(false, &[CardId::Steamer]);
    game.state.players[0].inventory.insert(Good::Grain, 1);
    let quote = game
        .stored_crop_conversion_quotes(0, CardId::GiantPumpkin)
        .into_iter()
        .find(|quote| {
            matches!(
                quote.method,
                StoredCropConversionMethod::Equipment {
                    equipment_source,
                    ..
                } if equipment_source.card() == CardId::Steamer)
        })
        .expect("Steamer can combine a real grain with the stored vegetable");
    assert_eq!(
        quote.input,
        goods(&[(Good::Vegetable, 1), (Good::Grain, 1)])
    );
    assert_eq!(quote.output, goods(&[(Good::Food, 5)]));
    let mut unfunded = game.clone();
    unfunded.state.players[0].inventory.remove(&Good::Grain);
    assert!(
        !unfunded
            .stored_crop_conversion_quotes(0, CardId::GiantPumpkin)
            .iter()
            .any(|quote| matches!(
                quote.method,
                StoredCropConversionMethod::Equipment {
                    equipment_source,
                    ..
                } if equipment_source.card() == CardId::Steamer))
    );
    let before = game.state.clone();
    let food = game.state.players[0].inventory[&Good::Food];
    let command = game
        .during_ability_choices()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::ConvertStoredCrop {
                        method: StoredCropConversionMethod::Equipment {
                            equipment_source,
                            ..
                        }
                    },
                    ..
                } if equipment_source.card() == CardId::Steamer)
        })
        .unwrap();
    apply(&mut game, command);
    settle(&mut game, |g| {
        matches!(
            g.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::ConvertStoredCrop { .. })
        )
    });
    let mut lost_grain = game.clone();
    lost_grain.state.players[0].inventory.remove(&Good::Grain);
    let unchanged = lost_grain.clone();
    assert!(
        lost_grain
            .apply("missing-steamer-grain", Command::Advance)
            .is_err()
    );
    assert!(lost_grain == unchanged);
    assert_eq!(
        lost_grain.stored_crop_for(0, CardId::GiantPumpkin),
        goods(&[(Good::Vegetable, 1)])
    );
    settle(&mut game, |g| {
        g.stored_crop_for(0, CardId::GiantPumpkin).is_empty()
            && g.state.lifecycle.is_empty()
            && g.state.timing_frames.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food + 5);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Grain));
    assert!(
        !game.state.players[0]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before);
}

#[test]
fn z_giant_pumpkin_public_conversion_choices_exclude_runtime_ids() {
    let game = fixture(true, &[]);
    let commands: Vec<_> = game
        .during_ability_choices()
        .into_iter()
        .filter(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::ConvertStoredCrop { .. },
                    ..
                }
            )
        })
        .collect();
    assert_eq!(commands.len(), 2);
    for command in commands {
        let decision = game.record_decision(&command).unwrap().unwrap();
        let value = serde_json::to_value(&decision).unwrap();
        assert_eq!(value["type"], "choose_stored_crop_conversion");
        let text = serde_json::to_string(&decision).unwrap();
        assert!(!text.contains("activation_event_id"));
        assert!(!text.contains("opportunity_id"));
        let decoded: RecordDecision = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(decoded.resolve(&game).unwrap(), command);
        let Command::ChooseEffectOption { option, .. } = command else {
            unreachable!()
        };
        let RecordDecision::ChooseStoredCropConversion { effect, .. } = decision else {
            unreachable!()
        };
        let generic = RecordDecision::ChooseEffectOption {
            player: 0,
            effect,
            option,
        };
        assert!(generic.resolve(&game).is_err());
        assert!(
            serde_json::from_value::<RecordDecision>(serde_json::to_value(&generic).unwrap())
                .is_err()
        );
        let mut injected = value;
        injected["method"]["equipment_activation_event_id"] = serde_json::json!(99);
        assert!(serde_json::from_value::<RecordDecision>(injected).is_err());
    }
}

#[test]
fn z_giant_pumpkin_can_cook_after_the_final_work_phase() {
    cook(&mut work_end(14, &[]));
}

#[test]
fn z_giant_pumpkin_can_cook_after_last_feeding_but_not_interrupt_accepted_payment() {
    for round in [4, 14] {
        let mut game = work_end(round, &[]);
        game.state.round_starting_player = 1;
        settle(&mut game, |g| {
            g.feeding_observation().is_some_and(|feed| feed.player == 0)
        });
        let feed = game.feeding_observation().unwrap();
        apply(
            &mut game,
            Command::Feed {
                player: 0,
                food: feed.required,
            },
        );
        for _ in 0..30 {
            if game.state.lifecycle_trace.iter().any(|event| {
                event.actor == Some(0)
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
            }) {
                break;
            }
            assert!(
                !game
                    .during_ability_sources()
                    .iter()
                    .any(|(_, card, _)| *card == CardId::GiantPumpkin)
            );
            apply(&mut game, Command::Advance);
        }
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .any(|event| event.actor == Some(0)
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. })))
        );
        cook(&mut game);
        assert_eq!(game.state.round, round);
    }
}

#[test]
fn z_giant_pumpkin_reusing_a_grocer_window_has_an_independent_undo() {
    let mut game = fixture(true, &[CardId::Grocer]);
    let activation = game
        .state
        .card_table
        .activation(CardId::Grocer)
        .unwrap()
        .event_id;
    let key = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::Grocer)
        .unwrap()
        .2;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    settle(&mut game, |g| {
        g.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation,
        }) == 1
            && g.timing_observation().is_some()
    });
    let before = game.state.clone();
    cook(&mut game);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "cooking Undo must retain the completed Grocer purchase"
    );
}

#[test]
fn z_giant_pumpkin_can_cook_after_the_last_winterer_receipt_before_harvest_closes() {
    let mut game = work_end(14, &[CardId::Winterer]);
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|window| {
            window.operation.target == "harvest" && window.boundary == Boundary::End
        })
    });
    let frame = game.timing_observation().unwrap().frame_id;
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Winterer)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    settle(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Vegetable) == Some(&1)
            && (g.state.timing_frames.is_empty()
                || g.timing_observation()
                    .is_some_and(|window| window.frame_id == frame))
    });
    let mut declined = game.clone();
    assert!(
        declined
            .legal_actions()
            .contains(&Command::FinishTiming { player: 0 })
    );
    apply(&mut declined, Command::FinishTiming { player: 0 });
    settle(&mut declined, |g| g.state.phase == Phase::GameComplete);
    assert_eq!(
        declined.stored_crop_for(0, CardId::GiantPumpkin),
        goods(&[(Good::Vegetable, 1)])
    );
    cook(&mut game);
    settle(&mut game, |g| g.state.phase == Phase::GameComplete);
    assert!(game.stored_crop_for(0, CardId::GiantPumpkin).is_empty());
}

#[test]
fn z_giant_pumpkin_can_cook_while_an_ordinary_farm_choice_waits() {
    let mut game = fixture(true, &[]);
    game.state.players[0].workers.fill(None);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    settle(&mut game, |g| {
        g.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice && g.state.lifecycle.is_empty()
        })
    });
    let action = game.state.pending.as_ref().unwrap().action_event_id;
    let workers = game.state.players[0].workers.clone();
    let spaces = game.state.spaces.clone();
    cook(&mut game);
    settle(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.pending.as_ref().unwrap().action_event_id, action);
    assert_eq!(
        game.state.pending.as_ref().unwrap().stage,
        Stage::ActionChoice
    );
    assert_eq!(game.state.players[0].workers, workers);
    assert_eq!(game.state.spaces, spaces);
}

#[test]
fn z_giant_pumpkin_cannot_reopen_play_during_final_scoring() {
    let mut game = work_end(14, &[CardId::HideFarmer]);
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|window| {
            window
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::HideFarmer)
        })
    });
    assert!(game.state.outcome.is_none());
    assert!(
        !game
            .during_ability_sources()
            .iter()
            .any(|(_, card, _)| *card == CardId::GiantPumpkin)
    );
    assert_eq!(
        game.stored_crop_for(0, CardId::GiantPumpkin),
        goods(&[(Good::Vegetable, 1)])
    );
}
