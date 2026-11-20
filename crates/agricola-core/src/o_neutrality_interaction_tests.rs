use super::*;
use crate::farm::{CellId, FarmPlan};
use crate::worker_availability::{GuestPlacementTiming, GuestUseDecision, WorkerAvailability};

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("neutrality-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn ready(game: &Game, round: u8, player: usize) -> bool {
    game.state.round == round
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(player)
        && settled(game)
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_500 {
        if stop(game) {
            return;
        }
        let legal = game.legal_actions();
        let next = if let Some(timing) = game.timing_observation() {
            if game
                .neutrality_source(game.state.round)
                .is_some_and(|source| source.owner == timing.player)
            {
                assert!(
                    timing
                        .choices
                        .iter()
                        .all(|choice| choice.source_card != CardId::Taster),
                    "Neutrality must suppress its owner's Taster offer"
                );
            }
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
                legal.iter().find(|command| {
                    matches!(command, Command::Place { space: actual, .. } if actual == space)
                })
            })
            .cloned()
            .unwrap_or_else(|| game.recommend().expect("legal continuation"))
        };
        apply(game, next);
    }
    panic!("Neutrality interaction did not reach its boundary");
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            player,
            card,
            &game.state.players[player].inventory,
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
    game.create_card_action_space(player, card, activation)
        .unwrap();
}

fn fixture(round: u8, owner_extra: &[CardId], other_extra: &[CardId]) -> Game {
    let mut game = Game::new(105_016, 0).unwrap();
    game.state.round = round;
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => [CardId::Neutrality, CardId::Woodcutter, CardId::WellBuilder]
            .into_iter()
            .chain(owner_extra.iter().copied())
            .collect(),
        1 => other_extra.to_vec(),
        _ => vec![],
    }))
    .unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 100),
            (Good::Wood, 20),
            (Good::Clay, 20),
            (Good::Stone, 20),
            (Good::Reed, 20),
        ]);
    }
    for card in [CardId::Woodcutter, CardId::WellBuilder] {
        activate(&mut game, 0, card);
    }
    set_current_round_space_for_test(&mut game, "major_or_minor");
    game
}

fn play(game: &mut Game, player: usize, space: &str, card: CardId) {
    drive(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::Place { player: actor, space: actual, .. }
            if *actor == player && actual == space)
        })
    });
    let place = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space: actual, .. }
            if *actor == player && actual == space)
        })
        .unwrap();
    apply(game, place);
    drive(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseCard { player: actor, card: offered, .. }
            if *actor == player && *offered == card)
        })
    });
    let choose = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseCard { player: actor, card: offered, .. }
            if *actor == player && *offered == card)
        })
        .unwrap();
    apply(game, choose);
    drive(game, settled);
}

fn points(game: &Game) -> i64 {
    earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
}

fn assert_neutrality_waits(game: &Game) {
    assert_eq!(
        game.worker_availability(0, 0).unwrap(),
        WorkerAvailability::WaitingForEarlierPeople
    );
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|command| matches!(command, Command::Place { player: 0, .. }))
    );
}

#[test]
fn o_neutrality_interaction_waits_for_actual_reed_hut_and_optional_keg_without_circular_wait() {
    let mut prepared = fixture(1, &[], &[CardId::ReedHut, CardId::Keg]);
    play(&mut prepared, 0, "starting_player", CardId::Neutrality);
    play(&mut prepared, 1, "major_or_minor", CardId::ReedHut);
    drive(&mut prepared, |game| ready(game, 2, 1));
    play(&mut prepared, 1, "starting_player", CardId::Keg);
    assert_neutrality_waits(&prepared);
    drive(&mut prepared, |game| {
        game.legal_actions()
            .iter()
            .any(|command| matches!(command, Command::PlaceReedHut { player: 1, .. }))
    });
    assert!(
        prepared.state.players[1]
            .workers
            .iter()
            .all(Option::is_some)
    );
    assert_neutrality_waits(&prepared);
    let place = prepared
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::PlaceReedHut { player: 1, .. }))
        .unwrap();
    apply(&mut prepared, place);
    drive(&mut prepared, |game| game.delayed_guest_offer().is_some());
    assert_eq!(prepared.delayed_guest_offer(), Some((1, 0)));
    assert_eq!(
        prepared.state.players[1].guest_workers[0].use_decision,
        GuestUseDecision::Undecided
    );
    assert_neutrality_waits(&prepared);
    assert!(
        prepared
            .state
            .players
            .iter()
            .skip(1)
            .all(|player| player.workers.iter().all(Option::is_some))
    );
    for accept in [false, true] {
        let mut game = prepared.clone();
        let command = Command::ChooseDelayedGuest {
            player: 1,
            guest: 0,
            use_guest: accept,
        };
        let accepted = game
            .apply("neutrality-keg-decision", command.clone())
            .unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("neutrality-keg-decision", command).unwrap(),
            accepted
        );
        assert!(game == once, "Keg decision retry changed Neutrality state");
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for continuation in [&mut game, &mut restored] {
            if accept {
                drive(continuation, |game| {
                    settled(game) && game.state.current_player == Some(1)
                });
                assert_neutrality_waits(continuation);
                let placement = continuation
                    .legal_actions()
                    .into_iter()
                    .find(|command| {
                        matches!(
                            command,
                            Command::PlaceGuest {
                                player: 1,
                                guest: 0,
                                ..
                            }
                        )
                    })
                    .expect("accepted Keg guest must be placeable before Neutrality's family");
                apply(continuation, placement);
            }
            drive(continuation, |game| ready(game, 2, 0));
            assert_eq!(
                continuation.state.players[1].guest_workers[0]
                    .space
                    .is_some(),
                accept
            );
            assert_eq!(
                continuation.state.players[1].guest_workers[0].use_decision,
                if accept {
                    GuestUseDecision::Accepted
                } else {
                    GuestUseDecision::Declined
                }
            );
            assert!(
                continuation.state.players[1]
                    .reed_hut_resident
                    .as_ref()
                    .unwrap()
                    .space
                    .is_some()
            );
            assert!(
                continuation.state.players[0]
                    .workers
                    .iter()
                    .all(Option::is_none)
            );
            assert_eq!(points(continuation), 2);
        }
        assert!(
            game == restored,
            "Keg decision continuation changed after save/load"
        );
    }
}

#[test]
fn o_neutrality_interaction_actual_return_keeps_source_and_counts_restricted_family_not_guests() {
    let mut game = fixture(
        9,
        &[CardId::Spices, CardId::MadonnaStatue],
        &[CardId::Ratcatcher],
    );
    let (farm, _) = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![CellId::new(2, 0).unwrap()],
            stables: vec![],
        })
        .unwrap();
    game.state.players[0].farm = farm;
    game.state.players[0].workers.push(None);
    game.state.players[0].guest_workers.push(GuestWorker {
        timing: GuestPlacementTiming::Ordinary,
        use_decision: GuestUseDecision::Accepted,
        round: 10,
        space: None,
    });
    activate(&mut game, 0, CardId::Spices);
    activate(&mut game, 1, CardId::Ratcatcher);
    play(&mut game, 0, "starting_player", CardId::Neutrality);
    let source = game
        .state
        .card_table
        .successful_plays()
        .find(|play| play.card == CardId::Neutrality)
        .unwrap();
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::CardBody
            && event
                .operation
                .as_ref()
                .is_some_and(|operation| operation.event_id == source.event_id)
    }));
    assert_eq!(points(&game), 0);
    play(&mut game, 0, "major_or_minor", CardId::MadonnaStatue);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Neutrality)
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::Neutrality)
            .is_none()
    );
    drive(&mut game, |game| ready(game, 10, 0));
    assert_eq!(points(&game), 3);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(
        matches!(game.worker_availability(0, 2).unwrap(), WorkerAvailability::CardRestricted { source }
        if source.card == CardId::Ratcatcher)
    );
    assert!(game.state.players[0].guest_workers[0].space.is_none());
    let bodies: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none()
        && matches!(event.result, Some(LifecycleResult::CardPoints { source: actual, bonus_points: 3 })
            if actual == source)).collect();
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0].round, 10);
    assert_eq!(bodies[0].actor, Some(0));
    assert_eq!(bodies[0].operation.target, "bonus-points");
    assert_eq!(
        bodies[0].operation.parent_event_id,
        Some(game.state.round_context.round_id)
    );
    let before = game.state.clone();
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { player: 0, .. }))
        .unwrap();
    let accepted = game
        .apply("neutrality-returned-late", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("neutrality-returned-late", command).unwrap(),
        accepted
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(
        game == restored,
        "returned Neutrality continuation changed after save/load"
    );
    assert_eq!(points(&game), 3);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "late placement Undo changed frozen Neutrality points"
    );
    assert_eq!(points(&game), 3);
}

#[test]
fn o_neutrality_interaction_suppresses_taster_fee_and_preserves_foreign_coffee_person() {
    let mut game = fixture(1, &[CardId::CoffeeHouse, CardId::Taster], &[]);
    activate(&mut game, 0, CardId::CoffeeHouse);
    activate(&mut game, 0, CardId::Taster);
    play(&mut game, 0, "starting_player", CardId::Neutrality);
    drive(&mut game, |game| ready(game, 1, 1));
    let visit = Command::Place {
        player: 1,
        worker: 0,
        space: "coffee_house".into(),
    };
    assert!(game.legal_actions().contains(&visit));
    apply(&mut game, visit);
    drive(&mut game, settled);
    game.state.starting_player = 2;
    let food_before = game.state.players[0].inventory[&Good::Food];
    drive(&mut game, |game| ready(game, 2, 1));
    assert_eq!(game.early_work_turn_player(), Some(1));
    assert_eq!(game.state.players[0].inventory[&Good::Food], food_before);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.round == 2)
            .all(|event| {
                event.actor != Some(0)
                    || !matches!(event.result, Some(LifecycleResult::PlayerTransfer { .. }))
            }),
        "Neutrality must suppress the Taster fee"
    );
    assert_neutrality_waits(&game);
    let before = game.clone();
    assert!(
        game.apply(
            "neutrality-wrong-coffee-person",
            Command::Place {
                player: 1,
                worker: 1,
                space: "day_laborer".into(),
            }
        )
        .is_err()
    );
    assert!(game == before, "wrong Coffee person changed the game");
    let command = Command::Place {
        player: 1,
        worker: 0,
        space: "day_laborer".into(),
    };
    assert!(game.legal_actions().contains(&command));
    let accepted = game
        .apply("neutrality-foreign-coffee", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("neutrality-foreign-coffee", command).unwrap(),
        accepted
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(
        game == restored,
        "foreign Coffee continuation changed after save/load"
    );
    assert_neutrality_waits(&game);
    drive(&mut game, |game| ready(game, 2, 0));
    assert!(
        game.state
            .players
            .iter()
            .skip(1)
            .all(|player| player.workers.iter().all(Option::is_some))
    );
    assert!(game.state.players[0].workers.iter().all(Option::is_none));
    assert_eq!(points(&game), 2);
}
