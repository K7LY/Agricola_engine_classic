use super::*;
use crate::worker_availability::{WorkerAvailability, WorkerIdentity};

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("singers-interaction-{}", game.ledger.len()),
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
    panic!("Family Singers interaction did not reach its boundary");
}

fn fixture(owner: &[CardId], opponent: &[CardId]) -> Game {
    let mut game = Game::new(105_009, 0).unwrap();
    game.state.card_table = CardTable::new(std::array::from_fn(|player| match player {
        0 => owner.to_vec(),
        1 => opponent.to_vec(),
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
    set_current_round_space_for_test(&mut game, "major_or_minor");
    game
}

fn place(game: &mut Game, player: usize, space: &str) {
    drive(game, |game| {
        settled(game)
            && game.legal_actions().iter().any(|command| {
                matches!(command, Command::Place { player: actor, space: actual, .. }
                    if *actor == player && actual == space)
            })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::Place { player: actor, space: actual, .. }
                if *actor == player && actual == space)
        })
        .unwrap();
    apply(game, command);
}

fn play(game: &mut Game, player: usize, space: &str, card: CardId) {
    place(game, player, space);
    let choose = Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    };
    drive(game, |game| game.legal_actions().contains(&choose));
    apply(game, choose);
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

fn sing(player: usize, worker: usize) -> Command {
    Command::PlacePersonOnCard {
        player,
        worker: WorkerRef::Family { index: worker },
        card: CardId::FamilySingers,
    }
}

fn points(game: &Game) -> i64 {
    earned_points::earned_card_points(&game.state.trace, &game.state.lifecycle_trace, 0)
}

#[test]
fn o_family_singers_interaction_coffee_person_sings_before_paid_taster_and_normal_start() {
    let mut game = fixture(
        &[CardId::FamilySingers, CardId::CoffeeHouse],
        &[CardId::Taster],
    );
    play(&mut game, 0, "occupation", CardId::FamilySingers);
    play(
        &mut game,
        1,
        "p5_occupation_or_family_growth",
        CardId::Taster,
    );
    play(&mut game, 0, "starting_player", CardId::CoffeeHouse);
    drive(&mut game, |game| ready(game, 2, 0));
    place(&mut game, 0, "coffee_house");
    drive(&mut game, settled);
    drive(&mut game, |game| {
        game.state.round == 3
            && game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Taster)
            })
    });
    let timing = game.timing_observation().unwrap();
    let taster = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Taster)
        .unwrap();
    let pay = Command::ChooseEffect {
        player: timing.player,
        key: taster.key,
    };
    apply(&mut game, pay);
    drive(&mut game, |game| ready(game, 3, 0));
    assert_eq!(game.early_work_turn_player(), Some(0));
    assert_eq!(game.state.round_starting_player, 0);
    assert!(game.legal_actions().contains(&sing(0, 0)));
    assert!(!game.legal_actions().contains(&sing(0, 1)));
    let before_wrong = game.clone();
    assert!(
        game.apply("singers-wrong-coffee-person", sing(0, 1))
            .is_err()
    );
    assert!(game == before_wrong, "wrong Coffee person changed state");
    let before = game.state.clone();
    let command = sing(0, 0);
    let receipt = game
        .apply("singers-coffee-person", command.clone())
        .unwrap();
    assert_eq!(
        game.apply("singers-coffee-person", command.clone())
            .unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(game == restored, "Coffee card placement save/load diverged");
    assert_eq!(points(&game), 1);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(game.early_work_turn_player(), Some(1));
    assert!(matches!(
        game.worker_availability(0, 0).unwrap(),
        WorkerAvailability::PlacedOnCard { .. }
    ));
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before, "Undo lost the exact Coffee priority");
    apply(&mut game, command);
    drive(&mut game, settled);
    place(&mut game, 1, "day_laborer");
    drive(&mut game, settled);
    assert_eq!(game.state.current_player, Some(0));
    assert_eq!(game.early_work_turn_player(), None);
    assert!(game.legal_actions().contains(&sing(0, 1)));
    assert_eq!(points(&game), 1);
}

#[test]
fn o_family_singers_interaction_neutrality_waits_for_real_reed_hut_and_keg_decision() {
    let mut prepared = fixture(
        &[
            CardId::FamilySingers,
            CardId::Woodcutter,
            CardId::Neutrality,
        ],
        &[CardId::ReedHut, CardId::Keg],
    );
    play(&mut prepared, 0, "occupation", CardId::FamilySingers);
    play(&mut prepared, 1, "starting_player", CardId::ReedHut);
    play(
        &mut prepared,
        0,
        "p5_occupation_or_family_growth",
        CardId::Woodcutter,
    );
    drive(&mut prepared, |game| ready(game, 2, 1));
    play(&mut prepared, 0, "starting_player", CardId::Neutrality);
    drive(&mut prepared, |game| ready(game, 3, 1));
    play(&mut prepared, 1, "major_or_minor", CardId::Keg);
    assert_eq!(
        prepared.worker_availability(0, 0).unwrap(),
        WorkerAvailability::WaitingForEarlierPeople
    );
    assert!(!prepared.legal_actions().contains(&sing(0, 0)));
    drive(&mut prepared, |game| {
        settled(game)
            && game
                .legal_actions()
                .iter()
                .any(|command| matches!(command, Command::PlaceReedHut { player: 1, .. }))
    });
    assert!(!prepared.legal_actions().contains(&sing(0, 0)));
    let resident = prepared
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::PlaceReedHut { player: 1, .. }))
        .unwrap();
    apply(&mut prepared, resident);
    drive(&mut prepared, |game| game.delayed_guest_offer().is_some());
    assert_eq!(prepared.delayed_guest_offer(), Some((1, 0)));
    assert!(!prepared.legal_actions().contains(&sing(0, 0)));
    for use_guest in [false, true] {
        let mut game = prepared.clone();
        let decision = Command::ChooseDelayedGuest {
            player: 1,
            guest: 0,
            use_guest,
        };
        apply(&mut game, decision);
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for continuation in [&mut game, &mut restored] {
            if use_guest {
                drive(continuation, |game| ready(game, 3, 1));
                assert!(!continuation.legal_actions().contains(&sing(0, 0)));
                let guest = continuation
                    .legal_actions()
                    .into_iter()
                    .find(|command| matches!(command, Command::PlaceGuest { player: 1, .. }))
                    .expect("accepted Keg guest acts before Neutrality's family");
                apply(continuation, guest);
            }
            drive(continuation, |game| ready(game, 3, 0));
            assert!(
                continuation.state.players[1]
                    .reed_hut_resident
                    .as_ref()
                    .unwrap()
                    .space
                    .is_some()
            );
            assert_eq!(
                continuation.state.players[1].guest_workers[0]
                    .space
                    .is_some(),
                use_guest
            );
            assert_eq!(points(continuation), 2);
            assert!(continuation.legal_actions().contains(&sing(0, 0)));
            apply(continuation, sing(0, 0));
            drive(continuation, settled);
            assert_eq!(continuation.state.current_player, Some(0));
            assert!(continuation.legal_actions().contains(&sing(0, 1)));
            assert_eq!(points(continuation), 3);
            apply(continuation, sing(0, 1));
            drive(continuation, settled);
            assert_eq!(points(continuation), 4);
            assert_eq!(continuation.state.phase, Phase::WorkPhaseComplete);
        }
        assert!(
            game == restored,
            "Keg decision continuation save/load diverged"
        );
    }
}

#[test]
fn o_family_singers_interaction_final_card_turn_opens_foreign_acrobat_movement() {
    let mut game = fixture(&[CardId::FamilySingers], &[CardId::Acrobat]);
    play(&mut game, 0, "occupation", CardId::FamilySingers);
    play(
        &mut game,
        1,
        "p5_occupation_or_family_growth",
        CardId::Acrobat,
    );
    place(&mut game, 1, "starting_player");
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 2, 1));
    place(&mut game, 1, "p5_build_room_or_traveling_players");
    drive(&mut game, |game| {
        game.legal_actions()
            .contains(&Command::ChooseTravelingPlayers { player: 1 })
    });
    apply(&mut game, Command::ChooseTravelingPlayers { player: 1 });
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 2, 0));
    place(&mut game, 0, "starting_player");
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 2, 0));
    assert!(
        game.state
            .players
            .iter()
            .skip(1)
            .all(|player| player.workers.iter().all(Option::is_some))
    );
    assert!(game.active_work_movement_window().is_none());
    apply(&mut game, sing(0, 1));
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for continuation in [&mut game, &mut restored] {
        drive(continuation, settled);
        let window = continuation
            .active_work_movement_window()
            .expect("the final singing turn opens end-work movement");
        assert_eq!(window.last_placement.player, 0);
        assert_eq!(window.owner_order.first(), Some(&1));
        assert_eq!(points(continuation), 1);
        assert!(
            !continuation
                .legal_actions()
                .iter()
                .any(|command| matches!(command, Command::MoveFamily { player: 0, .. }))
        );
        let movement = Command::MoveFamily {
            player: 1,
            worker: 0,
            source: CardId::Acrobat,
            space: "plow_field".into(),
        };
        assert!(continuation.legal_actions().contains(&movement));
        apply(continuation, movement);
        drive(continuation, settled);
        assert_eq!(
            continuation.state.players[1].workers[0].as_deref(),
            Some("plow_field")
        );
        assert!(matches!(
            continuation.worker_availability(0, 1).unwrap(),
            WorkerAvailability::PlacedOnCard { .. }
        ));
        assert_eq!(continuation.state.phase, Phase::WorkPhaseComplete);
        assert_eq!(points(continuation), 1);
    }
    assert!(
        game == restored,
        "final singing turn movement save/load diverged"
    );
}

#[test]
fn o_family_singers_interaction_final_singing_turn_resolves_its_real_optional_keg_guest() {
    let mut prepared = fixture(&[CardId::FamilySingers, CardId::Keg], &[]);
    play(&mut prepared, 0, "occupation", CardId::FamilySingers);
    place(&mut prepared, 1, "starting_player");
    drive(&mut prepared, settled);
    drive(&mut prepared, |game| ready(game, 2, 1));
    play(&mut prepared, 0, "major_or_minor", CardId::Keg);
    drive(&mut prepared, |game| ready(game, 2, 0));
    assert!(
        prepared
            .state
            .players
            .iter()
            .skip(1)
            .all(|player| player.workers.iter().all(Option::is_some))
    );
    assert!(prepared.legal_actions().contains(&sing(0, 1)));
    apply(&mut prepared, sing(0, 1));
    drive(&mut prepared, |game| {
        game.delayed_guest_offer().is_some() || game.state.phase == Phase::WorkPhaseComplete
    });
    assert_eq!(prepared.delayed_guest_offer(), Some((0, 0)));
    assert_eq!(prepared.state.phase, Phase::Work);
    assert_eq!(points(&prepared), 1);
    for use_guest in [false, true] {
        let mut game = prepared.clone();
        let decision = Command::ChooseDelayedGuest {
            player: 0,
            guest: 0,
            use_guest,
        };
        let receipt = game
            .apply("singers-final-keg-decision", decision.clone())
            .unwrap();
        assert_eq!(
            game.apply("singers-final-keg-decision", decision).unwrap(),
            receipt
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        for continuation in [&mut game, &mut restored] {
            if use_guest {
                drive(continuation, |game| ready(game, 2, 0));
                assert_eq!(continuation.state.phase, Phase::Work);
                let guest = sing_person(0, WorkerRef::Guest { index: 0 });
                assert!(continuation.legal_actions().contains(&guest));
                apply(continuation, guest);
            }
            drive(continuation, settled);
            assert_eq!(continuation.state.phase, Phase::WorkPhaseComplete);
            assert!(
                !continuation
                    .guest_availability(0, 0)
                    .unwrap()
                    .is_available()
            );
            assert_eq!(points(continuation), if use_guest { 2 } else { 1 });
            assert!(matches!(
                continuation.worker_availability(0, 1).unwrap(),
                WorkerAvailability::PlacedOnCard { .. }
            ));
        }
        assert!(
            game == restored,
            "final singing Keg decision save/load diverged"
        );
    }
}

fn sing_person(player: usize, worker: WorkerRef) -> Command {
    Command::PlacePersonOnCard {
        player,
        worker,
        card: CardId::FamilySingers,
    }
}

#[test]
fn o_family_singers_interaction_actual_guest_sings_once_with_public_identity_and_undo() {
    let mut game = fixture(&[CardId::FamilySingers, CardId::Guest], &[]);
    play(&mut game, 0, "occupation", CardId::FamilySingers);
    drive(&mut game, |game| ready(game, 3, 0));
    play(&mut game, 0, "starting_player", CardId::Guest);
    drive(&mut game, |game| ready(game, 4, 0));
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    let command = sing_person(0, WorkerRef::Guest { index: 0 });
    assert!(game.legal_actions().contains(&command));
    let before = game.state.clone();
    let trace_len = game.state.trace.len();
    let receipt = game.apply("singers-real-guest", command.clone()).unwrap();
    assert_eq!(
        game.apply("singers-real-guest", command.clone()).unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(game == restored, "guest singing save/load diverged");
    assert_eq!(points(&game), 1);
    assert_eq!(game.state.trace.len(), trace_len);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert!(game.state.players[0].workers.iter().all(Option::is_none));
    assert!(!game.guest_availability(0, 0).unwrap().is_available());
    assert!(!game.legal_actions().contains(&command));
    assert!(game.state.players[0].guest_workers[0].space.is_none());
    assert!(
        game.observe(1)
            .unwrap()
            .lifecycle_trace
            .iter()
            .any(|event| {
                matches!(event.result, Some(LifecycleResult::CardWorkerPlacement {
            source,
            person: WorkerIdentity::Guest { index: 0, round: 4 },
            bonus_points: 1,
        }) if source.user() == 0 && source.card() == CardId::FamilySingers)
            })
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo lost the unplaced ordinary guest"
    );
    apply(&mut game, command);
    drive(&mut game, settled);
    drive(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(game.feeding_observation().unwrap().required, 4);
    assert_eq!(game.calculate_outcome().scores[0].family, 6);
    drive(&mut game, |game| ready(game, 5, 0));
    assert!(game.state.players[0].guest_workers.is_empty());
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(points(&game), 1);
}

#[test]
fn o_family_singers_interaction_actual_reed_hut_person_waits_then_sings_and_refreshes() {
    let mut game = fixture(&[CardId::FamilySingers, CardId::ReedHut], &[]);
    play(&mut game, 0, "occupation", CardId::FamilySingers);
    play(&mut game, 0, "starting_player", CardId::ReedHut);
    drive(&mut game, |game| ready(game, 2, 0));
    let activation = game.state.players[0]
        .reed_hut_resident
        .as_ref()
        .unwrap()
        .activation_event_id;
    let command = sing_person(0, WorkerRef::ReedHut);
    assert_eq!(
        game.person_availability(0, WorkerRef::ReedHut).unwrap(),
        WorkerAvailability::WaitingForEarlierPeople
    );
    assert!(!game.legal_actions().contains(&command));
    let before_bad = game.clone();
    assert!(
        game.apply("singers-reed-hut-too-early", command.clone())
            .is_err()
    );
    assert!(game == before_bad, "early Reed Hut placement changed state");
    drive(&mut game, |game| {
        settled(game) && game.legal_actions().contains(&command)
    });
    assert!(game.state.players[0].workers.iter().all(Option::is_some));
    let before = game.state.clone();
    apply(&mut game, command.clone());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    drive(&mut game, settled);
    drive(&mut restored, settled);
    assert!(game == restored, "Reed Hut singing save/load diverged");
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert!(
        game.state.players[0]
            .reed_hut_resident
            .as_ref()
            .unwrap()
            .space
            .is_none()
    );
    assert!(
        !game
            .person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
    assert_eq!(points(&game), 1);
    assert!(
        game.observe(1)
            .unwrap()
            .lifecycle_trace
            .iter()
            .any(|event| {
                matches!(
                    event.result,
                    Some(LifecycleResult::CardWorkerPlacement {
                        person: WorkerIdentity::ReedHut { activation_event_id },
                        bonus_points: 1,
                        ..
                    }) if activation_event_id == activation
                )
            })
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "Undo lost the qualified Reed Hut person"
    );
    apply(&mut game, command);
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 3, 0));
    assert_eq!(
        game.person_availability(0, WorkerRef::ReedHut).unwrap(),
        WorkerAvailability::WaitingForEarlierPeople
    );
    assert_eq!(points(&game), 1);
}

fn adopt(game: &mut Game, worker: usize) {
    drive(game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseEffectOption {
                player: 0,
                option: EffectOption::AdoptNewborns { workers },
                ..
            } if workers == &[worker])
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseEffectOption {
                player: 0,
                option: EffectOption::AdoptNewborns { workers },
                ..
            } if workers == &[worker])
        })
        .unwrap();
    apply(game, command);
    drive(game, settled);
}

#[test]
fn o_family_singers_interaction_worked_reed_hut_admission_cannot_gain_a_second_turn() {
    let mut game = fixture(
        &[
            CardId::FamilySingers,
            CardId::ReedHut,
            CardId::AdoptiveParents,
            CardId::VillageBeauty,
        ],
        &[],
    );
    play(&mut game, 0, "occupation", CardId::FamilySingers);
    play(&mut game, 0, "starting_player", CardId::ReedHut);
    drive(&mut game, |game| ready(game, 2, 0));
    play(&mut game, 0, "occupation", CardId::AdoptiveParents);
    play(
        &mut game,
        0,
        "p5_occupation_or_family_growth",
        CardId::VillageBeauty,
    );
    drive(&mut game, |game| ready(game, 3, 0));
    place(&mut game, 0, "build_rooms_or_stables");
    drive(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(command, Command::ChooseFarm {
                plan: farm::FarmPlan::Build { rooms, stables },
                ..
            } if rooms.len() == 2 && stables.is_empty())
        })
    });
    let build = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseFarm {
                plan: farm::FarmPlan::Build { rooms, stables },
                ..
            } if rooms.len() == 2 && stables.is_empty())
        })
        .unwrap();
    apply(&mut game, build);
    drive(&mut game, settled);
    drive(&mut game, |game| ready(game, 5, 0));
    let resident = sing_person(0, WorkerRef::ReedHut);
    drive(&mut game, |game| {
        settled(game) && game.legal_actions().contains(&resident)
    });
    let activation = game.state.players[0]
        .reed_hut_resident
        .as_ref()
        .unwrap()
        .activation_event_id;
    apply(&mut game, resident);
    drive(&mut game, settled);
    assert_eq!(points(&game), 1);
    let (player, _, key) = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::VillageBeauty)
        .expect("a free room allows real workerless growth after singing");
    apply(&mut game, Command::ChooseEffect { player, key });
    adopt(&mut game, 2);
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    let growth = Command::Place {
        player: 0,
        worker: 2,
        space: "p5_occupation_or_family_growth".into(),
    };
    drive(&mut game, |game| game.legal_actions().contains(&growth));
    let before_growth = game.state.clone();
    apply(&mut game, growth);
    let choose_growth = Command::ChooseFamilyGrowth { player: 0 };
    drive(&mut game, |game| {
        game.legal_actions().contains(&choose_growth)
    });
    apply(&mut game, choose_growth);
    let admit = Command::ChooseFamilyGrowthDestination {
        player: 0,
        destination: FamilyGrowthDestination::ReedHutResident,
    };
    drive(&mut game, |game| game.legal_actions().contains(&admit));
    let receipt = game
        .apply("singers-worked-admission", admit.clone())
        .unwrap();
    assert_eq!(
        game.apply("singers-worked-admission", admit).unwrap(),
        receipt
    );
    let mut resumed: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    adopt(&mut game, 3);
    adopt(&mut resumed, 3);
    assert!(
        game == resumed,
        "admitted person continuation diverged after save/load"
    );
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert!(game.state.players[0].reed_hut_resident.is_none());
    assert!(!game.state.players[0].newborns.contains(&3));
    assert!(
        matches!(
            game.worker_availability(0, 3).unwrap(),
            WorkerAvailability::PlacedOnCard { .. }
        ),
        "adopting a resident who already sang cannot create an unused family turn"
    );
    assert!(game.state.players[0].workers[3].is_none());
    assert!(!game.legal_actions().contains(&sing(0, 3)));
    assert_eq!(points(&game), 1);
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        matches!(event.result, Some(LifecycleResult::CardWorkerPlacement {
            person: WorkerIdentity::ReedHut { activation_event_id },
            ..
        }) if activation_event_id == activation)
    }));
    let restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(
        game == restored,
        "admitted on-card person save/load diverged"
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before_growth,
        "Undo lost the worked resident before admission"
    );
    assert!(matches!(
        game.person_availability(0, WorkerRef::ReedHut).unwrap(),
        WorkerAvailability::PlacedOnCard { .. }
    ));
    assert_eq!(points(&game), 1);
}
