use super::*;
use crate::farm::FarmPlan;
use crate::rounds::LifecycleEffect;

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("cz-feed-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

#[track_caller]
fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    let clay: Vec<_> = before
        .state
        .players
        .iter()
        .map(|player| player.inventory.get(&Good::Clay).copied().unwrap_or(0))
        .collect();
    let result = game.apply("rejected-cz-feed", command.clone());
    assert!(
        result.is_err(),
        "accepted {command:?}; round {}, phase {:?}, pending {:?}, feeding {:?}, personal clay {clay:?}",
        before.round(),
        before.state.phase,
        before.state.pending.as_ref().map(|pending| pending.stage),
        before.feeding_observation().map(|feeding| feeding.player)
    );
    assert!(game == &before, "a rejected choice must be atomic");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.timing_frames.is_empty()
}

fn action_choice(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game.timing_observation().is_none()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
}

fn person_command(player: usize, worker: WorkerRef, space: &str) -> Command {
    match worker {
        WorkerRef::Family { index } => Command::Place {
            player,
            worker: index,
            space: space.into(),
        },
        WorkerRef::Guest { index } => Command::PlaceGuest {
            player,
            guest: index,
            space: space.into(),
        },
        WorkerRef::ReedHut => Command::PlaceReedHut {
            player,
            space: space.into(),
        },
    }
}

fn progress(game: &mut Game, reserved: &[&str]) {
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
    if let Some(housing) = game.housing_observation() {
        apply(
            game,
            Command::ChooseHousing {
                player: housing.player,
                plan: housing.recommended,
            },
        );
        return;
    }
    if let Some(breeding) = game.breeding_observation() {
        let command = game
            .breeding_choices(breeding.player)
            .into_iter()
            .next()
            .unwrap();
        apply(game, command);
        return;
    }
    if let Some(feeding) = game.feeding_observation() {
        apply(
            game,
            Command::Feed {
                player: feeding.player,
                food: feeding.required.min(feeding.available_food),
            },
        );
        return;
    }
    if game.state.lifecycle.is_empty() {
        if let Some(pending) = &game.state.pending {
            let player = pending.player;
            if pending.stage == Stage::FamilyGrowthChoice {
                let choices = game.pending_growth_destinations(pending);
                let command = if choices.len() == 1 {
                    Command::Advance
                } else {
                    Command::ChooseFamilyGrowthDestination {
                        player,
                        destination: FamilyGrowthDestination::Supply,
                    }
                };
                apply(game, command);
                return;
            }
            if pending.stage == Stage::ActionChoice {
                let command = match pending.space.as_str() {
                    "plow_field" => plow(game, player),
                    "plow_and_sow"
                        if matches!(
                            pending.progress,
                            ActionProgress::PlowAndSow { plowed: false, .. }
                        ) =>
                    {
                        plow(game, player)
                    }
                    "p5_build_room_or_traveling_players" => {
                        Command::ChooseTravelingPlayers { player }
                    }
                    _ => Command::FinishAction { player },
                };
                apply(game, command);
                return;
            }
        } else if game.state.phase == Phase::Work {
            if game.active_work_movement_window().is_some() {
                let player = game.state.current_player.expect("movement owner");
                apply(game, Command::FinishWorkMovements { player });
                return;
            }
            let player = game.state.current_player.expect("work player");
            let person = game.state.players[player]
                .people()
                .into_iter()
                .find(|&person| {
                    game.person_availability(player, person)
                        .unwrap()
                        .is_available()
                })
                .expect("a real available person");
            for space in [
                "p5_wood_4",
                "p5_clay_3",
                "reed_bank",
                "clay_pit",
                "fishing",
                "p5_reed_stone_wood",
                "forest",
                "stone_1",
                "stone_2",
                "vegetable",
                "grain_seeds",
                "day_laborer",
                "plow_field",
                "p5_build_room_or_traveling_players",
                "sheep",
            ] {
                if reserved.contains(&space)
                    || !game
                        .state
                        .spaces
                        .iter()
                        .any(|candidate| candidate.id == space)
                    || !game.space_occupants(space).is_empty()
                {
                    continue;
                }
                if game
                    .apply(
                        &format!("cz-feed-filler-{}", game.ledger.len()),
                        person_command(player, person, space),
                    )
                    .is_ok()
                {
                    return;
                }
            }
            panic!(
                "no cheap empty filler in round {} for player {player}",
                game.round()
            );
        }
    }
    apply(game, Command::Advance);
}

fn plow(game: &Game, player: usize) -> Command {
    Command::ChooseFarm {
        wood_substitution: None,
        construction_payment: None,
        player,
        plan: FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![game.state.players[player].farm.legal_field_cells()[0]],
        },
        room_costs: vec![],
        wood_carver: None,
        decline_hedge_keeper: false,
        renovation_cost: None,
    }
}

#[track_caller]
fn until_reserved(game: &mut Game, reserved: &[&str], stop: impl Fn(&Game) -> bool) {
    for _ in 0..2_000 {
        if stop(game) {
            return;
        }
        progress(game, reserved);
    }
    panic!(
        "feeding boundary: round {}, phase {:?}, player {:?}, pending {:?}",
        game.round(),
        game.state.phase,
        game.state.current_player,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    until_reserved(game, &[], stop);
}

fn fixture(round: u8, owner: &[CardId], foreign: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.round = round;
    game.state.card_table =
        CardTable::new([owner.to_vec(), foreign.to_vec(), vec![], vec![], vec![]]).unwrap();
    for actor in &mut game.state.players {
        actor.inventory = goods(&[
            (Good::Food, 40),
            (Good::Wood, 20),
            (Good::Clay, 20),
            (Good::Reed, 20),
            (Good::Stone, 20),
        ]);
    }
    for space in game
        .round_order
        .iter()
        .take(usize::from(round))
        .cloned()
        .collect::<Vec<_>>()
    {
        if !game
            .state
            .spaces
            .iter()
            .any(|candidate| candidate.id == space)
        {
            game.state.spaces.push(round_space(&space));
        }
    }
    game
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let conditions = game.card_play_conditions(player, fee);
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            conditions,
            game.round(),
        )
        .unwrap();
    farm_actions::pay_inventory(
        &mut game.state.players[player].inventory,
        &prepared.quote().pay,
    )
    .unwrap();
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            prepared,
            event,
            conditions.farm,
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
}

fn add_room(game: &mut Game, player: usize) {
    let cell = game.state.players[player].farm.legal_room_cells()[0];
    let (farm, cost) = game.state.players[player]
        .farm
        .plan(FarmPlan::Build {
            rooms: vec![cell],
            stables: vec![],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[player].inventory, &cost).unwrap();
    game.state.players[player].farm = farm;
}

fn place(game: &mut Game, player: usize, worker: WorkerRef, space: &str, reserved: &[&str]) {
    until_reserved(game, reserved, |game| {
        settled(game)
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(player)
    });
    apply(game, person_command(player, worker, space));
}

fn play(
    game: &mut Game,
    player: usize,
    worker: usize,
    space: &str,
    card: CardId,
    reserved: &[&str],
) {
    place(
        game,
        player,
        WorkerRef::Family { index: worker },
        space,
        reserved,
    );
    until_reserved(game, reserved, action_choice);
    let command = game
        .card_choices_for_card_at(player, space, card)
        .into_iter()
        .next()
        .expect("requested paid card play");
    apply(game, command);
    until_reserved(game, reserved, settled);
}

fn feeding(game: &mut Game, player: usize) {
    until(game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == player)
    });
}

fn wall_fixture(round: u8) -> Game {
    let mut game = fixture(round, &[], &[CardId::HungerWall]);
    activate(&mut game, 1, CardId::HungerWall);
    game
}

fn clay_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(step.effect, LifecycleEffect::HungerWallPayment { .. })
    })
}

fn wall_payments(game: &Game) -> Vec<&rounds::LifecycleEvent> {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::HungerWallPayment { .. })
                )
        })
        .collect()
}

#[test]
fn cz_individual_feeding_printed_contracts_use_normal_paid_card_plays() {
    let bible = cards::card(CardId::try_from(107022).unwrap()).unwrap();
    assert_eq!(bible.printed_points, 1);
    assert_eq!(
        bible.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1)])
        }
    );
    assert_eq!(
        bible.prerequisite,
        cards::Prerequisite::Occupations { minimum: 1 }
    );
    let wall = cards::card(CardId::try_from(107023).unwrap()).unwrap();
    assert_eq!(wall.printed_points, 0);
    assert_eq!(
        wall.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Clay, 3)])
        }
    );
    assert_eq!(wall.prerequisite, cards::Prerequisite::None);
    let mut game = fixture(4, &[CardId::Woodcutter, CardId::Bible], &[]);
    assert!(
        game.card_choices_for_card_at(0, "starting_player", CardId::Bible)
            .is_empty()
    );
    activate(&mut game, 0, CardId::Woodcutter);
    let mut unaffordable = game.clone();
    unaffordable.state.players[0].inventory.remove(&Good::Wood);
    assert!(
        unaffordable
            .card_choices_for_card_at(0, "starting_player", CardId::Bible)
            .is_empty()
    );
    let wood = game.state.players[0].inventory[&Good::Wood];
    play(&mut game, 0, 0, "starting_player", CardId::Bible, &[]);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood - 1);
    let event = game
        .state
        .trace
        .iter()
        .find(|event| {
            event.stage == Stage::CardBody
                && event
                    .card
                    .as_ref()
                    .and_then(|card| card.result.as_ref())
                    .is_some_and(|result| result.card == CardId::Bible)
        })
        .unwrap();
    assert_eq!(event.actor, 0);
    let mut wall_game = fixture(4, &[CardId::HungerWall], &[]);
    let clay = wall_game.state.players[0].inventory[&Good::Clay];
    play(
        &mut wall_game,
        0,
        0,
        "starting_player",
        CardId::HungerWall,
        &[],
    );
    assert_eq!(wall_game.state.players[0].inventory[&Good::Clay], clay - 3);
    assert_eq!(wall_game.hunger_wall_source().unwrap().owner, 0);
}

#[test]
fn cz_individual_feeding_wall_payment_save_retry_parent_food_and_undo() {
    let mut game = wall_fixture(4);
    feeding(&mut game, 0);
    let before = game.state.clone();
    let payer = game.state.players[0].inventory.clone();
    let owner = game.state.players[1].inventory.clone();
    let source = game.hunger_wall_source().unwrap();
    let command = Command::FeedWithClay {
        player: 0,
        source,
        worker: WorkerRef::Family { index: 1 },
        food: 2,
    };
    let mut no_clay = game.clone();
    no_clay.state.players[0].inventory.remove(&Good::Clay);
    assert!(
        no_clay
            .feeding_observation()
            .unwrap()
            .clay_options
            .is_empty()
    );
    reject(&mut no_clay, command.clone());
    reject(
        &mut game,
        Command::FeedWithClay {
            player: 0,
            source,
            worker: WorkerRef::Family { index: 1 },
            food: 3,
        },
    );
    reject(
        &mut game,
        Command::FeedWithClay {
            player: 1,
            source,
            worker: WorkerRef::Family { index: 0 },
            food: 0,
        },
    );
    let mut stale_source = source;
    stale_source.activation_event_id += 1;
    reject(
        &mut game,
        Command::FeedWithClay {
            player: 0,
            source: stale_source,
            worker: WorkerRef::Family { index: 1 },
            food: 0,
        },
    );
    let receipt = game.apply("wall-feed-choice", command.clone()).unwrap();
    let selected = game.clone();
    assert_eq!(game.apply("wall-feed-choice", command).unwrap(), receipt);
    assert!(game == selected);
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    feeding(&mut game, 1);
    feeding(&mut saved, 1);
    assert!(game == saved);
    assert_eq!(
        game.state.players[0].inventory[&Good::Clay],
        payer[&Good::Clay] - 1
    );
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        payer[&Good::Food] - 2
    );
    assert_eq!(game.state.players[1].inventory, owner);
    assert_eq!(game.state.players[0].begging, 0);
    assert_eq!(wall_payments(&game).len(), 1);
    let paid = wall_payments(&game)[0];
    let parent = paid.operation.parent_event_id.unwrap();
    let feed = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.boundary.is_none()
                && event.operation.event_id == parent
                && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
        })
        .unwrap();
    assert!(matches!(
        feed.result,
        Some(LifecycleResult::Feeding {
            required: 2,
            paid: 2,
            begging: 0
        })
    ));
    let clay_index = game
        .state
        .lifecycle_trace
        .iter()
        .position(|event| event == paid)
        .unwrap();
    let food_index = game.state.lifecycle_trace.iter().position(|event| event.boundary.is_none() && event.operation.parent_event_id == Some(parent) && matches!(&event.result, Some(LifecycleResult::Payment { goods }) if goods.get(&Good::Food) == Some(&2))).unwrap();
    assert!(clay_index < food_index);
    assert_eq!(
        game.stored_card_goods_observations()[0].goods,
        goods(&[(Good::Clay, 1)])
    );
    assert_eq!(game.stored_card_resource_points(1), 0);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before);
    assert!(game.stored_card_goods_observations().is_empty());
}

#[test]
fn cz_individual_feeding_wall_body_rejects_expired_snapshot_boundaries_atomically() {
    let mut game = wall_fixture(4);
    feeding(&mut game, 0);
    let source = game.hunger_wall_source().unwrap();
    apply(
        &mut game,
        Command::FeedWithClay {
            player: 0,
            source,
            worker: WorkerRef::Family { index: 1 },
            food: 0,
        },
    );
    until(&mut game, clay_body);
    for expired in 0..5 {
        let mut stale = game.clone();
        // These changes inject stale snapshots; no public effect is claimed to
        // remove a Wall source or replace a family member in this payment gap.
        match expired {
            0 => stale.state.card_table = CardTable::default(),
            1 => {
                stale.state.card_table =
                    CardTable::new([vec![], vec![CardId::HungerWall], vec![], vec![], vec![]])
                        .unwrap();
                activate(&mut stale, 1, CardId::HungerWall);
            }
            2 => {
                stale.state.players[0].newborns.insert(1);
            }
            3 => {
                stale.state.players[0].inventory.remove(&Good::Clay);
            }
            4 => {
                stale
                    .state
                    .lifecycle
                    .front_mut()
                    .unwrap()
                    .event
                    .operation
                    .parent_event_id = None
            }
            _ => unreachable!(),
        }
        reject(&mut stale, Command::Advance);
        assert!(wall_payments(&stale).is_empty());
        assert!(stale.stored_card_goods_observations().is_empty());
    }
}

#[test]
fn cz_individual_feeding_wall_binds_a_real_room_resident_identity_at_choice() {
    let mut game = fixture(3, &[CardId::GuestWorker], &[CardId::HungerWall]);
    activate(&mut game, 1, CardId::HungerWall);
    add_room(&mut game, 0);
    play(&mut game, 0, 0, "starting_player", CardId::GuestWorker, &[]);
    feeding(&mut game, 0);
    assert_eq!(game.round(), 4);
    let worker = WorkerRef::Guest { index: 0 };
    assert!(
        game.individual_feeding_requirements(0)
            .iter()
            .any(|member| member.worker == worker && member.food == 2)
    );
    let person = game.worker_identity(0, worker).unwrap();
    let source = game.hunger_wall_source().unwrap();
    apply(
        &mut game,
        Command::FeedWithClay {
            player: 0,
            source,
            worker,
            food: 0,
        },
    );
    until(&mut game, clay_body);
    let mut stale = game.clone();
    // A second resident cannot replace this one through the public API during
    // feeding; this deliberately injects a same-slot, different-person snapshot.
    stale.state.players[0].guest_workers[0].timing =
        worker_availability::GuestPlacementTiming::RoomResident {
            activation_event_id: 99_999,
        };
    assert_ne!(stale.worker_identity(0, worker), Some(person));
    reject(&mut stale, Command::Advance);
    let receipt = game.apply("wall-resident-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("wall-resident-body", Command::Advance).unwrap(),
        receipt
    );
    assert!(game == once);
    assert_eq!(wall_payments(&game).len(), 1);
}

fn bible_fixture(round: u8, extra: &[CardId]) -> Game {
    let mut cards = vec![CardId::Woodcutter, CardId::Bible];
    cards.extend_from_slice(extra);
    let mut game = fixture(round, &cards, &[]);
    activate(&mut game, 0, CardId::Woodcutter);
    activate(&mut game, 0, CardId::Bible);
    game
}

fn needs(game: &Game, player: usize) -> Vec<u32> {
    game.individual_feeding_requirements(player)
        .into_iter()
        .map(|member| member.food)
        .collect()
}

fn ready(game: &Game, round: u8, player: usize) -> bool {
    game.round() == round
        && settled(game)
        && game.state.phase == Phase::Work
        && game.state.current_player == Some(player)
}

#[test]
fn cz_individual_feeding_bible_qualifies_exactly_the_five_printed_spaces() {
    for (space, expected) in [
        ("plow_field", 1),
        ("plow_and_sow", 1),
        ("grain_seeds", 1),
        ("vegetable", 1),
        ("day_laborer", 1),
        ("forest", 2),
        ("p5_reed_stone_wood", 2),
    ] {
        let mut game = bible_fixture(13, &[]);
        place(
            &mut game,
            0,
            WorkerRef::Family { index: 0 },
            space,
            &[space],
        );
        until_reserved(&mut game, &[space], settled);
        assert_eq!(needs(&game, 0), vec![expected, 2], "{space}");
        let placements: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerPlaceBody && event.actor == 0)
            .collect();
        assert_eq!(placements.len(), 1);
        assert_eq!(placements[0].space, space);
        assert_eq!(
            placements[0]
                .action_use
                .as_ref()
                .unwrap()
                .placement
                .unwrap()
                .worker,
            WorkerRef::Family { index: 0 }
        );
    }
}

#[test]
fn cz_individual_feeding_bible_requires_this_harvest_rounds_actual_placement() {
    let mut game = bible_fixture(12, &[]);
    place(
        &mut game,
        0,
        WorkerRef::Family { index: 0 },
        "grain_seeds",
        &["grain_seeds"],
    );
    until(&mut game, settled);
    assert_eq!(needs(&game, 0), vec![2, 2], "round twelve has no harvest");
    let old_work = game.state.round_context.work_id;
    until(&mut game, |game| ready(game, 13, 0));
    assert_ne!(game.state.round_context.work_id, old_work);
    assert_eq!(
        needs(&game, 0),
        vec![2, 2],
        "last rounds successful grain placement cannot qualify"
    );
    place(
        &mut game,
        0,
        WorkerRef::Family { index: 0 },
        "forest",
        &["day_laborer"],
    );
    until_reserved(&mut game, &["day_laborer"], settled);
    place(
        &mut game,
        0,
        WorkerRef::Family { index: 1 },
        "day_laborer",
        &["day_laborer"],
    );
    until(&mut game, settled);
    assert_eq!(needs(&game, 0), vec![2, 1]);
    feeding(&mut game, 0);
    assert!(game.state.players[0].workers.iter().all(Option::is_none));
    assert_eq!(
        needs(&game, 0),
        vec![2, 1],
        "return home preserves successful current-round facts"
    );
}

#[test]
fn cz_individual_feeding_bible_adopted_late_ownership_covers_earlier_same_round_use() {
    let mut game = fixture(13, &[CardId::Woodcutter, CardId::Bible], &[]);
    activate(&mut game, 0, CardId::Woodcutter);
    place(
        &mut game,
        0,
        WorkerRef::Family { index: 0 },
        "grain_seeds",
        &["starting_player"],
    );
    until_reserved(&mut game, &["starting_player"], settled);
    assert_eq!(needs(&game, 0), vec![2, 2]);
    play(
        &mut game,
        0,
        1,
        "starting_player",
        CardId::Bible,
        &["starting_player"],
    );
    assert_eq!(needs(&game, 0), vec![1, 2]);
    feeding(&mut game, 0);
    assert_eq!(game.feeding_observation().unwrap().required, 3);
}

#[test]
fn cz_individual_feeding_bible_counts_the_acrobats_actual_end_work_move() {
    let mut game = bible_fixture(4, &[CardId::Acrobat]);
    let reserved = ["grain_seeds", "p5_build_room_or_traveling_players"];
    play(&mut game, 0, 0, "occupation", CardId::Acrobat, &reserved);
    place(
        &mut game,
        0,
        WorkerRef::Family { index: 1 },
        "p5_build_room_or_traveling_players",
        &reserved,
    );
    until_reserved(&mut game, &reserved, |game| {
        settled(game)
            && game.active_work_movement_window().is_some()
            && game.state.current_player == Some(0)
    });
    assert_eq!(needs(&game, 0), vec![2, 2]);
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 1,
            source: CardId::Acrobat,
            space: "grain_seeds".into(),
        },
    );
    until(&mut game, settled);
    assert_eq!(needs(&game, 0), vec![2, 1]);
    let movements: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::WorkerMoveBody && event.actor == 0)
        .collect();
    assert_eq!(movements.len(), 1);
    let fact = movements[0]
        .action_use
        .as_ref()
        .unwrap()
        .movement
        .as_ref()
        .unwrap();
    assert_eq!(
        (fact.source.card(), fact.worker.identity(), fact.to.as_str()),
        (
            CardId::Acrobat,
            WorkerIdentity::Family { index: 1 },
            "grain_seeds"
        )
    );
    feeding(&mut game, 0);
    assert_eq!(game.feeding_observation().unwrap().required, 3);
}

#[test]
fn cz_individual_feeding_bible_discounts_countrymans_two_real_qualifying_uses_once() {
    let mut game = bible_fixture(13, &[CardId::Countryman]);
    let reserved = ["occupation", "plow_and_sow"];
    place(
        &mut game,
        0,
        WorkerRef::Family { index: 0 },
        "grain_seeds",
        &reserved,
    );
    until_reserved(&mut game, &reserved, settled);
    play(&mut game, 0, 1, "occupation", CardId::Countryman, &reserved);
    until_reserved(&mut game, &reserved, |game| {
        settled(game)
            && game.active_work_movement_window().is_some()
            && game.state.current_player == Some(0)
    });
    assert_eq!(needs(&game, 0), vec![1, 2]);
    apply(
        &mut game,
        Command::MoveFamily {
            player: 0,
            worker: 0,
            source: CardId::Countryman,
            space: "plow_and_sow".into(),
        },
    );
    until(&mut game, settled);
    assert_eq!(needs(&game, 0), vec![1, 2]);
    assert!(!game.state.players[0].farm.fields().is_empty());
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerPlaceBody
                && event.actor == 0
                && event.space == "grain_seeds")
            .count(),
        1
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|event| event.stage == Stage::WorkerMoveBody
                && event.actor == 0
                && event.space == "plow_and_sow")
            .count(),
        1
    );
    feeding(&mut game, 0);
    assert_eq!(game.feeding_observation().unwrap().required, 3);
}

#[test]
fn cz_individual_feeding_actual_growth_adoption_and_cook_keep_zero_one_two_food_distinct() {
    for adopt in [false, true] {
        let owner = [
            CardId::Woodcutter,
            CardId::Bible,
            CardId::Cook,
            CardId::AdoptiveParents,
        ];
        let mut game = fixture(4, &owner, &[CardId::HungerWall]);
        for card in [CardId::Woodcutter, CardId::Bible, CardId::Cook] {
            activate(&mut game, 0, card);
        }
        if adopt {
            activate(&mut game, 0, CardId::AdoptiveParents);
        }
        activate(&mut game, 1, CardId::HungerWall);
        set_current_round_space_for_test(&mut game, "family_growth_without_room");
        let reserved = ["family_growth_without_room", "grain_seeds"];
        place(
            &mut game,
            0,
            WorkerRef::Family { index: 0 },
            "day_laborer",
            &reserved,
        );
        until_reserved(&mut game, &reserved, settled);
        place(
            &mut game,
            0,
            WorkerRef::Family { index: 1 },
            "family_growth_without_room",
            &reserved,
        );
        until_reserved(&mut game, &reserved, |game| {
            game.state.players[0].newborns.contains(&2)
        });
        assert_eq!(needs(&game, 0), vec![1, 2, 1]);
        assert!(game.state.trace.iter().any(|event| {
            event.stage == Stage::FamilyGrowBody
                && event
                    .family
                    .as_ref()
                    .is_some_and(|fact| fact.newborn_workers == vec![2])
        }));
        if adopt {
            until_reserved(&mut game, &reserved, |game| {
                game.timing_observation().is_some_and(|timing| {
                    timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::AdoptiveParents)
                })
            });
            let command = game.legal_actions().into_iter().find(|command| matches!(command, Command::ChooseEffectOption { option: EffectOption::AdoptNewborns { workers }, .. } if workers == &vec![2])).unwrap();
            apply(&mut game, command);
            until_reserved(&mut game, &reserved, settled);
            assert!(!game.state.players[0].newborns.contains(&2));
            assert_eq!(needs(&game, 0), vec![1, 2, 1]);
            place(
                &mut game,
                0,
                WorkerRef::Family { index: 2 },
                "grain_seeds",
                &reserved,
            );
            until(&mut game, settled);
            assert_eq!(needs(&game, 0), vec![1, 2, 0]);
        } else {
            until(&mut game, settled);
            assert!(
                !game
                    .person_availability(0, WorkerRef::Family { index: 2 })
                    .unwrap()
                    .is_available()
            );
        }
        feeding(&mut game, 0);
        let observation = game.feeding_observation().unwrap();
        assert_eq!(
            observation
                .members
                .iter()
                .map(|member| member.food)
                .collect::<Vec<_>>(),
            if adopt { vec![1, 2, 0] } else { vec![1, 2, 1] }
        );
        assert_eq!(
            observation
                .clay_options
                .iter()
                .map(|option| option.worker)
                .collect::<Vec<_>>(),
            vec![WorkerRef::Family { index: 1 }]
        );
        let source = game.hunger_wall_source().unwrap();
        for worker in [
            WorkerRef::Family { index: 0 },
            WorkerRef::Family { index: 2 },
            WorkerRef::Guest { index: 0 },
        ] {
            reject(
                &mut game,
                Command::FeedWithClay {
                    player: 0,
                    source,
                    worker,
                    food: 0,
                },
            );
        }
        let required = observation.required;
        apply(
            &mut game,
            Command::FeedWithClay {
                player: 0,
                source,
                worker: WorkerRef::Family { index: 1 },
                food: required - 2,
            },
        );
        feeding(&mut game, 1);
        assert_eq!(game.state.players[0].begging, 0);
        assert!(game.state.players[0].newborns.is_empty());
    }
}

#[test]
fn cz_individual_feeding_real_reed_hut_room_resident_and_ordinary_guest_lifecycles() {
    let mut game = bible_fixture(3, &[CardId::Guest, CardId::GuestWorker, CardId::ReedHut]);
    set_current_round_space_for_test(&mut game, "major_or_minor");
    add_room(&mut game, 0);
    play(
        &mut game,
        0,
        0,
        "starting_player",
        CardId::Guest,
        &["major_or_minor"],
    );
    play(
        &mut game,
        0,
        1,
        "major_or_minor",
        CardId::GuestWorker,
        &["major_or_minor"],
    );
    until(&mut game, |game| ready(game, 4, 0));
    assert_eq!(game.state.players[0].guest_workers.len(), 2);
    assert_eq!(game.state.players[0].workers.len(), 2);
    let resident = game
        .worker_identity(0, WorkerRef::Guest { index: 1 })
        .unwrap();
    assert!(matches!(resident, WorkerIdentity::RoomResident { .. }));
    let reserved = ["grain_seeds", "plow_field", "day_laborer", "forest"];
    play(
        &mut game,
        0,
        0,
        "starting_player",
        CardId::ReedHut,
        &reserved,
    );
    let hut = game.worker_identity(0, WorkerRef::ReedHut).unwrap();
    assert!(game.state.players[0].newborns.is_empty());
    place(
        &mut game,
        0,
        WorkerRef::Guest { index: 1 },
        "grain_seeds",
        &reserved,
    );
    until_reserved(&mut game, &reserved, settled);
    let after_resident = needs(&game, 0);
    place(
        &mut game,
        0,
        WorkerRef::Guest { index: 0 },
        "plow_field",
        &reserved,
    );
    until_reserved(&mut game, &reserved, settled);
    assert_eq!(
        needs(&game, 0),
        after_resident,
        "an ordinary guest adds no food requirement or production"
    );
    place(
        &mut game,
        0,
        WorkerRef::Family { index: 1 },
        "forest",
        &reserved,
    );
    until_reserved(&mut game, &reserved, settled);
    place(&mut game, 0, WorkerRef::ReedHut, "day_laborer", &reserved);
    until(&mut game, settled);
    feeding(&mut game, 0);
    assert_eq!(needs(&game, 0), vec![2, 2, 1, 1]);
    assert_eq!(
        game.worker_identity(0, WorkerRef::Guest { index: 1 }),
        Some(resident)
    );
    assert_eq!(game.worker_identity(0, WorkerRef::ReedHut), Some(hut));
    assert!(
        game.state.players[0]
            .guest_workers
            .iter()
            .all(|person| person.space.is_none())
    );
    assert!(
        game.state.players[0]
            .reed_hut_resident
            .as_ref()
            .unwrap()
            .space
            .is_none()
    );
    until(&mut game, |game| ready(game, 5, 0));
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    assert_eq!(
        game.worker_identity(0, WorkerRef::Guest { index: 0 }),
        Some(resident)
    );
    assert_eq!(game.worker_identity(0, WorkerRef::ReedHut), Some(hut));
    assert_eq!(needs(&game, 0), vec![2, 2, 2, 2]);
    assert_eq!(game.state.players[0].workers.len(), 2);
}

#[test]
fn cz_individual_feeding_wall_each_player_once_each_real_harvest_and_owner_floor_points() {
    let mut game = fixture(7, &[], &[CardId::HungerWall, CardId::PotteryMaker]);
    activate(&mut game, 1, CardId::HungerWall);
    activate(&mut game, 1, CardId::PotteryMaker);
    for player in 0..PLAYER_COUNT {
        game.state.players[player].inventory.remove(&Good::Clay);
    }
    game.state.players[0].inventory.insert(Good::Clay, 2);
    game.state.players[1].inventory.insert(Good::Clay, 2);
    let reserved = ["p5_clay_3", "clay_pit", "p5_reed_stone_wood"];
    let source = game.hunger_wall_source().unwrap();
    let mut count = 0;
    let mut harvests = Vec::new();
    for round in [7, 9] {
        for player in [0, 1] {
            until_reserved(&mut game, &reserved, |game| {
                game.round() == round
                    && game
                        .feeding_observation()
                        .is_some_and(|feeding| feeding.player == player)
            });
            if player == 0 {
                harvests.push(game.state.round_context.harvest_id.unwrap());
            }
            if round == 9 && player == 1 {
                assert_eq!(game.state.players[1].inventory[&Good::Clay], 1);
                reject(
                    &mut game,
                    Command::ConvertCard {
                        player: 1,
                        card: CardId::PotteryMaker,
                        recipe_index: 0,
                        units: 2,
                    },
                );
            }
            let command = Command::FeedWithClay {
                player,
                source,
                worker: WorkerRef::Family { index: 0 },
                food: 2,
            };
            apply(&mut game, command);
            reject(
                &mut game,
                Command::FeedWithClay {
                    player,
                    source,
                    worker: WorkerRef::Family { index: 1 },
                    food: 0,
                },
            );
            until_reserved(&mut game, &reserved, |game| {
                game.feeding_observation()
                    .is_some_and(|feeding| feeding.player == player + 1)
            });
            reject(
                &mut game,
                Command::FeedWithClay {
                    player,
                    source,
                    worker: WorkerRef::Family { index: 1 },
                    food: 0,
                },
            );
            count += 1;
            assert_eq!(wall_payments(&game).len(), count);
            assert_eq!(
                game.stored_card_goods_observations()[0].goods,
                goods(&[(Good::Clay, count as u32)])
            );
            let scores = game.calculate_outcome().scores;
            assert_eq!(scores[1].cards, (count / 2) as i64);
            assert_eq!(scores[0].cards, 0);
        }
        if round == 7 {
            until_reserved(&mut game, &reserved, |game| ready(game, 8, 1));
            let before_purchase_attempt = game.state.clone();
            place(
                &mut game,
                1,
                WorkerRef::Family { index: 0 },
                "major_or_minor",
                &reserved,
            );
            until_reserved(&mut game, &reserved, action_choice);
            assert_eq!(game.state.players[1].inventory[&Good::Clay], 1);
            assert!(
                game.card_choices_for_card_at(1, "major_or_minor", CardId::Fireplace2)
                    .is_empty()
            );
            let inventory = game.state.players[1].inventory.clone();
            let stored = game.stored_card_goods_observations();
            reject(
                &mut game,
                Command::ChooseCard {
                    player: 1,
                    card: CardId::Fireplace2,
                    cost: CostChoice::Resources,
                },
            );
            assert!(
                action_choice(&game),
                "an unaffordable choice must leave the card choice open"
            );
            assert_eq!(game.state.players[1].inventory, inventory);
            assert_eq!(game.stored_card_goods_observations(), stored);
            assert!(
                game.state
                    .card_table
                    .major_supply()
                    .contains(&CardId::Fireplace2)
            );
            assert!(
                !game
                    .state
                    .card_table
                    .owned(1)
                    .unwrap()
                    .contains(&CardId::Fireplace2)
            );
            apply(&mut game, Command::Undo { player: 1 });
            assert!(game.state == before_purchase_attempt);
            place(
                &mut game,
                1,
                WorkerRef::Family { index: 0 },
                "reed_bank",
                &reserved,
            );
            until_reserved(&mut game, &reserved, settled);
        }
    }
    assert_ne!(harvests[0], harvests[1]);
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), None);
    assert_eq!(game.state.players[1].inventory.get(&Good::Clay), None);
    let body = (*wall_payments(&game)[0]).clone();
    // Duplicate evidence is a snapshot robustness check, not another payment.
    game.state.lifecycle_trace.push(body);
    assert_eq!(
        game.stored_card_goods_observations()[0].goods,
        goods(&[(Good::Clay, 4)])
    );
    assert_eq!(game.calculate_outcome().scores[1].cards, 2);
}

#[test]
fn cz_individual_feeding_wall_has_no_food_receipt_and_keeps_exhaustion_relief() {
    for (stock, paid, begging) in [(0, 0, 1), (1, 0, 2), (1, 1, 0)] {
        let mut game = fixture(4, &[CardId::LovableVagabond], &[CardId::HungerWall]);
        activate(&mut game, 0, CardId::LovableVagabond);
        activate(&mut game, 1, CardId::HungerWall);
        game.state.players[0].inventory = goods(&[(Good::Clay, 1), (Good::Food, stock)]);
        place(
            &mut game,
            0,
            WorkerRef::Family { index: 0 },
            "p5_wood_4",
            &["grain_seeds"],
        );
        until_reserved(&mut game, &["grain_seeds"], settled);
        place(
            &mut game,
            0,
            WorkerRef::Family { index: 1 },
            "grain_seeds",
            &["grain_seeds"],
        );
        until(&mut game, settled);
        feeding(&mut game, 0);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            stock
        );
        let trace_start = game.state.lifecycle_trace.len();
        let source = game.hunger_wall_source().unwrap();
        apply(
            &mut game,
            Command::FeedWithClay {
                player: 0,
                source,
                worker: WorkerRef::Family { index: 0 },
                food: paid,
            },
        );
        feeding(&mut game, 1);
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            stock - paid
        );
        assert_eq!(game.state.players[0].begging, begging);
        assert!(
            game.state.lifecycle_trace[trace_start..]
                .iter()
                .all(|event| !matches!(
                    event.operation.target.as_str(),
                    "goods-receive" | "goods-convert"
                ))
        );
        assert!(
            game.state.lifecycle_trace[trace_start..]
                .iter()
                .all(|event| !matches!(event.result, Some(LifecycleResult::AbilityReceipt { .. })))
        );
        let result = game.state.lifecycle_trace[trace_start..]
            .iter()
            .find(|event| {
                event.boundary.is_none()
                    && matches!(event.result, Some(LifecycleResult::Feeding { .. }))
            })
            .unwrap();
        assert!(
            matches!(result.result, Some(LifecycleResult::Feeding { required: 2, paid: actual_paid, begging: actual_begging }) if actual_paid == paid && actual_begging == begging)
        );
    }
}

#[test]
fn cz_individual_feeding_normal_e_cz_deal_first_harvest_all_viewers_save_retry_and_undo() {
    let decks = vec![Deck::E, Deck::Cz];
    let seed = (0..4_096)
        .find(|&seed| {
            let hand = &setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0];
            [CardId::Thatcher, CardId::Bible, CardId::HungerWall]
                .iter()
                .all(|card| hand.contains(card))
        })
        .expect("bounded E+Cz hand containing both minors and a quiet occupation");
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    for (round, worker, space, card, reserved) in [
        (1, 0, "p5_clay_3", None, "starting_player"),
        (
            1,
            1,
            "starting_player",
            Some(CardId::HungerWall),
            "starting_player",
        ),
        (2, 0, "forest", None, "occupation"),
        (2, 1, "occupation", Some(CardId::Thatcher), "occupation"),
        (3, 0, "starting_player", Some(CardId::Bible), "p5_clay_3"),
        (3, 1, "p5_clay_3", None, "p5_clay_3"),
        (4, 0, "grain_seeds", None, "p5_clay_3"),
        (4, 1, "p5_clay_3", None, "p5_clay_3"),
    ] {
        until_reserved(&mut game, &[reserved], |game| ready(game, round, 0));
        if let Some(card) = card {
            play(&mut game, 0, worker, space, card, &[reserved]);
        } else {
            place(
                &mut game,
                0,
                WorkerRef::Family { index: worker },
                space,
                &[reserved],
            );
            until_reserved(&mut game, &[reserved], settled);
        }
    }
    feeding(&mut game, 0);
    assert_eq!(needs(&game, 0), vec![1, 2]);
    let before = game.state.clone();
    let source = game.hunger_wall_source().unwrap();
    let command = Command::FeedWithClay {
        player: 0,
        source,
        worker: WorkerRef::Family { index: 1 },
        food: 1,
    };
    let decision = game.record_decision(&command).unwrap().unwrap();
    assert_eq!(decision.resolve(&game).unwrap(), command);
    let public = serde_json::to_value(&decision).unwrap();
    assert_eq!(public["source_card"], "107023");
    assert!(public.get("source").is_none());
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    saved.validate().unwrap();
    let receipt = game.apply("normal-wall-feed", command.clone()).unwrap();
    let selected = game.clone();
    assert_eq!(
        game.apply("normal-wall-feed", command.clone()).unwrap(),
        receipt
    );
    assert!(game == selected);
    assert_eq!(saved.apply("normal-wall-feed", command).unwrap(), receipt);
    feeding(&mut game, 1);
    feeding(&mut saved, 1);
    assert!(game == saved);
    game.validate().unwrap();
    let record = game.record();
    assert!(
        record
            .commands
            .iter()
            .any(|decision| matches!(decision.command, RecordDecision::FeedWithClay { .. }))
    );
    let replay = record.replay().unwrap();
    assert!(replay.game().state == game.state);
    assert!(replay.record() == record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert!(
            replay.observe(viewer).unwrap() == live,
            "viewer {viewer}: public replay differs"
        );
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert!(game.state == before);
    assert!(game.stored_card_goods_observations().is_empty());
    game.validate().unwrap();
}
