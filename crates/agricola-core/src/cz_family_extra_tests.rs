use super::*;
use crate::rounds::LifecycleEffect;

fn nicholas() -> CardId {
    CardId::try_from(107012).unwrap()
}

#[test]
fn cz_nicholas_is_an_ordinary_three_player_occupation() {
    let card = cards::card(nicholas()).unwrap();
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.printed_points, 0);
    assert_eq!(cards::metadata(nicholas()).min_players, Some(3));
    assert_eq!(
        cards::on_play(nicholas(), 1).unwrap(),
        vec![cards::Effect::OffspringGifts { source: nicholas() }]
    );
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("nicholas-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.timing_frames.is_empty()
}

fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|choice| choice.execution == abilities::Execution::Mandatory)
            .map_or(
                Command::FinishTiming {
                    player: timing.player,
                },
                |choice| Command::ChooseEffect {
                    player: timing.player,
                    key: choice.key,
                },
            )
    } else if let Some(feed) = game.feeding_observation() {
        Command::Feed {
            player: feed.player,
            food: feed.required.min(feed.available_food),
        }
    } else if game
        .state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.stage == Stage::Handoff)
    {
        Command::Advance
    } else {
        let legal = game.legal_actions();
        ["day_laborer", "fishing", "reed_bank", "clay_pit", "p5_wood_4", "grain_seeds", "p5_clay_3", "forest", "p5_reed_stone_wood", "vegetable", "stone_1", "stone_2", "sheep", "wild_boar", "cattle", "plow_field"]
            .into_iter()
            .find_map(|space| legal.iter().find(|command| matches!(command, Command::Place { space: actual, .. } if actual == space)))
            .cloned()
            .unwrap_or_else(|| game.recommend().unwrap_or(Command::Advance))
    };
    apply(game, command);
}

#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..2_000 {
        if stop(game) {
            return;
        }
        progress(game);
    }
    panic!(
        "Nicholas boundary: round {}, phase {:?}, player {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.current_player,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("invalid-nicholas", command).is_err());
    assert!(game == &before, "rejected command must be atomic");
}

fn fixture(hands: [Vec<CardId>; PLAYER_COUNT], owned: &[(usize, CardId)]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[
            (Good::Food, 100),
            (Good::Wood, 30),
            (Good::Reed, 20),
            (Good::Clay, 30),
            (Good::Stone, 30),
        ]);
    }
    for &(player, card) in owned {
        let conditions = game.card_play_conditions(player, Some(0));
        let ready = game
            .state
            .card_table
            .prepare_play_with_conditions(
                player,
                card,
                &game.state.players[player].inventory,
                CostChoice::Resources,
                conditions,
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(
            &mut game.state.players[player].inventory,
            &ready.quote().pay,
        )
        .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(
                ready,
                activation,
                conditions.farm,
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
    }
    game
}

fn add_room(game: &mut Game, player: usize) {
    let cell = game.state.players[player].farm.legal_room_cells()[0];
    let (farm, cost) = game.state.players[player]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[player].inventory, &cost).unwrap();
    game.state.players[player].farm = farm;
}

fn place(game: &mut Game, player: usize, space: &str) {
    until(game, |game| {
        settled(game) && game.legal_actions().iter().any(|command| matches!(command, Command::Place { player: actor, space: actual, .. } if *actor == player && actual == space))
    });
    let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::Place { player: actor, space: actual, .. } if *actor == player && actual == space)).unwrap();
    apply(game, command);
}

fn choose_card(game: &mut Game, player: usize, card: CardId) {
    let command = Command::ChooseCard {
        player,
        card,
        cost: CostChoice::Resources,
    };
    until(game, |game| game.legal_actions().contains(&command));
    apply(game, command);
}

fn play(game: &mut Game, player: usize, space: &str, card: CardId) {
    place(game, player, space);
    choose_card(game, player, card);
    until(game, settled);
}

fn key(game: &Game, source: CardId) -> Option<(usize, BoundaryKey)> {
    let timing = game.timing_observation()?;
    timing
        .choices
        .iter()
        .find(|choice| choice.source_card == source)
        .map(|choice| (timing.player, choice.key))
}

fn choose_effect(game: &mut Game, source: CardId) {
    let (player, key) = key(game, source).expect("actual source opportunity");
    apply(game, Command::ChooseEffect { player, key });
}

fn growth_choice(game: &mut Game, player: usize, space: &str) {
    place(game, player, space);
    until(game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
            && game.state.lifecycle.is_empty()
    });
}

fn grow(game: &mut Game, player: usize, destination: FamilyGrowthDestination) {
    growth_choice(game, player, "family_growth_without_room");
    apply(
        game,
        Command::ChooseFamilyGrowthDestination {
            player,
            destination,
        },
    );
    until(game, settled);
}

fn receipts(game: &Game) -> Vec<(usize, Inventory)> {
    let source = game
        .state
        .card_table
        .successful_plays()
        .find(|play| play.card == nicholas())
        .unwrap();
    game.state
        .lifecycle_trace
        .iter()
        .filter_map(|event| {
            if event.boundary.is_some() {
                return None;
            }
            match &event.result {
                Some(LifecycleResult::ImmediateCardReceipt {
                    card,
                    activation_event_id,
                    from,
                    goods,
                    ..
                }) if *card == nicholas() => {
                    assert_eq!(*activation_event_id, source.event_id);
                    assert_eq!(*from, GoodsSource::GeneralStock);
                    assert_eq!(event.operation.parent_event_id, Some(source.event_id));
                    assert_eq!(
                        event.action_cause.as_ref().map(|cause| cause.player),
                        Some(source.owner)
                    );
                    Some((event.actor.unwrap(), goods.clone()))
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn cz_nicholas_counts_only_successful_birth_body_and_undo_removes_it() {
    let mut game = fixture([vec![nicholas()], vec![], vec![], vec![], vec![]], &[]);
    set_current_round_space_for_test(&mut game, "family_growth_without_room");
    let initial = game.state.clone();
    growth_choice(&mut game, 0, "family_growth_without_room");
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    reject(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 1,
            destination: FamilyGrowthDestination::Supply,
        },
    );
    apply(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::Supply,
        },
    );
    until(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::FamilyGrowBody)
            && game.state.lifecycle.is_empty()
            && game.timing_observation().is_none()
    });
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    let accepted = game.apply("actual-birth-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("actual-birth-body", Command::Advance).unwrap(),
        accepted
    );
    assert!(game == once);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
    until(&mut game, settled);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
    assert!(
        game.state
            .trace
            .iter()
            .any(|entry| entry.stage == Stage::FamilyGrowAfter && entry.family.is_some())
    );
    reject(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::Supply,
        },
    );
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, initial);
    grow(&mut game, 0, FamilyGrowthDestination::Supply);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
}

#[test]
fn cz_nicholas_counts_newborn_still_on_growth_space_and_excludes_owner_from_minimum() {
    let mut game = fixture([vec![nicholas()], vec![], vec![], vec![], vec![]], &[]);
    set_current_round_space_for_test(&mut game, "family_growth_without_room");
    grow(&mut game, 0, FamilyGrowthDestination::Supply);
    assert!(game.state.players[0].newborns.contains(&2));
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("family_growth_without_room")
    );
    play(&mut game, 0, "occupation", nicholas());
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
    assert_eq!(
        receipts(&game),
        vec![
            (0, goods(&[(Good::Food, 1)])),
            (1, goods(&[(Good::Vegetable, 1)])),
            (2, goods(&[(Good::Vegetable, 1)])),
            (3, goods(&[(Good::Vegetable, 1)])),
            (4, goods(&[(Good::Vegetable, 1)]))
        ]
    );
    assert!(game.state.players[0].newborns.contains(&2));
}

#[test]
fn cz_nicholas_actual_global_births_cap_food_and_merge_the_owners_tied_vegetable() {
    fn available_worker(game: &Game, player: usize) -> usize {
        (0..game.state.players[player].workers.len())
            .find(|&worker| {
                game.worker_availability(player, worker)
                    .unwrap()
                    .is_available()
            })
            .expect("current player has an available family member")
    }

    fn step(game: &mut Game) {
        if let Some(timing) = game.timing_observation() {
            let command = timing
                .choices
                .iter()
                .find(|choice| choice.execution == abilities::Execution::Mandatory)
                .map_or(
                    Command::FinishTiming {
                        player: timing.player,
                    },
                    |choice| Command::ChooseEffect {
                        player: timing.player,
                        key: choice.key,
                    },
                );
            apply(game, command);
            return;
        }
        if let Some(feed) = game.feeding_observation() {
            apply(
                game,
                Command::Feed {
                    player: feed.player,
                    food: feed.required.min(feed.available_food),
                },
            );
            return;
        }
        if game.state.lifecycle.is_empty() {
            if let Some(pending) = &game.state.pending {
                if pending.stage == Stage::ActionChoice {
                    let player = pending.player;
                    let command = match pending.space.as_str() {
                        "plow_field" => Command::ChooseFarm {
                            wood_substitution: None,
                            construction_payment: None,
                            player,
                            plan: farm::FarmPlan::Plow {
                                cells: vec![game.state.players[player].farm.legal_field_cells()[0]],
                                source: PlowSource::Ordinary,
                            },
                            room_costs: vec![],
                            renovation_cost: None,
                            wood_carver: None,
                            decline_hedge_keeper: false,
                        },
                        "p5_build_room_or_traveling_players" => {
                            Command::ChooseTravelingPlayers { player }
                        }
                        other => panic!("unexpected filler action choice: {other}"),
                    };
                    apply(game, command);
                    return;
                }
            } else if game.state.phase == Phase::Work {
                let player = game.state.current_player.expect("ordinary work player");
                let worker = available_worker(game, player);
                if player == 0 {
                    apply(
                        game,
                        Command::PlacePersonOnCard {
                            player,
                            worker: WorkerRef::Family { index: worker },
                            card: CardId::FamilySingers,
                        },
                    );
                    return;
                }
                // Explicit cheap placements reserve Nicholas and avoid enumerating unrelated farm plans.
                for space in [
                    "day_laborer",
                    "fishing",
                    "reed_bank",
                    "clay_pit",
                    "p5_wood_4",
                    "grain_seeds",
                    "p5_clay_3",
                    "forest",
                    "p5_reed_stone_wood",
                    "p5_build_room_or_traveling_players",
                    "stone_1",
                    "plow_field",
                ] {
                    let id = format!("nicholas-cap-{}", game.ledger.len());
                    if game
                        .apply(
                            &id,
                            Command::Place {
                                player,
                                worker,
                                space: space.into(),
                            },
                        )
                        .is_ok()
                    {
                        return;
                    }
                }
                panic!(
                    "no cheap filler placement for player {player} in round {}",
                    game.state.round
                );
            }
        }
        apply(game, Command::Advance);
    }

    fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
        for _ in 0..800 {
            if stop(game) {
                return;
            }
            step(game);
        }
        panic!(
            "bounded cap fixture: round {}, player {:?}, stage {:?}",
            game.state.round,
            game.state.current_player,
            game.state.pending.as_ref().map(|pending| pending.stage)
        );
    }

    let mut game = fixture(
        [
            vec![CardId::FamilySingers],
            vec![],
            vec![],
            vec![nicholas()],
            vec![],
        ],
        &[(0, CardId::FamilySingers)],
    );
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 100)]);
    }
    set_current_round_space_for_test(&mut game, "family_growth_without_room");
    for (round, player) in [(1, 0), (2, 1), (3, 2), (4, 0), (5, 1), (6, 2), (7, 0)] {
        drive(&mut game, |game| {
            game.state.round == round && settled(game) && game.state.current_player == Some(player)
        });
        let worker = available_worker(&game, player);
        apply(
            &mut game,
            Command::Place {
                player,
                worker,
                space: "family_growth_without_room".into(),
            },
        );
        drive(&mut game, |game| {
            game.state.lifecycle.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
        });
        apply(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player,
                destination: FamilyGrowthDestination::Supply,
            },
        );
        drive(&mut game, settled);
    }
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::FamilyGrowBody && entry.family.is_some())
            .count(),
        7
    );
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [3, 2, 2, 0, 0]
    );
    assert_eq!(
        game.state
            .players
            .iter()
            .map(|player| player.workers.len())
            .collect::<Vec<_>>(),
        vec![5, 4, 4, 2, 2]
    );
    assert_eq!(
        offspring::gifts(0, game.completed_family_growths()),
        vec![
            (0, goods(&[(Good::Food, 6)])),
            (3, goods(&[(Good::Vegetable, 1)])),
            (4, goods(&[(Good::Vegetable, 1)]))
        ]
    );
    assert!(
        !game
            .state
            .card_table
            .owned(3)
            .unwrap()
            .contains(&nicholas())
    );
    drive(&mut game, |game| {
        settled(game) && game.state.current_player == Some(3)
    });
    let worker = available_worker(&game, 3);
    apply(
        &mut game,
        Command::Place {
            player: 3,
            worker,
            space: "occupation".into(),
        },
    );
    drive(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 3,
            card: nicholas(),
            cost: CostChoice::Resources,
        },
    );
    drive(&mut game, settled);
    assert_eq!(
        receipts(&game),
        vec![
            (3, goods(&[(Good::Food, 6), (Good::Vegetable, 1)])),
            (4, goods(&[(Good::Vegetable, 1)]))
        ]
    );
}

#[test]
fn cz_nicholas_lover_twins_and_adopted_newborn_work_still_count_each_birth_once() {
    let mut game = fixture(
        [
            vec![
                nicholas(),
                CardId::Lover,
                CardId::MotherOfTwins,
                CardId::AdoptiveParents,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::MotherOfTwins), (0, CardId::AdoptiveParents)],
    );
    place(&mut game, 0, "occupation");
    choose_card(&mut game, 0, CardId::Lover);
    until(&mut game, |game| key(game, CardId::MotherOfTwins).is_some());
    choose_effect(&mut game, CardId::MotherOfTwins);
    until(&mut game, |game| {
        key(game, CardId::AdoptiveParents).is_some()
    });
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [2, 0, 0, 0, 0]
    );
    let (player, key) = key(&game, CardId::AdoptiveParents).unwrap();
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::AdoptNewborns {
                workers: vec![2, 3],
            },
        },
    );
    until(&mut game, settled);
    assert!(game.state.players[0].newborns.is_empty());
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(0)
    });
    let place = Command::Place {
        player: 0,
        worker: 2,
        space: "p5_occupation_or_family_growth".into(),
    };
    assert!(game.legal_actions().contains(&place));
    apply(&mut game, place);
    choose_card(&mut game, 0, nicholas());
    until(&mut game, settled);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [2, 0, 0, 0, 0]
    );
    let births: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::FamilyGrowBody)
        .filter_map(|entry| entry.family.as_ref())
        .collect();
    assert_eq!(births.len(), 1);
    assert_eq!(births[0].newborn_workers, vec![2, 3]);
    assert_eq!(
        births[0].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::Lover
        }
    );
    assert_eq!(receipts(&game)[0], (0, goods(&[(Good::Food, 2)])));
}

#[test]
fn cz_nicholas_compulsory_education_child_sees_the_just_completed_birth() {
    let mut game = fixture(
        [
            vec![nicholas(), CardId::Magnate, CardId::CompulsoryEducation],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::Magnate), (0, CardId::CompulsoryEducation)],
    );
    add_room(&mut game, 0);
    set_current_round_space_for_test(&mut game, "family_growth_then_minor");
    growth_choice(&mut game, 0, "family_growth_then_minor");
    apply(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::Supply,
        },
    );
    until(&mut game, |game| {
        key(game, CardId::CompulsoryEducation).is_some()
    });
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
    choose_effect(&mut game, CardId::CompulsoryEducation);
    choose_card(&mut game, 0, nicholas());
    until(&mut game, settled);
    assert_eq!(receipts(&game)[0], (0, goods(&[(Good::Food, 1)])));
    assert!(game.state.players[0].newborns.contains(&2));
    let card = game
        .state
        .trace
        .iter()
        .find(|entry| {
            entry.stage == Stage::CardBody
                && entry
                    .card
                    .as_ref()
                    .is_some_and(|fact| fact.card == nicholas())
        })
        .unwrap()
        .card
        .as_ref()
        .unwrap();
    assert_eq!(card.payment, goods(&[(Good::Food, 1)]));
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
}

#[test]
fn cz_nicholas_post_feeding_village_beauty_birth_counts_while_still_a_newborn() {
    let mut game = fixture(
        [
            vec![nicholas(), CardId::VillageBeauty],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::VillageBeauty)],
    );
    add_room(&mut game, 0);
    until(&mut game, |game| {
        game.state.round == 4
            && game.state.lifecycle_trace.iter().any(|event| {
                event.round == 4
                    && event.actor == Some(0)
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
            })
            && game
                .during_ability_sources()
                .iter()
                .any(|(player, card, _)| *player == 0 && *card == CardId::VillageBeauty)
    });
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    let suspended = game.feeding_observation();
    let (player, _, key) = game
        .during_ability_sources()
        .into_iter()
        .find(|(player, card, _)| *player == 0 && *card == CardId::VillageBeauty)
        .unwrap();
    apply(&mut game, Command::ChooseEffect { player, key });
    until(&mut game, |game| {
        offspring::counts(game.completed_family_growths()) == [1, 0, 0, 0, 0]
            && game.state.pending.is_none()
            && game.feeding_observation() == suspended
    });
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
    until(&mut game, |game| {
        game.state.round == 5 && settled(game) && game.state.current_player == Some(0)
    });
    assert!(game.state.players[0].newborns.contains(&2));
    assert_eq!(
        game.worker_availability(0, 2).unwrap(),
        worker_availability::WorkerAvailability::Newborn
    );
    play(&mut game, 0, "occupation", nicholas());
    assert_eq!(receipts(&game)[0], (0, goods(&[(Good::Food, 1)])));
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
}

#[test]
fn cz_nicholas_real_reed_hut_resident_admission_is_not_a_birth() {
    let mut game = fixture(
        [
            vec![nicholas(), CardId::ReedHut],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[],
    );
    set_current_round_space_for_test(&mut game, "family_growth_without_room");
    play(&mut game, 0, "starting_player", CardId::ReedHut);
    assert!(game.state.players[0].reed_hut_resident.is_some());
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    grow(&mut game, 0, FamilyGrowthDestination::ReedHutResident);
    assert!(game.state.players[0].reed_hut_resident.is_none());
    assert_eq!(game.state.players[0].workers.len(), 3);
    let admission = game
        .state
        .trace
        .iter()
        .find(|entry| entry.stage == Stage::FamilyGrowBody)
        .unwrap()
        .family
        .as_ref()
        .unwrap();
    assert_eq!(
        admission.reed_hut_admission.as_ref().unwrap().family_worker,
        2
    );
    assert!(game.state.players[0].newborns.contains(&2));
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    play(&mut game, 0, "occupation", nicholas());
    assert_eq!(
        receipts(&game),
        (0..PLAYER_COUNT)
            .map(|player| (player, goods(&[(Good::Vegetable, 1)])))
            .collect::<Vec<_>>()
    );
}

#[test]
fn cz_nicholas_returned_family_card_placement_and_guest_are_not_births() {
    let mut game = fixture(
        [
            vec![
                nicholas(),
                CardId::Bagpiper,
                CardId::FamilySingers,
                CardId::Guest,
            ],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[(0, CardId::FamilySingers)],
    );
    play(&mut game, 0, "occupation", CardId::Bagpiper);
    assert!(game.state.lifecycle_trace.iter().any(|event| matches!(
        event.result,
        Some(LifecycleResult::PlayingWorkerReturn { .. })
    )));
    play(&mut game, 0, "starting_player", CardId::Guest);
    assert!(game.state.trace.iter().any(|entry| {
        entry.stage == Stage::ActionUseEnd
            && entry.actor == 0
            && entry.space == "starting_player"
            && entry
                .action_use
                .as_ref()
                .and_then(|action| action.placement)
                .is_some_and(|placement| placement.worker == WorkerRef::Family { index: 0 })
    }));
    until(&mut game, |game| {
        game.state.round == 2 && settled(game) && game.state.current_player == Some(0)
    });
    apply(
        &mut game,
        Command::PlacePersonOnCard {
            player: 0,
            worker: WorkerRef::Family { index: 0 },
            card: CardId::FamilySingers,
        },
    );
    until(&mut game, settled);
    until(&mut game, |game| {
        settled(game) && game.state.current_player == Some(0)
    });
    let guest = game.legal_actions().into_iter().find(|command| matches!(command, Command::PlaceGuest { player: 0, guest: 0, space } if space == "p5_occupation_or_family_growth")).unwrap();
    apply(&mut game, guest);
    choose_card(&mut game, 0, nicholas());
    until(&mut game, settled);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(
        receipts(&game),
        (0..PLAYER_COUNT)
            .map(|player| (player, goods(&[(Good::Vegetable, 1)])))
            .collect::<Vec<_>>()
    );
}

#[test]
fn cz_nicholas_foreign_receipt_reaction_preserves_frozen_gifts_and_closes_undo() {
    let mut game = fixture(
        [
            vec![nicholas()],
            vec![CardId::Sower],
            vec![],
            vec![],
            vec![],
        ],
        &[(1, CardId::Sower)],
    );
    let cell = game.state.players[1].farm.legal_field_cells()[0];
    game.state.players[1].farm = game.state.players[1]
        .farm
        .plan(farm::FarmPlan::Plow {
            cells: vec![cell],
            source: PlowSource::Ordinary,
        })
        .unwrap()
        .0;
    place(&mut game, 0, "occupation");
    choose_card(&mut game, 0, nicholas());
    until(&mut game, |game| key(game, CardId::Sower).is_some());
    assert_eq!(
        receipts(&game),
        vec![
            (0, goods(&[(Good::Vegetable, 1)])),
            (1, goods(&[(Good::Vegetable, 1)]))
        ]
    );
    assert!(
        !game.state.players[2]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    let mut undo = game.clone();
    apply(&mut undo, Command::Undo { player: 0 });
    assert!(
        !undo
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&nicholas())
    );
    choose_effect(&mut game, CardId::Sower);
    let sow = Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player: 1,
        plan: farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Vegetable,
            }],
        },
        room_costs: vec![],
        renovation_cost: None,
        wood_carver: None,
        decline_hedge_keeper: false,
    };
    until(&mut game, |game| game.legal_actions().contains(&sow));
    apply(&mut game, sow);
    until(&mut game, settled);
    assert_eq!(
        game.state.players[1].farm.crops(),
        goods(&[(Good::Vegetable, 2)])
    );
    assert!(
        !game.state.players[1]
            .inventory
            .contains_key(&Good::Vegetable)
    );
    assert_eq!(
        receipts(&game),
        (0..PLAYER_COUNT)
            .map(|player| (player, goods(&[(Good::Vegetable, 1)])))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    reject(&mut game, Command::Undo { player: 0 });
}

#[test]
fn cz_nicholas_normal_paid_deal_delivers_all_ties_save_retry_undo_and_public_record() {
    let decks = vec![Deck::E, Deck::Cz];
    let seed = (0..1_000)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&nicholas())
        })
        .expect("bounded normal E/Cz Nicholas hand");
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    let initial = game.state.clone();
    let food_before = game.state.players[0].inventory[&Good::Food];
    let fee = game
        .occupation_fee(0, "p5_occupation_or_family_growth")
        .unwrap();
    assert!(fee > 0);
    place(&mut game, 0, "p5_occupation_or_family_growth");
    let choose = Command::ChooseCard {
        player: 0,
        card: nicholas(),
        cost: CostChoice::Resources,
    };
    until(&mut game, |game| game.legal_actions().contains(&choose));
    let accepted = game.apply("paid-nicholas", choose.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("paid-nicholas", choose).unwrap(), accepted);
    assert!(game == once);
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| step.event.boundary.is_none() && matches!(step.effect, LifecycleEffect::ReceiveImmediateCard { card, .. } if card == nicholas()))
    });
    assert!(receipts(&game).is_empty());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let received = game
        .apply("nicholas-receipt-body", Command::Advance)
        .unwrap();
    assert_eq!(
        restored
            .apply("nicholas-receipt-body", Command::Advance)
            .unwrap(),
        received
    );
    let once = game.clone();
    assert_eq!(
        game.apply("nicholas-receipt-body", Command::Advance)
            .unwrap(),
        received
    );
    assert!(game == once);
    until(&mut game, settled);
    until(&mut restored, settled);
    assert!(game == restored, "saved gift continuation must converge");
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        food_before - fee
    );
    assert_eq!(
        receipts(&game),
        (0..PLAYER_COUNT)
            .map(|player| (player, goods(&[(Good::Vegetable, 1)])))
            .collect::<Vec<_>>()
    );
    for player in 0..PLAYER_COUNT {
        assert_eq!(game.state.players[player].inventory[&Good::Vegetable], 1);
        if player != 0 {
            assert_eq!(
                game.state.players[player].inventory[&Good::Food],
                initial.players[player].inventory[&Good::Food]
            );
        }
    }
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: replay differs beyond Undo controls"
        );
    }
    let mut foreign = game.clone();
    let command = foreign
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command, Command::Place { player: 1, .. }))
        .unwrap();
    apply(&mut foreign, command);
    reject(&mut foreign, Command::Undo { player: 0 });
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, initial);
    game.validate().unwrap();
}
