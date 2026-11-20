//! Placement pairs retain their real card source and ordinary person identity.
use super::*;
use crate::farm::FarmPlan;

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("waltzer-interaction-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn ready(game: &Game, round: u8) -> bool {
    game.state.round == round && game.state.current_player == Some(0) && settled(game)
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
    if let Some(housing) = game.housing_observation() {
        return Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        };
    }
    if let Some(feeding) = game.feeding_observation() {
        return Command::Feed {
            player: feeding.player,
            food: feeding.required.min(feeding.available_food),
        };
    }
    let legal = game.legal_actions();
    if game
        .state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.stage == Stage::Handoff)
    {
        return Command::Advance;
    }
    for preferred in [
        "day_laborer",
        "fishing",
        "grain_seeds",
        "reed_bank",
        "p5_wood_4",
        "p5_clay_3",
        "forest",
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
        apply(game, next(game));
    }
    panic!(
        "Waltzer interaction missed boundary: round {}, phase {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.pending.as_ref().map(|p| p.stage)
    );
}

fn fixture(hand: &[CardId], family: usize, rooms: usize) -> Game {
    let mut game = Game::new(105_010, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| {
        if player == 0 { hand.to_vec() } else { vec![] }
    }))
    .unwrap();
    game.state.players[0].workers.resize(family, None);
    for _ in 2..rooms {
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
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 100),
            (Good::Wood, 20),
            (Good::Clay, 20),
            (Good::Reed, 20),
            (Good::Stone, 20),
        ]);
    }
    set_current_round_space_for_test(&mut game, "major_or_minor");
    game
}

fn place(game: &mut Game, worker: usize, space: &str) {
    let command = Command::Place {
        player: 0,
        worker,
        space: space.into(),
    };
    drive(game, |game| {
        settled(game) && game.legal_actions().contains(&command)
    });
    apply(game, command);
}

fn play(game: &mut Game, worker: usize, space: &str, card: CardId) {
    place(game, worker, space);
    let command = Command::ChooseCard {
        player: 0,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
    drive(game, settled);
    assert!(
        game.state.trace.iter().any(|event| {
            event.stage == Stage::CardBody
                && event
                    .card
                    .as_ref()
                    .and_then(|operation| operation.result.as_ref())
                    .is_some_and(|result| result.card == card)
        }),
        "card must resolve through an actual CardBody"
    );
}

fn handoff(game: &mut Game) {
    drive(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::Handoff)
    });
}

#[test]
fn o_waltzer_interaction_shared_lasso_source_keeps_pair_and_prevents_third_placement() {
    let mut game = fixture(&[CardId::Waltzer, CardId::Lasso], 3, 3);
    play(&mut game, 0, "occupation", CardId::Waltzer);
    play(&mut game, 1, "starting_player", CardId::Lasso);
    drive(&mut game, |game| ready(game, 2));
    let checkpoint = game.state.clone();
    let trace_start = game.state.trace.len();
    place(&mut game, 0, "forest");
    handoff(&mut game);
    assert_eq!(
        game.person_pair_source(
            0,
            cards::PersonPlacementDestination::ActionSpace("forest"),
            cards::PersonPlacementDestination::ActionSpace("clay_pit")
        )
        .unwrap()
        .card(),
        CardId::Waltzer
    );
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "clay_pit".into(),
    };
    let receipt = game.apply("waltzer-lasso-second", second.clone()).unwrap();
    assert_eq!(game.apply("waltzer-lasso-second", second).unwrap(), receipt);
    let source = match game.state.pending.as_ref().unwrap().completion {
        PendingCompletion::PersonPairSecond { source, .. } => source,
        _ => panic!("second placement must retain its selected source"),
    };
    assert_eq!(source.card(), CardId::Waltzer);
    assert_eq!(
        Some(source.activation_event_id()),
        game.state
            .card_table
            .activation(CardId::Waltzer)
            .map(|a| a.event_id)
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    handoff(&mut game);
    assert_eq!(game.state.players[0].workers[2], None);
    assert_eq!(game.legal_actions(), vec![Command::Advance]);
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(
        game == restored,
        "saved second placement changed its continuation"
    );
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(
        game.state.trace[trace_start..]
            .iter()
            .filter(|event| { event.actor == 0 && event.stage == Stage::ActionUseEnd })
            .count(),
        2
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == checkpoint,
        "pair Undo must restore all three available family members"
    );
}

#[test]
fn o_waltzer_interaction_lasso_can_supply_a_nonadjacent_pair_when_both_cards_are_owned() {
    let mut game = fixture(&[CardId::Waltzer, CardId::Lasso], 2, 2);
    play(&mut game, 0, "occupation", CardId::Waltzer);
    play(&mut game, 1, "starting_player", CardId::Lasso);
    drive(&mut game, |game| ready(game, 4));
    place(&mut game, 0, "sheep");
    handoff(&mut game);
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "grain_seeds".into(),
    };
    assert!(game.legal_actions().contains(&second));
    apply(&mut game, second);
    assert!(matches!(game.state.pending.as_ref().unwrap().completion,
        PendingCompletion::PersonPairSecond { source, .. } if source.card() == CardId::Lasso));
    drive(&mut game, settled);
    assert_eq!(
        game.state.players[0].workers,
        vec![Some("sheep".into()), Some("grain_seeds".into())]
    );
    assert_eq!(game.state.current_player, Some(1));
}

#[test]
fn o_waltzer_interaction_actual_guest_and_room_resident_can_place_either_person_in_pair() {
    for guest_card in [CardId::Guest, CardId::GuestWorker] {
        for guest_first in [false, true] {
            let rooms = if guest_card == CardId::GuestWorker {
                3
            } else {
                2
            };
            let mut game = fixture(&[CardId::Waltzer, guest_card], 2, rooms);
            play(&mut game, 0, "occupation", CardId::Waltzer);
            play(&mut game, 1, "starting_player", guest_card);
            drive(&mut game, |game| ready(game, 2));
            let guest_identity = game
                .worker_identity(0, WorkerRef::Guest { index: 0 })
                .unwrap();
            assert!(
                game.person_availability(0, WorkerRef::Guest { index: 0 })
                    .unwrap()
                    .is_available()
            );
            let first = if guest_first {
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    space: "forest".into(),
                }
            } else {
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "forest".into(),
                }
            };
            assert!(game.legal_actions().contains(&first));
            let checkpoint = game.state.clone();
            apply(&mut game, first);
            handoff(&mut game);
            let second = if guest_first {
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "clay_pit".into(),
                }
            } else {
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    space: "clay_pit".into(),
                }
            };
            assert!(
                game.legal_actions().contains(&second),
                "printed People includes {guest_card:?} as the {} person",
                if guest_first { "first" } else { "second" }
            );
            let receipt = game
                .apply("waltzer-real-guest-second", second.clone())
                .unwrap();
            assert_eq!(
                game.apply("waltzer-real-guest-second", second).unwrap(),
                receipt
            );
            let mut restored: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            drive(&mut game, settled);
            drive(&mut restored, settled);
            assert!(
                game == restored,
                "guest pair must resume with the same person"
            );
            assert_eq!(game.state.current_player, Some(1));
            assert_eq!(
                game.state.players[0].guest_workers[0].space.as_deref(),
                Some(if guest_first { "forest" } else { "clay_pit" })
            );
            assert_eq!(
                game.worker_identity(0, WorkerRef::Guest { index: 0 })
                    .unwrap(),
                guest_identity
            );
            apply(&mut game, Command::Undo { player: 0 });
            assert!(
                game.state == checkpoint,
                "guest pair Undo must restore both persons"
            );
        }
    }
}

#[test]
fn o_waltzer_interaction_lasso_can_pair_an_animal_action_with_family_singers() {
    let mut game = fixture(
        &[
            CardId::FamilySingers,
            CardId::Lasso,
            CardId::Spices,
            CardId::MadonnaStatue,
        ],
        3,
        3,
    );
    play(&mut game, 0, "occupation", CardId::FamilySingers);
    play(&mut game, 1, "starting_player", CardId::Lasso);
    play(&mut game, 2, "major_or_minor", CardId::Spices);
    drive(&mut game, |game| ready(game, 4));
    let checkpoint = game.state.clone();
    let trace_start = game.state.trace.len();
    let mut singer_first = game.clone();
    place(&mut game, 0, "sheep");
    handoff(&mut game);
    let sing = Command::PlacePersonOnCard {
        player: 0,
        worker: WorkerRef::Family { index: 1 },
        card: CardId::FamilySingers,
    };
    assert!(
        game.legal_actions().contains(&sing),
        "Lasso's other person may use Family Singers instead of an action space"
    );
    let receipt = game
        .apply("lasso-animal-then-singer", sing.clone())
        .unwrap();
    assert_eq!(
        game.apply("lasso-animal-then-singer", sing).unwrap(),
        receipt
    );
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::PlacePersonOnCard { .. }
            ) && step.event.boundary.is_none()
        })
    });
    let mut stale = game.clone();
    let returned = stale
        .state
        .card_table
        .prepare_play(
            0,
            CardId::MadonnaStatue,
            &stale.state.players[0].inventory,
            CostChoice::ReturnImprovements {
                cards: vec![CardId::Lasso, CardId::Spices],
            },
            None,
            stale.state.round,
        )
        .unwrap();
    let returned_event = stale.allocate_id().unwrap();
    stale
        .state
        .card_table
        .commit_play(returned, returned_event)
        .unwrap();
    assert!(stale.card_worker_quote(0, CardId::FamilySingers).is_ok());
    assert!(stale.state.card_table.activation(CardId::Lasso).is_none());
    let before_stale = stale.clone();
    assert!(
        stale
            .apply("lasso-returned-before-singer-body", Command::Advance)
            .is_err()
    );
    assert!(
        stale == before_stale,
        "a lost pair source must reject the singer Body atomically"
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::EndCardWorkTurn {
                    completion: PendingCompletion::PersonPairSecond { .. },
                    ..
                }
            )
        })
    });
    assert_eq!(game.state.players[0].workers[2], None);
    assert!(
        !game.legal_actions().iter().any(|command| matches!(
            command,
            Command::Place { .. }
                | Command::PlaceGuest { .. }
                | Command::PlaceReedHut { .. }
                | Command::PlacePersonOnCard { .. }
        )),
        "the second card turn must not open a third placement"
    );
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(
        game == restored,
        "saved second singer must complete the same pair"
    );
    let animal_turn = game.state.trace[trace_start..]
        .iter()
        .find(|event| event.actor == 0 && event.stage == Stage::WorkerPlaceBody)
        .and_then(|event| event.operation.as_ref())
        .and_then(|operation| operation.parent_event_id)
        .unwrap();
    let singer_turn = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.round == 4
                && matches!(
                    event.result,
                    Some(LifecycleResult::CardWorkerPlacement {
                        person: WorkerIdentity::Family { index: 1 },
                        ..
                    })
                )
        })
        .and_then(|event| event.operation.parent_event_id)
        .unwrap();
    assert_ne!(
        animal_turn, singer_turn,
        "the animal and singer require separate work turns"
    );
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.state.players[0].workers[1], None);
    assert!(
        game.person_on_card(0, WorkerRef::Family { index: 1 })
            .is_some()
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == checkpoint,
        "animal then singer Undo must restore the pair"
    );

    apply(
        &mut singer_first,
        Command::PlacePersonOnCard {
            player: 0,
            worker: WorkerRef::Family { index: 0 },
            card: CardId::FamilySingers,
        },
    );
    let animal = Command::Place {
        player: 0,
        worker: 1,
        space: "sheep".into(),
    };
    drive(&mut singer_first, |game| {
        game.legal_actions().contains(&animal)
            || (settled(game) && game.state.current_player != Some(0))
    });
    assert!(
        singer_first.legal_actions().contains(&animal),
        "a singer's completed turn may be Lasso's first person"
    );
    apply(&mut singer_first, animal);
    drive(&mut singer_first, settled);
    assert_eq!(singer_first.state.current_player, Some(1));
    assert!(
        singer_first
            .person_on_card(0, WorkerRef::Family { index: 0 })
            .is_some()
    );
    apply(&mut singer_first, Command::Undo { player: 0 });
    assert!(
        singer_first.state == checkpoint,
        "singer then animal Undo must restore the pair"
    );
}

#[test]
fn o_waltzer_interaction_reed_hut_second_person_waits_for_the_owners_last_family() {
    let mut game = fixture(&[CardId::Waltzer, CardId::ReedHut], 2, 2);
    play(&mut game, 0, "occupation", CardId::Waltzer);
    play(&mut game, 1, "starting_player", CardId::ReedHut);
    drive(&mut game, |game| ready(game, 2));
    assert_eq!(
        game.person_availability(0, WorkerRef::ReedHut).unwrap(),
        worker_availability::WorkerAvailability::WaitingForEarlierPeople
    );
    place(&mut game, 0, "day_laborer");
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 2));
    let checkpoint = game.state.clone();
    let resident = game.worker_identity(0, WorkerRef::ReedHut).unwrap();
    place(&mut game, 1, "forest");
    handoff(&mut game);
    assert!(
        game.person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
    let second = Command::PlaceReedHut {
        player: 0,
        space: "clay_pit".into(),
    };
    assert!(
        game.legal_actions().contains(&second),
        "the resident qualifies after the owner's last family placement"
    );
    let receipt = game
        .apply("waltzer-qualified-resident", second.clone())
        .unwrap();
    assert_eq!(
        game.apply("waltzer-qualified-resident", second).unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(
        game == restored,
        "resident pair continuation must retain its source"
    );
    assert_eq!(
        game.worker_identity(0, WorkerRef::ReedHut).unwrap(),
        resident
    );
    assert_eq!(
        game.state.players[0]
            .reed_hut_resident
            .as_ref()
            .unwrap()
            .space
            .as_deref(),
        Some("clay_pit")
    );
    assert_eq!(game.state.current_player, Some(1));
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == checkpoint,
        "resident pair Undo must restore the last family and resident"
    );
}

#[test]
fn o_waltzer_interaction_coffee_taster_same_owner_keeps_second_guest_outside_the_next_early_turn() {
    let mut game = fixture(
        &[
            CardId::Waltzer,
            CardId::Taster,
            CardId::CoffeeHouse,
            CardId::GuestWorker,
        ],
        4,
        5,
    );
    play(&mut game, 0, "occupation", CardId::Waltzer);
    play(
        &mut game,
        1,
        "p5_occupation_or_family_growth",
        CardId::Taster,
    );
    play(&mut game, 2, "starting_player", CardId::CoffeeHouse);
    play(&mut game, 3, "major_or_minor", CardId::GuestWorker);
    let accept_taster = |game: &mut Game, round| {
        drive(game, |game| {
            game.state.round == round
                && game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Taster)
                })
        });
        let timing = game.timing_observation().unwrap();
        let key = timing
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Taster)
            .unwrap()
            .key;
        apply(game, Command::ChooseEffect { player: 0, key });
        drive(game, |game| ready(game, round));
    };
    drive(&mut game, |game| ready(game, 2));
    place(&mut game, 0, "coffee_house");
    drive(&mut game, settled);
    let new_starter = Command::Place {
        player: 1,
        worker: 0,
        space: "starting_player".into(),
    };
    assert!(game.legal_actions().contains(&new_starter));
    apply(&mut game, new_starter);
    drive(&mut game, settled);
    accept_taster(&mut game, 3);
    assert_eq!(game.state.round_context.early_work_turns.len(), 2);
    let checkpoint = game.state.clone();
    let wrong_first = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "forest".into(),
    };
    assert!(
        !game.legal_actions().contains(&wrong_first),
        "Coffee's first person remains the actual visitor"
    );
    let before_invalid = game.clone();
    assert!(
        game.apply("coffee-wrong-first-resident", wrong_first)
            .is_err()
    );
    assert!(
        game == before_invalid,
        "rejecting a different Coffee person must be atomic"
    );
    place(&mut game, 0, "forest");
    handoff(&mut game);
    let second = Command::PlaceGuest {
        player: 0,
        guest: 0,
        space: "clay_pit".into(),
    };
    assert!(game.legal_actions().contains(&second));
    let receipt = game
        .apply("coffee-waltzer-before-own-taster", second.clone())
        .unwrap();
    assert_eq!(
        game.apply("coffee-waltzer-before-own-taster", second)
            .unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(
        game == restored,
        "saved Coffee pair must preserve the separate Taster turn"
    );
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("clay_pit")
    );
    assert_eq!(game.state.round_context.early_work_turns.len(), 1);
    assert_eq!(game.early_work_turn_player(), Some(0));
    assert!(
        !game
            .legal_actions()
            .contains(&Command::DeclineCoffeePriority { player: 0 })
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == checkpoint,
        "Coffee pair Undo must restore both queued early turns"
    );
}

#[cfg(test)]
#[path = "o_waltzer_green_layout_tests.rs"]
mod green_layout;
