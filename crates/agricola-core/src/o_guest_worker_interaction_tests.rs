use super::*;
use crate::farm::{CellId, FarmPlan};
use crate::worker_availability::WorkerAvailability;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("room-guest-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn ready(game: &Game, round: u8, player: usize) -> bool {
    game.round() == round
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(player)
        && settled(game)
}

fn next(game: &Game) -> Command {
    if let Some(timing) = game.timing_observation() {
        return timing
            .choices
            .iter()
            .find(|choice| {
                choice.execution == abilities::Execution::Mandatory
                    || choice.source_card == CardId::Taster
            })
            .map(|choice| Command::ChooseEffect {
                player: timing.player,
                key: choice.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            });
    }
    if let Some(feeding) = game.feeding_observation() {
        return Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        };
    }
    let legal = game.legal_actions();
    if let Some(command) = legal
        .iter()
        .find(|command| matches!(command, Command::FinishAction { .. }))
    {
        return command.clone();
    }
    for preferred in [
        "day_laborer",
        "fishing",
        "grain_seeds",
        "reed_bank",
        "p5_wood_4",
        "forest",
        "p5_clay_3",
        "clay_pit",
        "p5_reed_stone_wood",
        "plow_field",
    ] {
        if let Some(command) = legal
            .iter()
            .find(|command| matches!(command, Command::Place { space, .. } if space == preferred))
        {
            return command.clone();
        }
    }
    game.recommend().unwrap_or(Command::Advance)
}

#[track_caller]
fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1_500 {
        if stop(game) {
            return;
        }
        let command = next(game);
        apply(game, command);
    }
    panic!(
        "room guest interaction did not reach its boundary: round {}, phase {:?}, pending {:?}, timing {:?}",
        game.round(),
        game.state.phase,
        game.state.pending.as_ref().map(|pending| pending.stage),
        game.timing_observation()
    );
}

fn fixture(owner: &[CardId], opponent: &[CardId], extra_room: bool) -> Game {
    let mut game = Game::new(105_017, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => owner.to_vec(),
        1 => opponent.to_vec(),
        _ => vec![],
    }))
    .unwrap();
    for actor in &mut game.state.players {
        actor.inventory = goods(&[
            (Good::Food, 100),
            (Good::Wood, 20),
            (Good::Reed, 20),
            (Good::Clay, 20),
            (Good::Stone, 20),
        ]);
    }
    if extra_room {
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
    set_current_round_space_for_test(&mut game, "major_or_minor");
    game
}

fn place(game: &mut Game, player: usize, space: &str) {
    drive(game, |game| {
        settled(game)
            && game.legal_actions().iter().any(|command| {
                matches!(command, Command::Place { player: actor, space: target, .. }
                    if *actor == player && target == space)
            })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space: target, .. }
                if *actor == player && target == space)
        })
        .unwrap();
    apply(game, command);
}

fn start_card(game: &mut Game, player: usize, space: &str, card: CardId) {
    place(game, player, space);
    let command = Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
}

fn play(game: &mut Game, player: usize, space: &str, card: CardId) {
    start_card(game, player, space, card);
    drive(game, settled);
    assert!(game.state.trace.iter().any(|event| {
        event.stage == Stage::CardBody
            && event.actor == player
            && event
                .card
                .as_ref()
                .and_then(|play| play.result.as_ref())
                .is_some_and(|result| result.card == card)
    }));
}

#[test]
fn o_guest_worker_interaction_coffee_visitor_survives_expiry_of_an_earlier_temporary_guest() {
    let mut game = fixture(
        &[CardId::Guest, CardId::GuestWorker, CardId::CoffeeHouse],
        &[CardId::Taster],
        true,
    );
    play(&mut game, 0, "starting_player", CardId::Guest);
    play(&mut game, 1, "occupation", CardId::Taster);
    play(&mut game, 0, "major_or_minor", CardId::GuestWorker);
    assert_eq!(game.round(), 1);
    assert_eq!(game.state.players[0].guest_workers.len(), 2);
    let visitor = game
        .worker_identity(0, WorkerRef::Guest { index: 1 })
        .unwrap();
    drive(&mut game, |game| ready(game, 2, 0));
    play(&mut game, 0, "starting_player", CardId::CoffeeHouse);
    drive(&mut game, |game| ready(game, 2, 0));
    let visit = Command::PlaceGuest {
        player: 0,
        guest: 1,
        space: "coffee_house".into(),
    };
    assert!(game.legal_actions().contains(&visit));
    apply(&mut game, visit);
    drive(&mut game, settled);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for continuation in [&mut game, &mut restored] {
        drive(continuation, |game| ready(game, 3, 0));
        assert_eq!(continuation.state.players[0].guest_workers.len(), 1);
        assert_eq!(
            continuation.resolve_worker_identity(0, visitor),
            Some(WorkerRef::Guest { index: 0 }),
            "expiry must preserve the person who visited Coffee House"
        );
        assert_eq!(continuation.early_work_turn_player(), Some(0));
        assert!(continuation.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    ..
                }
            )
        }));
        assert!(
            !continuation
                .legal_actions()
                .iter()
                .any(|command| { matches!(command, Command::Place { player: 0, .. }) })
        );
        let before = continuation.state.clone();
        let placement = Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "day_laborer".into(),
        };
        let receipt = continuation
            .apply("coffee-permanent-visitor", placement.clone())
            .unwrap();
        assert_eq!(
            continuation
                .apply("coffee-permanent-visitor", placement)
                .unwrap(),
            receipt
        );
        drive(continuation, settled);
        assert_eq!(continuation.early_work_turn_player(), Some(1));
        assert_eq!(continuation.state.current_player, Some(1));
        assert_eq!(
            continuation.state.players[0].guest_workers[0]
                .space
                .as_deref(),
            Some("day_laborer")
        );
        assert!(
            continuation.state.players[0]
                .workers
                .iter()
                .all(Option::is_none)
        );
        apply(continuation, Command::Undo { player: 0 });
        assert_eq!(continuation.state, before);
    }
    assert_eq!(game.state.round, restored.state.round);
    assert_eq!(game.state.phase, restored.state.phase);
    assert_eq!(
        game.worker_identity(0, WorkerRef::Guest { index: 0 }),
        restored.worker_identity(0, WorkerRef::Guest { index: 0 })
    );
}

#[test]
fn o_guest_worker_interaction_temporary_guest_and_reed_hut_do_not_consume_its_house_room() {
    let mut game = fixture(
        &[CardId::Guest, CardId::ReedHut, CardId::GuestWorker],
        &[],
        true,
    );
    play(&mut game, 0, "starting_player", CardId::Guest);
    play(&mut game, 0, "major_or_minor", CardId::ReedHut);
    drive(&mut game, |game| ready(game, 2, 0));
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(game.state.players[0].reed_hut_resident.is_some());
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.vacant_family_rooms(0), 1);
    play(&mut game, 0, "starting_player", CardId::GuestWorker);
    assert_eq!(game.round(), 2);
    assert_eq!(game.state.players[0].guest_workers.len(), 2);
    assert_eq!(game.state.players[0].room_occupant_count(), 3);
    assert_eq!(game.vacant_family_rooms(0), 0);
    assert_eq!(game.card_farm_facts(0).family_members, 2);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert!(game.state.players[0].newborns.is_empty());
    assert!(matches!(
        game.guest_availability(0, 1).unwrap(),
        WorkerAvailability::OutsideRound { round: 3 }
    ));
}

#[test]
fn o_guest_worker_interaction_emergency_housing_supplies_and_reserves_the_guest_room() {
    use crate::z_animal_fences::FarmCardMovement;

    let mut game = fixture(&[CardId::EmergencyHousing, CardId::GuestWorker], &[], false);
    let cell = CellId::try_from(14).unwrap();
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![],
            stables: vec![cell],
        })
        .unwrap()
        .0;
    assert!(
        game.card_choices_for_card_at(0, "major_or_minor", CardId::GuestWorker)
            .is_empty()
    );
    start_card(&mut game, 0, "starting_player", CardId::EmergencyHousing);
    drive(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::EmergencyHousing)
        })
    });
    let timing = game.timing_observation().unwrap();
    let key = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::EmergencyHousing)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::FarmCardMovement {
                movement: FarmCardMovement::ConvertStableToFamilyRoom { cell },
            },
        },
    );
    drive(&mut game, settled);
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    assert_eq!(game.state.players[0].farm.family_room_count(), 3);
    assert_eq!(game.family_growth_capacity(0, true), 1);
    assert!(
        !game
            .card_choices_for_card_at(0, "major_or_minor", CardId::GuestWorker)
            .is_empty()
    );
    play(&mut game, 0, "major_or_minor", CardId::GuestWorker);
    assert_eq!(game.round(), 1);
    assert_eq!(game.state.players[0].farm.room_count(), 2);
    assert_eq!(game.state.players[0].farm.family_room_count(), 3);
    assert_eq!(game.card_farm_facts(0).rooms, 2);
    assert_eq!(game.card_farm_facts(0).family_members, 2);
    assert_eq!(game.vacant_family_rooms(0), 0);
    assert_eq!(game.family_growth_capacity(0, true), 0);
    assert!(
        game.growth_destinations_with_room_quota(
            0,
            None,
            cards::FamilyGrowthRoomRule::Ordinary,
            1,
            1,
            false,
        )
        .is_empty()
    );
    assert_eq!(game.family_growth_capacity(0, false), 3);
    drive(&mut game, |game| ready(game, 2, 0));
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert_eq!(game.family_growth_capacity(0, true), 0);
}

fn sing_guest(guest: usize) -> Command {
    Command::PlacePersonOnCard {
        player: 0,
        worker: WorkerRef::Guest { index: guest },
        card: CardId::FamilySingers,
    }
}

fn singer_points(game: &Game) -> i64 {
    earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
}

#[test]
fn o_guest_worker_interaction_final_singing_resident_opens_keg_and_can_sing_next_round() {
    let mut game = fixture(
        &[CardId::FamilySingers, CardId::GuestWorker, CardId::Keg],
        &[],
        true,
    );
    play(&mut game, 0, "occupation", CardId::FamilySingers);
    play(&mut game, 0, "starting_player", CardId::GuestWorker);
    drive(&mut game, |game| ready(game, 2, 0));
    let resident = game
        .worker_identity(0, WorkerRef::Guest { index: 0 })
        .unwrap();
    play(&mut game, 0, "major_or_minor", CardId::Keg);
    place(&mut game, 0, "starting_player");
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 2, 0));
    assert!(
        game.state
            .players
            .iter()
            .all(|actor| actor.workers.iter().all(Option::is_some))
    );
    assert_eq!(game.delayed_guest_offer(), None);
    assert!(game.legal_actions().contains(&sing_guest(0)));
    let trace_count = game.state.trace.len();
    let command = sing_guest(0);
    let receipt = game
        .apply("singing-permanent-resident", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("singing-permanent-resident", command).unwrap(),
        receipt
    );
    drive(&mut game, |game| game.delayed_guest_offer().is_some());
    assert_eq!(game.delayed_guest_offer(), Some((0, 1)));
    assert_eq!(game.state.trace.len(), trace_count);
    assert_eq!(singer_points(&game), 1);
    assert!(matches!(
        game.guest_availability(0, 0).unwrap(),
        WorkerAvailability::PlacedOnCard { .. }
    ));
    assert!(game.state.players[0].guest_workers[0].space.is_none());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for continuation in [&mut game, &mut restored] {
        apply(
            continuation,
            Command::ChooseDelayedGuest {
                player: 0,
                guest: 1,
                use_guest: true,
            },
        );
        drive(continuation, |game| {
            settled(game) && game.legal_actions().contains(&sing_guest(1))
        });
        assert!(!continuation.legal_actions().contains(&sing_guest(0)));
        apply(continuation, sing_guest(1));
        drive(continuation, settled);
        assert_eq!(continuation.state.phase, Phase::WorkPhaseComplete);
        assert_eq!(singer_points(continuation), 2);
        drive(continuation, |game| ready(game, 3, 0));
        assert_eq!(continuation.state.players[0].guest_workers.len(), 1);
        assert_eq!(
            continuation.worker_identity(0, WorkerRef::Guest { index: 0 }),
            Some(resident)
        );
        assert!(continuation.legal_actions().contains(&sing_guest(0)));
        apply(continuation, sing_guest(0));
        drive(continuation, settled);
        assert_eq!(singer_points(continuation), 3);
        let placements: Vec<_> = continuation
            .state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && matches!(event.result, Some(LifecycleResult::CardWorkerPlacement {
                    source,
                    person,
                    bonus_points: 1,
                }) if source.card() == CardId::FamilySingers && person == resident)
            })
            .collect();
        assert_eq!(placements.len(), 2);
        assert_eq!(
            placements
                .iter()
                .map(|event| event.round)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
        assert_eq!(continuation.state.players[0].workers.len(), 2);
        assert_eq!(continuation.calculate_outcome().scores[0].family, 6);
    }
}

#[test]
fn o_guest_worker_interaction_madonna_return_preserves_the_existing_markers_latest_permission() {
    let mut game = fixture(
        &[CardId::GuestWorker, CardId::Spices, CardId::MadonnaStatue],
        &[],
        true,
    );
    let fences = game
        .round_order
        .iter()
        .position(|space| space == "fences")
        .unwrap();
    game.round_order.swap(1, fences);
    play(&mut game, 0, "starting_player", CardId::GuestWorker);
    play(&mut game, 0, "major_or_minor", CardId::Spices);
    let source = game
        .state
        .card_table
        .successful_plays()
        .find(|play| play.card == CardId::GuestWorker)
        .unwrap();
    drive(&mut game, |game| ready(game, 2, 0));
    place(&mut game, 0, "starting_player");
    let return_cards = Command::ChooseCard {
        player: 0,
        card: CardId::MadonnaStatue,
        cost: CostChoice::ReturnImprovements {
            cards: vec![CardId::Spices, CardId::GuestWorker],
        },
    };
    drive(&mut game, |game| {
        game.legal_actions().contains(&return_cards)
    });
    apply(&mut game, return_cards);
    drive(&mut game, settled);
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::GuestWorker)
    );
    assert!(
        game.state
            .card_table
            .activation(CardId::GuestWorker)
            .is_none()
    );
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert_eq!(game.vacant_family_rooms(0), 0);
    place(&mut game, 1, "fences");
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 2, 0));
    let permission = game
        .placement_permission(0, WorkerRef::Guest { index: 0 }, "fences")
        .expect("the already-created marker retains its latest-card permission")
        .expect("the occupied latest action requires its original source");
    let crate::stored_goods::PlacementPermission::SourceAccess(permission) = permission else {
        panic!("guest placement must retain its original free source permission");
    };
    assert_eq!(permission.card(), CardId::GuestWorker);
    assert_eq!(permission.user(), 0);
    assert_eq!(permission.activation_event_id(), source.event_id);
    let placement = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "fences".into(),
    };
    assert!(game.legal_actions().contains(&placement));
    apply(&mut game, placement);
    drive(&mut game, settled);
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("fences")
    );
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(game.calculate_outcome().scores[0].family, 6);
}

#[test]
fn o_guest_worker_interaction_chamberlain_reveal_keeps_the_current_round_as_its_latest_card() {
    use crate::future_rounds::StageFiveOrder;

    let mut game = fixture(&[CardId::GuestWorker], &[CardId::Chamberlain], true);
    // Earlier rounds do not affect the source card's round-eleven trigger.
    game.state.round = 10;
    game.state.spaces = fixed_spaces();
    for space in game.round_order.iter().take(10) {
        game.state.spaces.push(round_space(space));
    }
    play(&mut game, 0, "starting_player", CardId::GuestWorker);
    play(&mut game, 1, "occupation", CardId::Chamberlain);
    drive(&mut game, |game| {
        game.future_round_order_observation().is_some()
    });
    assert_eq!(game.round(), 11);
    assert_eq!(game.future_round_order_observation().unwrap().player, 1);
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: 1,
            order: StageFiveOrder::GrowthThenPlow,
        },
    );
    drive(&mut game, |game| ready(game, 12, 0));
    assert_eq!(game.round_order[11], "family_growth_without_room");
    assert!(
        game.state
            .spaces
            .iter()
            .any(|space| space.id == "plow_and_sow")
    );
    assert!(
        game.placement_permission(0, WorkerRef::Guest { index: 0 }, "plow_and_sow")
            .is_err()
    );
    place(&mut game, 0, "day_laborer");
    drive(&mut game, settled);
    place(&mut game, 1, "family_growth_without_room");
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 12, 0));
    let permission = game
        .placement_permission(
            0,
            WorkerRef::Guest { index: 0 },
            "family_growth_without_room",
        )
        .unwrap()
        .unwrap();
    let crate::stored_goods::PlacementPermission::SourceAccess(permission) = permission else {
        panic!("guest placement must retain its original free source permission");
    };
    assert_eq!(permission.card(), CardId::GuestWorker);
    assert!(
        game.placement_permission(
            0,
            WorkerRef::Family { index: 1 },
            "family_growth_without_room"
        )
        .is_err()
    );
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "family_growth_without_room".into(),
        },
    );
    drive(&mut game, settled);
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("family_growth_without_room")
    );
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
}
