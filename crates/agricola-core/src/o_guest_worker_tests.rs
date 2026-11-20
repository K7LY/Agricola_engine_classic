//! Permanent room guests are physical people without family membership.
use super::*;
#[test]
fn o_guest_worker_definition_is_a_free_one_point_minor() {
    let definition =
        cards::card(CardId::try_from(105017).unwrap()).expect("Guest Worker must execute");
    assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: Inventory::new()
        }
    );
    assert_eq!(definition.printed_points, 1);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("o-resident-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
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
    panic!("bounded permanent guest continuation");
}
fn fixture() -> Game {
    fixture_at(1)
}
fn fixture_at(round: u8) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.round = round;
    game.state.card_table = CardTable::new([
        vec![CardId::GuestWorker, CardId::Alms],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let cell = game.state.players[0].farm.legal_room_cells()[0];
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap()
        .0;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::GuestWorker,
                    ..
                }
            )
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::GuestWorker,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    game
}
#[test]
fn o_guest_worker_creates_one_nonfamily_person_and_starts_only_next_round() {
    let mut game = fixture();
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert!(game.state.players[0].newborns.is_empty());
    assert_eq!(
        game.guest_availability(0, 0).unwrap(),
        worker_availability::WorkerAvailability::OutsideRound { round: 2 }
    );
    game.state.round = 2;
    assert_eq!(
        game.guest_availability(0, 0).unwrap(),
        worker_availability::WorkerAvailability::Available
    );
    game.state.round = 3;
    assert_eq!(
        game.guest_availability(0, 0).unwrap(),
        worker_availability::WorkerAvailability::Available
    );
}

#[test]
fn o_guest_worker_occupies_a_room_immediately_without_growth_or_family_points() {
    let game = fixture();
    assert_eq!(game.state.players[0].room_occupant_count(), 3);
    assert_eq!(game.vacant_family_rooms(0), 0);
    assert_eq!(game.family_growth_capacity(0, true), 0);
    assert_eq!(game.family_growth_capacity(0, false), 3);
    assert_eq!(game.card_farm_facts(0).family_members, 2);
    assert!(!game.state.trace.iter().any(|entry| entry.family.is_some()));
    let mut no_room = Game::new(7, 0).unwrap();
    no_room.state.card_table =
        CardTable::new([vec![CardId::GuestWorker], vec![], vec![], vec![], vec![]]).unwrap();
    assert!(
        no_room
            .card_choices_for_card_at(0, "starting_player", CardId::GuestWorker)
            .is_empty()
    );
}
#[test]
fn o_guest_worker_feeds_even_before_its_first_round_and_returns_permanently() {
    let mut game = fixture_at(4);
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for actor in &mut game.state.players {
        actor.workers.fill(Some("fixture-finished".into()));
    }
    until(&mut game, |game| game.feeding_observation().is_some());
    assert_eq!(game.feeding_observation().unwrap().required, 6);
    until(&mut game, |game| {
        game.state.round == 5 && game.state.phase == Phase::Work && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(game.state.players[0].guest_workers[0].space.is_none());
}
fn latest_minor_fixture() -> Game {
    let mut game = fixture();
    // This bounded fixture preserves a valid stage-one permutation.
    let minor = game
        .round_order
        .iter()
        .position(|id| id == "major_or_minor")
        .unwrap();
    game.round_order.swap(1, minor);
    game.state.round = 2;
    game.state.current_player = Some(0);
    if !game
        .state
        .spaces
        .iter()
        .any(|space| space.id == "major_or_minor")
    {
        game.state.spaces.push(round_space("major_or_minor"));
    }
    game.state.players[1].workers[0] = Some("major_or_minor".into());
    game
}
#[test]
fn o_guest_worker_latest_card_permission_is_marker_qualified_and_body_rechecks_it() {
    let mut game = latest_minor_fixture();
    let guest = WorkerRef::Guest { index: 0 };
    let permission = game
        .placement_permission(0, guest, "major_or_minor")
        .unwrap()
        .unwrap();
    let stored_goods::PlacementPermission::SourceAccess(permission) = permission else {
        panic!("room guest source access");
    };
    assert_eq!(permission.card(), CardId::GuestWorker);
    assert!(
        game.placement_permission(0, WorkerRef::Family { index: 1 }, "major_or_minor")
            .is_err()
    );
    assert!(game.legal_actions().iter().any(|command| matches!(command, Command::PlaceGuest {player: 0, guest: 0, space} if space == "major_or_minor")));
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "major_or_minor".into(),
        },
    );
    apply(&mut game, Command::Advance);
    assert_eq!(
        game.state.pending.as_ref().unwrap().stage,
        Stage::WorkerPlaceBody
    );
    let mut stale = game.clone();
    stale.state.players[0].guest_workers[0].timing =
        worker_availability::GuestPlacementTiming::RoomResident {
            activation_event_id: permission.activation_event_id() + 1,
        };
    let before = stale.state.clone();
    assert!(stale.apply("stale-room-source", Command::Advance).is_err());
    assert_eq!(stale.state, before);
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("major_or_minor")
    );
    game.capture_work_phase_end();
    assert!(
        game.state.work_phase_facts.players[0]
            .spaces
            .contains(&"major_or_minor".to_string())
    );
}
#[test]
fn o_guest_worker_rejects_own_occupancy_future_cards_and_empty_latest_piles() {
    let mut game = latest_minor_fixture();
    game.state.players[0].workers[1] = Some("major_or_minor".into());
    assert!(
        game.placement_permission(0, WorkerRef::Guest { index: 0 }, "major_or_minor")
            .is_err()
    );
    game.state.players[0].workers[1] = None;
    let future = game.round_order[2].clone();
    assert!(
        game.placement_permission(0, WorkerRef::Guest { index: 0 }, &future)
            .is_err()
    );
    let sheep = game
        .round_order
        .iter()
        .position(|id| id == "sheep")
        .unwrap();
    game.round_order.swap(1, sheep);
    if !game.state.spaces.iter().any(|space| space.id == "sheep") {
        game.state.spaces.push(round_space("sheep"));
    }
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "sheep")
        .unwrap()
        .accumulation
        .clear();
    game.state.players[1].workers[0] = Some("sheep".into());
    assert!(matches!(
        game.placement_permission(0, WorkerRef::Guest { index: 0 }, "sheep"),
        Err(RuleError::NoLegalAction(_))
    ));
    game.state.players[1].workers[0] = None;
    assert!(matches!(
        game.placement_permission(0, WorkerRef::Guest { index: 0 }, "sheep"),
        Err(RuleError::NoLegalAction(_))
    ));
}

#[test]
fn o_guest_worker_normal_deal_real_room_save_retry_undo_and_public_record() {
    use crate::z_village_beauty_tests::{normal_turn, normal_until, place};
    let mut game = Game::with_decks(3, 0, vec![Deck::K, Deck::O]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::GuestWorker)
    );
    place(&mut game, 0, "day_laborer");
    normal_until(&mut game, |game| normal_turn(game, 1));
    place(&mut game, 1, "reed_bank");
    normal_until(&mut game, |game| normal_turn(game, 2));
    place(&mut game, 0, "forest");
    normal_until(&mut game, |game| normal_turn(game, 2));
    place(&mut game, 1, "reed_bank");
    normal_until(&mut game, |game| normal_turn(game, 3));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| matches!(command, Command::ChooseFarm {plan: farm::FarmPlan::Build {rooms, stables}, ..} if rooms.len() == 1 && stables.is_empty()))
    });
    let build = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseFarm {plan: farm::FarmPlan::Build {rooms, stables}, ..} if rooms.len() == 1 && stables.is_empty())).unwrap();
    apply(&mut game, build);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    normal_until(&mut game, |game| normal_turn(game, 3));
    let before = game.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::GuestWorker,
                    ..
                }
            )
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::GuestWorker,
                    ..
                }
            )
        })
        .unwrap();
    let accepted = game.apply("normal-room-guest", command.clone()).unwrap();
    let guest_count = game.state.players[0].guest_workers.len();
    assert_eq!(game.apply("normal-room-guest", command).unwrap(), accepted);
    assert_eq!(game.state.players[0].guest_workers.len(), guest_count);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        until(current, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    assert_eq!(
        game.state.players[0].guest_workers,
        restored.state.players[0].guest_workers
    );
    assert_eq!(game.state.phase, restored.state.phase);
    assert_eq!(game.state.current_player, restored.state.current_player);
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(restored.state == before.state);
    assert!(
        restored
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::GuestWorker)
    );
    assert!(restored.state.players[0].guest_workers.is_empty());
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].room_occupant_count(), 3);
    assert!(matches!(
        game.guest_availability(0, 0).unwrap(),
        worker_availability::WorkerAvailability::OutsideRound { round: 4 }
    ));
    normal_until(&mut game, |game| normal_turn(game, 4));
    let placement = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, placement);
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].guest_workers[0].space.is_some());
    game.validate().unwrap();
    let replay = game.record().replay().unwrap();
    replay.game().validate().unwrap();
    assert_eq!(replay.game().state.round, game.state.round);
    assert_eq!(
        replay.game().state.players[0].guest_workers,
        game.state.players[0].guest_workers
    );
    assert_eq!(
        replay.game().state.players[0].workers,
        game.state.players[0].workers
    );
    assert_eq!(
        replay.game().state.card_table.owned(0).unwrap(),
        game.state.card_table.owned(0).unwrap()
    );
}
