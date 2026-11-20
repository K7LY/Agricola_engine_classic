use super::*;
use crate::action_spaces::CardActionSpaceRef;
use crate::future_rounds::StageFiveOrder;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("opinion-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn next(game: &Game) -> Command {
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
    if let Some(pending) = game.state.pending.as_ref()
        && pending.stage == Stage::ActionChoice
        && game.state.lifecycle.is_empty()
    {
        return if pending.space == "p5_build_room_or_traveling_players" {
            Command::ChooseTravelingPlayers {
                player: pending.player,
            }
        } else {
            let finish = Command::FinishAction {
                player: pending.player,
            };
            if legal.contains(&finish) {
                finish
            } else {
                game.recommend().expect("mandatory farm continuation")
            }
        };
    }
    for space in [
        "day_laborer",
        "fishing",
        "reed_bank",
        "clay_pit",
        "p5_clay_3",
        "p5_wood_4",
        "forest",
        "p5_reed_stone_wood",
        "starting_player",
        "build_rooms_or_stables",
    ] {
        if let Some(command) = legal
            .iter()
            .find(|command| matches!(command, Command::Place { space: id, .. } if id == space))
        {
            return command.clone();
        }
    }
    game.recommend().unwrap_or(Command::Advance)
}

#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1500 {
        if stop(game) {
            return;
        }
        let command = next(game);
        apply(game, command);
    }
    panic!(
        "Opinion Leader boundary not reached: round {}, phase {:?}",
        game.state.round, game.state.phase
    );
}

fn finish(game: &mut Game) {
    until(game, settled);
}

fn activate(game: &mut Game, card: CardId) -> CardActionSpaceRef {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &goods(&[(Good::Food, 30)]),
            CostChoice::Resources,
            Some(0),
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    CardActionSpaceRef {
        card,
        owner: 0,
        activation_event_id: activation,
    }
}

fn fixture(owned: &[CardId]) -> Game {
    let mut game = Game::new(105_006, 0).unwrap();
    game.state.card_table =
        CardTable::new([owned.to_vec(), vec![], vec![], vec![], vec![]]).unwrap();
    for &card in owned {
        activate(&mut game, card);
    }
    game
}

fn source(game: &Game) -> AbilityReceiptSource {
    let activation = game
        .state
        .card_table
        .activation(CardId::OpinionLeader)
        .unwrap()
        .event_id;
    AbilityReceiptSource {
        key: abilities::BoundaryKey::Ability {
            instance_id: activation,
            ability_index: 0,
        },
        source: game
            .state
            .card_table
            .rule_source(0, CardId::OpinionLeader)
            .unwrap(),
        trigger_event_id: activation,
    }
}

fn choose_space(game: &mut Game, card: CardId, space: &str) {
    until(game, |game| {
        game.round() == 2
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == card)
            })
    });
    let timing = game.timing_observation().unwrap();
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .unwrap();
    apply(
        game,
        Command::ChooseEffectOption {
            player: timing.player,
            key: choice.key,
            option: EffectOption::ActionSpace {
                space: space.into(),
            },
        },
    );
}

fn place(game: &mut Game, player: usize, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
    finish(game);
}

#[test]
fn o_opinion_interaction_foreman_repeated_compound_visits_collect_only_actual_goods() {
    let mut game = fixture(&[CardId::OpinionLeader, CardId::Foreman]);
    choose_space(&mut game, CardId::OpinionLeader, "p5_reed_stone_wood");
    until(&mut game, |game| game.public_action_space_claim().is_some());
    let claim_event = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::ActionSpaceClaim { .. })
                )
        })
        .unwrap();
    let claim_index = game
        .state
        .lifecycle_trace
        .iter()
        .position(|event| std::ptr::eq(event, claim_event))
        .unwrap();
    assert!(
        game.state.lifecycle_trace[..claim_index]
            .iter()
            .any(|event| event.round == 2
                && matches!(event.result, Some(rounds::LifecycleResult::Reveal { .. })))
    );
    assert!(
        !game.state.lifecycle_trace[..claim_index]
            .iter()
            .any(|event| event.round == 2
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::Replenishment { .. })
                ))
    );
    choose_space(&mut game, CardId::Foreman, "p5_reed_stone_wood");
    until(&mut game, |game| {
        game.round() == 2 && game.state.current_player == Some(0) && settled(game)
    });
    let accumulation = game
        .state
        .spaces
        .iter()
        .find(|space| space.id == "p5_reed_stone_wood")
        .unwrap()
        .accumulation
        .clone();
    assert_eq!(accumulation.get(&Good::Food), Some(&1));
    for player in [0, 1] {
        let before = game.state.clone();
        let stock = game.state.players[player].inventory.clone();
        let visit = Command::Place {
            player,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        };
        let key = format!("opinion-compound-{player}");
        let receipt = game.apply(&key, visit.clone()).unwrap();
        assert_eq!(game.apply(&key, visit.clone()).unwrap(), receipt);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        finish(&mut game);
        finish(&mut restored);
        assert!(
            game == restored,
            "claimed compound visit diverged after save/load"
        );
        for good in [Good::Food, Good::Reed, Good::Stone, Good::Wood] {
            let expected = stock.get(&good).copied().unwrap_or(0)
                + u32::from(matches!(good, Good::Stone | Good::Wood))
                + if player == 0 {
                    accumulation.get(&good).copied().unwrap_or(0)
                } else {
                    0
                };
            assert_eq!(
                game.state.players[player]
                    .inventory
                    .get(&good)
                    .copied()
                    .unwrap_or(0),
                expected,
                "actual {good:?} for visitor {player}"
            );
        }
        let received: Vec<_> = game
            .state
            .trace
            .iter()
            .skip(game.state.round_context.work_trace_start)
            .filter(|event| {
                event.actor == player
                    && event.space == "p5_reed_stone_wood"
                    && event.stage == Stage::GoodsReceiveBody
            })
            .collect();
        assert_eq!(received.len(), if player == 0 { 2 } else { 1 });
        let bodies: Vec<_> = received.iter().flat_map(|event| &event.goods).collect();
        let action_id = bodies[0].cause.event_id;
        assert!(bodies.iter().all(|fact| fact.cause.event_id == action_id));
        assert!(bodies.iter().any(|fact| fact.goods
            == goods(&[(Good::Stone, 1), (Good::Wood, 1)])
            && fact.from == GoodsSource::GeneralStock));
        if player == 0 {
            assert!(bodies.iter().any(|fact| fact.goods == accumulation && matches!(&fact.from, GoodsSource::ActionSpace { space } if space == "p5_reed_stone_wood")));
        } else {
            assert!(
                bodies
                    .iter()
                    .all(|fact| !fact.goods.contains_key(&Good::Food)
                        && !fact.goods.contains_key(&Good::Reed))
            );
        }
        let once = game.clone();
        game.apply(&key, visit).unwrap();
        assert!(game == once, "retry repeated the claimed action's goods");
        let mut undone = game.clone();
        apply(&mut undone, Command::Undo { player });
        assert!(
            undone.state == before,
            "Undo lost claim, goods or occupants"
        );
    }
    assert_eq!(game.space_occupants("p5_reed_stone_wood").len(), 2);
}

#[test]
fn o_opinion_interaction_acrobat_vacancy_does_not_restore_the_same_players_claim() {
    let mut game = Game::new(105_006, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::OpinionLeader, CardId::Acrobat],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    activate(&mut game, CardId::OpinionLeader);
    let claim = game
        .claim_action_space(
            0,
            source(&game),
            "p5_build_room_or_traveling_players".into(),
        )
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    let play = Command::ChooseCard {
        player: 0,
        card: CardId::Acrobat,
        cost: CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&play));
    apply(&mut game, play);
    finish(&mut game);
    until(&mut game, |game| {
        game.state.current_player == Some(0) && settled(game)
    });
    place(&mut game, 0, 1, "p5_build_room_or_traveling_players");
    until(&mut game, |game| {
        game.active_work_movement_window().is_some()
    });
    let movement = Command::MoveFamily {
        player: 0,
        worker: 1,
        source: CardId::Acrobat,
        space: "grain_seeds".into(),
    };
    assert!(game.legal_actions().contains(&movement));
    let before = game.state.clone();
    let grain = game.state.players[0]
        .inventory
        .get(&Good::Grain)
        .copied()
        .unwrap_or(0);
    let receipt = game
        .apply("opinion-acrobat-move", movement.clone())
        .unwrap();
    assert_eq!(
        game.apply("opinion-acrobat-move", movement.clone())
            .unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(game == restored, "movement save/load lost the claim usage");
    assert!(game.space_occupants(&claim.space).is_empty());
    assert!(
        game.placement_permission(0, crate::WorkerRef::Family { index: 0 }, &claim.space)
            .is_err()
    );
    assert!(
        game.placement_permission(1, crate::WorkerRef::Family { index: 0 }, &claim.space)
            .is_ok()
    );
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Grain)
            .copied()
            .unwrap_or(0),
        grain + 1
    );
    assert!(game.state.trace.iter().any(|event| event.actor == 0
        && event.stage == Stage::WorkerMoveBody
        && event.space == "grain_seeds"));
    let once = game.clone();
    game.apply("opinion-acrobat-move", movement).unwrap();
    assert!(game == once, "movement retry changed the game");
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo did not restore the moved family and claim"
    );
}

#[test]
fn o_opinion_interaction_chamberlain_exposure_does_not_create_a_public_future_claim() {
    let mut game = fixture(&[CardId::OpinionLeader, CardId::Chamberlain]);
    game.state.round = 11;
    game.state.spaces = fixed_spaces();
    for id in game.round_order.iter().take(11) {
        game.state.spaces.push(round_space(id));
    }
    let activation = game
        .state
        .card_table
        .activation(CardId::Chamberlain)
        .unwrap()
        .event_id;
    let chamberlain = CardActionSpaceRef {
        card: CardId::Chamberlain,
        owner: 0,
        activation_event_id: activation,
    };
    let parent = game.allocate_id().unwrap();
    game.request_future_rounds(chamberlain, parent, None)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: 0,
            order: StageFiveOrder::GrowthThenPlow,
        },
    );
    finish(&mut game);
    for future in [
        "family_growth_without_room",
        "plow_and_sow",
        "renovate_then_fences",
    ] {
        assert!(game.state.spaces.iter().any(|space| space.id == future));
        assert!(!game.claimable_action_space_ids().contains(&future.into()));
        assert_eq!(
            game.placement_permission(0, crate::WorkerRef::Family { index: 0 }, future)
                .unwrap(),
            Some(crate::stored_goods::PlacementPermission::SourceAccess(
                chamberlain.physical_rule_source()
            ))
        );
        assert!(
            game.placement_permission(1, crate::WorkerRef::Family { index: 0 }, future)
                .is_err()
        );
        let before = game.clone();
        assert!(
            game.claim_action_space(0, source(&before), future.into())
                .is_err()
        );
        assert!(game == before, "invalid future claim mutated the game");
    }
    let current = "starting_player";
    game.claim_action_space(0, source(&game), current.into())
        .unwrap();
    let before = game.state.clone();
    let growth = Command::Place {
        player: 0,
        worker: 0,
        space: "family_growth_without_room".into(),
    };
    let receipt = game
        .apply("opinion-private-growth", growth.clone())
        .unwrap();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert!(
        game == restored,
        "early future action diverged after save/load"
    );
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.public_action_space_claim().unwrap().space, current);
    assert!(
        game.placement_permission(
            1,
            crate::WorkerRef::Family { index: 0 },
            "family_growth_without_room"
        )
        .is_err()
    );
    let once = game.clone();
    assert_eq!(
        game.apply("opinion-private-growth", growth).unwrap(),
        receipt
    );
    assert!(game == once, "early growth retry repeated family growth");
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "early growth Undo lost the public claim"
    );
}
