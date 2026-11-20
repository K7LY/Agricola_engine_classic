use super::*;

fn venus() -> CardId {
    CardId::try_from(107021).unwrap()
}

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("cz-venus-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}

// Fixed continuations avoid enumerating farm plans or playing unrelated cards.
fn step(game: &mut Game) {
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
    } else if let Some(feeding) = game.feeding_observation() {
        Command::Feed {
            player: feeding.player,
            food: feeding.available_food.min(feeding.required),
        }
    } else if let Some(pending) = game
        .state
        .pending
        .as_ref()
        .filter(|_| game.state.lifecycle.is_empty())
    {
        if pending.stage == Stage::ActionChoice {
            Command::FinishAction {
                player: pending.player,
            }
        } else {
            Command::Advance
        }
    } else {
        Command::Advance
    };
    apply(game, command);
}

fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..400 {
        if stop(game) {
            return;
        }
        step(game);
    }
    panic!("bounded Venus continuation: {:?}", game.state.pending);
}

fn minor_choice(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice
                && pending.granted_action.is_none()
                && pending.progress.may_minor()
        })
}

fn finished(game: &Game) -> bool {
    game.state.pending.is_none() && game.state.lifecycle.is_empty()
}

fn effect_key(game: &Game, card: CardId) -> Option<(usize, BoundaryKey)> {
    game.timing_observation().and_then(|timing| {
        timing
            .choices
            .iter()
            .find(|choice| choice.source_card == card)
            .map(|choice| (timing.player, choice.key))
    })
}

fn choose_effect(game: &mut Game, card: CardId) {
    let (player, key) = effect_key(game, card).expect("expected card reaction");
    apply(game, Command::ChooseEffect { player, key });
}

fn activate(game: &mut Game, player: usize, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let ready = game
        .state
        .card_table
        .prepare_play_with_conditions(
            player,
            card,
            &game.state.players[player].inventory,
            CostChoice::Resources,
            game.card_play_conditions(player, fee),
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
        .commit_play(ready, activation)
        .unwrap();
}

// Local interaction fixture: inject stock/round, pay real room/card costs, then
// execute placement and each growth through their actual operation bodies.
fn fixture(rooms: usize, extra: &[CardId], own_venus: bool) -> Game {
    fixture_with_midwife(rooms, extra, own_venus, true)
}

fn fixture_with_midwife(rooms: usize, extra: &[CardId], own_venus: bool, midwife: bool) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = std::iter::once(venus())
        .chain(extra.iter().copied())
        .chain(
            [
                CardId::Woodcutter,
                CardId::Conservator,
                CardId::FarmSteward,
                CardId::Lover,
                CardId::FishingRod,
                CardId::GuestWorker,
                CardId::EmergencyHousing,
                CardId::ReedHut,
                CardId::Guest,
                CardId::Nicholas,
                CardId::WoodenHutExtension,
            ]
            .into_iter()
            .filter(|card| !extra.contains(card)),
        )
        .collect();
    if midwife {
        hands[1] = vec![CardId::Midwife];
        if !extra.contains(&CardId::SkiInstructor) {
            hands[1].push(CardId::SkiInstructor);
        }
    }
    game.state.card_table = CardTable::new(hands).unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Food, 30),
        (Good::Wood, 30),
        (Good::Reed, 20),
        (Good::Clay, 20),
    ]);
    for _ in 2..rooms {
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
    for &card in extra {
        activate(&mut game, 0, card);
    }
    if own_venus {
        activate(&mut game, 0, venus());
    }
    if midwife {
        activate(&mut game, 1, CardId::Midwife);
    }
    game.state.round = 6;
    game.state
        .spaces
        .push(round_space("family_growth_then_minor"));
    game
}

fn place_growth(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_then_minor".into(),
        },
    );
}

fn first_growth(game: &mut Game) {
    place_growth(game);
    until(game, |game| {
        effect_key(game, venus()).is_some() || minor_choice(game)
    });
}

fn births(game: &Game) -> Vec<&TraceEntry> {
    game.state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::FamilyGrowBody)
        .collect()
}

fn regular_action_use_ids(game: &Game) -> BTreeSet<u64> {
    game.state
        .trace
        .iter()
        .filter(|entry| {
            entry.stage == Stage::ActionUseAfter
                && entry
                    .action_use
                    .as_ref()
                    .is_some_and(|fact| fact.placement.is_some())
        })
        .map(|entry| {
            let operation = entry.operation.as_ref().unwrap();
            assert_eq!(operation.target, "action-use");
            operation.event_id
        })
        .collect()
}

#[test]
fn cz_venus_printed_identity_and_typed_room_rule() {
    let definition = cards::card(venus()).unwrap();
    assert_eq!(definition.kind, cards::CardKind::MinorImprovement);
    assert_eq!(
        definition.cost,
        cards::CardCost::Resources {
            goods: goods(&[(Good::Clay, 2)])
        }
    );
    assert_eq!(definition.prerequisite, cards::Prerequisite::None);
    assert_eq!(definition.printed_points, 0);
    let grant = cards::GrantedAction::FamilyGrowth {
        source: venus(),
        room_rule: cards::FamilyGrowthRoomRule::VacantRoomsOnly,
        count: 1,
    };
    let encoded = serde_json::to_value(&grant).unwrap();
    assert_eq!(encoded["room_rule"], "vacant_rooms_only");
    assert!(encoded.get("requires_room").is_none());
    assert_eq!(
        serde_json::from_value::<cards::GrantedAction>(encoded).unwrap(),
        grant
    );
    assert!(
        serde_json::from_value::<cards::GrantedAction>(serde_json::json!({
            "kind": "family_growth", "source": "107021", "requires_room": true, "count": 1
        }))
        .is_err()
    );
}

#[test]
fn cz_venus_two_actual_births_share_one_placement_action_and_minor() {
    let mut game = fixture(4, &[], true);
    let food_before = game.state.players[1].inventory[&Good::Food];
    first_growth(&mut game);
    assert_eq!(game.state.players[0].workers.len(), 3);
    choose_effect(&mut game, venus());
    until(&mut game, minor_choice);
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2, 3]));
    assert_eq!(
        game.state.players[0].workers[2].as_deref(),
        Some("family_growth_then_minor")
    );
    assert_eq!(
        game.state.players[0].workers[3].as_deref(),
        Some("family_growth_then_minor")
    );
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        food_before + 3
    );
    let birth_events = births(&game);
    assert_eq!(birth_events.len(), 2);
    assert_ne!(birth_events[0].operation, birth_events[1].operation);
    assert_eq!(birth_events[0].action_cause, birth_events[1].action_cause);
    assert!(birth_events[0].action_cause.is_some());
    assert_eq!(
        birth_events[0].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::ActionSpace
    );
    assert_eq!(
        birth_events[0].family.as_ref().unwrap().newborn_workers,
        vec![2]
    );
    assert_eq!(
        birth_events[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect { source: venus() }
    );
    assert_eq!(
        birth_events[1].family.as_ref().unwrap().newborn_workers,
        vec![3]
    );
    assert!(
        birth_events
            .iter()
            .all(|entry| entry.family.as_ref().unwrap().requires_room)
    );
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| {
            if entry.boundary.is_none()
                && let Some(LifecycleResult::AbilityReceipt { source, goods, .. }) = &entry.result
                && source.card() == CardId::Midwife
            {
                return Some((source.trigger_event_id, goods.clone()));
            }
            None
        })
        .collect();
    let first_event = birth_events[0].operation.as_ref().unwrap().event_id;
    let second_event = birth_events[1].operation.as_ref().unwrap().event_id;
    // Venus suspends the first foreign reaction, so the nested birth's receipt
    // completes first. Its captured birth fact determines each food amount.
    assert_eq!(
        receipts,
        vec![
            (second_event, goods(&[(Good::Food, 2)])),
            (first_event, goods(&[(Good::Food, 1)]))
        ]
    );
    assert!(effect_key(&game, venus()).is_none());
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FishingRod,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, finished);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        1
    );
    assert_eq!(
        regular_action_use_ids(&game),
        BTreeSet::from([births(&game)[0].action_cause.unwrap().action_event_id])
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::CardBody)
            .count(),
        1
    );
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FishingRod)
    );
}

#[test]
fn cz_venus_room_and_physical_disc_limits_and_optional_decline() {
    for rooms in [3, 4] {
        let mut game = fixture(rooms, &[], true);
        first_growth(&mut game);
        assert_eq!(effect_key(&game, venus()).is_some(), rooms == 4);
        until(&mut game, finished);
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert_eq!(births(&game).len(), 1);
    }
    let mut two_rooms = fixture(2, &[], true);
    let before = two_rooms.clone();
    assert!(
        two_rooms
            .apply(
                "full-initial-house",
                Command::Place {
                    player: 0,
                    worker: 0,
                    space: "family_growth_then_minor".into(),
                }
            )
            .is_err()
    );
    assert_eq!(two_rooms, before);
    let mut fifth_disc = fixture(5, &[], true);
    fifth_disc.state.players[0].workers.extend([None, None]);
    first_growth(&mut fifth_disc);
    assert_eq!(fifth_disc.state.players[0].workers.len(), 5);
    assert!(effect_key(&fifth_disc, venus()).is_none());
    until(&mut fifth_disc, finished);
    assert_eq!(births(&fifth_disc).len(), 1);
}

#[test]
fn cz_venus_played_in_original_minor_does_not_retroactively_offer_growth() {
    let mut game = fixture(4, &[], false);
    first_growth(&mut game);
    assert!(minor_choice(&game));
    assert!(effect_key(&game, venus()).is_none());
    let clay = game.state.players[0].inventory[&Good::Clay];
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: venus(),
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, finished);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], clay - 2);
    assert!(game.state.card_table.owned(0).unwrap().contains(&venus()));
    assert_eq!(game.state.players[0].workers.len(), 3);
    assert_eq!(births(&game).len(), 1);
}

fn occupation_choice(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice
                && matches!(
                    pending.granted_action,
                    Some(cards::GrantedAction::PlayCard {
                        allow_occupation: true,
                        allow_minor: false,
                        ..
                    })
                )
        })
}

fn pay_birth_reactions(game: &mut Game, newborn: usize, occupation: CardId) {
    until(game, |game| {
        effect_key(game, CardId::ChildProdigy).is_some()
    });
    let (player, key) = effect_key(game, CardId::ChildProdigy).unwrap();
    apply(
        game,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::PayThenReceive {
                cost: goods(&[(Good::Wood, 2)]),
                goods: Inventory::new(),
            },
        },
    );
    until(game, |game| {
        effect_key(game, CardId::AdoptiveParents).is_some()
    });
    let (player, key) = effect_key(game, CardId::AdoptiveParents).unwrap();
    apply(
        game,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::AdoptNewborns {
                workers: vec![newborn],
            },
        },
    );
    until(game, |game| {
        effect_key(game, CardId::CompulsoryEducation).is_some()
    });
    choose_effect(game, CardId::CompulsoryEducation);
    until(game, occupation_choice);
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card: occupation,
            cost: CostChoice::Resources,
        },
    );
}

#[test]
fn cz_venus_both_births_pay_prodigy_adoption_and_education_before_the_single_minor() {
    let mut game = fixture(
        4,
        &[
            CardId::ChildProdigy,
            CardId::AdoptiveParents,
            CardId::CompulsoryEducation,
        ],
        true,
    );
    let wood = game.state.players[0].inventory[&Good::Wood];
    let food = game.state.players[0].inventory[&Good::Food];
    place_growth(&mut game);
    pay_birth_reactions(&mut game, 2, CardId::Woodcutter);
    until(&mut game, |game| effect_key(game, venus()).is_some());
    choose_effect(&mut game, venus());
    pay_birth_reactions(&mut game, 3, CardId::Conservator);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    until(&mut restored, minor_choice);
    until(&mut game, minor_choice);
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], wood - 4);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 4);
    assert!(game.state.players[0].newborns.is_empty());
    for worker in [2, 3] {
        assert_eq!(game.state.players[0].workers[worker], None);
        assert!(game.worker_availability(0, worker).unwrap().is_available());
    }
    let conversions: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::AbilityConversion {
                source,
                input,
                output,
                bonus_points,
                ..
            }) if entry.boundary.is_none() && source.card() == CardId::ChildProdigy => {
                assert_eq!(input, &goods(&[(Good::Wood, 2)]));
                assert!(output.is_empty());
                assert_eq!(*bonus_points, 2);
                Some(source.trigger_event_id)
            }
            _ => None,
        })
        .collect();
    let adoptions: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::NewbornAdoption {
                source,
                workers,
                food_before,
                food_after,
            }) if entry.boundary.is_none() => {
                assert_eq!(food_before - food_after, 1);
                Some((source.trigger_event_id, workers.clone()))
            }
            _ => None,
        })
        .collect();
    let operations: Vec<_> = births(&game)
        .iter()
        .map(|entry| entry.operation.as_ref().unwrap().event_id)
        .collect();
    assert_eq!(conversions, operations);
    assert_eq!(
        adoptions,
        vec![(operations[0], vec![2]), (operations[1], vec![3])]
    );
    let occupation_plays: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::CardBody)
        .filter_map(|entry| entry.card.as_ref())
        .collect();
    assert_eq!(
        occupation_plays
            .iter()
            .map(|fact| fact.card)
            .collect::<Vec<_>>(),
        vec![CardId::Woodcutter, CardId::Conservator]
    );
    assert!(
        occupation_plays
            .iter()
            .all(|fact| fact.payment == goods(&[(Good::Food, 1)]))
    );
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::FishingRod,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, finished);
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::CardBody)
            .count(),
        3
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody)
            .count(),
        1
    );
    assert_eq!(
        regular_action_use_ids(&game),
        BTreeSet::from([births(&game)[0].action_cause.unwrap().action_event_id,])
    );
}

fn queued_second_body(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::FamilyGrowBody
                && matches!(pending.granted_action,
            Some(cards::GrantedAction::FamilyGrowth { source, .. }) if source == venus())
        })
}

#[test]
fn cz_venus_second_birth_body_save_retry_and_foreign_receipt_prevents_undo() {
    let mut game = fixture(4, &[], true);
    first_growth(&mut game);
    choose_effect(&mut game, venus());
    until(&mut game, queued_second_body);
    assert_eq!(game.state.players[0].workers.len(), 3);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let receipt = game
        .apply("venus-second-birth-body", Command::Advance)
        .unwrap();
    assert_eq!(
        restored
            .apply("venus-second-birth-body", Command::Advance)
            .unwrap(),
        receipt
    );
    let once = game.clone();
    assert_eq!(
        game.apply("venus-second-birth-body", Command::Advance)
            .unwrap(),
        receipt
    );
    assert_eq!(game, once);
    until(&mut game, minor_choice);
    until(&mut restored, minor_choice);
    assert_eq!(game, restored);
    assert_eq!(births(&game).len(), 2);
    apply(&mut game, Command::FinishAction { player: 0 });
    until(&mut game, finished);
    let before = game.clone();
    assert!(
        game.apply("foreign-midwife-prevents-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn cz_venus_without_foreign_choices_undo_restores_the_original_placement() {
    let mut game = fixture_with_midwife(4, &[], true, false);
    let before = game.state.clone();
    first_growth(&mut game);
    choose_effect(&mut game, venus());
    until(&mut game, minor_choice);
    assert_eq!(births(&game).len(), 2);
    apply(&mut game, Command::FinishAction { player: 0 });
    until(&mut game, finished);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn cz_venus_injected_stale_second_body_rechecks_live_source_room_and_actual_actor_atomically() {
    let mut game = fixture(4, &[], true);
    first_growth(&mut game);
    choose_effect(&mut game, venus());
    until(&mut game, queued_second_body);
    for invalidation in 0..3 {
        let mut stale = game.clone();
        match invalidation {
            0 => {
                stale.state.card_table =
                    CardTable::new([vec![venus()], vec![], vec![], vec![], vec![]]).unwrap()
            }
            1 => stale.state.players[0].farm = fixture(3, &[], true).state.players[0].farm.clone(),
            2 => stale.state.players[0].workers[0] = Some("forest".into()),
            _ => unreachable!(),
        }
        let before = stale.clone();
        assert!(
            stale
                .apply(
                    &format!("stale-venus-body-{invalidation}"),
                    Command::Advance
                )
                .is_err(),
            "injected stale Body invalidation {invalidation} must be rejected"
        );
        assert_eq!(stale, before);
        assert_eq!(births(&stale).len(), 1);
    }
}

fn renovate(game: &mut Game) {
    let (farm, cost) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::NextMaterial,
        })
        .unwrap();
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &cost).unwrap();
    game.state.players[0].farm = farm;
}

#[test]
fn cz_venus_farm_steward_waives_only_first_growth_and_new_unused_waiver_cannot_offer_second() {
    let mut waived_first = fixture(2, &[CardId::FarmSteward], true);
    renovate(&mut waived_first);
    let activation = waived_first
        .state
        .card_table
        .activation(CardId::FarmSteward)
        .unwrap()
        .event_id;
    first_growth(&mut waived_first);
    assert_eq!(waived_first.state.players[0].workers.len(), 3);
    assert_eq!(
        waived_first.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert!(
        !births(&waived_first)[0]
            .family
            .as_ref()
            .unwrap()
            .requires_room
    );
    assert!(effect_key(&waived_first, venus()).is_none());
    until(&mut waived_first, finished);

    let mut unused = fixture(3, &[CardId::Woodcutter, CardId::CompulsoryEducation], true);
    renovate(&mut unused);
    place_growth(&mut unused);
    until(&mut unused, |game| {
        effect_key(game, CardId::CompulsoryEducation).is_some()
    });
    assert!(effect_key(&unused, venus()).is_none());
    choose_effect(&mut unused, CardId::CompulsoryEducation);
    until(&mut unused, occupation_choice);
    apply(
        &mut unused,
        Command::ChooseCard {
            player: 0,
            card: CardId::FarmSteward,
            cost: CostChoice::Resources,
        },
    );
    until(&mut unused, minor_choice);
    let activation = unused
        .state
        .card_table
        .activation(CardId::FarmSteward)
        .unwrap()
        .event_id;
    assert_eq!(
        unused.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    assert!(effect_key(&unused, venus()).is_none());
    let cause = unused.state.pending.as_ref().unwrap().action_cause();
    assert!(unused.can_grant_family_growth(0, cards::FamilyGrowthRoomRule::Ordinary, 1, cause));
    assert!(!unused.can_grant_family_growth(
        0,
        cards::FamilyGrowthRoomRule::VacantRoomsOnly,
        1,
        cause
    ));
    until(&mut unused, finished);
    assert_eq!(unused.state.players[0].workers.len(), 3);
    assert_eq!(
        unused.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
}

#[test]
fn cz_venus_roomless_and_five_player_choice_are_actual_excluded_births() {
    for space in [
        "family_growth_without_room",
        "p5_occupation_or_family_growth",
    ] {
        let mut game = fixture(4, &[], true);
        game.state.round = 14;
        if !game.state.spaces.iter().any(|action| action.id == space) {
            game.state.spaces.push(round_space(space));
        }
        apply(
            &mut game,
            Command::Place {
                player: 0,
                worker: 0,
                space: space.into(),
            },
        );
        if space == "p5_occupation_or_family_growth" {
            until(&mut game, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            });
            apply(&mut game, Command::ChooseFamilyGrowth { player: 0 });
        }
        until(&mut game, finished);
        assert_eq!(game.state.players[0].workers.len(), 3);
        assert_eq!(births(&game).len(), 1);
        assert_eq!(
            births(&game)[0].family.as_ref().unwrap().origin,
            FamilyGrowthOrigin::ActionSpace
        );
    }
}

#[test]
fn cz_venus_hero_nested_in_original_minor_keeps_its_card_origin() {
    let mut game = fixture(5, &[CardId::Hero], true);
    game.state.players[0].inventory.insert(Good::Boar, 1);
    first_growth(&mut game);
    until(&mut game, minor_choice);
    assert!(births(&game)[0].action_cause.is_some());
    let (_, _, key) = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::Hero)
        .expect("actual during Hero ability");
    apply(&mut game, Command::ChooseEffect { player: 0, key });
    until(&mut game, minor_choice);
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Boar)
            .copied()
            .unwrap_or(0),
        0
    );
    let events = births(&game);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].action_cause, None);
    assert_eq!(
        events[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::Hero
        }
    );
    assert!(effect_key(&game, venus()).is_none());
    until(&mut game, finished);
}

#[test]
fn cz_venus_twins_on_either_operation_use_one_base_room_but_obey_total_disc_supply() {
    for twins_on_first in [false, true] {
        let mut game = fixture(
            if twins_on_first { 5 } else { 4 },
            &[CardId::MotherOfTwins],
            true,
        );
        let food = game.state.players[0].inventory[&Good::Food];
        place_growth(&mut game);
        until(&mut game, |game| {
            effect_key(game, CardId::MotherOfTwins).is_some()
        });
        if twins_on_first {
            choose_effect(&mut game, CardId::MotherOfTwins);
        }
        until(&mut game, |game| effect_key(game, venus()).is_some());
        choose_effect(&mut game, venus());
        until(&mut game, |game| {
            effect_key(game, CardId::MotherOfTwins).is_some() || minor_choice(game)
        });
        assert_eq!(
            effect_key(&game, CardId::MotherOfTwins).is_some(),
            !twins_on_first
        );
        if !twins_on_first {
            choose_effect(&mut game, CardId::MotherOfTwins);
        }
        until(&mut game, minor_choice);
        let facts = births(&game);
        assert_eq!(facts.len(), 2);
        assert_eq!(
            facts[0].family.as_ref().unwrap().newborn_workers,
            if twins_on_first { vec![2, 3] } else { vec![2] }
        );
        assert_eq!(
            facts[1].family.as_ref().unwrap().newborn_workers,
            if twins_on_first { vec![4] } else { vec![3, 4] }
        );
        assert_eq!(game.state.players[0].workers.len(), 5);
        assert_eq!(game.state.players[0].inventory[&Good::Food], food - 3);
        assert!(effect_key(&game, venus()).is_none());
        until(&mut game, finished);
    }
}

fn action_choice(game: &Game) -> bool {
    game.state.lifecycle.is_empty()
        && game
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
}

fn choose_build(game: &mut Game, rooms: Vec<farm::CellId>, stables: Vec<farm::CellId>) {
    let room_costs = vec![cards::RoomCostChoice::Ordinary; rooms.len()];
    apply(
        game,
        Command::ChooseFarm {
            wood_substitution: None,
            construction_payment: None,
            player: 0,
            plan: farm::FarmPlan::Build { rooms, stables },
            room_costs,
            wood_carver: None,
            decline_hedge_keeper: false,
            renovation_cost: None,
        },
    );
}

fn normal_step(game: &mut Game) {
    if game.timing_observation().is_some()
        || game.feeding_observation().is_some()
        || !game.state.lifecycle.is_empty()
    {
        step(game);
        return;
    }
    if let Some(pending) = &game.state.pending {
        let player = pending.player;
        if pending.stage == Stage::ActionChoice
            && pending.space == "p5_build_room_or_traveling_players"
        {
            apply(game, Command::ChooseTravelingPlayers { player });
        } else if pending.stage == Stage::ActionChoice && pending.space == "plow_field" {
            let cell = game.state.players[player].farm.legal_field_cells()[0];
            apply(
                game,
                Command::ChooseFarm {
                    wood_substitution: None,
                    construction_payment: None,
                    player,
                    plan: farm::FarmPlan::Plow {
                        source: PlowSource::Ordinary,
                        cells: vec![cell],
                    },
                    room_costs: vec![],
                    wood_carver: None,
                    decline_hedge_keeper: false,
                    renovation_cost: None,
                },
            );
        } else {
            step(game);
        }
        return;
    }
    if game.state.phase != Phase::Work {
        apply(game, Command::Advance);
        return;
    }
    let player = game
        .state
        .current_player
        .expect("normal game has a current player");
    let worker = (0..game.state.players[player].workers.len())
        .find(|&worker| {
            game.worker_availability(player, worker)
                .unwrap()
                .is_available()
        })
        .unwrap();
    let person = WorkerRef::Family { index: worker };
    let space = [
        "day_laborer",
        "fishing",
        "forest",
        "clay_pit",
        "grain_seeds",
        "p5_reed_stone_wood",
        "p5_build_room_or_traveling_players",
        "plow_field",
    ]
    .into_iter()
    .find(|space| game.placement_permission(player, person, space).is_ok())
    .expect("eight explicit cheap filler spaces");
    apply(
        game,
        Command::Place {
            player,
            worker,
            space: space.into(),
        },
    );
}

fn normal_until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..2_000 {
        if stop(game) {
            return;
        }
        normal_step(game);
    }
    panic!(
        "bounded normal Venus route at round {} {:?}",
        game.state.round, game.state.pending
    );
}

fn normal_turn(game: &mut Game, round: u8) {
    normal_until(game, |game| {
        game.state.round == round
            && finished(game)
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(0)
    });
}

fn normal_place(game: &mut Game, space: &str) {
    let worker = (0..game.state.players[0].workers.len())
        .find(|&worker| game.worker_availability(0, worker).unwrap().is_available())
        .unwrap();
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
}

fn validated_save(game: &Game) -> Game {
    let restored: Game = serde_json::from_value(serde_json::to_value(game).unwrap()).unwrap();
    restored.validate().unwrap();
    assert_eq!(&restored, game);
    restored
}

#[test]
fn cz_venus_normal_e_cz_deal_builds_two_paid_rooms_then_saves_retries_replays_all_views_and_undoes()
{
    let mut game = Game::with_decks(237, 0, vec![Deck::E, Deck::Cz]).unwrap();
    assert!(game.state.card_table.hand(0).unwrap().contains(&venus()));
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::BakingTray)
    );
    assert_eq!(
        game.scheduled_space_round("family_growth_then_minor"),
        Some(5)
    );
    normal_place(&mut game, "p5_clay_3");
    normal_until(&mut game, finished);
    normal_turn(&mut game, 1);
    normal_place(&mut game, "starting_player");
    normal_until(&mut game, action_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: venus(),
            cost: CostChoice::Resources,
        },
    );
    normal_until(&mut game, finished);
    assert_eq!(game.state.players[0].inventory[&Good::Clay], 1);
    for round in [2, 3] {
        normal_turn(&mut game, round);
        normal_place(&mut game, "p5_wood_4");
        normal_until(&mut game, finished);
        normal_turn(&mut game, round);
        normal_place(&mut game, "reed_bank");
        normal_until(&mut game, finished);
    }
    normal_turn(&mut game, 4);
    normal_place(&mut game, "reed_bank");
    normal_until(&mut game, finished);
    normal_turn(&mut game, 4);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 12);
    assert_eq!(game.state.players[0].inventory[&Good::Reed], 4);
    normal_place(&mut game, "build_rooms_or_stables");
    normal_until(&mut game, action_choice);
    let first = game.state.players[0].farm.legal_room_cells()[0];
    let after_one = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![first],
            stables: vec![],
        })
        .unwrap()
        .0;
    let second = after_one.legal_room_cells()[0];
    choose_build(&mut game, vec![first, second], vec![]);
    normal_until(&mut game, finished);
    assert_eq!(game.state.players[0].farm.room_count(), 4);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Reed)
            .copied()
            .unwrap_or(0),
        0
    );
    normal_turn(&mut game, 5);
    let before_growth = game.state.clone();
    normal_place(&mut game, "family_growth_then_minor");
    normal_until(&mut game, |game| effect_key(game, venus()).is_some());
    let mut saves = vec![validated_save(&game)];
    choose_effect(&mut game, venus());
    normal_until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.stage == Stage::FamilyGrowBefore)
    });
    saves.push(validated_save(&game));
    normal_until(&mut game, queued_second_body);
    saves.push(validated_save(&game));
    let receipt = game
        .apply("normal-venus-second-body", Command::Advance)
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-venus-second-body", Command::Advance)
            .unwrap(),
        receipt
    );
    assert_eq!(game, once);
    normal_until(&mut game, minor_choice);
    saves.push(validated_save(&game));
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([2, 3]));
    let growth = births(&game);
    assert_eq!(growth.len(), 2);
    assert_eq!(growth[0].space, "family_growth_then_minor");
    assert_ne!(growth[0].operation, growth[1].operation);
    assert_eq!(growth[0].action_cause, growth[1].action_cause);
    assert_eq!(
        growth[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect { source: venus() }
    );
    let cause = growth[0].action_cause.unwrap();
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::BakingTray,
            cost: CostChoice::Resources,
        },
    );
    normal_until(&mut game, finished);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 1);
    let plays: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|entry| entry.stage == Stage::CardBody)
        .filter_map(|entry| entry.card.as_ref())
        .collect();
    assert_eq!(
        plays.iter().map(|fact| fact.card).collect::<Vec<_>>(),
        vec![venus(), CardId::BakingTray]
    );
    assert_eq!(plays[0].payment, goods(&[(Good::Clay, 2)]));
    assert_eq!(plays[1].payment, goods(&[(Good::Wood, 1)]));
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::WorkerPlaceBody
                && entry.work_turn.event_id == cause.work_turn_event_id)
            .count(),
        1
    );
    assert_eq!(
        game.state
            .trace
            .iter()
            .filter(|entry| entry.stage == Stage::ActionUseAfter
                && entry
                    .operation
                    .as_ref()
                    .is_some_and(|operation| operation.event_id == cause.action_event_id))
            .count(),
        1
    );
    for mut restored in saves {
        for entry in &game.ledger[restored.ledger.len()..] {
            assert_eq!(
                restored.apply(&entry.id, entry.command.clone()).unwrap(),
                entry.transition
            );
        }
        assert_eq!(restored, game);
    }
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
    for viewer in 0..PLAYER_COUNT {
        let mut live = game.observe(viewer).unwrap();
        assert_eq!(
            live.cards.hand,
            game.state
                .card_table
                .hand(viewer)
                .unwrap()
                .iter()
                .copied()
                .collect::<Vec<_>>()
        );
        live.undo_available_for = None;
        live.undo_barrier_warning = None;
        assert_eq!(replay.observe(viewer).unwrap(), live, "viewer {viewer}");
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before_growth);
}

#[test]
fn cz_venus_injected_stale_twins_offer_and_payment_reject_lost_source_or_actor_without_spending() {
    let mut game = fixture(4, &[CardId::MotherOfTwins], true);
    first_growth(&mut game);
    choose_effect(&mut game, venus());
    until(&mut game, |game| {
        effect_key(game, CardId::MotherOfTwins).is_some()
    });
    let (player, key) = effect_key(&game, CardId::MotherOfTwins).unwrap();
    let offered = game.clone();
    choose_effect(&mut game, CardId::MotherOfTwins);
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            matches!(&step.effect, rounds::LifecycleEffect::PayAbility { source, .. }
            if source.card() == CardId::MotherOfTwins)
        })
    });
    for source_lost in [false, true] {
        for at_payment in [false, true] {
            let mut stale = if at_payment {
                game.clone()
            } else {
                offered.clone()
            };
            if source_lost {
                let replacement = fixture(4, &[CardId::MotherOfTwins], false);
                assert_eq!(
                    stale.state.card_table.activation(CardId::MotherOfTwins),
                    replacement
                        .state
                        .card_table
                        .activation(CardId::MotherOfTwins)
                );
                stale.state.card_table = replacement.state.card_table;
            } else {
                stale.state.players[0].workers[0] = Some("forest".into());
            }
            let mut restored: Game =
                serde_json::from_value(serde_json::to_value(&stale).unwrap()).unwrap();
            assert_eq!(restored, stale);
            assert!(!stale.can_have_twins(0));
            if !at_payment {
                assert!(effect_key(&stale, CardId::MotherOfTwins).is_none());
            }
            let command = if at_payment {
                Command::Advance
            } else {
                Command::ChooseEffect { player, key }
            };
            let before = stale.clone();
            assert!(
                stale
                    .apply("stale-twins-boundary", command.clone())
                    .is_err()
            );
            assert!(restored.apply("stale-twins-boundary", command).is_err());
            assert_eq!(stale, before);
            assert_eq!(restored, before);
            assert!(
                stale
                    .state
                    .pending
                    .as_ref()
                    .unwrap()
                    .growth_amendment
                    .is_none()
            );
            assert_eq!(births(&stale).len(), 1);
        }
    }
}

#[test]
fn cz_venus_ski_instructor_collects_two_real_fees_or_retires_on_its_owners_first_birth() {
    let mut other = fixture(4, &[], true);
    activate(&mut other, 1, CardId::SkiInstructor);
    let payer = other.state.players[0].inventory[&Good::Food];
    let recipient = other.state.players[1].inventory[&Good::Food];
    first_growth(&mut other);
    choose_effect(&mut other, venus());
    until(&mut other, minor_choice);
    assert_eq!(other.state.players[0].inventory[&Good::Food], payer - 2);
    assert_eq!(
        other.state.players[1].inventory[&Good::Food],
        recipient + 2 + 3
    );
    let mut fees: BTreeMap<_, _> = other
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| {
            if let Some(LifecycleResult::GrowthFoodTransfer {
                source,
                payer,
                paid,
                begging,
                ..
            }) = &entry.result
                && entry.boundary.is_none()
                && source.card() == CardId::SkiInstructor
            {
                assert_eq!((*payer, *paid, *begging), (0, 1, 0));
                return Some((source.trigger_event_id, *paid));
            }
            None
        })
        .collect();
    for birth in births(&other) {
        assert_eq!(
            fees.remove(&birth.operation.as_ref().unwrap().event_id),
            Some(1)
        );
    }
    assert!(fees.is_empty());
    let mut own = fixture(4, &[CardId::SkiInstructor], true);
    let activation = own
        .state
        .card_table
        .activation(CardId::SkiInstructor)
        .unwrap()
        .event_id;
    let food = own.state.players[0].inventory[&Good::Food];
    first_growth(&mut own);
    assert_eq!(
        own.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    choose_effect(&mut own, venus());
    until(&mut own, minor_choice);
    assert_eq!(
        own.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        1
    );
    assert_eq!(own.state.players[0].inventory[&Good::Food], food);
    assert!(
        own.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::SkiInstructor)
    );
    assert_eq!(births(&own).len(), 2);
}

#[test]
fn cz_venus_nicholas_observes_both_births_while_clapper_and_church_count_the_original_person_once()
{
    let mut game = fixture(
        4,
        &[
            CardId::Woodcutter,
            CardId::CompulsoryEducation,
            CardId::Clapper,
            CardId::ChurchWarden,
        ],
        true,
    );
    game.state.round = 14;
    let cell = game.state.players[0].farm.legal_field_cells()[0];
    let (farm, _) = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Plow {
            source: PlowSource::Ordinary,
            cells: vec![cell],
        })
        .unwrap();
    let (farm, sow_cost) = farm
        .plan(farm::FarmPlan::Sow {
            plantings: vec![farm::Planting {
                site: cell.into(),
                crop: farm::Crop::Grain,
            }],
        })
        .unwrap();
    game.state.players[0].inventory.insert(Good::Grain, 1);
    farm_actions::pay_inventory(&mut game.state.players[0].inventory, &sow_cost).unwrap();
    game.state.players[0].farm = farm;
    let food = game.state.players[0].inventory[&Good::Food];
    first_growth(&mut game);
    choose_effect(&mut game, venus());
    until(&mut game, |game| {
        effect_key(game, CardId::CompulsoryEducation).is_some()
    });
    choose_effect(&mut game, CardId::CompulsoryEducation);
    until(&mut game, occupation_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Nicholas,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, minor_choice);
    assert_eq!(
        offspring::counts(game.completed_family_growths()),
        [2, 0, 0, 0, 0]
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1 + 2);
    let gifts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|entry| match &entry.result {
            Some(LifecycleResult::ImmediateCardReceipt { card, goods, .. })
                if entry.boundary.is_none() && *card == CardId::Nicholas =>
            {
                Some((entry.actor.unwrap(), goods.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        gifts,
        vec![
            (0, goods(&[(Good::Food, 2)])),
            (1, goods(&[(Good::Vegetable, 1)])),
            (2, goods(&[(Good::Vegetable, 1)])),
            (3, goods(&[(Good::Vegetable, 1)])),
            (4, goods(&[(Good::Vegetable, 1)]))
        ]
    );
    assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 3);
    apply(&mut game, Command::FinishAction { player: 0 });
    until(&mut game, finished);
    assert_eq!(game.state.players[0].farm.field_stacks(cell)[0].count, 4);
    assert_eq!(game.worked_people_at_end(0), 1);
    game.capture_work_phase_end();
    assert_eq!(game.state.work_phase_facts.players[0].worked_people, 1);
    assert_eq!(regular_action_use_ids(&game).len(), 1);
}

fn begin_fixture_minor(game: &mut Game, worker: usize, card: CardId) {
    game.state.current_player = Some(0);
    let space = if game.space_occupants("starting_player").is_empty() {
        "starting_player"
    } else {
        "major_or_minor"
    };
    if !game.state.spaces.iter().any(|action| action.id == space) {
        game.state.spaces.push(round_space(space));
    }
    apply(
        game,
        Command::Place {
            player: 0,
            worker,
            space: space.into(),
        },
    );
    until(game, action_choice);
    apply(
        game,
        Command::ChooseCard {
            player: 0,
            card,
            cost: CostChoice::Resources,
        },
    );
}

fn growth_with_second_family_worker(game: &mut Game) {
    game.state.current_player = Some(0);
    apply(
        game,
        Command::Place {
            player: 0,
            worker: 1,
            space: "family_growth_then_minor".into(),
        },
    );
}

#[test]
fn cz_venus_live_family_capacity_counts_converted_stable_and_resident_guests_and_reed_hut_discs() {
    let mut emergency = fixture(3, &[], true);
    let stable = emergency.state.players[0].farm.legal_stable_cells()[0];
    let (farm, cost) = emergency.state.players[0]
        .farm
        .plan(farm::FarmPlan::Build {
            rooms: vec![],
            stables: vec![stable],
        })
        .unwrap();
    farm_actions::pay_inventory(&mut emergency.state.players[0].inventory, &cost).unwrap();
    emergency.state.players[0].farm = farm;
    begin_fixture_minor(&mut emergency, 0, CardId::EmergencyHousing);
    until(&mut emergency, |game| {
        effect_key(game, CardId::EmergencyHousing).is_some()
    });
    let (player, key) = effect_key(&emergency, CardId::EmergencyHousing).unwrap();
    apply(
        &mut emergency,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::FarmCardMovement {
                movement: z_animal_fences::FarmCardMovement::ConvertStableToFamilyRoom {
                    cell: stable,
                },
            },
        },
    );
    until(&mut emergency, finished);
    assert_eq!(emergency.state.players[0].farm.room_count(), 3);
    assert_eq!(emergency.state.players[0].farm.family_room_count(), 4);
    growth_with_second_family_worker(&mut emergency);
    until(&mut emergency, |game| effect_key(game, venus()).is_some());
    choose_effect(&mut emergency, venus());
    until(&mut emergency, minor_choice);
    assert_eq!(emergency.state.players[0].workers.len(), 4);
    assert_eq!(births(&emergency).len(), 2);

    let mut resident = fixture(4, &[], true);
    begin_fixture_minor(&mut resident, 0, CardId::GuestWorker);
    until(&mut resident, finished);
    assert_eq!(resident.state.players[0].guest_workers.len(), 1);
    assert_eq!(resident.state.players[0].room_occupant_count(), 3);
    resident.state.round = 7;
    growth_with_second_family_worker(&mut resident);
    until(&mut resident, |game| {
        effect_key(game, venus()).is_some() || minor_choice(game)
    });
    assert!(effect_key(&resident, venus()).is_none());
    assert_eq!(resident.state.players[0].workers.len(), 3);
    assert_eq!(resident.state.players[0].room_occupant_count(), 4);
    assert_eq!(births(&resident).len(), 1);

    for guest_actor in [false, true] {
        let mut hut = fixture(5, &[], true);
        // Three initial family members isolate the fifth physical disc boundary.
        hut.state.players[0].workers.push(None);
        begin_fixture_minor(&mut hut, 0, CardId::ReedHut);
        until(&mut hut, finished);
        assert!(hut.state.players[0].reed_hut_resident.is_some());
        if guest_actor {
            begin_fixture_minor(&mut hut, 1, CardId::Guest);
            until(&mut hut, finished);
            hut.state.round = 7;
            hut.state.current_player = Some(0);
            assert!(hut.guest_availability(0, 0).unwrap().is_available());
            apply(
                &mut hut,
                Command::PlaceGuest {
                    player: 0,
                    guest: 0,
                    space: "family_growth_then_minor".into(),
                },
            );
        } else {
            growth_with_second_family_worker(&mut hut);
            until(&mut hut, |game| {
                game.state.lifecycle.is_empty()
                    && game
                        .state
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.stage == Stage::FamilyGrowthChoice)
            });
            apply(
                &mut hut,
                Command::ChooseFamilyGrowthDestination {
                    player: 0,
                    destination: FamilyGrowthDestination::Supply,
                },
            );
        }
        until(&mut hut, |game| {
            effect_key(game, venus()).is_some() || minor_choice(game)
        });
        assert_eq!(effect_key(&hut, venus()).is_some(), !guest_actor);
        if !guest_actor {
            choose_effect(&mut hut, venus());
            until(&mut hut, minor_choice);
            assert_eq!(hut.state.players[0].workers.len(), 5);
            assert!(hut.state.players[0].reed_hut_resident.is_none());
            let events = births(&hut);
            assert_eq!(events.len(), 2);
            assert!(
                events[0]
                    .family
                    .as_ref()
                    .unwrap()
                    .reed_hut_admission
                    .is_none()
            );
            assert_eq!(
                events[1]
                    .family
                    .as_ref()
                    .unwrap()
                    .reed_hut_admission
                    .as_ref()
                    .unwrap()
                    .family_worker,
                4
            );
            assert_eq!(
                offspring::counts(hut.completed_family_growths()),
                [1, 0, 0, 0, 0]
            );
        } else {
            assert_eq!(hut.state.players[0].workers.len(), 4);
            assert!(hut.state.players[0].reed_hut_resident.is_some());
            assert_eq!(births(&hut).len(), 1);
        }
    }
}

fn after_latest_birth(game: &Game, count: usize) -> bool {
    let events = births(game);
    events.len() == count
        && game.timing_observation().is_some_and(|timing| {
            timing.operation.event_id == events[count - 1].operation.as_ref().unwrap().event_id
        })
}

#[test]
fn cz_venus_lovers_real_inherited_family_cause_does_not_offer_a_card_origin_growth() {
    let mut game = fixture(5, &[CardId::Woodcutter, CardId::CompulsoryEducation], true);
    let food = game.state.players[0].inventory[&Good::Food];
    first_growth(&mut game);
    let cause = births(&game)[0].action_cause;
    choose_effect(&mut game, CardId::CompulsoryEducation);
    until(&mut game, occupation_choice);
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Lover,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, |game| after_latest_birth(game, 2));
    assert!(effect_key(&game, venus()).is_none());
    assert_eq!(births(&game)[1].action_cause, cause);
    assert_eq!(
        births(&game)[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::Lover
        }
    );
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 5);
    until(&mut game, |game| effect_key(game, venus()).is_some());
    let timing = game.timing_observation().unwrap();
    assert_eq!(
        timing.operation.event_id,
        births(&game)[0].operation.as_ref().unwrap().event_id
    );
    choose_effect(&mut game, venus());
    until(&mut game, minor_choice);
    assert_eq!(game.state.players[0].workers.len(), 5);
    assert_eq!(births(&game).len(), 3);
    assert_eq!(
        births(&game)[2].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect { source: venus() }
    );
}

#[test]
fn cz_venus_wet_nurse_real_room_extension_inherits_the_cause_but_not_the_action_space_origin() {
    let mut game = fixture(4, &[CardId::WetNurse], true);
    first_growth(&mut game);
    until(&mut game, minor_choice);
    let cause = births(&game)[0].action_cause;
    let food = game.state.players[0].inventory[&Good::Food];
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::WoodenHutExtension,
            cost: CostChoice::Resources,
        },
    );
    until(&mut game, action_choice);
    let cell = game.state.players[0].farm.legal_room_cells()[0];
    choose_build(&mut game, vec![cell], vec![]);
    until(&mut game, |game| {
        effect_key(game, CardId::WetNurse).is_some()
    });
    let (player, key) = effect_key(&game, CardId::WetNurse).unwrap();
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player,
            key,
            option: EffectOption::GrowFamily { count: 1 },
        },
    );
    until(&mut game, |game| after_latest_birth(game, 2));
    assert!(effect_key(&game, venus()).is_none());
    assert_eq!(births(&game)[1].action_cause, cause);
    assert_eq!(
        births(&game)[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::WetNurse
        }
    );
    assert_eq!(game.state.players[0].farm.room_count(), 5);
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
    until(&mut game, finished);
    assert_eq!(births(&game).len(), 2);
}

#[test]
fn cz_venus_village_beauty_after_real_feeding_preserves_its_own_card_origin() {
    let mut game = fixture(4, &[CardId::VillageBeauty], true);
    game.state.round = 7;
    first_growth(&mut game);
    until(&mut game, finished);
    normal_turn(&mut game, 7);
    normal_place(&mut game, "p5_clay_3");
    normal_until(&mut game, finished);
    normal_until(&mut game, |game| {
        game.state.round == 7
            && game.state.phase == Phase::Feeding
            && game.state.lifecycle.front().is_some_and(|step| {
                step.event.actor == Some(0)
                    && step.event.operation.target == "family-feed"
                    && step.event.boundary == Some(Boundary::After)
                    && game.state.lifecycle_trace.iter().any(|entry| {
                        entry.operation.event_id == step.event.operation.event_id
                            && entry.actor == Some(0)
                            && entry.round == 7
                            && entry.boundary.is_none()
                            && matches!(entry.result, Some(LifecycleResult::Feeding { .. }))
                    })
            })
            && game
                .during_ability_sources()
                .iter()
                .any(|(_, card, _)| *card == CardId::VillageBeauty)
    });
    let feeding_operation = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .clone();
    let feeding_body = game
        .state
        .lifecycle_trace
        .iter()
        .find(|entry| {
            entry.operation.event_id == feeding_operation.event_id
                && entry.boundary.is_none()
                && matches!(entry.result, Some(LifecycleResult::Feeding { .. }))
        })
        .unwrap();
    assert_eq!(
        feeding_body.result,
        Some(LifecycleResult::Feeding {
            required: 5,
            paid: 5,
            begging: 0
        })
    );
    assert!(game.state.players[0].newborns.is_empty());
    let food = game.state.players[0].inventory[&Good::Food];
    let (player, _, key) = game
        .during_ability_sources()
        .into_iter()
        .find(|(_, card, _)| *card == CardId::VillageBeauty)
        .unwrap();
    apply(&mut game, Command::ChooseEffect { player, key });
    until(&mut game, |game| after_latest_birth(game, 2));
    assert!(effect_key(&game, venus()).is_none());
    assert_eq!(births(&game)[1].action_cause, None);
    assert_eq!(
        births(&game)[1].family.as_ref().unwrap().origin,
        FamilyGrowthOrigin::CardEffect {
            source: CardId::VillageBeauty
        }
    );
    until(&mut game, |game| {
        game.state.pending.is_none()
            && game.state.phase == Phase::Feeding
            && game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation == feeding_operation
                    && step.event.boundary == Some(Boundary::After)
            })
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 3);
    assert_eq!(game.state.players[0].workers.len(), 4);
    assert_eq!(game.state.players[0].newborns, BTreeSet::from([3]));
    assert_eq!(births(&game).len(), 2);
}
