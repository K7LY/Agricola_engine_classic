use super::*;
use rounds::LifecycleEffect;
use worker_availability::WorkerAvailability;

fn hero() -> CardId {
    CardId::try_from(107005).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("hero-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

fn reject(game: &mut Game, command: Command) {
    let before = game.clone();
    assert!(game.apply("rejected-hero", command).is_err());
    assert!(game == &before, "rejected operation must be atomic");
}

fn settled(game: &Game) -> bool {
    game.state.pending.is_none()
        && game.state.lifecycle.is_empty()
        && game.state.timing_frames.is_empty()
}

fn stage(game: &Game, expected: Stage) -> bool {
    game.state.lifecycle.is_empty()
        && game.timing_observation().is_none()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == expected)
}

fn progress(game: &mut Game) {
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
            if pending.stage == Stage::FamilyGrowthChoice {
                let destinations = game.pending_growth_destinations(pending);
                assert!(
                    !destinations.is_empty(),
                    "growth must retain a legal destination"
                );
                let command = if destinations.len() == 1 {
                    Command::Advance
                } else {
                    Command::ChooseFamilyGrowthDestination {
                        player: pending.player,
                        destination: FamilyGrowthDestination::Supply,
                    }
                };
                apply(game, command);
                return;
            }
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
                        wood_carver: None,
                        decline_hedge_keeper: false,
                        renovation_cost: None,
                    },
                    "p5_build_room_or_traveling_players" => {
                        Command::ChooseTravelingPlayers { player }
                    }
                    _ => Command::FinishAction { player },
                };
                apply(game, command);
                return;
            }
        } else if game.state.phase == Phase::Work {
            let player = game.state.current_player.expect("work player");
            let person = game.state.players[player]
                .people()
                .into_iter()
                .find(|&person| {
                    game.person_availability(player, person)
                        .unwrap()
                        .is_available()
                })
                .expect("an actual person for cheap filler");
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
                "stone_1",
                "stone_2",
                "vegetable",
                "plow_field",
                "p5_build_room_or_traveling_players",
            ] {
                if !game
                    .state
                    .spaces
                    .iter()
                    .any(|candidate| candidate.id == space)
                    || !game.space_occupants(space).is_empty()
                {
                    continue;
                }
                let command = match person {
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
                };
                if game
                    .apply(&format!("hero-filler-{}", game.ledger.len()), command)
                    .is_ok()
                {
                    return;
                }
            }
            panic!(
                "no cheap empty space in round {} for player {player}",
                game.state.round
            );
        }
    }
    apply(game, Command::Advance);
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
        "Hero boundary: round {}, phase {:?}, player {:?}, stage {:?}",
        game.state.round,
        game.state.phase,
        game.state.current_player,
        game.state.pending.as_ref().map(|pending| pending.stage)
    );
}

fn activate(game: &mut Game, player: usize, card: CardId) -> u64 {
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
            game.state.round,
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
    event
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

fn fixture(room: bool, extra: &[CardId]) -> Game {
    fixture_at(room, extra, 0)
}

fn fixture_at(room: bool, extra: &[CardId], starting: usize) -> Game {
    let mut game = Game::new(7, starting).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = std::iter::once(hero())
        .chain(extra.iter().copied())
        .collect();
    hands[1] = vec![CardId::Cook];
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 40)]);
    }
    game.state.players[0].inventory = goods(&[
        (Good::Food, 40),
        (Good::Wood, 20),
        (Good::Reed, 15),
        (Good::Clay, 10),
        (Good::Boar, 2),
    ]);
    if room {
        add_room(&mut game, 0);
    }
    activate(&mut game, 0, hero());
    game
}

fn hero_command(game: &Game) -> Option<Command> {
    game.during_ability_sources()
        .into_iter()
        .find(|(owner, card, _)| *owner == 0 && *card == hero())
        .map(|(player, _, key)| Command::ChooseEffect { player, key })
}

fn place(game: &mut Game, player: usize, space: &str) {
    until(game, |game| {
        settled(game)
            && game.state.current_player == Some(player)
            && game.has_available_family(player)
    });
    let worker = (0..game.state.players[player].workers.len())
        .find(|&worker| {
            game.worker_availability(player, worker)
                .unwrap()
                .is_available()
        })
        .expect("available actual family");
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}

fn real_delayed_guest_fixture(guest_owner: usize, adoption: bool) -> (Game, Command) {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0].push(hero());
    if adoption {
        hands[0].push(CardId::AdoptiveParents);
    }
    hands[guest_owner].push(CardId::Keg);
    game.state.card_table = CardTable::new(hands).unwrap();
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 40), (Good::Wood, 2)]);
    }
    game.state.players[0].inventory = goods(&[
        (Good::Food, 40),
        (Good::Wood, 6),
        (Good::Reed, 2),
        (Good::Boar, 1),
    ]);
    add_room(&mut game, 0);
    activate(&mut game, 0, hero());
    if adoption {
        activate(&mut game, 0, CardId::AdoptiveParents);
    }
    let growth = hero_command(&game).expect("actual live key before the guest offer");
    place(&mut game, guest_owner, "forest");
    until(&mut game, settled);
    place(&mut game, guest_owner, "starting_player");
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    apply(
        &mut game,
        Command::ChooseCard {
            player: guest_owner,
            card: CardId::Keg,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| game.delayed_guest_offer().is_some());
    (game, growth)
}

fn grow_at_real_delayed_guest_offer(guest_owner: usize) {
    let (mut game, growth) = real_delayed_guest_fixture(guest_owner, false);
    let offer = game.delayed_guest_offer().unwrap();
    assert_eq!(offer.0, guest_owner);
    let pending = game.state.pending.clone();
    let lifecycle = game.state.lifecycle.clone();
    let actor = game.state.current_player;
    let guests = game.state.players[guest_owner].guest_workers.clone();
    let boar_before = game.state.players[0]
        .inventory
        .get(&Good::Boar)
        .copied()
        .unwrap_or(0);
    assert_eq!(boar_before, 1);
    let guest_choices: Vec<_> = game
        .legal_actions()
        .into_iter()
        .filter(|command| matches!(command, Command::ChooseDelayedGuest { .. }))
        .collect();
    assert!(
        hero_command(&game).is_some(),
        "a guest decision is a settled Game.During window"
    );
    assert!(
        game.legal_actions_for(0).unwrap().contains(&growth),
        "the live Hero operation must coexist with the real delayed guest decision"
    );
    apply(&mut game, growth);
    until(&mut game, |game| {
        game.delayed_guest_offer() == Some(offer)
            && offspring::counts(game.completed_family_growths()) == [1, 0, 0, 0, 0]
    });
    assert_eq!(game.state.pending, pending);
    assert_eq!(game.state.lifecycle, lifecycle);
    assert_eq!(game.state.current_player, actor);
    assert_eq!(game.state.players[guest_owner].guest_workers, guests);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Boar)
            .copied()
            .unwrap_or(0),
        boar_before - 1
    );
    assert_eq!(hero_payments(&game).len(), 1);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(
        game.legal_actions()
            .into_iter()
            .filter(|command| matches!(command, Command::ChooseDelayedGuest { .. }))
            .collect::<Vec<_>>(),
        guest_choices
    );
    let use_guest = guest_owner == 0;
    apply(
        &mut game,
        Command::ChooseDelayedGuest {
            player: offer.0,
            guest: offer.1,
            use_guest,
        },
    );
    assert_eq!(
        game.state.players[guest_owner].guest_workers[offer.1].use_decision,
        if use_guest {
            worker_availability::GuestUseDecision::Accepted
        } else {
            worker_availability::GuestUseDecision::Declined
        }
    );
}

#[test]
fn cz_hero_during_own_real_delayed_guest_offer_restores_and_accepts() {
    grow_at_real_delayed_guest_offer(0);
}

#[test]
fn cz_hero_during_foreign_real_delayed_guest_offer_restores_and_declines() {
    grow_at_real_delayed_guest_offer(1);
}

fn deactivate_hero_for_stale_source_test(game: &mut Game) {
    let activation = game.state.card_table.activation(hero()).unwrap().event_id;
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(0, hero(), activation, cause)
        .unwrap();
}

#[test]
fn cz_hero_printed_definition_receives_three_food_at_ordinary_occupation_fee() {
    let card = cards::card(hero()).unwrap();
    assert_eq!(card.kind, cards::CardKind::Occupation);
    assert_eq!(card.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(card.prerequisite, cards::Prerequisite::None);
    assert_eq!(card.printed_points, 0);
    assert_eq!(cards::metadata(hero()).min_players, Some(1));
    assert_eq!(
        cards::on_play(hero(), 1).unwrap(),
        vec![cards::Effect::Receive {
            source: hero(),
            goods: goods(&[(Good::Food, 3)]),
        }]
    );
}

#[test]
fn cz_hero_stale_source_at_paid_growth_choice_exposes_no_destination() {
    let mut game = fixture(true, &[]);
    let command = hero_command(&game).unwrap();
    apply(&mut game, command);
    until(&mut game, |game| stage(game, Stage::FamilyGrowthChoice));
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    // A stale snapshot at this boundary must not retain an already quoted destination.
    deactivate_hero_for_stale_source_test(&mut game);
    assert!(
        game.pending_growth_destinations(game.state.pending.as_ref().unwrap())
            .is_empty()
    );
    reject(
        &mut game,
        Command::ChooseFamilyGrowthDestination {
            player: 0,
            destination: FamilyGrowthDestination::Supply,
        },
    );
    reject(&mut game, Command::Advance);
}

fn hero_payments(game: &Game) -> Vec<&rounds::LifecycleEvent> {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!((&event.subject, &event.result),
            (Some(LifecycleSubject::AbilityPayment { source, goods: paid }),
             Some(LifecycleResult::Payment { goods: result }))
                if source.card() == hero() && paid == &goods(&[(Good::Boar, 1)]) && paid == result)
        })
        .collect()
}

fn births(game: &Game) -> Vec<&FamilyGrowthFact> {
    game.state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::FamilyGrowBody)
        .filter_map(|entry| entry.family.as_ref())
        .collect()
}

fn pay_body(game: &Game) -> bool {
    game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(&step.effect, LifecycleEffect::PayAbility { source, .. } if source.card() == hero())
    })
}

fn key(game: &Game, card: CardId) -> Option<(usize, BoundaryKey)> {
    let timing = game.timing_observation()?;
    timing
        .choices
        .iter()
        .find(|choice| choice.source_card == card)
        .map(|choice| (timing.player, choice.key))
}

fn choose_effect(game: &mut Game, card: CardId) {
    let (player, key) = key(game, card).expect("actual source timing choice");
    apply(game, Command::ChooseEffect { player, key });
}

fn begin_card(game: &mut Game, player: usize, space: &str, card: CardId) {
    place(game, player, space);
    until(game, |game| stage(game, Stage::ActionChoice));
    apply(
        game,
        Command::ChooseCard {
            player,
            card,
            cost: CostChoice::Resources,
        },
    );
}

fn play(game: &mut Game, player: usize, space: &str, card: CardId) {
    begin_card(game, player, space, card);
    until(game, settled);
}

fn grow(game: &mut Game) {
    let pending = game.state.pending.clone();
    let lifecycle = game.state.lifecycle.clone();
    let timing_frames = game.state.timing_frames.clone();
    let actor = game.state.current_player;
    let before = offspring::counts(game.completed_family_growths())[0];
    let command = hero_command(game).expect("live Hero growth opportunity");
    apply(game, command);
    until(game, |game| {
        offspring::counts(game.completed_family_growths())[0] > before
            && game.state.pending == pending
            && game.state.lifecycle == lifecycle
            && game.state.timing_frames == timing_frames
    });
    assert_eq!(
        game.state.current_player,
        actor,
        "completed growth must restore the parent actor after all timing frames close: phase {:?}, timing frames {}, ordinary people {}",
        game.state.phase,
        game.state.timing_frames.len(),
        game.has_ordinary_people()
    );
}

#[test]
fn cz_hero_workerless_growth_pays_one_boar_once_without_action_use_or_placement() {
    let mut game = fixture(true, &[CardId::Clapper]);
    activate(&mut game, 0, CardId::Clapper);
    let cell = game.state.players[0].farm.legal_field_cells()[0];
    let (farm, _) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            cells: vec![cell],
            source: PlowSource::Ordinary,
        })
        .unwrap();
    let (farm, _) = farm
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap();
    game.state.players[0].farm = farm;
    let initial = game.state.clone();
    let activation = game.state.card_table.activation(hero()).unwrap().event_id;
    let command = hero_command(&game).unwrap();
    reject(
        &mut game,
        match command.clone() {
            Command::ChooseEffect { key, .. } => Command::ChooseEffect { player: 1, key },
            _ => unreachable!(),
        },
    );
    apply(&mut game, command.clone());
    until(&mut game, pay_body);
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&2));
    assert!(births(&game).is_empty());
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let paid = game.apply("hero-boar-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("hero-boar-body", Command::Advance).unwrap(),
        paid
    );
    assert!(game == once);
    restored.apply("hero-boar-body", Command::Advance).unwrap();
    assert!(game == restored);
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert_eq!(hero_payments(&game).len(), 1);
    until(&mut game, |game| stage(game, Stage::FamilyGrowBody));
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let born = game.apply("hero-growth-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("hero-growth-body", Command::Advance).unwrap(),
        born
    );
    assert!(game == once);
    saved.apply("hero-growth-body", Command::Advance).unwrap();
    until(&mut game, settled);
    until(&mut saved, settled);
    assert!(game == saved);
    assert_eq!(game.state.players[0].workers, vec![None, None, None]);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    assert_eq!(births(&game).len(), 1);
    assert_eq!(
        births(&game)[0].origin,
        FamilyGrowthOrigin::CardEffect { source: hero() }
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(game.state.spaces, initial.spaces);
    assert_eq!(game.state.current_player, initial.current_player);
    assert_eq!(
        game.state.players[0].farm, initial.players[0].farm,
        "Clapper does not add a crop"
    );
    assert!(game.state.trace.iter().all(|entry| {
        !matches!(
            entry.stage,
            Stage::WorkerPlaceBody | Stage::ActionUseBody | Stage::CardBody
        ) && entry
            .action_use
            .as_ref()
            .is_none_or(|fact| fact.placement.is_none() && fact.movement.is_none())
    }));
    let payment = hero_payments(&game)[0];
    assert_eq!(payment.operation.target, "goods-pay");
    assert!(payment.action_cause.is_none());
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.operation.event_id == payment.operation.event_id)
            .map(|event| event.boundary)
            .collect::<Vec<_>>(),
        vec![Some(Boundary::Before), None, Some(Boundary::After)]
    );
    assert!(
        hero_command(&game).is_none(),
        "the remaining pig cannot fund a second use"
    );
    reject(&mut game, command);
    apply(&mut game, Command::Undo { player: 0 });
    assert!(
        game.state == initial,
        "Undo restores the paid pig, birth and one-use qualification"
    );
    assert!(hero_command(&game).is_some());
}

#[test]
fn cz_hero_requires_boar_room_and_a_live_source_before_selection() {
    assert!(hero_command(&fixture(false, &[])).is_none());
    let mut no_pig = fixture(true, &[]);
    no_pig.state.players[0].inventory.remove(&Good::Boar);
    assert!(hero_command(&no_pig).is_none());
    let mut inactive = fixture(true, &[]);
    let command = hero_command(&inactive).unwrap();
    deactivate_hero_for_stale_source_test(&mut inactive);
    assert!(hero_command(&inactive).is_none());
    reject(&mut inactive, command);
}

#[test]
fn cz_hero_payment_body_rechecks_its_active_source_and_identity_atomically() {
    let mut game = fixture(true, &[]);
    let command = hero_command(&game).unwrap();
    apply(&mut game, command);
    until(&mut game, pay_body);
    for fault in 0..4 {
        let mut stale = game.clone();
        if fault == 0 {
            deactivate_hero_for_stale_source_test(&mut stale);
        } else {
            let LifecycleEffect::PayAbility { player, source, .. } =
                &mut stale.state.lifecycle.front_mut().unwrap().effect
            else {
                unreachable!()
            };
            match fault {
                1 => *player = 1,
                2 => {
                    source.source = crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            activation_event_id: source.activation_event_id() + 10_000,
                            ..source.source.physical()
                        },
                    }
                }
                _ => source.trigger_event_id += 10_000,
            }
        }
        reject(&mut stale, Command::Advance);
        assert_eq!(stale.state.players[0].inventory.get(&Good::Boar), Some(&2));
        assert_eq!(
            offspring::counts(stale.completed_family_growths()),
            [0; PLAYER_COUNT]
        );
    }
}

#[test]
fn cz_hero_growth_body_rechecks_source_after_successful_boar_payment() {
    let mut game = fixture(true, &[]);
    let command = hero_command(&game).unwrap();
    apply(&mut game, command);
    until(&mut game, |game| stage(game, Stage::FamilyGrowBody));
    assert_eq!(hero_payments(&game).len(), 1);
    for fault in 0..3 {
        let mut stale = game.clone();
        match fault {
            0 => deactivate_hero_for_stale_source_test(&mut stale),
            1 => stale.state.players[0].farm = farm::Farm::default(),
            _ => {
                let PendingCompletion::TimingEffect { frame_id, .. } =
                    &mut stale.state.pending.as_mut().unwrap().completion
                else {
                    unreachable!()
                };
                *frame_id += 10_000;
            }
        }
        reject(&mut stale, Command::Advance);
        assert_eq!(stale.state.players[0].inventory.get(&Good::Boar), Some(&1));
        assert_eq!(hero_payments(&stale).len(), 1);
        assert_eq!(
            offspring::counts(stale.completed_family_growths()),
            [0; PLAYER_COUNT]
        );
    }
}

#[test]
fn cz_hero_normal_e_cz_deal_food_receipt_save_retry_undo_and_record() {
    let decks = vec![Deck::E, Deck::Cz];
    let seed = (0..2_048)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &decks, None)
                .unwrap()
                .hands[0]
                .contains(&hero())
        })
        .expect("bounded normal E+Cz deal");
    for space in ["occupation", "p5_occupation_or_family_growth"] {
        let mut game = Game::with_decks(seed, 0, decks.clone()).unwrap();
        let initial = game.state.clone();
        let food = game.state.players[0].inventory[&Good::Food];
        let fee = game.occupation_fee(0, space).unwrap();
        begin_card(&mut game, 0, space, hero());
        until(&mut game, |game| {
            game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(step.effect, LifecycleEffect::ReceiveImmediateCard { card, .. } if card == hero())
        })
        });
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - fee);
        let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        saved.validate().unwrap();
        let receipt = game.apply("normal-hero-food", Command::Advance).unwrap();
        let once = game.clone();
        assert_eq!(
            game.apply("normal-hero-food", Command::Advance).unwrap(),
            receipt
        );
        assert!(game == once);
        saved.apply("normal-hero-food", Command::Advance).unwrap();
        until(&mut game, settled);
        until(&mut saved, settled);
        assert!(game == saved);
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - fee + 3);
        let received: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| {
            event.boundary.is_none() && matches!(&event.result,
                Some(LifecycleResult::ImmediateCardReceipt { card, from: GoodsSource::GeneralStock, goods: bundle, .. })
                    if *card == hero() && bundle == &goods(&[(Good::Food, 3)]))
        }).collect();
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].actor, Some(0));
        assert_eq!(received[0].action_cause.unwrap().player, 0);
        let activation = game.state.card_table.activation(hero()).unwrap().event_id;
        assert_eq!(received[0].operation.parent_event_id, Some(activation));
        game.validate().unwrap();
        let record = game.record();
        let replay = record.replay().unwrap();
        assert!(
            replay.game().state == game.state,
            "exact normal state replay"
        );
        assert!(replay.record() == record, "exact public record replay");
        for viewer in 0..PLAYER_COUNT {
            let mut live = game.observe(viewer).unwrap();
            live.undo_available_for = None;
            live.undo_barrier_warning = None;
            assert!(
                replay.observe(viewer).unwrap() == live,
                "viewer {viewer}: gameplay replay differs"
            );
        }
        apply(&mut game, Command::Undo { player: 0 });
        assert!(game.state == initial);
        game.validate().unwrap();
    }
}

#[test]
fn cz_hero_actual_snitch_flip_preserves_physical_card_but_disables_new_growth() {
    let mut game = fixture(true, &[CardId::Snitch]);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    let stale_choice = hero_command(&game).unwrap();
    let activation = game.state.card_table.activation(hero()).unwrap().event_id;
    let food = game.state.players[0].inventory[&Good::Food];
    let fee = game.occupation_fee(0, "occupation").unwrap();
    begin_card(&mut game, 0, "occupation", CardId::Snitch);
    until(&mut game, |game| key(game, CardId::Snitch).is_some());
    let (player, key) = key(&game, CardId::Snitch).unwrap();
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::DeactivateOccupation {
                card: hero(),
                goods: goods(&[(Good::Food, 5)]),
            },
        },
    );
    until(&mut game, settled);
    assert!(game.state.card_table.owned(0).unwrap().contains(&hero()));
    assert!(
        !game
            .state
            .card_table
            .active_owned(0)
            .unwrap()
            .contains(&hero())
    );
    assert_eq!(
        game.state.card_table.activation(hero()).unwrap().event_id,
        activation
    );
    assert_eq!(game.state.card_table.occupation_count(0).unwrap(), 2);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - fee + 5);
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert!(hero_command(&game).is_none());
    reject(&mut game, stale_choice);
    assert!(hero_payments(&game).is_empty());
    assert!(births(&game).is_empty());
}

#[test]
fn cz_hero_twins_adoption_and_lover_are_actual_births_for_nicholas() {
    let mut game = fixture(
        true,
        &[
            CardId::MotherOfTwins,
            CardId::AdoptiveParents,
            CardId::Lover,
            CardId::Nicholas,
        ],
    );
    game.state.players[0].inventory.insert(Good::Boar, 1);
    activate(&mut game, 0, CardId::MotherOfTwins);
    activate(&mut game, 0, CardId::AdoptiveParents);
    let food = game.state.players[0].inventory[&Good::Food];
    let command = hero_command(&game).unwrap();
    apply(&mut game, command);
    until(&mut game, |game| key(game, CardId::MotherOfTwins).is_some());
    choose_effect(&mut game, CardId::MotherOfTwins);
    until(&mut game, |game| {
        key(game, CardId::AdoptiveParents).is_some()
    });
    assert_eq!(births(&game).len(), 1);
    assert_eq!(births(&game)[0].newborn_workers, vec![2, 3]);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [2, 0, 0, 0, 0]
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 3);
    let (player, key) = key(&game, CardId::AdoptiveParents).unwrap();
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::AdoptNewborns { workers: vec![2] },
        },
    );
    until(&mut game, settled);
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    assert_eq!(
        game.worker_availability(0, 3).unwrap(),
        WorkerAvailability::Newborn
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 4);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [2, 0, 0, 0, 0]
    );
    play(&mut game, 0, "occupation", CardId::Lover);
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert_eq!(births(&game).len(), 2);
    assert_eq!(
        births(&game)[1].origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::Lover
        }
    );
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [3, 0, 0, 0, 0]
    );
    play(
        &mut game,
        0,
        "p5_occupation_or_family_growth",
        CardId::Nicholas,
    );
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| {
            if event.boundary.is_some() {
                return None;
            }
            match &event.result {
                Some(LifecycleResult::ImmediateCardReceipt {
                    card: CardId::Nicholas,
                    from: GoodsSource::GeneralStock,
                    goods,
                    ..
                }) => Some((event.actor.unwrap(), goods.clone())),
                _ => None,
            }
        })
        .collect();
    assert_eq!(
        receipts,
        vec![
            (0, goods(&[(Good::Food, 3)])),
            (1, goods(&[(Good::Vegetable, 1)])),
            (2, goods(&[(Good::Vegetable, 1)])),
            (3, goods(&[(Good::Vegetable, 1)])),
            (4, goods(&[(Good::Vegetable, 1)])),
        ]
    );
    assert_eq!(hero_payments(&game).len(), 1);
}

#[test]
fn cz_hero_farm_steward_supplies_one_room_exemption_on_success() {
    let mut game = fixture(false, &[CardId::FarmSteward]);
    let activation = activate(&mut game, 0, CardId::FarmSteward);
    let (farm, cost) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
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
    assert_eq!(births(&game).len(), 1);
    assert!(!births(&game)[0].requires_room);
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert!(hero_command(&game).is_none());
}

#[test]
fn cz_hero_real_reed_hut_reserves_a_disc_and_interrupted_family_cannot_admit_it() {
    for twins in [false, true] {
        let mut game = fixture(
            false,
            &[CardId::ReedHut, CardId::Lover, CardId::MotherOfTwins],
        );
        for _ in 0..3 {
            add_room(&mut game, 0);
        }
        if twins {
            activate(&mut game, 0, CardId::MotherOfTwins);
        }
        play(&mut game, 0, "starting_player", CardId::ReedHut);
        assert!(game.state.players[0].reed_hut_resident.is_some());
        assert_eq!(
            offspring::counts(game.completed_family_growths()),
            [0; PLAYER_COUNT]
        );
        let cached = hero_command(&game).unwrap();
        begin_card(&mut game, 0, "occupation", CardId::Lover);
        until(&mut game, |game| stage(game, Stage::FamilyGrowthChoice));
        apply(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination: FamilyGrowthDestination::Supply,
            },
        );
        if twins {
            until(&mut game, |game| key(game, CardId::MotherOfTwins).is_some());
            choose_effect(&mut game, CardId::MotherOfTwins);
        }
        until(&mut game, settled);
        assert_eq!(
            game.state.players[0].workers.len(),
            if twins { 4 } else { 3 }
        );
        place(&mut game, 0, "plow_field");
        until(&mut game, |game| stage(game, Stage::ActionChoice));
        let parent = game.state.pending.clone();
        let resident = game.state.players[0].reed_hut_resident.clone();
        let previous_births = offspring::counts(game.completed_family_growths())[0];
        if twins {
            assert!(
                hero_command(&game).is_none(),
                "four family plus the real resident use all five discs"
            );
            reject(&mut game, cached);
            continue;
        }
        let command = hero_command(&game).unwrap();
        apply(&mut game, command);
        until(&mut game, |game| stage(game, Stage::FamilyGrowthChoice));
        assert_eq!(
            game.pending_growth_destinations(game.state.pending.as_ref().unwrap()),
            vec![FamilyGrowthDestination::Supply]
        );
        reject(
            &mut game,
            Command::ChooseFamilyGrowthDestination {
                player: 0,
                destination: FamilyGrowthDestination::ReedHutResident,
            },
        );
        until(&mut game, |game| {
            game.state.pending == parent && game.state.lifecycle.is_empty()
        });
        assert_eq!(
            offspring::counts(game.completed_family_growths())[0],
            previous_births + 1
        );
        assert_eq!(game.state.players[0].workers[3], None);
        assert_eq!(
            game.state.players[0].workers[0].as_deref(),
            Some("plow_field")
        );
        assert_eq!(game.state.players[0].reed_hut_resident, resident);
        assert!(births(&game).last().unwrap().reed_hut_admission.is_none());
    }
}

#[test]
fn cz_hero_five_actual_family_members_leave_no_unused_supply_disc() {
    let mut game = fixture(false, &[CardId::Lover, CardId::MotherOfTwins]);
    for _ in 0..3 {
        add_room(&mut game, 0);
    }
    activate(&mut game, 0, CardId::MotherOfTwins);
    set_current_round_space_for_test(&mut game, "family_growth_without_room");
    begin_card(&mut game, 0, "occupation", CardId::Lover);
    until(&mut game, |game| key(game, CardId::MotherOfTwins).is_some());
    choose_effect(&mut game, CardId::MotherOfTwins);
    until(&mut game, settled);
    assert_eq!(game.state.players[0].workers.len(), 4);
    place(&mut game, 0, "family_growth_without_room");
    until(&mut game, settled);
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [3, 0, 0, 0, 0]
    );
    assert!(
        game.state.players[0]
            .inventory
            .get(&Good::Boar)
            .copied()
            .unwrap_or(0)
            > 0
    );
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: game.state.card_table.activation(hero()).unwrap().event_id
        }),
        0
    );
    assert!(hero_command(&game).is_none());
}

#[test]
fn cz_hero_during_foreign_occupation_choice_restores_actor_pending_and_human_undo() {
    let mut game = fixture(true, &[]);
    place(&mut game, 0, "forest");
    until(&mut game, settled);
    place(&mut game, 1, "occupation");
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    let initial = game.state.clone();
    let pending = game.state.pending.clone();
    let choice = Command::ChooseCard {
        player: 1,
        card: CardId::Cook,
        cost: CostChoice::Resources,
    };
    assert!(game.legal_actions_for(1).unwrap().contains(&choice));
    grow(&mut game);
    assert!(game.state.pending == pending);
    assert_eq!(game.state.current_player, Some(1));
    assert!(game.legal_actions_for(1).unwrap().contains(&choice));
    assert_eq!(game.state.players[0].workers[0].as_deref(), Some("forest"));
    assert_eq!(
        game.state.players[1].workers[0].as_deref(),
        Some("occupation")
    );
    assert_eq!(game.state.players[0].workers[2], None);
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert!(
        undone.state == initial,
        "Undo restores the exact foreign occupation decision"
    );
    apply(&mut game, choice);
    until(&mut game, settled);
}

#[test]
fn cz_hero_real_lasso_second_placement_is_resumed_without_a_third_placement() {
    let mut game = fixture(true, &[CardId::Lasso]);
    activate(&mut game, 0, CardId::Lasso);
    set_current_round_space_for_test(&mut game, "wild_boar");
    place(&mut game, 0, "wild_boar");
    until(&mut game, |game| stage(game, Stage::Handoff));
    let second = Command::Place {
        player: 0,
        worker: 1,
        space: "plow_field".into(),
    };
    assert!(game.person_pair_placement_actions().contains(&second));
    apply(&mut game, second);
    until(&mut game, |game| stage(game, Stage::ActionChoice));
    assert!(matches!(
        game.state.pending.as_ref().unwrap().completion,
        PendingCompletion::PersonPairSecond { .. }
    ));
    let pending = game.state.pending.clone();
    let placed = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
        .count();
    assert_eq!(placed, 2);
    grow(&mut game);
    assert!(game.state.pending == pending);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        placed
    );
    assert_eq!(
        game.state.players[0].workers[1].as_deref(),
        Some("plow_field")
    );
    assert_eq!(game.state.players[0].workers[2], None);
    until(&mut game, settled);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
}

#[test]
fn cz_hero_before_feeding_birth_is_fed_as_one_and_matures_next_round() {
    let mut game = fixture(true, &[]);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    until(&mut game, |game| {
        game.state.round == 4 && game.state.phase == Phase::WorkPhaseComplete
    });
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [0; PLAYER_COUNT]
    );
    grow(&mut game);
    until(&mut game, |game| {
        game.feeding_observation()
            .is_some_and(|feeding| feeding.player == 0)
    });
    assert_eq!(game.feeding_observation().unwrap().required, 5);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2]));
    until(&mut game, |game| {
        game.state.round == 5 && settled(game) && game.state.current_player == Some(0)
    });
    assert!(game.worker_availability(0, 2).unwrap().is_available());
    assert!(game.state.players[0].newborns.is_empty());
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [1, 0, 0, 0, 0]
    );
}

#[test]
fn cz_hero_birth_after_own_feeding_stays_newborn_through_next_round() {
    for starting in [0, 1] {
        let mut game = fixture_at(true, &[], starting);
        game.state.players[0].inventory.insert(Good::Boar, 1);
        until(&mut game, |game| {
            game.state.round == 4
                && game
                    .feeding_observation()
                    .is_some_and(|feeding| feeding.player == 0)
        });
        let feeding = game.feeding_observation().unwrap();
        apply(
            &mut game,
            Command::Feed {
                player: 0,
                food: feeding.required,
            },
        );
        until(&mut game, |game| {
            game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.target == "family-feed"
                    && step.event.actor == Some(0)
                    && step.event.boundary == Some(Boundary::After)
            })
        });
        let lifecycle = game.state.lifecycle.clone();
        let actor = game.state.current_player;
        grow(&mut game);
        assert_eq!(
            game.state.lifecycle, lifecycle,
            "growth resumes the completed feeding's exact continuation"
        );
        assert_eq!(game.state.current_player, actor);
        until(&mut game, |game| {
            game.state.round == 5 && settled(game) && game.state.current_player == Some(0)
        });
        assert_eq!(
            game.worker_availability(0, 2).unwrap(),
            WorkerAvailability::Newborn
        );
        assert_eq!(game.state.players[0].workers[2], None);
        until(&mut game, |game| {
            game.state.round == 6 && settled(game) && game.state.current_player == Some(0)
        });
        assert!(game.worker_availability(0, 2).unwrap().is_available());
        assert_eq!(
            offspring::counts(game.completed_family_growths()),
            [1, 0, 0, 0, 0]
        );
    }
}

#[test]
fn cz_hero_during_foreign_feeding_restores_the_exact_required_food_and_actor() {
    let mut game = fixture(true, &[]);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    until(&mut game, |game| {
        game.state.round == 4
            && game
                .feeding_observation()
                .is_some_and(|feeding| feeding.player == 1)
    });
    let feeding = game.feeding_observation();
    let pending = game.state.pending.clone();
    grow(&mut game);
    assert_eq!(game.feeding_observation(), feeding);
    assert!(game.state.pending == pending);
    assert_eq!(game.state.current_player, Some(1));
    assert_eq!(
        game.worker_availability(0, 2).unwrap(),
        WorkerAvailability::Newborn
    );
    assert_eq!(hero_payments(&game).len(), 1);
}

#[test]
fn cz_hero_uses_received_boar_before_housing_and_resumes_its_parent_action() {
    let mut game = fixture(true, &[]);
    game.state.players[0].inventory.remove(&Good::Boar);
    set_current_round_space_for_test(&mut game, "wild_boar");
    game.state
        .spaces
        .iter_mut()
        .find(|space| space.id == "wild_boar")
        .unwrap()
        .accumulation = goods(&[(Good::Boar, 2)]);
    place(&mut game, 0, "wild_boar");
    until(&mut game, |game| game.housing_observation().is_some());
    let housing = game.housing_observation().unwrap();
    assert_eq!(housing.owned.get(&Good::Boar), Some(&2));
    let parent = game.state.pending.clone();
    let received = game
        .state
        .trace
        .iter()
        .find(|entry| entry.stage == Stage::GoodsReceiveBody)
        .unwrap()
        .clone();
    assert_eq!(received.goods[0].goods, goods(&[(Good::Boar, 2)]));
    assert_eq!(
        received.goods[0].from,
        GoodsSource::ActionSpace {
            space: "wild_boar".into()
        }
    );
    assert_eq!(received.action_cause.unwrap().player, 0);
    grow(&mut game);
    assert!(game.state.pending == parent);
    let remaining = game
        .housing_observation()
        .expect("the original housing decision resumes");
    assert_eq!(remaining.cause, housing.cause);
    assert_eq!(remaining.owned.get(&Good::Boar), Some(&1));
    assert_eq!(
        remaining
            .recommended
            .released
            .get(&Good::Boar)
            .copied()
            .unwrap_or(0),
        0
    );
    assert!(
        game.state.trace.iter().any(|entry| entry == &received),
        "the successful two-pig receipt remains fixed"
    );
    assert_eq!(
        game.state.players[0].workers[0].as_deref(),
        Some("wild_boar")
    );
    assert_eq!(game.state.players[0].workers[2], None);
    assert_eq!(hero_payments(&game).len(), 1);
    assert!(hero_payments(&game)[0].action_cause.is_none());
    until(&mut game, settled);
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert_eq!(
        game.state.players[0]
            .housing
            .iter()
            .map(|placement| placement.count)
            .sum::<u32>(),
        1
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        1
    );
}

#[test]
fn cz_hero_adopted_newborn_acts_before_own_or_foreign_delayed_guest_is_reoffered() {
    for guest_owner in [0, 1] {
        let (mut game, growth) = real_delayed_guest_fixture(guest_owner, true);
        let offer = game.delayed_guest_offer().unwrap();
        apply(&mut game, growth);
        until(&mut game, |game| {
            key(game, CardId::AdoptiveParents).is_some()
        });
        let child = game.state.pending.as_ref().unwrap();
        let child_action = child.action_event_id;
        let child_turn = child.work_turn_event_id;
        let child_space = child.space.clone();
        let (player, key) = key(&game, CardId::AdoptiveParents).unwrap();
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player,
                key,
                option: EffectOption::AdoptNewborns { workers: vec![2] },
            },
        );
        until(&mut game, |game| {
            game.state.timing_frames.is_empty()
                && game
                    .state
                    .pending
                    .as_ref()
                    .is_none_or(|pending| pending.action_event_id != child_action)
                && game.state.trace.iter().any(|entry| {
                    entry.stage == Stage::Handoff
                        && entry.space == child_space
                        && entry.work_turn.event_id == child_turn
                })
        });
        assert_eq!(
            offspring::counts(game.completed_family_growths()),
            [1, 0, 0, 0, 0]
        );
        assert!(game.worker_availability(0, 2).unwrap().is_available());
        assert!(
            game.delayed_guest_offer().is_none(),
            "guest owner {guest_owner}: the newly mature ordinary person must precede every delayed guest"
        );
        assert_eq!(
            game.state.players[guest_owner].guest_workers[offer.1].use_decision,
            worker_availability::GuestUseDecision::Undecided
        );
        assert!(
            game.state.lifecycle_trace.iter().all(|event| !matches!(
                event.result,
                Some(LifecycleResult::DelayedGuestUse { .. })
            )),
            "deferring a guest must not fabricate an accept or decline decision"
        );
        until(&mut game, |game| {
            settled(game) && game.state.current_player == Some(0)
        });
        assert!(game.space_occupants("plow_field").is_empty());
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 2,
                space: "plow_field".into(),
            },
        );
        until(&mut game, |game| game.delayed_guest_offer().is_some());
        assert_eq!(game.delayed_guest_offer(), Some(offer));
        assert_eq!(
            game.state.players[0].workers[2].as_deref(),
            Some("plow_field")
        );
        assert_eq!(
            game.state.players[guest_owner].guest_workers[offer.1].use_decision,
            worker_availability::GuestUseDecision::Undecided
        );
        apply(
            &mut game,
            Command::ChooseDelayedGuest {
                player: offer.0,
                guest: offer.1,
                use_guest: true,
            },
        );
        assert_eq!(
            game.state.players[guest_owner].guest_workers[offer.1].use_decision,
            worker_availability::GuestUseDecision::Accepted
        );
    }
}
