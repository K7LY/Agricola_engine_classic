use super::*;
use crate::rounds::LifecycleEffect;
use crate::worker_availability::{GuestPlacementTiming, GuestUseDecision};

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("herald-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..2_000 {
        if stop(game) {
            return;
        }
        let command = if let Some((player, guest)) = game.delayed_guest_offer() {
            Command::ChooseDelayedGuest {
                player,
                guest,
                use_guest: false,
            }
        } else if let Some(timing) = game.timing_observation() {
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
    panic!("Herald interaction did not reach its expected boundary");
}

fn fixture(active: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty() && game.state.pending.is_none()
    });
    game.state.card_table = CardTable::new(std::array::from_fn(|owner| {
        if owner == 0 { active.to_vec() } else { vec![] }
    }))
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 20)]);
    for &card in active {
        let conditions = game.card_play_conditions(0, Some(0));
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

fn swap_remaining(game: &Game) -> Command {
    let expected = game.private_round_observation(0).unwrap();
    let mut positions = expected
        .schedule
        .iter()
        .map(|card| card.round)
        .collect::<Vec<_>>();
    positions.swap(0, 1);
    Command::ReorderFutureRounds {
        player: 0,
        order: future_rounds::PrivateRoundOrder {
            expected,
            positions,
        },
    }
}

#[test]
fn z_herald_interaction_delayed_guest_offer_allows_private_inspection_without_resolving_offer() {
    let mut game = fixture(&[CardId::Herald]);
    for actor in &mut game.state.players[1..] {
        actor.workers.fill(Some("fixture-finished".into()));
    }
    game.state.players[0].workers[1] = Some("fixture-finished".into());
    game.state.players[2].guest_workers.push(GuestWorker {
        timing: GuestPlacementTiming::AfterOrdinaryPeople,
        use_decision: GuestUseDecision::Undecided,
        round: game.state.round,
        space: None,
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    );
    drive(&mut game, |game| game.delayed_guest_offer().is_some());
    assert_eq!(game.delayed_guest_offer(), Some((2, 0)));
    let before = game.state.clone();
    assert!(
        game.legal_actions_for(0)
            .unwrap()
            .contains(&Command::InspectFutureRounds {
                player: 0,
                source_card: CardId::Herald
            })
    );
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    assert_eq!(game.delayed_guest_offer(), Some((2, 0)));
    assert_eq!(game.state.pending, before.pending);
    assert_eq!(game.state.lifecycle, before.lifecycle);
    assert_eq!(game.state.players, before.players);
    assert_eq!(game.state.current_player, before.current_player);
    let inspected = game.state.clone();
    let reorder = swap_remaining(&game);
    apply(&mut game, reorder);
    assert_eq!(game.state, inspected);
    assert!(game.undo.is_none());
    assert!(game.observe(2).unwrap().private_rounds.is_none());
    apply(
        &mut game,
        Command::ChooseDelayedGuest {
            player: 2,
            guest: 0,
            use_guest: false,
        },
    );
    assert_eq!(
        game.state.players[2].guest_workers[0].use_decision,
        GuestUseDecision::Declined
    );
}

#[test]
fn z_herald_interaction_foreign_feeding_and_grocer_child_keep_the_original_decision() {
    let mut game = fixture(&[CardId::Herald, CardId::Grocer]);
    game.state.phase = Phase::Feeding;
    game.state.current_player = Some(4);
    let operation = game.operation("harvest-feeding", None).unwrap();
    game.state.lifecycle.push_back(LifecycleStep::new(
        Phase::Feeding,
        1,
        &operation,
        None,
        Some(4),
        LifecycleEffect::AwaitFeed { player: 4 },
    ));
    game.refresh_lifecycle_state();
    let feeding = game.feeding_observation().unwrap();
    let queue = game.state.lifecycle.clone();
    game.begin_attempt(4);
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    let reorder = swap_remaining(&game);
    apply(&mut game, reorder);
    assert_eq!(game.feeding_observation(), Some(feeding.clone()));
    assert_eq!(game.state.lifecycle, queue);
    assert!(game.undo.is_none());
    let grocer = game
        .during_ability_choices()
        .into_iter()
        .find(|command| matches!(command, Command::ChooseEffect { player: 0, .. }))
        .unwrap();
    apply(&mut game, grocer);
    drive(&mut game, |game| {
        matches!(
            game.state.lifecycle.front().map(|step| &step.effect),
            Some(LifecycleEffect::PayAbility { .. })
        )
    });
    assert!(game.undo.is_some());
    let child = game.state.clone();
    let round_order = game.round_order.clone();
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    assert_eq!(game.state, child);
    assert!(game.undo.is_none());
    let transition = game
        .apply(
            "inspect-grocer-payment-retry",
            Command::InspectFutureRounds {
                player: 0,
                source_card: CardId::Herald,
            },
        )
        .unwrap();
    let accepted = game.clone();
    assert_eq!(
        game.apply(
            "inspect-grocer-payment-retry",
            Command::InspectFutureRounds {
                player: 0,
                source_card: CardId::Herald
            }
        )
        .unwrap(),
        transition
    );
    assert_eq!(game, accepted);
    drive(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.feeding_observation(), Some(feeding));
    assert_eq!(game.state.current_player, Some(4));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&19));
    assert_eq!(game.state.players[0].inventory.get(&Good::Reed), Some(&1));
    assert_eq!(game.round_order, round_order);
    assert!(game.private_round_observation(0).is_some());
    let completed = game.clone();
    assert!(
        game.apply("cannot-undo-viewed-grocer", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(game, completed);
}

#[test]
fn z_herald_interaction_normal_deal_foreign_feeding_replays_and_undo_preserves_inspection() {
    let mut game = (0..256)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E, Deck::Z]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::Herald)
                .then_some(game)
        })
        .expect("bounded normal E/Z Herald seed");
    drive(&mut game, |game| {
        game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    drive(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    let play = game
        .card_choices_for_card_at(0, "occupation", CardId::Herald)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, play);
    drive(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player != 0)
    });
    assert_eq!(game.state.round, 4);
    let feeding = game.feeding_observation().unwrap();
    let progress = game.replay_progress();
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    let reorder = swap_remaining(&game);
    let transition = game
        .apply("herald-foreign-feed-order", reorder.clone())
        .unwrap();
    let accepted = game.clone();
    assert_eq!(
        game.apply("herald-foreign-feed-order", reorder).unwrap(),
        transition
    );
    assert_eq!(game, accepted);
    assert_eq!(game.replay_progress(), progress);
    assert_eq!(game.feeding_observation(), Some(feeding.clone()));
    let inspected = game.private_round_observation(0).unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let replay = game.record().replay().unwrap().game().clone();
    assert_eq!(replay.state, game.state);
    assert_eq!(replay.round_order, game.round_order);
    assert_eq!(replay.private_round_observation(0), Some(inspected.clone()));
    let serialized = serde_json::to_value(game.record()).unwrap();
    for entry in serialized["commands"].as_array().unwrap() {
        let command = &entry["command"];
        if matches!(
            command["type"].as_str(),
            Some("inspect_future_rounds" | "reorder_future_rounds")
        ) {
            assert!(command.get("expected").is_none());
            assert!(command.get("schedule").is_none());
        }
    }
    for branch in [&mut game, &mut restored] {
        let before = branch.state.clone();
        apply(
            branch,
            Command::Feed {
                player: feeding.player,
                food: feeding.required.min(feeding.available_food),
            },
        );
        apply(
            branch,
            Command::Undo {
                player: feeding.player,
            },
        );
        assert_eq!(branch.state, before);
        assert_eq!(branch.private_round_observation(0), Some(inspected.clone()));
        let replay = branch.record().replay().unwrap().game().clone();
        assert_eq!(replay.state, branch.state);
        assert_eq!(replay.round_order, branch.round_order);
    }
    assert_eq!(game, restored);
}
