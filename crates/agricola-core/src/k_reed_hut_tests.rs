//! Classic Reed Hut's separate person and admission boundaries.
use super::*;
use crate::card_table::CardTable;
use crate::cards::{CardCost, CardKind, Prerequisite};

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("reed-hut-{}", game.ledger.len()), command)
        .unwrap();
}
fn card_choice(game: &mut Game, id: CardId) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && game.state.lifecycle.is_empty()
        {
            break;
        }
        apply(game, Command::Advance);
    }
    let command = game
        .card_choices_for_card_at(0, "starting_player", id)
        .into_iter()
        .next()
        .unwrap();
    apply(game, command);
    crate::e_crop_tests::drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn k_reed_hut_classic_definition_has_resource_cost_and_one_point() {
    let id = CardId::try_from(101138).unwrap();
    let d = cards::card(id).expect("classic Reed Hut must execute");
    assert_eq!(d.kind, CardKind::MinorImprovement);
    assert_eq!(
        d.cost,
        CardCost::Resources {
            goods: goods(&[(Good::Reed, 4), (Good::Wood, 1)])
        }
    );
    assert_eq!(d.prerequisite, Prerequisite::None);
    assert_eq!(d.printed_points, 1);
}
#[test]
fn k_reed_hut_play_creates_a_separate_person_without_family_growth() {
    let id = CardId::try_from(101138).unwrap();
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![id];
    game.state.card_table = CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Reed, 4), (Good::Wood, 1), (Good::Food, 2)]);
    card_choice(&mut game, id);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert!(game.state.players[0].newborns.is_empty());
    assert_eq!(game.state.players[0].people().len(), 3);
    assert_eq!(
        serde_json::to_value(game.state.players[0].people()[2]).unwrap()["kind"],
        "reed_hut"
    );
    assert!(!game.state.trace.iter().any(|entry| entry.family.is_some()));
}
#[test]
fn k_reed_hut_resident_reserves_the_last_physical_disc() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.players[0].workers.resize(4, None);
    game.state.players[0].reed_hut_resident = Some(ReedHutResident {
        activation_event_id: 8,
        space: None,
    });
    assert!(
        !game.can_grant_family_growth(0, cards::FamilyGrowthRoomRule::WithoutRoom, 1, None),
        "a card growth without an actual family actor cannot manufacture a sixth disc"
    );
}
#[test]
fn k_reed_hut_waits_for_family_and_current_guests_and_is_fed_as_a_person() {
    let id = CardId::ReedHut;
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![id];
    game.state.card_table = CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Reed, 4), (Good::Wood, 1), (Good::Food, 2)]);
    card_choice(&mut game, id);
    assert_eq!(
        game.person_availability(0, WorkerRef::ReedHut).unwrap(),
        worker_availability::WorkerAvailability::WaitingForEarlierPeople
    );
    game.state.players[0].workers[1] = Some("day_laborer".into());
    assert!(
        game.person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
    game.state.players[0].guest_workers.push(GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: crate::worker_availability::GuestPlacementTiming::Ordinary,
        round: 1,
        space: None,
    });
    assert_eq!(
        game.person_availability(0, WorkerRef::ReedHut).unwrap(),
        worker_availability::WorkerAvailability::WaitingForEarlierPeople
    );
    game.state.players[0].guest_workers[0].space = Some("fishing".into());
    assert!(
        game.person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
}
fn hut_fixture() -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![
        CardId::ReedHut,
        CardId::AdoptiveParents,
        CardId::Cook,
        CardId::MadonnaStatue,
        CardId::FishingRod,
        CardId::HolidayHouse,
        CardId::Lover,
        CardId::WetNurse,
        CardId::Lasso,
        CardId::Taster,
    ];
    game.state.card_table = CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[(Good::Reed, 4), (Good::Wood, 1), (Good::Food, 6)]);
    card_choice(&mut game, CardId::ReedHut);
    game.state.players[0].workers.fill(None);
    game.state.current_player = Some(0);
    game.undo = None;
    crate::set_current_round_space_for_test(&mut game, "family_growth_without_room");
    game
}
fn growth_choice(game: &mut Game, person: WorkerRef) {
    let command = match person {
        WorkerRef::Family { index } => Command::Place {
            player: 0,
            worker: index,
            space: "family_growth_without_room".into(),
        },
        WorkerRef::Guest { index } => Command::PlaceGuest {
            player: 0,
            guest: index,
            space: "family_growth_without_room".into(),
        },
        WorkerRef::ReedHut => Command::PlaceReedHut {
            player: 0,
            space: "family_growth_without_room".into(),
        },
    };
    apply(game, command);
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
            && game.state.lifecycle.is_empty()
        {
            return;
        }
        apply(game, Command::Advance);
    }
    panic!("growth choice missing");
}
#[test]
fn k_reed_hut_family_can_choose_supply_or_admission_without_consuming_early() {
    for destination in [
        FamilyGrowthDestination::Supply,
        FamilyGrowthDestination::ReedHutResident,
    ] {
        let mut game = hut_fixture();
        growth_choice(&mut game, WorkerRef::Family { index: 0 });
        assert_eq!(
            game.pending_growth_destinations(game.state.pending.as_ref().unwrap())
                .len(),
            2
        );
        let before = game.state.players[0].clone();
        apply(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination,
            },
        );
        assert_eq!(game.state.players[0], before);
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert!(game.state.players[0].newborns.contains(&2));
        assert_eq!(
            game.state.players[0].reed_hut_resident.is_none(),
            destination == FamilyGrowthDestination::ReedHutResident
        );
        let fact = game
            .state
            .trace
            .iter()
            .find(|entry| entry.stage == Stage::FamilyGrowBody)
            .unwrap()
            .family
            .as_ref()
            .unwrap();
        assert_eq!(
            fact.reed_hut_admission.is_some(),
            destination == FamilyGrowthDestination::ReedHutResident
        );
    }
}
#[test]
fn k_reed_hut_only_an_actual_family_member_can_admit_the_fifth_disc() {
    let mut game = hut_fixture();
    game.state.players[0].workers.resize(4, None);
    assert!(game.can_grow_family_with_person(
        0,
        "family_growth_without_room",
        WorkerRef::Family { index: 0 }
    ));
    assert!(!game.can_grow_family_with_person(
        0,
        "family_growth_without_room",
        WorkerRef::Guest { index: 0 }
    ));
    assert!(!game.can_grow_family_with_person(0, "family_growth_without_room", WorkerRef::ReedHut));
    growth_choice(&mut game, WorkerRef::Family { index: 0 });
    assert_eq!(
        game.pending_growth_destinations(game.state.pending.as_ref().unwrap()),
        vec![FamilyGrowthDestination::ReedHutResident]
    );
    crate::e_crop_tests::drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert!(game.state.players[0].reed_hut_resident.is_none());
}
#[test]
fn k_reed_hut_fifth_family_disc_prevents_creation_and_cook_counts_resident_as_person() {
    let mut game = hut_fixture();
    let mut feeding = game.clone();
    feeding
        .state
        .lifecycle
        .push_back(rounds::LifecycleStep::new(
            Phase::Harvest,
            1,
            &OperationRef {
                event_id: 1,
                parent_event_id: None,
                target: "feeding".into(),
            },
            None,
            Some(0),
            rounds::LifecycleEffect::AwaitFeed { player: 0 },
        ));
    assert_eq!(feeding.observe(0).unwrap().feeding.unwrap().required, 6);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Cook,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, id).unwrap();
    feeding.state.card_table = game.state.card_table.clone();
    assert_eq!(feeding.observe(0).unwrap().feeding.unwrap().required, 5);
    let outcome = game.calculate_outcome();
    assert_eq!(outcome.scores[0].family, 6);
    assert_eq!(outcome.scores[0].cards, 1);
    let mut full = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::ReedHut];
    full.state.card_table = CardTable::new(hands).unwrap();
    full.state.players[0].workers.resize(5, None);
    full.state.players[0].inventory = goods(&[(Good::Reed, 4), (Good::Wood, 1)]);
    card_choice(&mut full, CardId::ReedHut);
    assert!(full.state.players[0].reed_hut_resident.is_none());
}
#[test]
fn k_reed_hut_adoption_does_not_reuse_a_resident_that_already_worked() {
    for worked in [false, true] {
        let mut game = hut_fixture();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::AdoptiveParents,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, id).unwrap();
        if worked {
            game.state.players[0]
                .reed_hut_resident
                .as_mut()
                .unwrap()
                .space = Some("fishing".into());
        }
        growth_choice(&mut game, WorkerRef::Family { index: 0 });
        apply(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination: FamilyGrowthDestination::ReedHutResident,
            },
        );
        for _ in 0..200 {
            if game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::AdoptiveParents)
            }) {
                break;
            }
            apply(&mut game, Command::Advance);
        }
        let command = game
            .legal_actions()
            .into_iter()
            .find(|command| {
                matches!(
                    command,
                    Command::ChooseEffectOption {
                        option: EffectOption::AdoptNewborns { .. },
                        ..
                    }
                )
            })
            .unwrap();
        apply(&mut game, command);
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert!(!game.state.players[0].newborns.contains(&2));
        assert_eq!(
            game.state.players[0].workers[2].as_deref(),
            if worked { Some("fishing") } else { None }
        );
        assert_eq!(
            game.worker_availability(0, 2).unwrap().is_available(),
            !worked
        );
    }
}
#[test]
fn k_reed_hut_madonna_returns_unplaced_resident_now_and_placed_resident_at_home() {
    for placed in [false, true] {
        let mut game = hut_fixture();
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                CardId::FishingRod,
                &goods(&[(Good::Wood, 10)]),
                CostChoice::Resources,
                None,
                1,
            )
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        if placed {
            game.state.players[0]
                .reed_hut_resident
                .as_mut()
                .unwrap()
                .space = Some("fishing".into());
        }
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: "starting_player".into(),
            },
        );
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                && game.state.lifecycle.is_empty()
        });
        apply(
            &mut game,
            Command::ChooseCard {
                player: 0,
                card: CardId::MadonnaStatue,
                cost: CostChoice::ReturnImprovements {
                    cards: vec![CardId::FishingRod, CardId::ReedHut],
                },
            },
        );
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        assert!(
            !game
                .state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::ReedHut)
        );
        assert_eq!(game.state.players[0].reed_hut_resident.is_some(), placed);
        if placed {
            assert_eq!(
                game.space_occupants("fishing"),
                vec![WorkerPlacement {
                    player: 0,
                    worker: WorkerRef::ReedHut
                }]
            );
            game.state.lifecycle.push_back(rounds::LifecycleStep::new(
                Phase::ReturnHome,
                1,
                &OperationRef {
                    event_id: game.state.round_context.work_id,
                    parent_event_id: None,
                    target: "worker-return".into(),
                },
                None,
                Some(0),
                rounds::LifecycleEffect::ReturnWorker {
                    player: 0,
                    worker: WorkerRef::ReedHut,
                },
            ));
            apply(&mut game, Command::Advance);
            assert!(game.state.players[0].reed_hut_resident.is_none());
            assert!(game.space_occupants("fishing").is_empty());
        }
    }
}
#[test]
fn k_reed_hut_holiday_restricts_the_resident_and_used_admission_counts_one_person() {
    let mut game = hut_fixture();
    game.state.players[0]
        .reed_hut_resident
        .as_mut()
        .unwrap()
        .space = Some("fishing".into());
    growth_choice(&mut game, WorkerRef::Family { index: 0 });
    apply(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::ReedHutResident,
        },
    );
    crate::e_crop_tests::drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    game.capture_work_phase_end();
    assert_eq!(
        game.state.work_phase_facts.players[0]
            .spaces
            .iter()
            .filter(|space| space.as_str() == "fishing")
            .count(),
        1
    );
    let mut holiday = hut_fixture();
    let prepared = holiday
        .state
        .card_table
        .prepare_play(
            0,
            CardId::HolidayHouse,
            &goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            },
            None,
            1,
        )
        .unwrap();
    let activation = holiday.allocate_id().unwrap();
    holiday
        .state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    holiday.state.round = 14;
    holiday.state.players[0]
        .workers
        .iter_mut()
        .for_each(|space| *space = Some("home-test".into()));
    assert!(
        !holiday
            .person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
    assert!(!holiday.has_unplaced_worker(0));
}
#[test]
fn k_reed_hut_lover_admits_only_through_the_real_family_work_continuation() {
    for person in [
        WorkerRef::Family { index: 0 },
        WorkerRef::ReedHut,
        WorkerRef::Guest { index: 0 },
    ] {
        let mut game = hut_fixture();
        game.state.players[0].workers.resize(4, None);
        if person == WorkerRef::ReedHut {
            game.state.players[0]
                .workers
                .iter_mut()
                .for_each(|space| *space = Some("family-finished".into()));
        }
        if matches!(person, WorkerRef::Guest { .. }) {
            game.state.players[0].guest_workers.push(GuestWorker {
                use_decision: crate::worker_availability::GuestUseDecision::Accepted,
                timing: crate::worker_availability::GuestPlacementTiming::Ordinary,
                round: 1,
                space: None,
            });
        }
        let command = match person {
            WorkerRef::Family { index } => Command::Place {
                player: 0,
                worker: index,
                space: "occupation".into(),
            },
            WorkerRef::Guest { index } => Command::PlaceGuest {
                player: 0,
                guest: index,
                space: "occupation".into(),
            },
            WorkerRef::ReedHut => Command::PlaceReedHut {
                player: 0,
                space: "occupation".into(),
            },
        };
        apply(&mut game, command);
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
                && game.state.lifecycle.is_empty()
        });
        let command = game
            .card_choices_for_card_at(0, "occupation", CardId::Lover)
            .into_iter()
            .next()
            .unwrap();
        apply(&mut game, command);
        crate::e_crop_tests::drive(&mut game, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
        let admitted = matches!(person, WorkerRef::Family { .. });
        assert_eq!(
            game.state.players[0].workers.len(),
            if admitted { 5 } else { 4 }
        );
        assert_eq!(game.state.players[0].reed_hut_resident.is_none(), admitted);
        assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
        assert_eq!(
            game.state.trace.iter().any(|entry| entry.family.is_some()),
            admitted
        );
    }
}

fn activate(game: &mut Game, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &goods(&[
                (Good::Food, 30),
                (Good::Wood, 30),
                (Good::Reed, 30),
                (Good::Clay, 30),
                (Good::Stone, 30),
            ]),
            CostChoice::Resources,
            (cards::metadata(card).kind == CardKind::Occupation).then_some(0),
            game.state.round,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    let farm = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, activation, farm, cards::CardPlayTiming::Ordinary)
        .unwrap();
}

#[test]
fn k_reed_hut_wet_nurse_two_children_admit_one_resident_and_one_supply_disc() {
    let mut game = hut_fixture();
    activate(&mut game, CardId::WetNurse);
    game.state.players[0].workers.resize(3, None);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![farm::CellId::try_from(2).unwrap()],
            stables: vec![],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory = goods(&[(Good::Wood, 10), (Good::Reed, 4), (Good::Food, 2)]);
    let activation = game.state.players[0]
        .reed_hut_resident
        .as_ref()
        .unwrap()
        .activation_event_id;
    let before = game.state.players[0].clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_carver: None,
            player: 0,
            plan: farm::FarmPlan::Build {
                rooms: vec![
                    farm::CellId::try_from(3).unwrap(),
                    farm::CellId::try_from(7).unwrap(),
                ],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary; 2],
            renovation_cost: None,
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WetNurse)
        })
    });
    let grow = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseEffectOption {
                    option: EffectOption::GrowFamily { count: 2 },
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, grow);
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
    });
    assert_eq!(
        game.pending_growth_destinations(game.state.pending.as_ref().unwrap()),
        vec![FamilyGrowthDestination::ReedHutResident]
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game
        .apply("hut-two-child-admission", Command::Advance)
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("hut-two-child-admission", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        restored
            .apply("hut-two-child-admission", Command::Advance)
            .unwrap(),
        accepted
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    crate::e_crop_tests::drive(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    let actor = &game.state.players[0];
    assert_eq!(actor.workers.len(), 5);
    assert_eq!(actor.newborns, BTreeSet::from([3, 4]));
    assert!(actor.reed_hut_resident.is_none());
    assert!(!actor.inventory.contains_key(&Good::Food));
    let facts: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::FamilyGrowBody)
        .map(|event| event.family.as_ref().unwrap())
        .collect();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].newborn_workers, vec![3, 4]);
    assert_eq!(
        facts[0].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::WetNurse
        }
    );
    let admission = facts[0].reed_hut_admission.as_ref().unwrap();
    assert_eq!(admission.activation_event_id, activation);
    assert_eq!(admission.family_worker, 3);
    assert_eq!(admission.space_before, None);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state.players[0], before);
}

#[test]
fn k_reed_hut_selected_admission_rechecks_live_source_and_activation_at_body() {
    let mut checkpoint = hut_fixture();
    growth_choice(&mut checkpoint, WorkerRef::Family { index: 0 });
    apply(
        &mut checkpoint,
        Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::ReedHutResident,
        },
    );
    crate::e_crop_tests::drive(&mut checkpoint, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FamilyGrowBody)
    });
    for fault in 0..4 {
        let mut stale = checkpoint.clone();
        match fault {
            0 => stale.state.card_table = CardTable::new(std::array::from_fn(|_| vec![])).unwrap(),
            1 => stale.state.players[0].reed_hut_resident = None,
            2 => {
                stale.state.players[0]
                    .reed_hut_resident
                    .as_mut()
                    .unwrap()
                    .activation_event_id += 1
            }
            3 => {
                stale.state.card_table = CardTable::new(std::array::from_fn(|player| {
                    if player == 0 {
                        vec![CardId::ReedHut]
                    } else {
                        vec![]
                    }
                }))
                .unwrap();
                activate(&mut stale, CardId::ReedHut);
            }
            _ => unreachable!(),
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("stale-hut-admission", Command::Advance)
                .is_err(),
            "fault={fault}"
        );
        assert_eq!(stale, before);
    }
}

#[test]
fn k_reed_hut_resident_can_be_a_lasso_second_person_after_its_family() {
    let mut game = hut_fixture();
    activate(&mut game, CardId::Lasso);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    game.state.current_player = Some(0);
    crate::set_current_round_space_for_test(&mut game, "sheep");
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "sheep".into(),
        },
    );
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::Handoff)
    });
    assert!(
        game.person_availability(0, WorkerRef::ReedHut)
            .unwrap()
            .is_available()
    );
    let command = Command::PlaceReedHut {
        player: 0,
        space: "day_laborer".into(),
    };
    assert!(game.legal_actions().contains(&command));
    let checkpoint = game.undo.as_ref().unwrap().state.clone();
    let accepted = game.apply("hut-lasso-second", command.clone()).unwrap();
    assert_eq!(game.apply("hut-lasso-second", command).unwrap(), accepted);
    crate::e_crop_tests::drive(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0]
            .reed_hut_resident
            .as_ref()
            .unwrap()
            .space
            .as_deref(),
        Some("day_laborer")
    );
    assert_eq!(game.state.current_player, Some(1));
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == checkpoint,
        "Lasso resident pair Undo must restore both people"
    );
}
