//! Workerless growth preserves the feeding boundary of newborn readiness.
use super::*;
use worker_availability::WorkerAvailability;

#[test]
fn z_village_beauty_printed_definition_is_a_normal_one_player_occupation() {
    let id = CardId::try_from(103325).unwrap();
    let definition = cards::card(id).expect("Village Beauty must execute");
    assert_eq!(definition.kind, cards::CardKind::Occupation);
    assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(definition.printed_points, 0);
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("z-beauty-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
fn settle(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if stop(game) {
            return;
        }
        let command = if let Some(window) = game.timing_observation() {
            window
                .choices
                .iter()
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map(|c| Command::ChooseEffect {
                    player: window.player,
                    key: c.key,
                })
                .unwrap_or(Command::FinishTiming {
                    player: window.player,
                })
        } else if let Some(feed) = game.feeding_observation() {
            Command::Feed {
                player: feed.player,
                food: feed.required.min(feed.available_food),
            }
        } else {
            game.recommend().unwrap_or(Command::Advance)
        };
        apply(game, command);
    }
    panic!("bounded Beauty continuation");
}
fn work_end(round: u8) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.round = round;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    game
}
#[test]
fn z_village_beauty_existing_newborn_matures_after_its_real_feeding_body() {
    let mut game = work_end(4);
    game.state.players[0]
        .workers
        .push(Some("family_growth_then_minor".into()));
    game.state.players[0].newborns.insert(2);
    settle(&mut game, |g| g.feeding_observation().is_some());
    assert_eq!(game.feeding_observation().unwrap().required, 5);
    let feed = game.feeding_observation().unwrap();
    apply(
        &mut game,
        Command::Feed {
            player: 0,
            food: feed.available_food.min(feed.required),
        },
    );
    settle(&mut game, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 1)
    });
    assert!(
        game.state.players[0].newborns.is_empty(),
        "feeding success matures existing newborns"
    );
}
#[test]
fn z_village_beauty_nonharvest_round_matures_existing_newborns_normally() {
    let mut game = work_end(1);
    game.state.players[0]
        .workers
        .push(Some("card-family-growth".into()));
    game.state.players[0].newborns.insert(2);
    settle(&mut game, |g| {
        g.state.round == 2 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
    });
    assert!(game.state.players[0].newborns.is_empty());
    assert!(game.worker_availability(0, 2).unwrap().is_available());
}

fn beauty_fixture(room: bool) -> Game {
    beauty_with(room, &[])
}
fn beauty_with(room: bool, extra: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = std::iter::once(CardId::VillageBeauty)
        .chain(extra.iter().copied())
        .collect();
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Food, 10),
        (Good::Wood, 6),
        (Good::Reed, 3),
        (Good::Clay, 2),
    ]);
    if room {
        let cell = game.state.players[0].farm.legal_room_cells()[0];
        let (farm, cost) = game.state.players[0]
            .farm
            .plan(farm::FarmPlan::Build {
                rooms: vec![cell],
                stables: vec![],
            })
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
        game.state.players[0].farm = farm;
    }
    let ready = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::VillageBeauty,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &ready.quote().pay).unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    for &card in extra {
        let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
        let ready = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                fee,
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &ready.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(ready, activation)
            .unwrap();
    }
    game
}
fn beauty_command(game: &Game) -> Option<Command> {
    game.during_ability_sources()
        .into_iter()
        .find(|(owner, card, _)| *owner == 0 && *card == CardId::VillageBeauty)
        .map(|(player, _, key)| Command::ChooseEffect { player, key })
}
fn grow(game: &mut Game) {
    let feeding = game.feeding_observation();
    apply(
        game,
        beauty_command(game).expect("printed Food3 growth opportunity"),
    );
    settle(game, |g| {
        g.state.pending.is_none()
            && if feeding.is_some() {
                g.feeding_observation() == feeding
            } else {
                g.state.lifecycle.is_empty()
            }
    });
}
#[test]
fn z_village_beauty_workerless_growth_pays_three_and_emits_one_ordinary_growth_fact() {
    let mut game = beauty_fixture(true);
    let food = game.state.players[0].inventory[&Good::Food];
    let current = game.state.current_player;
    let spaces = game.state.spaces.clone();
    grow(&mut game);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 3);
    assert_eq!(game.state.players[0].workers, vec![None, None, None]);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(game.state.current_player, current);
    assert_eq!(game.state.spaces, spaces);
    let facts: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|e| e.stage == Stage::FamilyGrowBody)
        .filter_map(|e| e.family.as_ref())
        .collect();
    assert_eq!(facts.len(), 1);
    assert_eq!(
        facts[0].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::VillageBeauty
        }
    );
    assert_eq!(facts[0].newborn_workers, vec![2]);
    assert!(facts[0].requires_room);
    assert!(!game.state.trace.iter().any(|e| e.stage == Stage::CardBody));
    assert!(beauty_command(&game).is_none());
}
#[test]
fn z_village_beauty_requires_available_room_food_and_a_free_physical_family_disc() {
    let game = beauty_fixture(false);
    assert!(beauty_command(&game).is_none());
    let mut game = beauty_fixture(true);
    game.state.players[0].inventory.insert(Good::Food, 2);
    assert!(beauty_command(&game).is_none());
    game.state.players[0].inventory.insert(Good::Food, 3);
    assert!(beauty_command(&game).is_some());
    game.state.players[0].workers.resize(5, None);
    assert!(beauty_command(&game).is_none());
}
#[test]
fn z_village_beauty_birth_after_own_feeding_stays_newborn_through_next_round() {
    let mut game = beauty_fixture(true);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    settle(&mut game, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 0)
    });
    let feeding = game.feeding_observation().unwrap();
    apply(
        &mut game,
        Command::Feed {
            player: 0,
            food: feeding.required,
        },
    );
    settle(&mut game, |g| {
        g.feeding_observation().is_some_and(|f| f.player == 1)
    });
    let suspended = game.feeding_observation();
    grow(&mut game);
    assert_eq!(game.feeding_observation(), suspended);
    settle(&mut game, |g| {
        g.state.round == 5 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.worker_availability(0, 2).unwrap(),
        WorkerAvailability::Newborn
    );
    assert_eq!(game.state.players[0].workers[2], None);
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        for worker in &mut player.workers {
            if worker.is_none() {
                *worker = Some("fixture-finished".into());
            }
        }
    }
    settle(&mut game, |g| {
        g.state.round == 6 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
    });
    assert!(game.worker_availability(0, 2).unwrap().is_available());
}
#[test]
fn z_village_beauty_before_feeding_birth_uses_one_food_and_matures_for_next_round() {
    let mut game = beauty_fixture(true);
    grow(&mut game);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("fixture-finished".into()));
    }
    settle(&mut game, |g| g.feeding_observation().is_some());
    assert_eq!(game.feeding_observation().unwrap().required, 5);
    settle(&mut game, |g| {
        g.state.round == 5 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
    });
    assert!(game.worker_availability(0, 2).unwrap().is_available());
}

#[test]
fn z_village_beauty_skipped_feeding_keeps_ordinary_next_round_readiness() {
    let mut game = beauty_fixture(true);
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = vec![CardId::VillageBeauty, CardId::Layabout];
    game.state.card_table = card_table::CardTable::new(hands).unwrap();
    for card in [CardId::VillageBeauty, CardId::Layabout] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
    }
    grow(&mut game);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("fixture-finished".into()));
    }
    settle(&mut game, |g| {
        g.state.round == 5 && g.state.phase == Phase::Work && g.state.lifecycle.is_empty()
    });
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    assert!(
        !game.state.lifecycle_trace.iter().any(
            |e| e.actor == Some(0) && matches!(e.result, Some(LifecycleResult::Feeding { .. }))
        )
    );
}
pub(super) fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..1200 {
        if stop(game) {
            return;
        }
        let preferred = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "p5_wood_4",
                "p5_clay_3",
                "clay_pit",
                "fishing",
                "p5_reed_stone_wood",
                "grain_seeds",
                "plow_field",
                "starting_player",
            ]
            .iter()
            .find_map(|space| {
                game.legal_actions()
                    .into_iter()
                    .find(|c| matches!(c, Command::Place {space: s, ..} if s == space))
            })
        } else {
            None
        };
        let command = preferred
            .or_else(|| game.recommend())
            .unwrap_or(Command::Advance);
        apply(game, command);
    }
    panic!("bounded three-round normal Beauty path");
}
pub(super) fn normal_turn(game: &Game, round: u8) -> bool {
    game.state.round == round
        && game.state.current_player == Some(0)
        && game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
}
pub(super) fn place(game: &mut Game, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
    settle(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
#[test]
fn z_village_beauty_normal_deal_real_room_save_retry_undo_and_public_record() {
    let mut game = (0..1024)
        .find_map(|seed| {
            let game = Game::with_decks(seed, 0, vec![Deck::E, Deck::I, Deck::K, Deck::Z]).unwrap();
            game.state
                .card_table
                .hand(0)
                .unwrap()
                .contains(&CardId::VillageBeauty)
                .then_some(game)
        })
        .expect("bounded normal deck seed with Village Beauty");
    place(&mut game, 0, "day_laborer");
    normal_until(&mut game, |g| normal_turn(g, 1));
    place(&mut game, 1, "reed_bank");
    normal_until(&mut game, |g| normal_turn(g, 2));
    place(&mut game, 0, "forest");
    normal_until(&mut game, |g| normal_turn(g, 2));
    place(&mut game, 1, "reed_bank");
    normal_until(&mut game, |g| normal_turn(g, 3));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    settle(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let build = game.legal_actions().into_iter().find(|c| matches!(c, Command::ChooseFarm {plan: farm::FarmPlan::Build {rooms, stables}, ..} if rooms.len() == 1 && stables.is_empty())).expect("real wood5 reed2 room");
    apply(&mut game, build);
    settle(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    normal_until(&mut game, |g| normal_turn(g, 3));
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "occupation".into(),
        },
    );
    settle(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::ActionChoice)
            && g.state.lifecycle.is_empty()
    });
    let card = game
        .card_choices_for_card_at(0, "occupation", CardId::VillageBeauty)
        .into_iter()
        .next()
        .unwrap();
    apply(&mut game, card);
    settle(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    let before = game.clone();
    let command = beauty_command(&game).unwrap();
    let accepted = game.apply("beauty-growth", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("beauty-growth", command).unwrap(), accepted);
    assert_eq!(game, once);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    for current in [&mut game, &mut restored] {
        settle(current, |g| {
            g.state.pending.is_none() && g.state.lifecycle.is_empty()
        });
    }
    assert_eq!(game, restored);
    apply(&mut restored, Command::Undo { player: 0 });
    assert!(
        restored.state == before.state,
        "Undo restores the standalone birth checkpoint"
    );
    assert_eq!(restored.record(), before.record());
    assert!(restored.record().replay().unwrap().game().state == restored.state);
    normal_until(&mut game, |g| normal_turn(g, 4));
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap_or_else(|error| {
        panic!(
            "{error}; surrounding public decisions: {:?}",
            record
                .commands
                .iter()
                .enumerate()
                .filter(|(i, _)| (31..38).contains(i))
                .collect::<Vec<_>>()
        )
    });
    assert!(
        replay.game().state == game.state,
        "public replay preserves growth and readiness"
    );
}

#[test]
fn z_village_beauty_interaction_adoption_uses_the_workerless_newborn() {
    let mut game = beauty_with(true, &[CardId::AdoptiveParents]);
    let food = game.state.players[0].inventory[&Good::Food];
    let command = beauty_command(&game).unwrap();
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|t| {
            t.choices
                .iter()
                .any(|c| c.source_card == CardId::AdoptiveParents)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|c| c.source_card == CardId::AdoptiveParents)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::AdoptNewborns { workers: vec![2] },
        },
    );
    settle(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 4);
}
#[test]
fn z_village_beauty_interaction_steward_consumes_once_without_room() {
    let mut game = beauty_with(false, &[CardId::FarmSteward]);
    let (farm, cost) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
    let activation = game
        .state
        .card_table
        .activation(CardId::FarmSteward)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    grow(&mut game);
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(game.state.players[0].workers.len(), 3);
    let fact = game
        .state
        .trace
        .iter()
        .find(|e| e.stage == Stage::FamilyGrowBody)
        .unwrap()
        .family
        .as_ref()
        .unwrap();
    assert!(!fact.requires_room);
    assert!(beauty_command(&game).is_none());
}

fn beauty_with_reed_hut_during_family_action(family_count: usize) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = card_table::CardTable::new([
        vec![CardId::VillageBeauty, CardId::ReedHut],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory =
        goods(&[(Good::Food, 20), (Good::Wood, 20), (Good::Reed, 20)]);
    let (farm, cost) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: [2, 3, 4]
                .map(|cell| farm::CellId::try_from(cell).unwrap())
                .to_vec(),
            stables: vec![],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
    game.state.players[0].workers.resize(family_count, None);
    for card in [CardId::VillageBeauty, CardId::ReedHut] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                0,
                card,
                &game.state.players[0].inventory,
                CostChoice::Resources,
                (card == CardId::VillageBeauty).then_some(0),
                1,
            )
            .unwrap();
        farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
            .unwrap();
        let activation = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play(prepared, activation)
            .unwrap();
        if card == CardId::ReedHut {
            game.state.players[0].reed_hut_resident = Some(ReedHutResident {
                activation_event_id: activation,
                space: None,
            });
        }
    }
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    settle(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::ActionChoice)
    });
    game
}

#[test]
fn z_village_beauty_cannot_borrow_a_suspended_family_action_to_admit_reed_hut() {
    let game = beauty_with_reed_hut_during_family_action(4);
    assert!(game.state.players[0].inventory[&Good::Food] >= 3);
    assert_eq!(game.state.players[0].farm.room_count(), 5);
    assert!(game.reed_hut_resident_active(0));
    assert!(
        beauty_command(&game).is_none(),
        "workerless growth needs a supply disc even while another family action is pending"
    );
}

#[test]
fn z_village_beauty_during_family_action_uses_supply_and_preserves_reed_hut() {
    let mut game = beauty_with_reed_hut_during_family_action(3);
    let parent = game.state.pending.as_ref().unwrap().action_event_id;
    let resident = game.state.players[0].reed_hut_resident.clone();
    let command = beauty_command(&game).expect("one physical family disc remains in supply");
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state.pending.as_ref().is_some_and(|pending| {
                pending.stage == Stage::FamilyGrowthChoice && pending.action_event_id != parent
            })
    });
    assert_eq!(
        game.pending_growth_destinations(game.state.pending.as_ref().unwrap()),
        vec![FamilyGrowthDestination::Supply]
    );
    settle(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.action_event_id == parent)
    });
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].workers[3], None);
    assert!(game.state.players[0].newborns.contains(&3));
    assert_eq!(game.state.players[0].reed_hut_resident, resident);
}

fn beauty_after_last_feeding_body(round: u8) -> Game {
    let mut game = beauty_fixture(true);
    game.state.round = round;
    game.state.round_starting_player = 1;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    settle(&mut game, |g| {
        g.feeding_observation().is_some_and(|feed| feed.player == 0)
    });
    let feed = game.feeding_observation().unwrap();
    apply(
        &mut game,
        Command::Feed {
            player: 0,
            food: feed.required,
        },
    );
    settle(&mut game, |g| {
        g.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(0) && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
        })
    });
    game
}

#[test]
fn z_village_beauty_last_feeder_can_grow_after_own_feeding_without_another_decision() {
    for round in [4, 14] {
        let game = beauty_after_last_feeding_body(round);
        assert!(game.feeding_observation().is_none());
        assert!(game.breeding_observation().is_none());
        assert!(game.state.outcome.is_none());
        assert!(
            beauty_command(&game).is_some(),
            "the last feeder must retain the same postfeeding growth opportunity in round {round}"
        );
    }
}

#[test]
fn z_village_beauty_does_not_interrupt_an_accepted_feeding_payment() {
    let mut game = beauty_fixture(true);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    settle(&mut game, |g| {
        g.feeding_observation().is_some_and(|feed| feed.player == 0)
    });
    let feed = game.feeding_observation().unwrap();
    apply(
        &mut game,
        Command::Feed {
            player: 0,
            food: feed.required,
        },
    );
    for _ in 0..20 {
        if game.state.lifecycle_trace.iter().any(|event| {
            event.actor == Some(0) && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
        }) {
            return;
        }
        assert!(
            beauty_command(&game).is_none(),
            "an accepted feeding amount must settle before another growth can begin"
        );
        apply(&mut game, Command::Advance);
    }
    panic!("accepted feeding did not settle");
}

#[test]
fn z_village_beauty_is_unavailable_after_final_harvest_ends_the_game() {
    let mut game = beauty_after_last_feeding_body(14);
    settle(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.target == "final-scoring"
                && step.event.boundary == Some(crate::Boundary::Before)
        })
    });
    assert!(game.state.outcome.is_none());
    assert!(
        beauty_command(&game).is_none(),
        "the final harvest ends ordinary play before final scoring begins"
    );
}

#[test]
fn z_village_beauty_cannot_reopen_play_from_a_final_scoring_card_window() {
    let mut game = beauty_with(true, &[CardId::HideFarmer]);
    game.state.round = 14;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|window| {
            window
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::HideFarmer)
        })
    });
    assert!(game.state.outcome.is_none());
    assert!(game.state.players[0].inventory[&Good::Food] >= 3);
    assert!(beauty_command(&game).is_none());
}

#[test]
fn z_village_beauty_completed_work_can_grow_and_adopt_for_a_final_action() {
    let mut game = beauty_with(true, &[CardId::AdoptiveParents]);
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    let command = beauty_command(&game).expect("growth is allowed before the return home phase");
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|window| {
            window
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::AdoptiveParents)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::AdoptiveParents)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::AdoptNewborns { workers: vec![2] },
        },
    );
    settle(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.phase, Phase::Work);
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.legal_actions().contains(&Command::Place {
        player: 0,
        worker: 2,
        space: "fishing".into(),
    }));
}

#[test]
fn z_village_beauty_can_spend_the_last_workers_completed_receipt_and_adopt() {
    let mut game = beauty_with(true, &[CardId::AdoptiveParents]);
    game.state.players[0].inventory.insert(Good::Food, 2);
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    game.state.players[0].workers[1] = None;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "day_laborer".into(),
        },
    );
    settle(&mut game, |g| {
        g.state.lifecycle.is_empty()
            && g.state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::Handoff)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 4);
    let command = beauty_command(&game).expect("completed action receipts can pay for growth");
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|window| {
            window
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::AdoptiveParents)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::AdoptiveParents)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: EffectOption::AdoptNewborns { workers: vec![2] },
        },
    );
    settle(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.phase, Phase::Work);
    assert_eq!(game.state.current_player, Some(0));
    assert!(game.worker_availability(0, 2).unwrap().is_available());
}

#[test]
fn z_village_beauty_reusing_a_grocer_window_gets_an_independent_undo() {
    let mut game = beauty_with(true, &[CardId::Grocer]);
    let grocer = game
        .state
        .card_table
        .activation(CardId::Grocer)
        .unwrap()
        .event_id;
    let key = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::Grocer)
        .unwrap()
        .2;
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    settle(&mut game, |g| {
        g.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: grocer,
        }) == 1
            && g.timing_observation().is_some()
    });
    let before = game.state.clone();
    let command = beauty_command(&game).unwrap();
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == before,
        "undoing growth must preserve the completed Grocer purchase and its open window"
    );
}

#[test]
fn z_village_beauty_can_spend_food_converted_in_the_final_winterer_window() {
    let mut game = beauty_with(true, &[CardId::Winterer]);
    let fireplace = CardId::Fireplace2;
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            fireplace,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.state.players[0].inventory.insert(Good::Food, 5);
    game.state.players[0].inventory.insert(Good::Vegetable, 1);
    game.state.round = 14;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|window| {
            window.operation.target == "harvest" && window.boundary == crate::Boundary::End
        })
    });
    let frame = game.timing_observation().unwrap().frame_id;
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    let recipe_index = cards::card(fireplace)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit == goods(&[(Good::Vegetable, 1)]))
        .unwrap();
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: fireplace,
            recipe_index,
            units: 1,
        },
    );
    settle(&mut game, |g| {
        g.timing_observation()
            .is_some_and(|window| window.frame_id == frame)
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
    let command = beauty_command(&game)
        .expect("the final harvest continues while its Winterer end window remains open");
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.state.pending.is_none()
            && g.timing_observation()
                .is_some_and(|window| window.frame_id == frame)
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(game.state.players[0].newborns.contains(&2));
}

#[test]
fn z_village_beauty_can_cook_the_last_winterer_receipt_before_the_final_harvest_closes() {
    let mut game = beauty_with(true, &[CardId::Winterer]);
    let fireplace = CardId::Fireplace2;
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            fireplace,
            &game.state.players[0].inventory,
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &prepared.quote().pay)
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.state.players[0].inventory.insert(Good::Food, 7);
    game.state.round = 14;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    for player in &mut game.state.players {
        player.workers.fill(Some("forest".into()));
    }
    settle(&mut game, |g| {
        g.timing_observation().is_some_and(|window| {
            window.operation.target == "harvest" && window.boundary == crate::Boundary::End
        })
    });
    let window = game.timing_observation().unwrap();
    let frame = window.frame_id;
    let key = window
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Winterer)
        .unwrap()
        .key;
    assert_eq!(game.state.players[0].inventory[&Good::Food], 3);
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    settle(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Vegetable) == Some(&1)
            && (g.state.timing_frames.is_empty()
                || g.timing_observation()
                    .is_some_and(|window| window.frame_id == frame))
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    let recipe_index = cards::card(fireplace)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit == goods(&[(Good::Vegetable, 1)]))
        .unwrap();
    let mut declined = game.clone();
    let finish = Command::FinishTiming { player: 0 };
    assert!(declined.legal_actions().contains(&finish));
    apply(&mut declined, finish);
    settle(&mut declined, |g| g.state.phase == Phase::GameComplete);
    assert_eq!(declined.state.players[0].workers.len(), 2);
    assert!(beauty_command(&declined).is_none());
    let convert = Command::ConvertCard {
        player: 0,
        card: fireplace,
        recipe_index,
        units: 1,
    };
    assert!(
        game.legal_actions().contains(&convert),
        "the final harvest must allow an at-any-time use of the goods its last effect just supplied"
    );
    apply(&mut game, convert);
    settle(&mut game, |g| {
        g.state.players[0].inventory.get(&Good::Food) == Some(&3)
            && g.timing_observation()
                .is_some_and(|window| window.frame_id == frame)
    });
    let command = beauty_command(&game).expect("the Winterer vegetable can fund workerless growth");
    apply(&mut game, command);
    settle(&mut game, |g| {
        g.state.pending.is_none()
            && g.state.players[0].workers.len() == 3
            && (g.state.timing_frames.is_empty()
                || g.timing_observation()
                    .is_some_and(|window| window.frame_id == frame))
    });
    assert!(game.state.players[0].newborns.contains(&2));
}

#[test]
fn z_village_beauty_granted_action_has_distinct_causal_identity() {
    let mut game = beauty_fixture(true);
    let command = beauty_command(&game).unwrap();
    apply(&mut game, command);
    settle(&mut game, |game| {
        game.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionUseAfter)
    });
    let pending = game.state.pending.as_ref().unwrap();
    let action = pending.trace().operation.unwrap();
    assert_ne!(Some(action.event_id), action.parent_event_id);
    assert_ne!(action.event_id, pending.worker_event_id);
    assert_eq!(action.parent_event_id, Some(pending.worker_event_id));
    assert!(pending.trace().action_cause.is_none());
}
