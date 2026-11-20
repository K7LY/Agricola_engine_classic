use super::*;
#[test]
fn z_herald_printed_definition_is_a_three_player_occupation() {
    let herald = CardId::try_from(103327).unwrap();
    let definition = cards::card(herald).unwrap();
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(cards::metadata(herald).min_players, Some(3));
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("z-herald-{}", game.ledger.len()), command)
        .unwrap();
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
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map(|c| Command::ChooseEffect {
                    player: timing.player,
                    key: c.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: timing.player,
                })
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded herald drive did not reach boundary");
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::Herald];
    game.state.card_table = CardTable::new(hands).unwrap();
    drive(&mut game, |g| {
        g.state.lifecycle.is_empty() && g.state.pending.is_none()
    });
    let play = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Herald,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &play.quote().pay).unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(play, event).unwrap();
    game
}
#[test]
fn z_herald_inspection_is_owner_private_and_closes_existing_undo() {
    let mut game = fixture();
    game.begin_attempt(0);
    assert!(game.undo.is_some());
    let command: Command = serde_json::from_value(
        serde_json::json!({"type":"inspect_future_rounds","player":0,"source_card":"103327"}),
    )
    .unwrap();
    apply(&mut game, command);
    assert!(game.undo.is_none());
    let owner = serde_json::to_value(game.observe(0).unwrap()).unwrap();
    assert!(
        owner["private_rounds"]["schedule"]
            .as_array()
            .unwrap()
            .len()
            > 1
    );
    for viewer in 1..PLAYER_COUNT {
        assert!(
            serde_json::to_value(game.observe(viewer).unwrap()).unwrap()["private_rounds"]
                .is_null()
        );
    }
}

fn order(game: &Game) -> future_rounds::PrivateRoundOrder {
    let expected = game.private_round_observation(0).unwrap();
    let positions = expected.schedule.iter().map(|card| card.round).collect();
    future_rounds::PrivateRoundOrder {
        expected,
        positions,
    }
}
#[test]
fn z_herald_permutation_is_complete_stage_local_and_keeps_revealed_cards_fixed() {
    let mut game = fixture();
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    let mut chosen = order(&game);
    chosen.positions.swap(0, 2);
    let original = game.round_order.clone();
    let random = game.state.card_random;
    let spaces = game.state.spaces.clone();
    let pending = game.state.pending.clone();
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: chosen.clone(),
        },
    );
    assert_eq!(game.round_order[0], original[0]);
    assert_eq!(game.round_order[1], original[3]);
    assert_eq!(game.round_order[3], original[1]);
    assert_eq!(game.state.card_random, random);
    assert_eq!(game.state.spaces, spaces);
    assert_eq!(game.state.pending, pending);
    assert!(game.undo.is_none());
    let before = game.clone();
    assert!(
        game.apply(
            "stale-order",
            Command::ReorderFutureRounds {
                player: 0,
                order: chosen
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
}
#[test]
fn z_herald_bad_or_foreign_permutations_reject_without_partial_mutation() {
    let mut game = fixture();
    let before = game.clone();
    assert!(
        game.apply(
            "foreign-view",
            Command::InspectFutureRounds {
                player: 1,
                source_card: CardId::Herald
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    let current = order(&game);
    for case in 0..7 {
        let mut bad = current.clone();
        let mut player = 0;
        match case {
            0 => {
                bad.positions.pop();
            }
            1 => bad.positions[0] = bad.positions[1],
            2 => bad.positions.swap(0, 3),
            3 => bad.positions[0] = 1,
            4 => {
                bad.expected.source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        activation_event_id: bad.expected.source.activation_event_id() + 1,
                        ..bad.expected.source.physical()
                    },
                }
            }
            5 => bad.expected.round += 1,
            _ => player = 1,
        }
        let mut clone = game.clone();
        let before = clone.clone();
        assert!(
            clone
                .apply(
                    "invalid-order",
                    Command::ReorderFutureRounds { player, order: bad }
                )
                .is_err(),
            "case {case}"
        );
        assert_eq!(clone, before, "case {case}");
    }
    let mut lost = game.clone();
    lost.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = lost.clone();
    assert!(
        lost.apply(
            "lost-source",
            Command::ReorderFutureRounds {
                player: 0,
                order: current
            }
        )
        .is_err()
    );
    assert_eq!(lost, before);
}
#[test]
fn z_herald_owner_ai_and_public_history_have_distinct_future_visibility() {
    let mut game = fixture();
    assert!(game.observe_bot(0).unwrap().private_rounds.is_none());
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    let mut chosen = order(&game);
    chosen.positions.swap(0, 1);
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: chosen,
        },
    );
    assert!(game.observe_bot(0).unwrap().private_rounds.is_some());
    for viewer in 1..PLAYER_COUNT {
        assert!(game.observe_bot(viewer).unwrap().private_rounds.is_none());
        assert!(
            game.observe_state_only(viewer)
                .unwrap()
                .private_rounds
                .is_none()
        );
        assert!(
            !game
                .legal_actions_for(viewer)
                .unwrap()
                .iter()
                .any(|c| matches!(
                    c,
                    Command::InspectFutureRounds { .. } | Command::ReorderFutureRounds { .. }
                ))
        );
    }
    let record = serde_json::to_string(&game.record()).unwrap();
    let trace = serde_json::to_string(&(&game.state.trace, &game.state.lifecycle_trace)).unwrap();
    for card in game.private_round_observation(0).unwrap().schedule {
        assert!(
            !record.contains(&format!("\"{}\"", card.space)),
            "public record leaked {}",
            card.space
        );
        assert!(
            !trace.contains(&format!("\"{}\"", card.space)),
            "trace leaked {}",
            card.space
        );
    }
    let encoded =
        serde_json::to_value(game.ledger.last().unwrap().decision.as_ref().unwrap()).unwrap();
    assert!(encoded.get("expected").is_none());
    assert!(encoded.get("positions").is_some());
}
#[test]
fn z_herald_chamberlain_public_early_reveal_removes_those_cards_from_private_control() {
    let mut game = fixture();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[1] = vec![CardId::Chamberlain];
    // Restore the existing owner activation through its real card-table boundary.
    hands[0] = vec![CardId::Herald];
    game.state.card_table = CardTable::new(hands).unwrap();
    for (player, card) in [(0, CardId::Herald), (1, CardId::Chamberlain)] {
        let play = game
            .state
            .card_table
            .prepare_play(
                player,
                card,
                &game.state.players[player].inventory,
                CostChoice::Resources,
                Some(0),
                11,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[player].inventory, &play.quote().pay)
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(play, id).unwrap();
    }
    game.state.round = 11;
    for id in game.round_order[..11].iter().cloned() {
        if !game.state.spaces.iter().any(|s| s.id == id) {
            game.state.spaces.push(round_space(&id));
        }
    }
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Herald,
        },
    );
    let mut chosen = order(&game);
    chosen.positions.swap(0, 1);
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: chosen,
        },
    );
    let source = game.early_round_source().unwrap();
    let reveal = game
        .quote_future_rounds(source, Some(future_rounds::StageFiveOrder::GrowthThenPlow))
        .unwrap();
    game.reveal_future_rounds(&reveal).unwrap();
    assert!(game.private_round_observation(0).is_none());
    assert!(game.private_round_choices(0).is_empty());
    assert!(
        game.state
            .spaces
            .iter()
            .any(|s| s.id == "family_growth_without_room")
    );
    assert_eq!(game.round_order[11], "family_growth_without_room");
}

fn normal_turn(game: &Game, round: u8) -> bool {
    game.state.round == round
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
#[test]
fn z_herald_normal_deal_mid_action_view_save_retry_undo_and_public_record() {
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
    drive(&mut game, |g| normal_turn(g, 1));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    drive(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let card = game
        .card_choices_for_card_at(0, "occupation", CardId::Herald)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card);
    drive(&mut game, |g| {
        g.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Herald)
    });
    assert!(game.state.pending.is_some());
    assert!(game.undo.is_some());
    let original = game.round_order.clone();
    let inspected = game
        .apply(
            "normal-private-view",
            Command::InspectFutureRounds {
                player: 0,
                source_card: CardId::Herald,
            },
        )
        .unwrap();
    assert!(inspected.events.is_empty() && inspected.lifecycle_events.is_empty());
    assert!(game.undo.is_none());
    let after_view = game.clone();
    assert!(
        game.apply("cannot-forget-view", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(game, after_view);
    let mut chosen = order(&game);
    chosen.positions.swap(0, 1);
    let command = Command::ReorderFutureRounds {
        player: 0,
        order: chosen,
    };
    let transition = game.apply("normal-reorder", command.clone()).unwrap();
    let after_reorder = game.clone();
    assert_eq!(game.apply("normal-reorder", command).unwrap(), transition);
    assert_eq!(game, after_reorder);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(restored, game);
    drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    drive(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert_eq!(game.round_order[1], original[2]);
    let replay = game.record().replay().unwrap().game().clone();
    assert_eq!(game.state, replay.state);
    assert_eq!(game.round_order, replay.round_order);
    drive(&mut game, |g| normal_turn(g, 1));
    let before = game.state.clone();
    let placement = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::Place {
                    player: 0,
                    worker: 1,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, placement);
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert_eq!(undo.state, before);
    assert_eq!(undo.round_order, game.round_order);
    drive(&mut game, |g| normal_turn(g, 2));
    assert!(game.state.spaces.iter().any(|s| s.id == original[2]));
    let revealed = game
        .state
        .spaces
        .iter()
        .find(|s| s.id == original[2])
        .unwrap();
    assert_eq!(revealed.accumulation, revealed.refill);
    game.validate().unwrap();
    let replay = game.record().replay().unwrap().game().clone();
    assert_eq!(game.state, replay.state);
    assert_eq!(game.round_order, replay.round_order);
    assert!(game.observe_bot(0).unwrap().private_rounds.is_some());
    for viewer in 1..PLAYER_COUNT {
        assert!(game.observe_bot(viewer).unwrap().private_rounds.is_none());
    }
    let mut damaged = game.record();
    let inspection = damaged
        .commands
        .iter_mut()
        .find(|entry| matches!(entry.command, RecordDecision::InspectFutureRounds { .. }))
        .unwrap();
    if let RecordDecision::InspectFutureRounds { progress, .. } = &mut inspection.command {
        progress.work_events += 1;
    }
    assert!(damaged.replay().is_err());
}
