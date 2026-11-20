use super::*;
fn animal_farm() -> CardId {
    CardId::try_from(108062).unwrap()
}
#[test]
fn g_animal_farm_printed_contract() {
    let card = cards::card(animal_farm()).unwrap();
    assert_eq!(
        card.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Wood, 1)])
        }
    );
    assert_eq!(card.printed_points, 0);
    assert_eq!(card.kind, cards::CardKind::MinorImprovement);
    assert_eq!(card.play_disposition, cards::PlayDisposition::Keep);
}

fn apply(game: &mut Game, command: Command) {
    game.apply(
        &format!("g-animal-guest-{}", game.ledger.len()),
        command.clone(),
    )
    .unwrap_or_else(|e| panic!("{command:?}: {e}"));
}
#[track_caller]
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if stop(game) {
            return;
        }
        let command = if let Some(t) = game.timing_observation() {
            t.choices
                .iter()
                .find(|c| c.execution == abilities::Execution::Mandatory)
                .map_or(Command::FinishTiming { player: t.player }, |c| {
                    Command::ChooseEffect {
                        player: t.player,
                        key: c.key,
                    }
                })
        } else {
            game.recommend().unwrap()
        };
        apply(game, command);
    }
    panic!(
        "bounded animal guest operation did not finish: round={}, pending={:?}, legal={:?}",
        game.state.round,
        game.state.pending,
        game.legal_actions()
    );
}
fn finish(game: &mut Game) {
    until(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn fixture(active: bool) -> Game {
    fixture_with_cards(active, 7, 0, &[], &[])
}
fn fixture_with_cards(
    active: bool,
    seed: u64,
    starting_player: usize,
    owner_extra: &[CardId],
    other_extra: &[CardId],
) -> Game {
    let mut game = Game::new(seed, starting_player).unwrap();
    let mut owner_hand = vec![
        animal_farm(),
        CardId::MadonnaStatue,
        CardId::Spices,
        CardId::Keg,
    ];
    owner_hand.extend_from_slice(owner_extra);
    game.state.card_table =
        CardTable::new([owner_hand, other_extra.to_vec(), vec![], vec![], vec![]]).unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 2),
        (Good::Food, 2),
        (Good::Sheep, 1),
        (Good::Boar, 1),
    ]);
    let stable = game.state.players[0].farm.legal_stable_cells()[0];
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![stable],
        })
        .unwrap()
        .0;
    game.state.players[0].housing = vec![
        farm::AnimalPlacement {
            pen: farm::AnimalPen::House {},
            animal: farm::Animal::Sheep,
            count: 1,
        },
        farm::AnimalPlacement {
            pen: farm::AnimalPen::UnfencedStable { cell: stable },
            animal: farm::Animal::Boar,
            count: 1,
        },
    ];
    if active {
        let ready = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                animal_farm(),
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(
                ready,
                event,
                game.card_farm_facts(0),
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
    }
    game
}
fn exchange(game: &mut Game, animal: Good) {
    apply(
        game,
        Command::ActivateTemporaryGuest {
            player: 0,
            card: animal_farm(),
            animal: Some(animal),
        },
    );
}
#[test]
fn g_animal_farm_requires_two_real_species() {
    let mut game = fixture(false);
    game.state.players[0].inventory.remove(&Good::Boar);
    game.state.players[0].inventory.insert(Good::Sheep, 10);
    assert_eq!(game.card_farm_facts(0).animal_species, 1);
    assert!(
        game.state
            .card_table
            .prepare_play_with_conditions(
                0,
                animal_farm(),
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1
            )
            .is_err()
    );
    game.state.players[0].inventory.insert(Good::Cattle, 1);
    assert_eq!(game.card_farm_facts(0).animal_species, 2);
    assert!(
        game.state
            .card_table
            .prepare_play_with_conditions(
                0,
                animal_farm(),
                &game.state.players[0].inventory,
                CostChoice::Resources,
                game.card_play_conditions(0, None),
                1
            )
            .is_ok()
    );
}
#[test]
fn g_animal_farm_real_return_no_food_guest_once_and_save_retry_undo() {
    let mut game = fixture(true);
    let before = game.state.clone();
    let command = Command::ActivateTemporaryGuest {
        player: 0,
        card: animal_farm(),
        animal: Some(Good::Sheep),
    };
    let receipt = game.apply("animal-guest", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("animal-guest", command).unwrap(), receipt);
    assert_eq!(game, once);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 2);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert_eq!(game.state.players[0].housing.len(), 1);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(
        !game
            .legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ActivateTemporaryGuest { .. }))
    );
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    for g in [&mut game, &mut saved] {
        apply(
            g,
            Command::PlaceGuest {
                player: 0,
                guest: 0,
                space: "grain_seeds".into(),
            },
        );
        finish(g);
    }
    assert_eq!(game, saved);
    assert_eq!(
        game.state.players[0].guest_workers[0].space.as_deref(),
        Some("grain_seeds")
    );
    let mut undone = once;
    apply(&mut undone, Command::Undo { player: 0 });
    assert_eq!(undone.state, before);
}

#[test]
fn g_animal_farm_received_animal_can_be_returned_before_housing() {
    let mut game = fixture(true);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_take_animals".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions().contains(&Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Cattle,
        })
    });
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Cattle,
        },
    );
    until(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory[&Good::Cattle], 1);
    exchange(&mut game, Good::Cattle);
    assert!(!game.state.players[0].inventory.contains_key(&Good::Cattle));
    assert_eq!(game.state.players[0].inventory[&Good::Food], 1);
    finish(&mut game);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert_eq!(game.state.players[0].housing.len(), 2);
}
fn activate_extra(game: &mut Game, card: CardId) {
    let inventory = goods(&[(Good::Wood, 10), (Good::Food, 10)]);
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            card,
            &inventory,
            CostChoice::Resources,
            game.card_play_conditions(0, Some(0)),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play_with_farm(
            ready,
            event,
            game.card_farm_facts(0),
            cards::CardPlayTiming::Ordinary,
        )
        .unwrap();
}

#[test]
fn g_animal_farm_cannot_interrupt_another_players_fishing_decision() {
    let mut game = fixture_with_cards(
        true,
        7,
        0,
        &[],
        &[CardId::FishermansApprentice, CardId::Academic],
    );
    let apprentice = game
        .state
        .card_table
        .prepare_play_with_conditions(
            1,
            CardId::FishermansApprentice,
            &game.state.players[1].inventory,
            CostChoice::Resources,
            game.card_play_conditions(1, Some(0)),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(apprentice, activation)
        .unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    );
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing.player == 1
                && timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::FishermansApprentice)
        })
    });
    let command = Command::ActivateTemporaryGuest {
        player: 0,
        card: animal_farm(),
        animal: Some(Good::Sheep),
    };
    assert!(!game.legal_actions().contains(&command));
    let before = game.clone();
    assert!(game.apply("other-player-timing-guest", command).is_err());
    assert_eq!(game, before);
}

#[test]
fn g_animal_farm_cloth_merchant_exchanges_received_sheep_on_other_players_turn() {
    let mut game = fixture_with_cards(true, 2, 1, &[CardId::ClothMerchant], &[]);
    activate_extra(&mut game, CardId::ClothMerchant);
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "sheep".into(),
        },
    );
    assert_eq!(
        game.undo.as_ref().map(|checkpoint| checkpoint.actor),
        Some(1)
    );
    until(&mut game, |game| {
        game.housing_observation()
            .is_some_and(|housing| housing.player == 0)
    });
    assert_eq!(game.state.current_player, Some(0));
    assert_eq!(
        game.state
            .pending
            .as_ref()
            .and_then(Pending::worker_action)
            .map(|pending| pending.player),
        Some(1)
    );
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.actor == Some(0)
            && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, goods, .. })
                if source.card() == CardId::ClothMerchant && goods.get(&Good::Sheep) == Some(&1))
    }));
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
    let command = Command::ActivateTemporaryGuest {
        player: 0,
        card: animal_farm(),
        animal: Some(Good::Sheep),
    };
    assert!(game.legal_actions().contains(&command));
    let before = game.state.clone();
    apply(&mut game, command.clone());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[0].guest_workers.len(), 1);
    let exchanged = game.clone();
    assert!(
        game.apply("foreign-old-checkpoint", Command::Undo { player: 1 })
            .is_err()
    );
    assert_eq!(game, exchanged);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
    assert!(game.state.players[0].guest_workers.is_empty());
    assert!(game.legal_actions().contains(&command));
    apply(&mut game, command);
    finish(&mut game);
}

#[test]
fn g_animal_farm_cannot_exchange_parents_during_almanac_breeding() {
    let mut game = fixture_with_cards(true, 7, 0, &[CardId::Almanac], &[]);
    let stable = game.state.players[0].farm.legal_stable_cells()[0];
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![stable],
        })
        .unwrap()
        .0;
    game.state.players[0].inventory.insert(Good::Sheep, 2);
    game.state.players[0].inventory.insert(Good::Stone, 1);
    game.state.players[0].housing.push(farm::AnimalPlacement {
        pen: farm::AnimalPen::UnfencedStable { cell: stable },
        animal: farm::Animal::Sheep,
        count: 1,
    });
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().contains(&Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Almanac,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| {
        matches!(game.state.lifecycle.front(), Some(step)
        if step.event.operation.target == "harvest-breeding"
        && matches!(step.effect, rounds::LifecycleEffect::AwaitPartialHarvestConversion { player: 0 }))
    });
    let command = Command::ActivateTemporaryGuest {
        player: 0,
        card: animal_farm(),
        animal: Some(Good::Sheep),
    };
    assert!(!game.legal_actions().contains(&command));
    let before = game.clone();
    assert!(game.apply("partial-breeding-guest", command).is_err());
    assert_eq!(game, before);
    apply(&mut game, Command::Advance);
    until(&mut game, |game| game.breeding_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&2));
}

#[test]
fn g_animal_farm_returned_card_cancels_unused_guest_but_keeps_placed_guest() {
    for placed in [false, true] {
        let mut game = fixture(true);
        activate_extra(&mut game, CardId::Spices);
        exchange(&mut game, Good::Sheep);
        if placed {
            apply(
                &mut game,
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    space: "grain_seeds".into(),
                },
            );
            finish(&mut game);
        }
        let ready = game
            .state
            .card_table
            .prepare_play_with_conditions(
                0,
                CardId::MadonnaStatue,
                &game.state.players[0].inventory,
                CostChoice::ReturnImprovements {
                    cards: vec![animal_farm(), CardId::Spices],
                },
                game.card_play_conditions(0, None),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state
            .card_table
            .commit_play_with_farm(
                ready,
                event,
                game.card_farm_facts(0),
                cards::CardPlayTiming::Ordinary,
            )
            .unwrap();
        assert!(!game.guest_availability(0, 0).unwrap().is_available());
        if placed {
            assert_eq!(
                game.state.players[0].guest_workers[0].space.as_deref(),
                Some("grain_seeds")
            );
        } else {
            assert!(game.state.players[0].guest_workers[0].space.is_none());
        }
        let before = game.clone();
        assert!(
            game.apply(
                "expired-animal-guest",
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    space: "day_laborer".into()
                }
            )
            .is_err()
        );
        assert_eq!(game, before);
    }
}

fn to_owner_turn(game: &mut Game, round: u8) {
    let reserved = [
        "starting_player",
        "forest",
        "p5_take_animals",
        "build_rooms_or_stables",
        "occupation",
        "p5_occupation_or_family_growth",
    ];
    for _ in 0..1000 {
        if game.state.round == round
            && game.state.current_player == Some(0)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            return;
        }
        let legal = game.legal_actions();
        let command = legal.iter().find(|c| matches!(c, Command::Place { player, space, .. } if *player != 0 && !reserved.contains(&space.as_str())))
            .cloned().or_else(|| legal.iter().find(|c| matches!(c, Command::FinishAction { .. })).cloned()).unwrap_or_else(|| game.recommend().unwrap());
        apply(game, command);
    }
    panic!("bounded next owner turn at round {round}");
}
fn place_family(game: &mut Game, worker: usize, space: &str) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}
#[test]
fn g_animal_farm_last_person_allows_one_optional_turn_and_pass_terminates_it() {
    let mut game = fixture(true);
    place_family(&mut game, 0, "grain_seeds");
    finish(&mut game);
    to_owner_turn(&mut game, 1);
    place_family(&mut game, 1, "forest");
    finish(&mut game);
    to_owner_turn(&mut game, 1);
    assert!(!game.has_qualified_person(0));
    assert!(!game.has_unplaced_worker(0));
    assert!(
        game.legal_actions()
            .contains(&Command::PassOptionalGuestTurn { player: 0 })
    );
    assert_eq!(
        game.recommend(),
        Some(Command::PassOptionalGuestTurn { player: 0 })
    );
    let mut passed = game.clone();
    apply(&mut passed, Command::PassOptionalGuestTurn { player: 0 });
    assert!(!passed.has_work_turn_opportunity(0));
    assert!(passed.state.current_player != Some(0));
    exchange(&mut game, Good::Sheep);
    assert!(game.has_qualified_person(0));
    assert!(game.has_unplaced_worker(0));
    apply(
        &mut game,
        Command::PlaceGuest {
            player: 0,
            guest: 0,
            space: "starting_player".into(),
        },
    );
    finish(&mut game);
    assert!(!game.has_work_turn_opportunity(0));
}

#[test]
fn g_animal_farm_last_family_member_on_family_singers_opens_optional_turn() {
    let mut game = fixture_with_cards(true, 7, 0, &[CardId::FamilySingers], &[]);
    activate_extra(&mut game, CardId::FamilySingers);
    place_family(&mut game, 0, "forest");
    finish(&mut game);
    to_owner_turn(&mut game, 1);
    let placement = Command::PlacePersonOnCard {
        player: 0,
        worker: WorkerRef::Family { index: 1 },
        card: CardId::FamilySingers,
    };
    assert!(game.legal_actions().contains(&placement));
    apply(&mut game, placement);
    finish(&mut game);
    to_owner_turn(&mut game, 1);
    assert!(
        game.legal_actions()
            .contains(&Command::PassOptionalGuestTurn { player: 0 })
    );
    assert!(
        game.legal_actions()
            .contains(&Command::ActivateTemporaryGuest {
                player: 0,
                card: animal_farm(),
                animal: Some(Good::Sheep),
            })
    );
}

#[test]
fn g_animal_farm_normal_deal_build_receive_play_guest_replays_and_undoes() {
    let decks = vec![cards::Deck::E, cards::Deck::G];
    let mut game = Game::with_decks(37, 0, decks).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&animal_farm())
    );
    place_family(&mut game, 0, "forest");
    finish(&mut game);
    to_owner_turn(&mut game, 1);
    place_family(&mut game, 1, "build_rooms_or_stables");
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(c,
        Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, stables }, .. }
        if rooms.is_empty() && stables.len() == 1)
        })
    });
    let build = game
        .legal_actions()
        .into_iter()
        .find(|c| {
            matches!(c,
        Command::ChooseFarm { plan: farm::FarmPlan::Build { rooms, stables }, .. }
        if rooms.is_empty() && stables.len() == 1)
        })
        .unwrap();
    apply(&mut game, build);
    finish(&mut game);
    to_owner_turn(&mut game, 2);
    place_family(&mut game, 0, "p5_take_animals");
    until(&mut game, |g| {
        g.legal_actions().contains(&Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Boar,
        })
    });
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::Boar,
        },
    );
    finish(&mut game);
    to_owner_turn(&mut game, 2);
    place_family(&mut game, 1, "starting_player");
    until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::FinishAction { player: 0 })
    });
    apply(&mut game, Command::FinishAction { player: 0 });
    finish(&mut game);
    to_owner_turn(&mut game, 3);
    place_family(&mut game, 0, "p5_take_animals");
    until(&mut game, |g| {
        g.legal_actions().contains(&Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::SheepAndFood,
        })
    });
    apply(
        &mut game,
        Command::ChooseAnimal {
            player: 0,
            choice: AnimalChoice::SheepAndFood,
        },
    );
    finish(&mut game);
    to_owner_turn(&mut game, 3);
    assert_eq!(game.card_farm_facts(0).animal_species, 2);
    let before = game.state.clone();
    place_family(&mut game, 1, "starting_player");
    let choose = Command::ChooseCard {
        player: 0,
        card: animal_farm(),
        cost: CostChoice::Resources,
    };
    until(&mut game, |g| g.legal_actions().contains(&choose));
    apply(&mut game, choose);
    let exchange = Command::ActivateTemporaryGuest {
        player: 0,
        card: animal_farm(),
        animal: Some(Good::Boar),
    };
    until(&mut game, |g| g.legal_actions().contains(&exchange));
    let receipt = game.apply("normal-animal-guest", exchange.clone()).unwrap();
    assert_eq!(
        game.apply("normal-animal-guest", exchange).unwrap(),
        receipt
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    finish(&mut game);
    finish(&mut restored);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].workers.len(), 2);
    assert!(game.guest_availability(0, 0).unwrap().is_available());
    assert!(!game.state.players[0].inventory.contains_key(&Good::Boar));
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn g_animal_farm_keg_placement_closes_the_exchange_deadline() {
    for place_on_card in [false, true] {
        let mut game = if place_on_card {
            let mut game = fixture_with_cards(true, 7, 0, &[CardId::FamilySingers], &[]);
            activate_extra(&mut game, CardId::FamilySingers);
            game
        } else {
            fixture(true)
        };
        place_family(&mut game, 0, "starting_player");
        let keg = Command::ChooseCard {
            player: 0,
            card: CardId::Keg,
            cost: CostChoice::Resources,
        };
        until(&mut game, |g| g.legal_actions().contains(&keg));
        apply(&mut game, keg);
        finish(&mut game);
        to_owner_turn(&mut game, 1);
        place_family(&mut game, 1, "forest");
        finish(&mut game);
        to_owner_turn(&mut game, 1);
        assert!(
            game.temporary_guest_choices()
                .iter()
                .any(|c| matches!(c, Command::ActivateTemporaryGuest { .. }))
        );
        let placement = if place_on_card {
            Command::PlacePersonOnCard {
                player: 0,
                worker: WorkerRef::Guest { index: 0 },
                card: CardId::FamilySingers,
            }
        } else {
            game.legal_actions()
                .into_iter()
                .find(|c| matches!(c, Command::PlaceGuest { guest: 0, .. }))
                .unwrap()
        };
        assert!(game.legal_actions().contains(&placement));
        if place_on_card {
            let mut passed = game.clone();
            let pass = Command::PassOptionalGuestTurn { player: 0 };
            assert!(passed.legal_actions().contains(&pass));
            apply(&mut passed, pass);
            assert!(!passed.guest_turn_deadline_open(0));
            to_owner_turn(&mut passed, 1);
            assert!(passed.legal_actions().contains(&placement));
            apply(&mut passed, placement.clone());
            finish(&mut passed);
            assert!(!passed.guest_turn_deadline_open(0));
            assert!(!passed.has_work_turn_opportunity(0));
        }
        apply(&mut game, placement);
        finish(&mut game);
        if place_on_card {
            assert!(
                game.state
                    .lifecycle_trace
                    .iter()
                    .any(|event| matches!(event.result,
            Some(LifecycleResult::CardWorkerPlacement {
                source,
                person: WorkerIdentity::Guest { index: 0, .. },
                ..
            }) if source.card() == CardId::FamilySingers))
            );
        }
        assert!(
            !game.has_work_turn_opportunity(0),
            "people={:?}, trace={:?}",
            game.state.players[0].people(),
            game.state
                .trace
                .iter()
                .filter(
                    |e| e.actor == 0 && matches!(e.stage, Stage::WorkerPlaceBody | Stage::Handoff)
                )
                .map(|e| (
                    e.stage,
                    e.work_turn.event_id,
                    e.action_use.as_ref().and_then(|a| a.placement)
                ))
                .collect::<Vec<_>>()
        );
        assert!(!game.guest_turn_deadline_open(0));
        let before = game.clone();
        for (player, animal) in [(0, Good::Sheep), (1, Good::Boar), (0, Good::Wood)] {
            assert!(
                game.apply(
                    "invalid-animal-guest",
                    Command::ActivateTemporaryGuest {
                        player,
                        card: animal_farm(),
                        animal: Some(animal)
                    }
                )
                .is_err()
            );
            assert_eq!(game, before);
        }
    }
}
