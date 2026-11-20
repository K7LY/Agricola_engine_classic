use super::*;

#[test]
fn cz_seeress_printed_stone_and_private_round_order_execute() {
    let id = CardId::try_from(107006).unwrap();
    let definition = cards::card(id).expect("Seeress executes");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(cards::metadata(id).min_players, Some(1));
    assert_eq!(definition.printed_points, 0);
    let effects = cards::on_play(id, 1).unwrap();
    assert_eq!(effects.len(), 2);
    assert!(
        matches!(&effects[0], cards::Effect::Receive { source, goods }
        if *source == id && *goods == super::goods(&[(Good::Stone, 1)]))
    );
    assert!(
        matches!(effects[1], cards::Effect::InspectFirstThreeRounds { source } if source == id)
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("seeress-{}", game.ledger.len()), command)
        .unwrap();
}
fn fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let card = CardId::try_from(107006).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![card, CardId::Snitch];
    game.state.card_table = CardTable::new(hands).unwrap();
    let plan = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &Inventory::new(),
            cards::CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(plan, id).unwrap();
    game
}
#[test]
fn cz_seeress_continuous_inspection_is_top_one_private_and_source_bound() {
    assert!(
        serde_json::from_value::<Command>(
            serde_json::json!({"type":"inspect_future_rounds","player":0})
        )
        .is_err()
    );
    let mut game = fixture();
    let before = game.round_order.clone();
    let random = game.state.card_random;
    for (player, source_card) in [(1, CardId::Seeress), (0, CardId::Herald)] {
        let before = game.clone();
        assert!(
            game.apply(
                "foreign-private-inspection",
                Command::InspectFutureRounds {
                    player,
                    source_card
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    game.begin_attempt(0);
    let command: Command = serde_json::from_value(
        serde_json::json!({"type":"inspect_future_rounds","player":0,"source_card":"107006"}),
    )
    .unwrap();
    apply(&mut game, command);
    assert!(game.undo.is_none());
    let observed = serde_json::to_value(game.observe(0).unwrap()).unwrap();
    let schedule = observed["private_rounds"]["schedule"]
        .as_array()
        .expect("owner has bounded private observation");
    assert_eq!(schedule.len(), 1);
    assert_eq!(schedule[0]["space"], before[1]);
    assert_eq!(observed["private_rounds"]["access"], "top_card");
    assert_eq!(game.round_order, before);
    assert_eq!(game.state.card_random, random);
    for viewer in 1..PLAYER_COUNT {
        assert!(game.observe(viewer).unwrap().private_rounds.is_none());
        assert!(game.observe_bot(viewer).unwrap().private_rounds.is_none());
        assert!(
            game.observe_state_only(viewer)
                .unwrap()
                .private_rounds
                .is_none()
        );
    }
    assert_eq!(
        game.observe_bot(0)
            .unwrap()
            .private_rounds
            .as_ref()
            .unwrap()
            .schedule
            .len(),
        1
    );
    let public = serde_json::to_string(&game.record()).unwrap();
    let trace = serde_json::to_string(&(&game.state.trace, &game.state.lifecycle_trace)).unwrap();
    assert!(!public.contains(&format!("\"{}\"", before[1])));
    assert!(!trace.contains(&format!("\"{}\"", before[1])));
    assert!(
        game.legal_actions_for(0)
            .unwrap()
            .iter()
            .all(|command| !matches!(command, Command::ReorderFutureRounds { .. }))
    );
    game.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = game.clone();
    assert!(game.apply("lost-seeress",serde_json::from_value(serde_json::json!({"type":"inspect_future_rounds","player":0,"source_card":"107006"})).unwrap()).is_err());
    assert_eq!(game, before);
}

fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |c| Command::ChooseEffect {
                    player: timing.player,
                    key: c.key,
                },
            )
    } else {
        game.recommend().unwrap_or(Command::Advance)
    };
    apply(game, command);
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..150 {
        if condition(game) {
            return;
        }
        progress(game);
    }
    panic!("expected Seeress boundary");
}
fn begin_play_body_at(round: u8) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::Seeress, CardId::Herald];
    hands[1] = vec![CardId::Chamberlain];
    game.state.card_table = CardTable::new(hands).unwrap();
    game.state.round = round;
    for index in 1..usize::from(round) {
        game.state
            .spaces
            .push(round_space(&game.round_order[index]));
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Seeress,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::InspectPrivateRounds { .. }
            ) && step.event.boundary.is_none()
        })
    });
    game
}
fn begin_play_at(round: u8) -> Game {
    let mut game = begin_play_body_at(round);
    until(&mut game, |g| {
        g.private_round_order_waiting().is_some()
            || (g.state.pending.is_none() && g.state.lifecycle.is_empty())
    });
    game
}
#[test]
fn cz_seeress_on_play_inspects_only_three_and_orders_once() {
    let mut game = begin_play_body_at(1);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    assert!(game.private_round_observation(0).is_none());
    assert!(game.undo.is_some());
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(
        event.result,
        Some(rounds::LifecycleResult::ImmediateCardReceipt { card: CardId::Seeress, ref goods, .. })
            if *goods == super::goods(&[(Good::Stone, 1)])
    )));
    apply(&mut game, Command::Advance);
    let view = game
        .private_round_observation(0)
        .expect("actual on-play private inspection");
    assert_eq!(
        view.access,
        future_rounds::PrivateRoundAccess::FirstThreeOrder
    );
    assert_eq!(view.schedule.len(), 3);
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
    assert!(game.undo.is_none());
    assert!(
        game.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ReorderFutureRounds { .. }))
    );
    let before = game.clone();
    for command in [
        Command::Advance,
        Command::FinishTiming { player: 0 },
        Command::Undo { player: 0 },
    ] {
        let mut branch = game.clone();
        assert!(branch.apply("mandatory-private-order", command).is_err());
        assert_eq!(branch, before);
    }
}

#[test]
fn cz_seeress_cross_stage_order_is_atomic_saved_once_and_does_not_shuffle() {
    let mut game = begin_play_at(3);
    let expected = game.private_round_observation(0).unwrap();
    assert_eq!(
        expected
            .schedule
            .iter()
            .map(|c| c.round)
            .collect::<Vec<_>>(),
        vec![4, 5, 6]
    );
    let before = game.clone();
    let random = game.state.card_random;
    let mut positions = vec![4, 5, 6];
    positions.swap(0, 1);
    let command = Command::ReorderFutureRounds {
        player: 0,
        order: future_rounds::PrivateRoundOrder {
            expected: expected.clone(),
            positions,
        },
    };
    let mut control = game.clone();
    control
        .apply("valid-private-order-control", command.clone())
        .unwrap();
    for case in 0..11 {
        let mut invalid = expected.clone();
        let mut positions = vec![4, 5, 6];
        let mut player = 0;
        match case {
            0 => invalid.schedule[0].space = "invented".into(),
            1 => {
                invalid.source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::Herald,
                        ..invalid.source.physical()
                    },
                }
            }
            2 => {
                invalid.source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        activation_event_id: invalid.source.activation_event_id() + 1,
                        ..invalid.source.physical()
                    },
                }
            }
            3 => {
                invalid.source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        owner: 1,
                        ..invalid.source.physical()
                    },
                }
            }
            4 => invalid.round += 1,
            5 => invalid.access = future_rounds::PrivateRoundAccess::StageOrder,
            6 => invalid.access = future_rounds::PrivateRoundAccess::TopCard,
            7 => positions[0] = positions[1],
            8 => {
                positions.pop();
            }
            9 => positions.push(7),
            _ => player = 1,
        }
        let mut branch = game.clone();
        assert!(
            branch
                .apply(
                    "bad-private-order",
                    Command::ReorderFutureRounds {
                        player,
                        order: future_rounds::PrivateRoundOrder {
                            expected: invalid,
                            positions
                        },
                    }
                )
                .is_err(),
            "tampered private order case {case}"
        );
        assert_eq!(branch, before);
    }
    assert!(
        game.apply(
            "overwrite-three",
            Command::InspectFutureRounds {
                player: 0,
                source_card: CardId::Seeress
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("seeress-cross-order", command.clone()).unwrap();
    assert_eq!(
        game.apply("seeress-cross-order", command.clone()).unwrap(),
        receipt
    );
    restored
        .apply("seeress-cross-order", command.clone())
        .unwrap();
    assert_eq!(game, restored);
    assert_eq!(game.round_order[3], before.round_order[4]);
    assert_eq!(game.round_order[4], before.round_order[3]);
    assert_eq!(game.round_order[5..], before.round_order[5..]);
    assert_eq!(game.state.spaces, before.state.spaces);
    assert_eq!(game.state.card_random, random);
    assert_eq!(game.private_round_observation(0).unwrap().schedule.len(), 1);
    let after = game.clone();
    assert!(game.apply("reused-three", command).is_err());
    assert_eq!(game, after);
    assert!(
        game.apply("knowledge-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(game, after);
    let mut stale = before;
    stale.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap();
    let before = stale.clone();
    assert!(
        stale
            .apply(
                "lost-before-order",
                Command::ReorderFutureRounds {
                    player: 0,
                    order: future_rounds::PrivateRoundOrder {
                        expected,
                        positions: vec![4, 5, 6]
                    }
                }
            )
            .is_err()
    );
    assert_eq!(stale, before);
}

#[test]
fn cz_seeress_late_play_orders_only_remaining_cards() {
    let mut two = begin_play_at(12);
    let expected = two.private_round_observation(0).unwrap();
    assert_eq!(
        expected
            .schedule
            .iter()
            .map(|card| card.round)
            .collect::<Vec<_>>(),
        vec![13, 14]
    );
    let before = two.round_order.clone();
    apply(
        &mut two,
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                positions: vec![14, 13],
                expected,
            },
        },
    );
    assert_eq!(two.round_order[12], before[13]);
    assert_eq!(two.round_order[13], before[12]);
    assert!(two.private_round_order_waiting().is_none());
    let mut game = begin_play_at(13);
    let expected = game.private_round_observation(0).unwrap();
    assert_eq!(expected.schedule.len(), 1);
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                positions: vec![14],
                expected,
            },
        },
    );
    assert!(game.private_round_order_waiting().is_none());
    let game = begin_play_at(14);
    assert!(game.private_round_order_waiting().is_none());
    assert!(game.private_round_observation(0).is_none());
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&1));
}

#[test]
fn cz_seeress_normal_e_cz_deal_private_replay_save_retry_and_undo_barrier() {
    let owner = 0;
    let mut game = (0..512)
        .map(|seed| Game::with_decks(seed, owner, vec![Deck::E, Deck::Cz]).unwrap())
        .find(|game| {
            game.state
                .card_table
                .hand(owner)
                .unwrap()
                .contains(&CardId::Seeress)
        })
        .expect("bounded real E+Cz deal containing Seeress");
    until(&mut game, |g| {
        g.state.phase == Phase::Work
            && g.state.current_player == Some(owner)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::Place {
            player: owner,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: owner,
            card: CardId::Seeress,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| g.private_round_order_waiting().is_some());
    let expected = game.private_round_observation(owner).unwrap();
    let hidden = expected
        .schedule
        .iter()
        .map(|card| card.space.clone())
        .collect::<Vec<_>>();
    let command = Command::ReorderFutureRounds {
        player: owner,
        order: future_rounds::PrivateRoundOrder {
            positions: expected.schedule.iter().map(|c| c.round).rev().collect(),
            expected,
        },
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game.apply("normal-seeress-order", command.clone()).unwrap();
    assert_eq!(
        game.apply("normal-seeress-order", command.clone()).unwrap(),
        receipt
    );
    restored.apply("normal-seeress-order", command).unwrap();
    assert_eq!(game, restored);
    assert!(
        game.apply("normal-private-undo", Command::Undo { player: owner })
            .is_err()
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: owner,
            source_card: CardId::Seeress,
        },
    );
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap().game().clone();
    assert_eq!(replay.state, game.state);
    assert_eq!(replay.round_order, game.round_order);
    let value = serde_json::to_value(&record).unwrap();
    assert!(!value.to_string().contains("first_three_order"));
    assert!(!value.to_string().contains("schedule"));
    let public = value.to_string();
    let trace = serde_json::to_string(&(&game.state.trace, &game.state.lifecycle_trace)).unwrap();
    for space in hidden {
        assert!(!public.contains(&format!("\"{space}\"")));
        assert!(!trace.contains(&format!("\"{space}\"")));
    }
    let mut wrong_source = record.clone();
    let order = wrong_source
        .commands
        .iter_mut()
        .find(|entry| matches!(entry.command, RecordDecision::ReorderFutureRounds { .. }))
        .unwrap();
    if let RecordDecision::ReorderFutureRounds { source_card, .. } = &mut order.command {
        *source_card = CardId::Herald;
    }
    assert!(wrong_source.replay().is_err());
    let mut wrong_inspection_source = record.clone();
    let inspection = wrong_inspection_source
        .commands
        .iter_mut()
        .find(|entry| matches!(entry.command, RecordDecision::InspectFutureRounds { .. }))
        .unwrap();
    if let RecordDecision::InspectFutureRounds { source_card, .. } = &mut inspection.command {
        *source_card = CardId::Herald;
    }
    assert!(wrong_inspection_source.replay().is_err());
    let mut missing_source = value;
    let order = missing_source["commands"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["command"]["type"] == "reorder_future_rounds")
        .unwrap();
    order["command"]
        .as_object_mut()
        .unwrap()
        .remove("source_card");
    assert!(serde_json::from_value::<GameRecord>(missing_source).is_err());
    for player in 0..PLAYER_COUNT {
        if player != owner {
            assert!(game.observe(player).unwrap().private_rounds.is_none());
            assert!(game.observe_bot(player).unwrap().private_rounds.is_none());
        }
    }
}

#[test]
fn cz_seeress_all_first_three_permutations_cross_stages_without_other_changes() {
    let game = begin_play_at(3);
    let expected = game.private_round_observation(0).unwrap();
    for positions in [
        vec![4, 5, 6],
        vec![4, 6, 5],
        vec![5, 4, 6],
        vec![5, 6, 4],
        vec![6, 4, 5],
        vec![6, 5, 4],
    ] {
        let mut branch = game.clone();
        apply(
            &mut branch,
            Command::ReorderFutureRounds {
                player: 0,
                order: future_rounds::PrivateRoundOrder {
                    expected: expected.clone(),
                    positions: positions.clone(),
                },
            },
        );
        for (destination, source) in (3..6).zip(positions) {
            assert_eq!(
                branch.round_order[destination],
                game.round_order[usize::from(source - 1)]
            );
        }
        assert_eq!(branch.round_order[..3], game.round_order[..3]);
        assert_eq!(branch.round_order[6..], game.round_order[6..]);
        assert_eq!(branch.state.spaces, game.state.spaces);
        assert_eq!(branch.state.card_random, game.state.card_random);
        assert_eq!(
            branch.private_round_observation(0).unwrap().access,
            future_rounds::PrivateRoundAccess::TopCard
        );
    }
}

#[test]
fn cz_seeress_private_knowledge_requires_its_actual_inspection_body() {
    let game = begin_play_body_at(1);
    let mut control = game.clone();
    apply(&mut control, Command::Advance);
    assert_eq!(
        control.private_round_observation(0).unwrap().access,
        future_rounds::PrivateRoundAccess::FirstThreeOrder
    );
    let expected = control.private_round_observation(0).unwrap();
    for command in [
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Seeress,
        },
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                positions: expected.schedule.iter().map(|card| card.round).collect(),
                expected,
            },
        },
    ] {
        let mut branch = game.clone();
        assert!(
            branch
                .apply("premature-private-knowledge", command)
                .is_err()
        );
        assert_eq!(branch, game);
    }
    for case in 0..9 {
        let mut branch = game.clone();
        let step = branch.state.lifecycle.front_mut().unwrap();
        let rounds::LifecycleEffect::InspectPrivateRounds { source } = &mut step.effect else {
            unreachable!()
        };
        match case {
            0 => {
                *source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        card: CardId::Herald,
                        ..source.physical()
                    },
                }
            }
            1 => {
                *source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        owner: 1,
                        ..source.physical()
                    },
                }
            }
            2 => {
                *source = crate::occupation_sources::RuleSource::Physical {
                    source: crate::occupation_sources::PhysicalRuleSource {
                        activation_event_id: source.activation_event_id() + 1,
                        ..source.physical()
                    },
                }
            }
            3 => step.event.operation.parent_event_id = Some(0),
            4 => step.event.operation.target = "invented-inspection".into(),
            5 => step.event.operation.event_id += 1000,
            6 => step.event.boundary = Some(Boundary::After),
            7 => step.event.actor = Some(1),
            _ => {
                let operation = step.event.operation.clone();
                branch
                    .state
                    .lifecycle_trace
                    .retain(|event| event.operation != operation);
            }
        }
        let before = branch.clone();
        assert!(
            branch
                .apply("forged-inspection-body", Command::Advance)
                .is_err(),
            "tampered inspection Body case {case}"
        );
        assert_eq!(branch, before);
    }
}

#[test]
fn cz_seeress_actual_snitch_body_removes_private_access_but_keeps_played_history() {
    let mut game = fixture();
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Seeress,
        },
    );
    let previous = game.private_round_observation(0).unwrap();
    let inspect = Command::InspectFutureRounds {
        player: 0,
        source_card: CardId::Seeress,
    };
    let mut control = game.clone();
    control
        .apply("active-seeress-inspection-control", inspect.clone())
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Snitch,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Snitch)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Snitch)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::DeactivateOccupation {
                card: CardId::Seeress,
                goods: goods(&[(Good::Food, 5)]),
            },
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::DeactivateOccupation { .. }
            ) && step.event.boundary.is_none()
        })
    });
    assert!(game.private_round_observation(0).is_some());
    apply(&mut game, Command::Advance);
    assert!(game.private_round_observation(0).is_none());
    assert!(game.observe(0).unwrap().private_rounds.is_none());
    assert!(game.observe_bot(0).unwrap().private_rounds.is_none());
    assert!(game.private_round_choices(0).is_empty());
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Seeress)
    );
    assert!(
        !game
            .state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&CardId::Seeress)
    );
    assert!(game.state.card_table.has_been_played(CardId::Seeress));
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert_eq!(
        game.card_observation(4).face_down_occupations,
        vec![CardId::Seeress]
    );
    for command in [
        inspect,
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                positions: previous.schedule.iter().map(|card| card.round).collect(),
                expected: previous,
            },
        },
    ] {
        let before = game.clone();
        assert!(
            game.apply("face-down-seeress-private-access", command)
                .is_err()
        );
        assert_eq!(game, before);
    }
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    game.state.card_table.validate().unwrap();
}

#[test]
fn cz_seeress_and_herald_inspection_exclude_chamberlains_public_future_cards() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Seeress, CardId::Herald],
        vec![CardId::Chamberlain],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for (player, card) in [
        (0, CardId::Seeress),
        (0, CardId::Herald),
        (1, CardId::Chamberlain),
    ] {
        let ready = game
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
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(ready, activation)
            .unwrap();
    }
    game.state.round = 11;
    for id in game.round_order[..11].iter().cloned() {
        if !game.state.spaces.iter().any(|space| space.id == id) {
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
    let herald = game.private_round_observation(0).unwrap();
    let order = Command::ReorderFutureRounds {
        player: 0,
        order: future_rounds::PrivateRoundOrder {
            expected: herald,
            positions: vec![13, 12, 14],
        },
    };
    let mut control = game.clone();
    control
        .apply("public-rounds-order-control", order.clone())
        .unwrap();
    apply(
        &mut game,
        Command::InspectFutureRounds {
            player: 0,
            source_card: CardId::Seeress,
        },
    );
    let seeress = game.private_round_observation(0).unwrap();
    assert_eq!(seeress.schedule.len(), 1);
    assert_eq!(seeress.schedule[0].round, 12);
    let source = game.early_round_source().unwrap();
    let reveal = game
        .quote_future_rounds(source, Some(future_rounds::StageFiveOrder::GrowthThenPlow))
        .unwrap();
    game.reveal_future_rounds(&reveal).unwrap();
    assert!(game.private_round_observation(0).is_none());
    assert!(game.private_round_choices(0).is_empty());
    let before = game.clone();
    assert!(
        game.apply("public-rounds-stale-herald-order", order)
            .is_err()
    );
    assert_eq!(game, before);
    for source_card in [CardId::Seeress, CardId::Herald] {
        assert!(
            game.apply(
                "already-public-round-inspection",
                Command::InspectFutureRounds {
                    player: 0,
                    source_card
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
    assert_eq!(game.round_order[11], "family_growth_without_room");
}

fn activate_chamberlain(game: &mut Game) -> action_spaces::CardActionSpaceRef {
    let ready = game
        .state
        .card_table
        .prepare_play(
            1,
            CardId::Chamberlain,
            &game.state.players[1].inventory,
            CostChoice::Resources,
            Some(0),
            11,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    game.early_round_source().unwrap()
}

fn assert_round_card_identities_preserved(game: &Game, original: &[String]) {
    let mut before = original.to_vec();
    let mut after = game.round_order.clone();
    before.sort();
    after.sort();
    assert_eq!(after, before);
    assert_eq!(
        game.round_order
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        14
    );
    assert_eq!(
        game.state
            .spaces
            .iter()
            .map(|space| &space.id)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        game.state.spaces.len()
    );
}

fn execute_chamberlain_reveal(
    game: &mut Game,
    source: action_spaces::CardActionSpaceRef,
    order: Option<future_rounds::StageFiveOrder>,
) {
    game.request_future_rounds(source, source.activation_event_id, None)
        .unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&*game).unwrap()).unwrap();
    if let Some(order) = order {
        let observation = game.future_round_order_observation().unwrap();
        assert_eq!(observation.player, source.owner);
        assert_eq!(observation.orders.len(), 2);
        let command = Command::ChooseFutureRoundOrder {
            player: source.owner,
            order,
        };
        let receipt = game
            .apply("chamberlain-saved-order", command.clone())
            .unwrap();
        assert_eq!(
            game.apply("chamberlain-saved-order", command.clone())
                .unwrap(),
            receipt
        );
        restored.apply("chamberlain-saved-order", command).unwrap();
    } else {
        assert!(game.future_round_order_observation().is_none());
        let before = game.clone();
        assert!(
            game.apply(
                "chamberlain-no-order-prompt",
                Command::ChooseFutureRoundOrder {
                    player: source.owner,
                    order: future_rounds::StageFiveOrder::PlowThenGrowth,
                }
            )
            .is_err()
        );
        assert_eq!(*game, before);
    }
    assert_eq!(*game, restored);
    for branch in [&mut *game, &mut restored] {
        until(branch, |g| {
            g.state.lifecycle.front().is_some_and(|step| {
                matches!(
                    step.effect,
                    rounds::LifecycleEffect::RevealFutureRounds { .. }
                ) && step.event.boundary.is_none()
            })
        });
    }
    assert_eq!(*game, restored);
    let mut body_restored: Game =
        serde_json::from_value(serde_json::to_value(&*game).unwrap()).unwrap();
    let receipt = game
        .apply("chamberlain-saved-reveal", Command::Advance)
        .unwrap();
    let revealed = game.clone();
    assert_eq!(
        game.apply("chamberlain-saved-reveal", Command::Advance)
            .unwrap(),
        receipt
    );
    assert_eq!(*game, revealed);
    body_restored
        .apply("chamberlain-saved-reveal", Command::Advance)
        .unwrap();
    assert_eq!(*game, body_restored);
}

#[test]
fn cz_seeress_cross_stage_then_chamberlain_orders_only_current_stage_five_slots() {
    let mut game = begin_play_at(11);
    let original = game.round_order.clone();
    let expected = game.private_round_observation(0).unwrap();
    let positions = [
        "renovate_then_fences",
        "family_growth_without_room",
        "plow_and_sow",
    ]
    .into_iter()
    .map(|name| {
        expected
            .schedule
            .iter()
            .find(|card| card.space == name)
            .unwrap()
            .round
    })
    .collect();
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                expected,
                positions,
            },
        },
    );
    assert_eq!(
        game.round_order[11..],
        [
            "renovate_then_fences",
            "family_growth_without_room",
            "plow_and_sow"
        ]
    );
    let source = activate_chamberlain(&mut game);
    for order in [
        future_rounds::StageFiveOrder::PlowThenGrowth,
        future_rounds::StageFiveOrder::GrowthThenPlow,
    ] {
        let mut branch = game.clone();
        let reveal = branch.quote_future_rounds(source, Some(order)).unwrap();
        let expected = match order {
            future_rounds::StageFiveOrder::PlowThenGrowth => [
                "renovate_then_fences",
                "plow_and_sow",
                "family_growth_without_room",
            ],
            future_rounds::StageFiveOrder::GrowthThenPlow => [
                "renovate_then_fences",
                "family_growth_without_room",
                "plow_and_sow",
            ],
        };
        assert_eq!(
            reveal
                .schedule
                .iter()
                .map(|card| card.space.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        execute_chamberlain_reveal(&mut branch, source, Some(order));
        assert_round_card_identities_preserved(&branch, &original);
        assert_eq!(branch.round_order[11..], expected);
        for name in [
            "renovate_then_fences",
            "plow_and_sow",
            "family_growth_without_room",
        ] {
            assert_eq!(
                branch
                    .state
                    .spaces
                    .iter()
                    .filter(|space| space.id == name)
                    .count(),
                1
            );
        }
    }
}

#[test]
fn cz_seeress_public_stage_five_card_is_not_resurrected_by_chamberlain() {
    let mut game = begin_play_at(10);
    let original = game.round_order.clone();
    let expected = game.private_round_observation(0).unwrap();
    let stage_four = expected
        .schedule
        .iter()
        .find(|card| card.space != "plow_and_sow" && card.space != "family_growth_without_room")
        .unwrap()
        .space
        .clone();
    let positions = [
        "plow_and_sow",
        stage_four.as_str(),
        "family_growth_without_room",
    ]
    .into_iter()
    .map(|name| {
        expected
            .schedule
            .iter()
            .find(|card| card.space == name)
            .unwrap()
            .round
    })
    .collect();
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                expected,
                positions,
            },
        },
    );
    game.state.round = 11;
    game.state.spaces.push(round_space(&game.round_order[10]));
    assert_eq!(game.round_order[10], "plow_and_sow");
    let source = activate_chamberlain(&mut game);
    for order in [
        future_rounds::StageFiveOrder::PlowThenGrowth,
        future_rounds::StageFiveOrder::GrowthThenPlow,
    ] {
        assert!(game.quote_future_rounds(source, Some(order)).is_none());
    }
    let reveal = game.quote_future_rounds(source, None).unwrap();
    assert_eq!(
        reveal
            .schedule
            .iter()
            .map(|card| card.space.as_str())
            .collect::<Vec<_>>(),
        [
            stage_four.as_str(),
            "family_growth_without_room",
            "renovate_then_fences"
        ]
    );
    execute_chamberlain_reveal(&mut game, source, None);
    assert_round_card_identities_preserved(&game, &original);
    assert_eq!(game.round_order[10], "plow_and_sow");
    assert_eq!(
        game.state
            .spaces
            .iter()
            .filter(|space| space.id == "plow_and_sow")
            .count(),
        1
    );
    assert!(game.state.spaces.iter().any(|space| space.id == stage_four));
    assert!(
        game.state
            .spaces
            .iter()
            .any(|space| space.id == "family_growth_without_room")
    );
}

#[test]
fn cz_seeress_queued_chamberlain_reveal_freezes_herald_permutations() {
    let mut game = begin_play_at(11);
    let original = game.round_order.clone();
    let expected = game.private_round_observation(0).unwrap();
    let positions = [
        "renovate_then_fences",
        "family_growth_without_room",
        "plow_and_sow",
    ]
    .into_iter()
    .map(|name| {
        expected
            .schedule
            .iter()
            .find(|card| card.space == name)
            .unwrap()
            .round
    })
    .collect();
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                expected,
                positions,
            },
        },
    );
    let ready = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Herald,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            11,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    let source = activate_chamberlain(&mut game);
    game.request_future_rounds(source, source.activation_event_id, None)
        .unwrap();
    assert!(game.future_round_order_observation().is_some());
    let inspect = Command::InspectFutureRounds {
        player: 0,
        source_card: CardId::Herald,
    };
    apply(&mut game, inspect.clone());
    let reorder = Command::ReorderFutureRounds {
        player: 0,
        order: future_rounds::PrivateRoundOrder {
            expected: game.private_round_observation(0).unwrap(),
            positions: vec![13, 12, 14],
        },
    };
    let mut before_queue_control = game.clone();
    before_queue_control
        .apply("herald-before-public-reveal-queue", reorder.clone())
        .unwrap();
    assert_eq!(
        before_queue_control.round_order[11..],
        [
            "family_growth_without_room",
            "renovate_then_fences",
            "plow_and_sow"
        ]
    );
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: source.owner,
            order: future_rounds::StageFiveOrder::PlowThenGrowth,
        },
    );
    assert!(game.state.lifecycle.front().is_some_and(|step| {
        step.event.operation.target == "round-cards-reveal"
            && step.event.boundary == Some(Boundary::Before)
    }));
    apply(&mut game, inspect.clone());
    assert!(game.private_round_observation(0).is_some());
    assert!(
        !game
            .legal_actions_for(0)
            .unwrap()
            .iter()
            .any(|command| matches!(command, Command::ReorderFutureRounds { .. }))
    );
    let before = game.clone();
    assert!(
        game.apply("herald-after-public-reveal-queue", reorder.clone())
            .is_err()
    );
    assert_eq!(game, before);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for branch in [&mut game, &mut restored] {
        until(branch, |g| {
            g.state.lifecycle.front().is_some_and(|step| {
                matches!(
                    step.effect,
                    rounds::LifecycleEffect::RevealFutureRounds { .. }
                ) && step.event.boundary.is_none()
            })
        });
        apply(branch, inspect.clone());
        assert!(branch.private_round_observation(0).is_some());
        assert!(
            !branch
                .legal_actions_for(0)
                .unwrap()
                .iter()
                .any(|command| matches!(command, Command::ReorderFutureRounds { .. }))
        );
        let before = branch.clone();
        assert!(
            branch
                .apply("herald-before-public-reveal-body", reorder.clone())
                .is_err()
        );
        assert_eq!(*branch, before);
        let receipt = branch
            .apply("frozen-public-reveal-body", Command::Advance)
            .unwrap();
        let after = branch.clone();
        assert_eq!(
            branch
                .apply("frozen-public-reveal-body", Command::Advance)
                .unwrap(),
            receipt
        );
        assert_eq!(*branch, after);
        assert_round_card_identities_preserved(branch, &original);
        assert_eq!(
            branch.round_order[11..],
            [
                "renovate_then_fences",
                "plow_and_sow",
                "family_growth_without_room"
            ]
        );
        assert!(branch.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "round-cards-reveal"
                && step.event.boundary == Some(Boundary::After)
        }));
        assert!(
            !branch
                .legal_actions_for(0)
                .unwrap()
                .iter()
                .any(|command| matches!(command, Command::ReorderFutureRounds { .. }))
        );
    }
    assert_eq!(game, restored);
}

#[test]
fn cz_seeress_chamberlain_schedule_becomes_public_only_at_reveal_body() {
    let mut game = begin_play_at(11);
    let expected = game.private_round_observation(0).unwrap();
    let positions = [
        "renovate_then_fences",
        "family_growth_without_room",
        "plow_and_sow",
    ]
    .into_iter()
    .map(|name| {
        expected
            .schedule
            .iter()
            .find(|card| card.space == name)
            .unwrap()
            .round
    })
    .collect();
    apply(
        &mut game,
        Command::ReorderFutureRounds {
            player: 0,
            order: future_rounds::PrivateRoundOrder {
                expected,
                positions,
            },
        },
    );
    let source = activate_chamberlain(&mut game);
    game.begin_attempt(source.owner);
    assert!(game.undo.is_some());
    game.request_future_rounds(source, source.activation_event_id, None)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: source.owner,
            order: future_rounds::StageFiveOrder::PlowThenGrowth,
        },
    );
    let reveal = game
        .quote_future_rounds(source, Some(future_rounds::StageFiveOrder::PlowThenGrowth))
        .unwrap();
    let before = game.lifecycle_observation().unwrap();
    assert_eq!(before.operation.target, "round-cards-reveal");
    assert_eq!(before.boundary, Some(Boundary::Before));
    assert!(game.undo.is_some());
    for viewer in 0..PLAYER_COUNT {
        let public = game.observe(viewer).unwrap();
        let subject = serde_json::to_value(&public.lifecycle.unwrap().subject).unwrap();
        assert!(
            subject.get("schedule").is_none(),
            "queued Before disclosed the future round schedule"
        );
    }
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::RevealFutureRounds { .. }
            ) && step.event.boundary.is_none()
        })
    });
    assert!(game.undo.is_some());
    for viewer in 0..PLAYER_COUNT {
        let public = game.observe(viewer).unwrap();
        let subject = serde_json::to_value(&public.lifecycle.unwrap().subject).unwrap();
        assert!(
            subject.get("schedule").is_none(),
            "queued Body disclosed the future round schedule"
        );
        let before_events = public.lifecycle_trace.iter().filter(|event| {
            event.operation == before.operation && event.boundary == Some(Boundary::Before)
        });
        for event in before_events {
            let subject = serde_json::to_value(&event.subject).unwrap();
            assert!(
                subject.get("schedule").is_none(),
                "Before trace persisted the future round schedule"
            );
            assert!(!matches!(
                event.result,
                Some(rounds::LifecycleResult::FutureRoundCards { .. })
            ));
        }
    }
    let receipt = game
        .apply("public-round-knowledge-body", Command::Advance)
        .unwrap();
    assert!(game.undo.is_none());
    let published = receipt
        .lifecycle_events
        .iter()
        .find_map(|event| match event.result.as_ref() {
            Some(rounds::LifecycleResult::FutureRoundCards { schedule }) => Some(schedule),
            _ => None,
        })
        .unwrap();
    assert_eq!(published, &reveal.schedule);
    for viewer in 0..PLAYER_COUNT {
        assert!(game.observe(viewer).unwrap().lifecycle_trace.iter().any(|event|
            matches!(&event.result, Some(rounds::LifecycleResult::FutureRoundCards { schedule })
                if *schedule == reveal.schedule)));
    }
    for card in &reveal.schedule {
        assert!(game.state.spaces.iter().any(|space| space.id == card.space));
    }
}
