//! Successful owner growth retires the instructor, while other growth pays a fee.
use super::*;
#[test]
fn o_ski_instructor_definition_retains_normal_occupation_and_four_player_minimum() {
    let definition =
        cards::card(CardId::try_from(105004).unwrap()).expect("Ski Instructor must execute");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(cards::metadata(definition.id).min_players, Some(4));
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("o-ski-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn key(game: &Game) -> Option<BoundaryKey> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .into_iter()
            .find(|choice| choice.source_card == CardId::SkiInstructor)
            .map(|choice| choice.key)
    })
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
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
    panic!("bounded instructor continuation");
}
fn fixture(activate: bool) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table =
        CardTable::new([vec![], vec![CardId::SkiInstructor], vec![], vec![], vec![]]).unwrap();
    if activate {
        own(&mut game);
    }
    game.state.round = 14;
    game.state
        .spaces
        .push(round_space("family_growth_without_room"));
    game
}
fn own(game: &mut Game) {
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            1,
            CardId::SkiInstructor,
            &game.state.players[1].inventory,
            CostChoice::Resources,
            game.card_play_conditions(1, Some(0)),
            1,
        )
        .unwrap();
    assert!(ready.quote().pay.is_empty());
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
}
fn grow(game: &mut Game, player: usize, expect_fee: bool) {
    game.state.current_player = Some(player);
    for actor in &mut game.state.players {
        actor.workers.fill(None);
    }
    apply(
        game,
        Command::Place {
            player,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    until(game, |game| {
        key(game).is_some() || (game.state.pending.is_none() && game.state.lifecycle.is_empty())
    });
    assert_eq!(key(game).is_some(), expect_fee);
}
fn finish(game: &mut Game) {
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
#[test]
fn o_ski_instructor_other_growth_transfers_food_and_borrows_only_missing_food() {
    let mut game = fixture(true);
    for index in 0..3 {
        grow(&mut game, 0, true);
        assert_eq!(game.state.players[0].workers.len(), index + 3);
        assert_eq!(game.timing_observation().unwrap().player, 1);
        finish(&mut game);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            2u32.saturating_sub(index as u32 + 1)
        );
        assert_eq!(
            game.state.players[1].inventory.get(&Good::Food),
            Some(&(index as u32 + 4))
        );
        assert_eq!(game.state.players[0].begging, u32::from(index == 2));
    }
}
#[test]
fn o_ski_instructor_successful_owner_growth_deactivates_without_removing_the_occupation() {
    let mut game = fixture(true);
    game.state.current_player = Some(1);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FamilyGrowBody)
            && game.state.lifecycle.is_empty()
    });
    let activation = game
        .state
        .card_table
        .activation(CardId::SkiInstructor)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    finish(&mut game);
    let activation = game
        .state
        .card_table
        .activation(CardId::SkiInstructor)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert!(
        game.state
            .card_table
            .owned(1)
            .unwrap()
            .contains(&CardId::SkiInstructor)
    );
    assert_eq!(game.state.card_table.occupation_count(1).unwrap(), 1);
    grow(&mut game, 0, false);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&3));
}

#[test]
fn o_ski_instructor_pre_play_growth_does_not_deactivate_a_new_activation() {
    let mut game = fixture(false);
    grow(&mut game, 1, false);
    own(&mut game);
    let activation = game
        .state
        .card_table
        .activation(CardId::SkiInstructor)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    grow(&mut game, 0, true);
    finish(&mut game);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
}
#[test]
fn o_ski_instructor_payment_body_is_atomic_source_bound_saved_and_retryable() {
    let mut game = fixture(true);
    grow(&mut game, 0, true);
    let command = Command::ChooseEffect {
        player: 1,
        key: key(&game).unwrap(),
    };
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::CollectGrowthFood { .. }
            )
        })
    });
    let before = game.clone();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("saved-ski-tax", Command::Advance).unwrap();
    restored.apply("saved-ski-tax", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("saved-ski-tax", Command::Advance).unwrap(),
        receipt
    );
    assert!(game == once, "retry must not mutate state");
    assert!(game == restored, "saved continuation must match");
    let result = game
        .state
        .lifecycle_trace
        .last()
        .unwrap()
        .result
        .as_ref()
        .unwrap();
    assert!(
        matches!(result, rounds::LifecycleResult::GrowthFoodTransfer {
        payer: 0, paid: 1, begging: 0, from: GoodsSource::PlayerStock {player: 0}, goods, ..
    } if goods == &crate::goods(&[(Good::Food, 1)]))
    );
    for scenario in 0..6 {
        let mut corrupt = before.clone();
        if scenario == 0 {
            corrupt.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
        } else if scenario == 1 {
            corrupt.state.players[1]
                .inventory
                .insert(Good::Food, u32::MAX);
        } else if scenario == 2 {
            let activation = corrupt
                .state
                .card_table
                .activation(CardId::SkiInstructor)
                .unwrap()
                .event_id;
            corrupt
                .record_source_use(
                    crate::occupation_sources::AbilityUseKey::Physical {
                        activation_event_id: activation,
                    },
                    None,
                )
                .unwrap();
        } else if scenario == 3 {
            corrupt
                .state
                .trace
                .iter_mut()
                .find(|event| event.stage == Stage::FamilyGrowBody)
                .unwrap()
                .family = None;
        } else if scenario == 4 {
            corrupt.state.players[0].inventory.remove(&Good::Food);
            corrupt.state.players[0].begging = u32::MAX;
        } else {
            let rounds::LifecycleEffect::CollectGrowthFood { source, .. } =
                &mut corrupt.state.lifecycle.front_mut().unwrap().effect
            else {
                panic!("frozen growth fee body");
            };
            source.source = crate::occupation_sources::RuleSource::Physical {
                source: crate::occupation_sources::PhysicalRuleSource {
                    activation_event_id: source.activation_event_id() + 1,
                    ..source.source.physical()
                },
            };
        }
        let prior = corrupt.clone();
        assert!(corrupt.apply("invalid-ski-body", Command::Advance).is_err());
        assert!(corrupt == prior, "failed body must be atomic");
    }
}
fn normal_step(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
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
    let legal = game.legal_actions();
    legal
        .iter()
        .find(|command| match command {
            Command::Place { space, .. } => game.state.spaces.iter().any(|candidate| {
                candidate.id == *space
                    && (!candidate.refill.is_empty() || !candidate.immediate.is_empty())
            }),
            _ => false,
        })
        .or_else(|| {
            legal
                .iter()
                .find(|command| matches!(command, Command::FinishAction { .. }))
        })
        .cloned()
        .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
}
fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..800 {
        if stop(game) {
            return;
        }
        let command = normal_step(game);
        apply(game, command);
    }
    panic!("bounded ordinary growth");
}
fn turn(game: &mut Game, player: usize, round: u8) {
    normal_until(game, |game| {
        game.round() == round
            && game.state.current_player == Some(player)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
}
fn place_normal(game: &mut Game, player: usize, space: &str) {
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
}
fn play_normal(game: &mut Game, player: usize, card: CardId) {
    place_normal(game, player, "occupation");
    normal_until(game, |game| {
        game.legal_actions().iter().any(|command|
        matches!(command, Command::ChooseCard { card: chosen, .. } if *chosen == card))
    });
    let play = game
        .card_choices_for_card_at(player, "occupation", card)
        .into_iter()
        .next()
        .unwrap();
    apply(game, play);
}
#[test]
fn o_ski_instructor_normal_k_o_lover_tax_save_retry_undo_and_public_record() {
    let mut game = Game::with_decks(10, 0, vec![Deck::K, Deck::O]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::SkiInstructor)
    );
    assert!(
        game.state
            .card_table
            .hand(1)
            .unwrap()
            .contains(&CardId::Lover)
    );
    let checkpoint = game.clone();
    play_normal(&mut game, 0, CardId::SkiInstructor);
    normal_until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert!(undone.state == checkpoint.state, "Undo must restore state");
    assert_eq!(undone.record(), checkpoint.record());
    turn(&mut game, 1, 1);
    place_normal(&mut game, 1, "day_laborer");
    turn(&mut game, 0, 1);
    place_normal(&mut game, 0, "starting_player");
    turn(&mut game, 1, 1);
    let command = normal_step(&game);
    assert!(matches!(command, Command::Place { player: 1, .. }));
    apply(&mut game, command);
    turn(&mut game, 0, 2);
    place_normal(&mut game, 0, "forest");
    turn(&mut game, 1, 2);
    play_normal(&mut game, 1, CardId::Lover);
    normal_until(&mut game, |game| key(game).is_some());
    assert_eq!(game.state.players[1].workers.len(), 3);
    let food = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    let command = Command::ChooseEffect {
        player: 0,
        key: key(&game).unwrap(),
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let accepted = game.apply("normal-ski-tax", command.clone()).unwrap();
    restored.apply("normal-ski-tax", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("normal-ski-tax", command).unwrap(), accepted);
    assert!(game == once, "retry must not mutate state");
    for candidate in [&mut game, &mut restored] {
        normal_until(candidate, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    assert!(game == restored, "saved continuation must match");
    assert_eq!(
        game.state.players[0].inventory.get(&Good::Food),
        Some(&(food + 1))
    );
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|event| event.boundary.is_none()
                && matches!(
                    &event.result,
                    Some(rounds::LifecycleResult::GrowthFoodTransfer {
                        payer: 1,
                        paid: 1,
                        begging: 0,
                        from: GoodsSource::PlayerStock { player: 1 },
                        ..
                    })
                ))
    );
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        replay.game().state == game.state,
        "public replay must match"
    );
    assert_eq!(replay.record(), record);
}

#[test]
fn o_ski_instructor_twins_still_pay_only_once_for_one_successful_growth() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::MotherOfTwins],
        vec![CardId::SkiInstructor],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    own(&mut game);
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::MotherOfTwins,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    );
    finish(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    game.state.round = 14;
    game.state.current_player = Some(0);
    for player in &mut game.state.players {
        player.workers.fill(None);
    }
    game.state
        .spaces
        .push(round_space("family_growth_without_room"));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::MotherOfTwins)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::MotherOfTwins)
        .unwrap()
        .key;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, |game| {
        crate::o_ski_instructor_tests::key(game).is_some()
    });
    assert_eq!(game.state.players[0].workers.len(), 4);
    finish(&mut game);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&4));
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::GrowthFoodTransfer { .. })
                ))
            .count(),
        1
    );
}
