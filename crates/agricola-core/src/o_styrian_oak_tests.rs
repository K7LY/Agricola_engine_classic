use super::*;
#[test]
fn o_oak_printed_contract() {
    let id = CardId::try_from(105024).unwrap();
    let d = cards::card(id).expect("Oak executable definition");
    assert_eq!(
        d.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(
        d.prerequisite,
        cards::Prerequisite::Occupations { minimum: 1 }
    );
    assert_eq!(d.printed_points, 0);
}

fn apply(game: &mut Game, command: Command) {
    let id = format!("oak-{}", game.ledger.len());
    game.apply(&id, command).unwrap();
}
fn drain(game: &mut Game) {
    for _ in 0..100 {
        if game.state.lifecycle.is_empty() {
            return;
        }
        let actions = game.legal_actions();
        let action = actions
            .iter()
            .find(|a| matches!(a, Command::ChooseEffect { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|a| matches!(a, Command::FinishTiming { .. }))
            })
            .or_else(|| actions.iter().find(|a| matches!(a, Command::Advance)))
            .cloned()
            .expect("deterministic Oak child");
        apply(game, action);
    }
    panic!("Oak child did not finish");
}
fn fixture(food: u32) -> Game {
    let mut game = Game::new(73, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 {
            vec![CardId::Academic, CardId::StyrianOak]
        } else {
            vec![]
        }
    }))
    .unwrap();
    for card in [CardId::Academic, CardId::StyrianOak] {
        let prepared = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                card,
                &goods(&[(Good::Food, 100)]),
                cards::CostChoice::Resources,
                card_table::CardPlayConditions {
                    occupation_food_cost: Some(0),
                    farm: cards::FarmFacts::default(),
                    owner_on_fishing: false,
                },
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    drain(&mut game);
    game.state.players[0].inventory = goods(&[(Good::Food, food)]);
    game
}
fn activation(game: &Game) -> u64 {
    game.state
        .card_table
        .activation(CardId::StyrianOak)
        .unwrap()
        .event_id
}
fn price(game: &Game) -> u8 {
    game.price_marker_facts(0, CardId::StyrianOak, Some(activation(game)))
        .unwrap()
        .remaining
}
fn countdown(game: &mut Game, round: u8) {
    game.state.round = round;
    let operation = game.operation("round-start-phase", None).unwrap();
    Game::queue_operation(
        &mut game.state.lifecycle,
        game.state.phase,
        round,
        &operation,
        Some(0),
        rounds::LifecycleEffect::None,
    );
    drain(game);
}
fn purchase(game: &Game) -> Command {
    let active = activation(game);
    game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseEffect { key: BoundaryKey::Ability { instance_id, ability_index: 1 }, .. } if *instance_id == active)).expect("live funded Oak purchase")
}
#[test]
fn o_oak_price_markers_are_not_funding_and_countdown_is_mandatory_once_per_future_round() {
    let mut game = fixture(0);
    assert_eq!(price(&game), 5);
    assert_eq!(game.card_observation(0).price_markers[0].remaining, 5);
    assert!(!game.legal_actions().iter().any(|command| matches!(command, Command::ChooseEffect { key: BoundaryKey::Ability { instance_id, .. }, .. } if *instance_id == activation(&game))));
    countdown(&mut game, 1);
    assert_eq!(price(&game), 5);
    for round in 2..=6 {
        countdown(&mut game, round);
        assert_eq!(price(&game), 6 - round);
        let trace_len = game.state.lifecycle_trace.len();
        countdown(&mut game, round);
        assert_eq!(price(&game), 6 - round);
        assert!(
            !game.state.lifecycle_trace[trace_len..]
                .iter()
                .any(|event| matches!(
                    &event.result,
                    Some(LifecycleResult::PriceMarkerReturn { .. })
                ))
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
    }
    countdown(&mut game, 7);
    assert_eq!(price(&game), 0);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(
                    &event.result,
                    Some(LifecycleResult::PriceMarkerReturn { .. })
                ))
            .count(),
        5
    );
}
#[test]
fn o_oak_actual_payment_records_once_including_zero_price_and_receives_supply_wood() {
    for remaining in [5, 4, 0] {
        let mut game = fixture(remaining);
        for round in 2..=6 - remaining as u8 {
            countdown(&mut game, round);
        }
        assert_eq!(price(&game), remaining as u8);
        let active = activation(&game);
        let command = purchase(&game);
        game.apply("buy-oak", command.clone()).unwrap();
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: active
            }),
            0
        );
        let accepted = game.clone();
        game.apply("buy-oak", command).unwrap();
        assert!(game == accepted, "Oak state must match");
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        drain(&mut game);
        drain(&mut restored);
        assert!(game == restored, "Oak state must match");
        assert_eq!(
            game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
                activation_event_id: active
            }),
            1
        );
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            0
        );
        assert_eq!(game.state.players[0].inventory[&Good::Wood], 6);
        assert_eq!(price(&game), remaining as u8);
        assert!(game.card_observation(0).price_markers[0].used);
        assert!(!game.legal_actions().contains(&purchase_command(active)));
        assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, from: GoodsSource::GeneralStock, goods: received, .. }) if source.card() == CardId::StyrianOak && received == &goods(&[(Good::Wood, 6)]))));
    }
}
fn purchase_command(active: u64) -> Command {
    Command::ChooseEffect {
        player: 0,
        key: BoundaryKey::Ability {
            instance_id: active,
            ability_index: 1,
        },
    }
}

#[test]
fn o_oak_changed_funding_and_stale_source_fail_atomically_at_real_body() {
    let mut game = fixture(5);
    let active = activation(&game);
    let command = purchase(&game);
    apply(&mut game, command);
    for _ in 0..20 {
        if matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::PayAbility { .. })
        ) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    assert!(matches!(
        game.state.lifecycle.front().map(|step| &step.effect),
        Some(rounds::LifecycleEffect::PayAbility { .. })
    ));
    let mut unfunded = game.clone();
    unfunded.state.players[0].inventory = goods(&[(Good::Food, 4)]);
    let before = unfunded.clone();
    assert!(
        unfunded
            .apply("oak-unfunded-body", Command::Advance)
            .is_err()
    );
    assert!(unfunded == before, "Oak state must match");
    assert_eq!(
        unfunded.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        0
    );
    let mut full = game.clone();
    full.state.players[0]
        .inventory
        .insert(Good::Wood, u32::MAX - 5);
    let before = full.clone();
    assert!(
        full.apply("oak-wood-headroom-body", Command::Advance)
            .is_err()
    );
    assert!(full == before, "Oak state must match");
    assert_eq!(
        full.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        0
    );
    let mut stale = game;
    if let rounds::LifecycleEffect::PayAbility { source, .. } =
        &mut stale.state.lifecycle.front_mut().unwrap().effect
    {
        source.source = crate::occupation_sources::RuleSource::Physical {
            source: crate::occupation_sources::PhysicalRuleSource {
                activation_event_id: source.activation_event_id() + 1,
                ..source.source.physical()
            },
        };
    }
    let before = stale.clone();
    assert!(stale.apply("oak-stale-body", Command::Advance).is_err());
    assert!(stale == before, "Oak state must match");
    assert_eq!(
        stale.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        0
    );
}

#[test]
fn o_oak_return_revalidates_current_price_at_body_and_serializes_partial_operation() {
    let mut game = fixture(0);
    game.state.round = 2;
    let operation = game.operation("round-start-phase", None).unwrap();
    Game::queue_operation(
        &mut game.state.lifecycle,
        game.state.phase,
        2,
        &operation,
        Some(0),
        rounds::LifecycleEffect::None,
    );
    for _ in 0..20 {
        if game.timing_observation().is_some() {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StyrianOak)
        .unwrap();
    assert_eq!(choice.execution, crate::abilities::Execution::Mandatory);
    assert_eq!(
        choice.effect,
        TimingEffect::ReturnPriceMarker { remaining: 5 }
    );
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: choice.key,
        },
    );
    for _ in 0..20 {
        if matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(rounds::LifecycleEffect::ReturnPriceMarker { .. })
        ) {
            break;
        }
        apply(&mut game, Command::Advance);
    }
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let mut stale = restored.clone();
    let rounds::LifecycleEffect::ReturnPriceMarker { remaining, .. } =
        &mut stale.state.lifecycle.front_mut().unwrap().effect
    else {
        panic!("actual return Body")
    };
    *remaining = 4;
    let before = stale.clone();
    assert!(
        stale
            .apply("oak-return-price-changed", Command::Advance)
            .is_err()
    );
    assert!(stale == before, "Oak state must match");
    assert_eq!(price(&stale), 5);
    drain(&mut restored);
    drain(&mut game);
    assert!(game == restored, "Oak state must match");
    assert_eq!(price(&restored), 4);
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&restored)
        }),
        0
    );
}

#[test]
fn o_oak_foreign_work_purchase_restores_the_original_actor() {
    let mut game = fixture(5);
    game.state.current_player = Some(1);
    let before = game.state.clone();
    let active = activation(&game);
    let command = purchase(&game);
    apply(&mut game, command);
    drain(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 6);
    assert_eq!(
        game.state.players[1]
            .inventory
            .get(&Good::Wood)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        1
    );
    assert_eq!(game.undo.as_ref().unwrap().actor, 0);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before, "Oak state must match");
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        0
    );
}

#[test]
fn o_oak_queued_purchase_rechecks_owner_key_price_and_prior_use_at_body() {
    for remaining in [5, 0] {
        let mut game = fixture(remaining);
        for round in 2..=6 - remaining as u8 {
            countdown(&mut game, round);
        }
        let active = activation(&game);
        let command = purchase(&game);
        apply(&mut game, command);
        for _ in 0..20 {
            if matches!(
                game.state.lifecycle.front().map(|step| &step.effect),
                Some(rounds::LifecycleEffect::PayAbility { .. })
            ) {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        for changed in 0..5 {
            let mut stale = game.clone();
            let rounds::LifecycleEffect::PayAbility {
                player,
                source,
                goods: payment,
            } = &mut stale.state.lifecycle.front_mut().unwrap().effect
            else {
                panic!("actual purchase payment Body")
            };
            match changed {
                0 => *player = 1,
                1 => {
                    source.key = BoundaryKey::Ability {
                        instance_id: active,
                        ability_index: 0,
                    }
                }
                2 => source.trigger_event_id += 1,
                3 => *payment = goods(&[(Good::Food, remaining + 1)]),
                4 => stale
                    .record_source_use(
                        crate::occupation_sources::AbilityUseKey::Physical {
                            activation_event_id: active,
                        },
                        None,
                    )
                    .unwrap(),
                _ => unreachable!(),
            }
            let before = stale.clone();
            assert!(
                stale
                    .apply("oak-recheck-purchase-body", Command::Advance)
                    .is_err(),
                "changed contract {changed} at price {remaining} must be rejected"
            );
            assert!(stale == before, "rejected Oak payment must be atomic");
        }
    }
}

fn timing_next_command(game: &Game, keep_food: u32) -> Command {
    let actions = game.legal_actions();
    if let Some(timing) = game.timing_observation() {
        if let Some(choice) = timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
        {
            return actions.iter().find(|command| matches!(command, Command::ChooseEffectOption { key, .. } if *key == choice.key))
                .cloned().unwrap_or(Command::ChooseEffect { player: timing.player, key: choice.key });
        }
        return Command::FinishTiming {
            player: timing.player,
        };
    }
    if let Some(feeding) = game.feeding_observation() {
        return Command::Feed {
            player: feeding.player,
            food: feeding
                .available_food
                .saturating_sub(if feeding.player == 0 { keep_food } else { 0 })
                .min(feeding.required),
        };
    }
    if game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.phase == Phase::Work
    {
        for space in [
            "p5_wood_4",
            "p5_clay_3",
            "reed_bank",
            "clay_pit",
            "grain_seeds",
            "p5_reed_stone_wood",
            "forest",
            "plow_field",
            "occupation",
            "build_rooms_or_stables",
        ] {
            if let Some(command) = actions.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space)) {
                return command.clone();
            }
        }
    }
    game.recommend().unwrap_or(Command::Advance)
}

#[track_caller]
fn timing_drive(game: &mut Game, keep_food: u32, stop: impl Fn(&Game) -> bool) {
    for _ in 0..5_000 {
        if stop(game) {
            return;
        }
        let command = timing_next_command(game, keep_food);
        assert!(
            game.legal_actions().contains(&command),
            "timing driver must use a legal command"
        );
        apply(game, command);
    }
    panic!("Oak timing boundary was not reached");
}

fn timing_settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn timing_play(game: &mut Game, card: CardId, space: &str, keep_food: u32) {
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, space: actual, .. } if actual == space)).unwrap();
    apply(game, command);
    timing_drive(game, keep_food, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseCard { player: 0, card: actual, .. } if *actual == card))
    });
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseCard { player: 0, card: actual, .. } if *actual == card)).unwrap();
    apply(game, command);
    timing_drive(game, keep_food, timing_settled);
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::CardBody
            && event.actor == 0
            && event
                .card
                .as_ref()
                .and_then(|card| card.result.as_ref())
                .is_some_and(|result| result.card == card)
    }));
}

fn timing_late_game(winterer: bool) -> Game {
    let mut game = Game::new(105_024, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 {
            let mut hand = vec![CardId::Mendicant, CardId::StyrianOak];
            if winterer {
                hand.push(CardId::Winterer);
            }
            hand
        } else {
            vec![]
        }
    }))
    .unwrap();
    let keep_food = if winterer { 2 } else { 0 };
    timing_drive(&mut game, keep_food, |game| {
        timing_settled(game)
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
    });
    timing_play(&mut game, CardId::Mendicant, "occupation", keep_food);
    timing_drive(&mut game, keep_food, |game| {
        timing_settled(game) && game.state.current_player == Some(0)
    });
    timing_play(&mut game, CardId::StyrianOak, "starting_player", keep_food);
    if winterer {
        timing_drive(&mut game, keep_food, |game| {
            game.state.round == 2 && timing_settled(game) && game.state.current_player == Some(0)
        });
        timing_play(&mut game, CardId::Winterer, "occupation", keep_food);
        timing_drive(&mut game, keep_food, |game| {
            timing_settled(game) && game.state.current_player == Some(0)
        });
        let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: 0, space, .. } if space == "day_laborer")).unwrap();
        apply(&mut game, command);
        timing_drive(&mut game, keep_food, timing_settled);
    }
    timing_drive(&mut game, keep_food, |game| {
        game.state.round == 14
            && game.state.phase == Phase::WorkPhaseComplete
            && timing_settled(game)
    });
    assert_eq!(price(&game), 0);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&game)
        }),
        0
    );
    assert!(
        game.state.players[0].begging > 0,
        "actual underfeeding must make Mendicant eligible"
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(&event.result, Some(LifecycleResult::Feeding { begging, .. }) if *begging > 0)));
    game
}

#[test]
fn o_oak_timing_last_work_phase_completion_preserves_free_purchase_retry_save_and_undo() {
    let mut game = timing_late_game(false);
    let command = purchase_command(activation(&game));
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert!(
        game.legal_actions().contains(&command),
        "unused Oak must remain available after the last worker and before round transition"
    );
    let before = game.state.clone();
    let wood = game.state.players[0]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    let accepted = game.apply("oak-last-work", command.clone()).unwrap();
    let selected = game.clone();
    assert_eq!(game.apply("oak-last-work", command).unwrap(), accepted);
    assert!(game == selected, "retry must retain the selected purchase");
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    timing_drive(&mut game, 0, timing_settled);
    timing_drive(&mut restored, 0, timing_settled);
    assert!(
        game == restored,
        "saved free purchase must settle identically"
    );
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&game)
        }),
        1
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood + 6);
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == before,
        "Undo must restore the last-work decision"
    );
    assert_eq!(
        restored.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&restored)
        }),
        0
    );
}

#[test]
fn o_oak_timing_final_scoring_mendicant_cannot_reopen_purchase_after_the_last_harvest() {
    let mut game = timing_late_game(false);
    let command = purchase_command(activation(&game));
    timing_drive(&mut game, 0, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "final-scoring"
                && timing.boundary == Boundary::Start
                && timing.player == 0
        })
    });
    let timing = game.timing_observation().unwrap();
    assert!(timing.choices.iter().any(|choice| choice.source_card == CardId::Mendicant && matches!(choice.effect, TimingEffect::DiscardBegging { maximum } if maximum > 0)));
    assert!(
        game.legal_actions()
            .contains(&Command::FinishTiming { player: 0 })
    );
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.round == 14
                && event.operation.target == "harvest"
                && event.boundary == Some(Boundary::End))
    );
    assert!(
        !game.legal_actions().contains(&command),
        "Mendicant final-scoring decision must not reopen an ended-game Oak purchase"
    );
    let before = game.clone();
    assert!(game.apply("oak-too-late", command).is_err());
    assert!(game == before, "rejected late purchase must be atomic");
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation(&game)
        }),
        0
    );
}

#[test]
fn o_oak_timing_last_harvest_end_keeps_the_final_free_purchase_after_winterer() {
    let mut game = timing_late_game(true);
    timing_drive(&mut game, 2, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.operation.target == "harvest"
                && timing.boundary == Boundary::End
                && timing.player == 0
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Winterer)
        })
    });
    let winterer = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Winterer)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: winterer,
        },
    );
    timing_drive(&mut game, 0, |game| {
        !game.state.lifecycle.iter().any(|step| matches!(step.effect, rounds::LifecycleEffect::CompleteTimingEffect { key, .. } if key == winterer))
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert!(
        game.timing_observation()
            .is_some_and(|timing| timing.operation.target == "harvest"
                && timing.boundary == Boundary::End
                && timing.player == 0),
        "last Harvest.End owner must retain a choice after Winterer finishes while Oak is unused"
    );
    let active = activation(&game);
    let command = purchase_command(active);
    assert!(game.legal_actions().contains(&command));
    let before = game.state.clone();
    let wood = game.state.players[0]
        .inventory
        .get(&Good::Wood)
        .copied()
        .unwrap_or(0);
    apply(&mut game, command.clone());
    timing_drive(&mut game, 0, |game| {
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical { activation_event_id: active }) == 1
            && !game.state.lifecycle.iter().any(|step| matches!(step.effect, rounds::LifecycleEffect::CompleteTimingEffect { key, .. } if key == BoundaryKey::Ability { instance_id: active, ability_index: 1 }))
    });
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood + 6);
    assert!(!game.legal_actions().contains(&command));
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo must restore the final harvest choice"
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: active
        }),
        0
    );
}
