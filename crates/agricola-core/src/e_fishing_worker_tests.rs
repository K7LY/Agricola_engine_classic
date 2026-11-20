//! Focused classic Fishing contract and temporary worker qualification.
use super::*;

#[test]
fn e_guest_interaction_brook_uses_only_owners_placed_people_on_fishing() {
    for guest_owner in [0, 1] {
        let mut game = fixture_with_unplayed(
            std::array::from_fn(|player| {
                let mut hand = vec![];
                if player == 0 {
                    hand.push(CardId::Brook);
                }
                if player == guest_owner {
                    hand.push(CardId::Guest);
                }
                hand
            }),
            &[CardId::Brook, CardId::Guest],
        );
        game.state.current_player = Some(guest_owner);
        ordinary_move(&mut game, "starting_player");
        game.apply(
            "brook-create-guest",
            Command::ChooseCard {
                player: guest_owner,
                card: CardId::Guest,
                cost: CostChoice::Resources,
            },
        )
        .unwrap();
        complete(&mut game);
        turn(&mut game, 2, guest_owner);
        game.apply(
            "brook-guest-fishing",
            Command::PlaceGuest {
                player: guest_owner,
                guest: 0,
                space: "fishing".into(),
            },
        )
        .unwrap();
        complete(&mut game);
        assert_eq!(
            game.space_occupants("fishing"),
            vec![WorkerPlacement {
                player: guest_owner,
                worker: WorkerRef::Guest { index: 0 },
            }]
        );
        assert!(
            game.state.players[guest_owner]
                .workers
                .iter()
                .all(|space| { space.as_deref() != Some("fishing") })
        );
        turn(&mut game, 2, 0);
        let before_placement = game.state.clone();
        ordinary_move(&mut game, "starting_player");
        assert_eq!(
            game.state.pending.as_ref().unwrap().worker,
            WorkerRef::Family { index: 0 }
        );
        let choice = Command::ChooseCard {
            player: 0,
            card: CardId::Brook,
            cost: CostChoice::Resources,
        };
        if guest_owner != 0 {
            assert!(!game.legal_actions().contains(&choice));
            let before = game.clone();
            assert!(
                game.apply("foreign-guest-cannot-build-brook", choice)
                    .is_err()
            );
            assert_eq!(game, before);
            continue;
        }
        assert!(game.legal_actions().contains(&choice));
        let accepted = game
            .apply("brook-after-own-guest", choice.clone())
            .expect("the owner's placed Guest satisfies Brook's Fishing prerequisite");
        complete(&mut game);
        assert!(
            game.state
                .card_table
                .owned(0)
                .unwrap()
                .contains(&CardId::Brook)
        );
        let completed = game.clone();
        assert_eq!(
            game.apply("brook-after-own-guest", choice.clone()).unwrap(),
            accepted
        );
        assert_eq!(game, completed);
        game.apply("undo-brook-after-guest", Command::Undo { player: 0 })
            .unwrap();
        assert_eq!(game.state, before_placement);
        assert_eq!(
            game.state.players[0].guest_workers[0].space.as_deref(),
            Some("fishing")
        );
        ordinary_move(&mut game, "starting_player");
        game.apply("brook-after-own-guest-again", choice).unwrap();
        complete(&mut game);
        turn(&mut game, 2, 0);
        let food = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        ordinary_move(&mut game, "forest");
        complete(&mut game);
        assert_eq!(game.state.players[0].inventory[&Good::Food], food + 1);
    }
}

#[test]
fn e_guest_interaction_ratcatcher_rejects_only_third_family_worker() {
    for round in [10, 12] {
        let mut game = fixture([vec![CardId::Ratcatcher], vec![], vec![], vec![], vec![]]);
        game.state.round = round;
        game.state.current_player = Some(1);
        game.state.players[1].workers = vec![None; 3];
        game.state.players[1].guest_workers = vec![GuestWorker {
            use_decision: crate::worker_availability::GuestUseDecision::Accepted,
            timing: worker_availability::GuestPlacementTiming::Ordinary,
            round,
            space: None,
        }];
        let before = game.clone();
        assert!(matches!(
            game.apply(
                "ratcatcher-third-family",
                Command::Place {
                    player: 1,
                    worker: 2,
                    space: "day_laborer".into(),
                },
            ),
            Err(RuleError::WorkerRestricted { worker: 2, .. })
        ));
        assert_eq!(game, before);
        assert!(game.worker_availability(1, 0).unwrap().is_available());
        assert!(game.worker_availability(1, 1).unwrap().is_available());
        let guest = Command::PlaceGuest {
            player: 1,
            guest: 0,
            space: "day_laborer".into(),
        };
        assert!(game.legal_actions().contains(&guest));
        let food = game.state.players[1].inventory[&Good::Food];
        game.apply("ratcatcher-guest", guest).unwrap();
        complete(&mut game);
        assert_eq!(game.state.players[1].inventory[&Good::Food], food + 2);
        assert_eq!(game.state.players[1].workers, vec![None; 3]);
        assert_eq!(
            game.space_occupants("day_laborer"),
            vec![WorkerPlacement {
                player: 1,
                worker: WorkerRef::Guest { index: 0 },
            }]
        );
        assert!(!game.guest_availability(1, 0).unwrap().is_available());
        assert!(!game.worker_availability(1, 2).unwrap().is_available());
    }
}

#[test]
fn i_guest_interaction_church_warden_holiday_owner_works_zero_people() {
    let mut game = fixture_with_unplayed(
        [
            vec![CardId::ChurchWarden, CardId::HolidayHouse],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        &[CardId::HolidayHouse],
    );
    game.state.round = 13;
    game.state.players[0].inventory = goods(&[(Good::Wood, 3), (Good::Reed, 2)]);
    ordinary_move(&mut game, "starting_player");
    game.apply(
        "church-holiday-play",
        Command::ChooseCard {
            player: 0,
            card: CardId::HolidayHouse,
            cost: CostChoice::ResourceAlternative {
                goods: goods(&[(Good::Wood, 3), (Good::Reed, 2)]),
            },
        },
    )
    .unwrap();
    complete(&mut game);
    game.state.round = 14;
    game.state.players[0].workers.fill(None);
    game.state.players[0].guest_workers = vec![GuestWorker {
        use_decision: crate::worker_availability::GuestUseDecision::Accepted,
        timing: worker_availability::GuestPlacementTiming::Ordinary,
        round: 14,
        space: None,
    }];
    for player in &mut game.state.players[1..] {
        player.workers.fill(Some("fishing".into()));
    }
    game.state.players[1].workers[0] = None;
    game.state.current_player = Some(1);
    game.apply(
        "last-nonholiday-worker",
        Command::Place {
            player: 1,
            worker: 0,
            space: "day_laborer".into(),
        },
    )
    .unwrap();
    complete(&mut game);
    assert_eq!(game.state.phase, Phase::WorkPhaseComplete);
    assert_eq!(game.state.current_player, None);
    game.apply("holiday-work-end", Command::Advance).unwrap();
    assert!(game.state.work_phase_facts.players[0].spaces.is_empty());
    assert_eq!(game.calculate_outcome().scores[0].cards, 8);
    drive(&mut game, |game| game.state.phase == Phase::GameComplete);
    assert_eq!(game.state.outcome.as_ref().unwrap().scores[0].cards, 8);
    assert!(game.state.players[0].guest_workers.is_empty());
    assert!(game.state.lifecycle_trace.iter().all(|event| {
        event.actor != Some(0)
            || !matches!(event.result, Some(LifecycleResult::WorkerReturn { .. }))
    }));
}

#[test]
fn e_fishing_workers_classic_printed_rules_are_complete() {
    for numeric in [101161, 101198] {
        let id = CardId::try_from(numeric).unwrap();
        let definition = cards::card(id).expect("complete classic occupation definition");
        assert_eq!(definition.kind, cards::CardKind::Occupation);
        assert_eq!(definition.cost, cards::CardCost::OccupationActionFee);
        assert_eq!(definition.printed_points, 0);
        assert_eq!(cards::metadata(id).min_players, Some(3));
        assert!(CardId::IMPLEMENTED.contains(&id));
        if numeric == 101198 {
            assert_eq!(
                definition.prerequisite,
                cards::Prerequisite::RoundAtMost { maximum: 9 }
            );
        } else {
            assert_eq!(definition.prerequisite, cards::Prerequisite::None);
            assert_eq!(
                definition.abilities[0].trigger.target,
                cards::Target::GoodsTake
            );
            assert_eq!(definition.abilities[0].trigger.boundary, Boundary::Before);
            assert_eq!(
                definition.abilities[0].execution,
                abilities::Execution::Optional
            );
        }
    }
}

fn fixture(hands: [Vec<CardId>; PLAYER_COUNT]) -> Game {
    fixture_with_unplayed(hands, &[])
}
fn fixture_with_unplayed(hands: [Vec<CardId>; PLAYER_COUNT], unplayed: &[CardId]) -> Game {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new(hands.clone()).unwrap();
    for (player, cards) in hands.iter().enumerate() {
        for &card in cards {
            if unplayed.contains(&card) {
                continue;
            }
            let prepared = game
                .state
                .card_table
                .prepare_play(
                    player,
                    card,
                    &goods(&[
                        (Good::Food, 100),
                        (Good::Wood, 100),
                        (Good::Reed, 100),
                        (Good::Stone, 100),
                        (Good::Clay, 100),
                    ]),
                    CostChoice::Resources,
                    Some(0),
                    1,
                )
                .unwrap();
            let activation = game.allocate_id().unwrap();
            game.state
                .card_table
                .commit_play(prepared, activation)
                .unwrap();
        }
    }
    game
}

#[test]
fn e_fishing_workers_ratcatcher_restricts_one_offspring_only_in_two_rounds() {
    use crate::worker_availability::WorkerAvailability;
    let rat = CardId::try_from(101198).unwrap();
    let mut game = fixture([vec![rat], vec![], vec![], vec![], vec![]]);
    for player in &mut game.state.players {
        player.workers = vec![None; 5];
    }
    for round in [9, 10, 11, 12, 13] {
        game.state.round = round;
        game.state.current_player = Some(1);
        for worker in 0..5 {
            let unavailable = [10, 12].contains(&round) && worker == 2;
            assert_eq!(
                game.worker_availability(1, worker).unwrap().is_available(),
                !unavailable
            );
            assert_eq!(
                game.legal_actions().iter().any(|c| matches!(c,
                Command::Place { player: 1, worker: w, .. } if *w == worker)),
                !unavailable
            );
            assert!(game.worker_availability(0, worker).unwrap().is_available());
            if unavailable {
                assert!(matches!(
                    game.worker_availability(1, worker).unwrap(),
                    WorkerAvailability::CardRestricted { .. }
                ));
                let before = game.clone();
                assert!(
                    game.apply(
                        "blocked-offspring",
                        Command::Place {
                            player: 1,
                            worker,
                            space: "fishing".into()
                        }
                    )
                    .is_err()
                );
                assert_eq!(game, before);
            }
        }
        assert_eq!(game.state.players[1].workers.len(), 5);
    }
    game.state.round = 10;
    game.state.players[1].newborns.insert(3);
    assert!(matches!(
        game.worker_availability(1, 3).unwrap(),
        WorkerAvailability::Newborn
    ));
    game.state.players[1].workers[4] = Some("forest".into());
    assert!(matches!(
        game.worker_availability(1, 4).unwrap(),
        WorkerAvailability::Placed { .. }
    ));
    game.state.players[1].workers[0] = Some("fishing".into());
    game.state.players[1].workers[1] = Some("day_laborer".into());
    assert!(!game.has_unplaced_worker(1));
    game.state.round = 11;
    assert!(game.has_unplaced_worker(1));
}

#[test]
fn e_fishing_workers_ratcatcher_printed_round_limit_and_family_room_count() {
    let rat = CardId::try_from(101198).unwrap();
    let table = CardTable::new([vec![rat], vec![], vec![], vec![], vec![]]).unwrap();
    assert!(
        table
            .prepare_play(0, rat, &Inventory::new(), CostChoice::Resources, Some(0), 9)
            .is_ok()
    );
    assert!(
        table
            .prepare_play(
                0,
                rat,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                10
            )
            .is_err()
    );
    let prepared = table
        .prepare_play(0, rat, &Inventory::new(), CostChoice::Resources, Some(0), 9)
        .unwrap();
    let mut wire = serde_json::to_value(prepared).unwrap();
    wire["round"] = serde_json::json!(10);
    let prepared: PreparedPlay = serde_json::from_value(wire).unwrap();
    let mut current = table.clone();
    assert!(current.commit_play(prepared, 123).is_err());
    assert_eq!(current, table);
    let mut game = fixture([vec![rat], vec![], vec![], vec![], vec![]]);
    game.state.round = 10;
    game.state.players[1].workers = vec![None; 3];
    assert!(!game.can_grow_family(1, "family_growth_then_minor"));
    assert!(game.can_grow_family(1, "family_growth_without_room"));
    let score = game.calculate_outcome();
    assert_eq!(score.scores[1].family, 9);
    assert_eq!(
        cards::feeding_food_required(3, 0, &cards::card(rat).unwrap().modifiers),
        6
    );
    game.state.players[1].workers = vec![None; 5];
    assert!(!game.can_grow_family(1, "family_growth_without_room"));
}

fn start_fishing(game: &mut Game, food: u32) {
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, food)]);
    game.apply(
        "fish-place",
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    )
    .unwrap();
    drive(game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Fisherman)
        })
    });
}
fn choose_fisherman(game: &mut Game) -> Command {
    let choice = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Fisherman)
        .unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    game.apply("double-fishing", command.clone()).unwrap();
    command
}
fn complete(game: &mut Game) {
    drive(game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
}
fn toll_cards() -> Vec<CardId> {
    vec![
        CardId::Woodcutter,
        CardId::Academic,
        CardId::FishingRod,
        CardId::Raft,
        CardId::Canoe,
        CardId::FishTrap,
        CardId::LandingNet,
    ]
}
#[test]
fn e_fishing_workers_fisherman_doubles_physical_food_and_pays_each_improvement_after_receipt() {
    let mut game = fixture([
        vec![CardId::Fisherman],
        toll_cards(),
        vec![],
        vec![],
        vec![],
    ]);
    game.state.players[0].inventory.clear();
    game.state.players[1].inventory.clear();
    start_fishing(&mut game, 3);
    let choice = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|c| c.source_card == CardId::Fisherman)
        .unwrap();
    assert!(
        matches!(choice.effect, TimingEffect::DoubleActionFood { food: 3, ref payments } if payments.len() == 5)
    );
    choose_fisherman(&mut game);
    assert!(
        game.observe(0)
            .unwrap()
            .pending
            .unwrap()
            .action_food_double
            .is_some()
    );
    let pending = game.state.pending.as_ref().unwrap();
    assert_eq!(
        pending
            .bundles
            .iter()
            .filter(|b| matches!(b.from, GoodsSource::ActionSpace { .. }))
            .map(|b| b.goods.get(&Good::Food).copied().unwrap_or(0))
            .sum::<u32>(),
        3
    );
    assert!(pending.bundles.iter().any(|b| !b.base
        && b.from == GoodsSource::GeneralStock
        && b.goods == goods(&[(Good::Food, 3)])));
    drive(&mut game, |g| {
        g.state.lifecycle.iter().any(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::TransferActionFoodFees { .. }
            )
        })
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&6));
    assert!(game.state.players[1].inventory.is_empty());
    complete(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&5));
    assert!(
        game.state
            .spaces
            .iter()
            .find(|s| s.id == "fishing")
            .unwrap()
            .accumulation
            .is_empty()
    );
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(rounds::LifecycleResult::ActionFoodTransfers { .. })
                ))
            .count(),
        1
    );
}
#[test]
fn e_fishing_workers_fisherman_optional_decline_and_total_affordability() {
    let mut game = fixture([
        vec![CardId::Fisherman],
        toll_cards(),
        vec![],
        vec![],
        vec![],
    ]);
    game.state.players[0].inventory.clear();
    let recipient_before = game.state.players[1].inventory.clone();
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 2)]);
    game.apply(
        "no-money-fish",
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    )
    .unwrap();
    complete(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&2));
    assert_eq!(game.state.players[1].inventory, recipient_before);
    assert!(
        !game
            .state
            .trace
            .iter()
            .flat_map(|e| e.goods.iter())
            .any(|b| !b.base)
    );
    let mut game = fixture([
        vec![CardId::Fisherman],
        toll_cards(),
        vec![],
        vec![],
        vec![],
    ]);
    game.state.players[0].inventory = goods(&[(Good::Food, 1)]);
    start_fishing(&mut game, 2);
    let finish = Command::FinishTiming { player: 0 };
    game.apply("decline-double", finish).unwrap();
    complete(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&3));
    assert!(!game.state.lifecycle_trace.iter().any(|e| matches!(
        e.result,
        Some(rounds::LifecycleResult::ActionFoodTransfers { .. })
    )));
    let mut game = fixture([
        vec![CardId::Fisherman],
        toll_cards(),
        vec![],
        vec![],
        vec![],
    ]);
    game.state.players[0].inventory = goods(&[(Good::Food, 3)]);
    game.state.players[1].inventory.clear();
    start_fishing(&mut game, 1);
    choose_fisherman(&mut game);
    complete(&mut game);
    assert_eq!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(game.state.players[1].inventory.get(&Good::Food), Some(&5));
}
#[test]
fn e_fishing_workers_fisherman_self_ownership_and_general_stock_are_not_fees_or_base() {
    let mut game = fixture([
        vec![
            CardId::Fisherman,
            CardId::Ratcatcher,
            CardId::FishingRod,
            CardId::Raft,
            CardId::Canoe,
            CardId::FishTrap,
            CardId::LandingNet,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    game.state.players[0].inventory.clear();
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "fishing")
        .unwrap()
        .immediate = goods(&[(Good::Food, 7), (Good::Wood, 2)]);
    start_fishing(&mut game, 2);
    choose_fisherman(&mut game);
    let pending = game.state.pending.as_ref().unwrap();
    assert!(
        pending
            .action_food_double
            .as_ref()
            .unwrap()
            .payments
            .is_empty()
    );
    assert_eq!(
        pending
            .bundles
            .iter()
            .filter(|b| !b.base)
            .map(|b| b.goods.get(&Good::Food).copied().unwrap_or(0))
            .sum::<u32>(),
        2
    );
    complete(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&2));
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&15));
}
#[test]
fn e_fishing_workers_fisherman_stale_contract_and_recipient_overflow_refuse_atomically() {
    let mut game = fixture([
        vec![CardId::Fisherman],
        vec![CardId::FishingRod],
        vec![],
        vec![],
        vec![],
    ]);
    game.state.players[1].inventory = goods(&[(Good::Food, u32::MAX)]);
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 2)]);
    game.apply(
        "overflow-place",
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    )
    .unwrap();
    complete(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&4));
    let mut game = fixture([
        vec![CardId::Fisherman],
        vec![CardId::FishingRod],
        vec![],
        vec![],
        vec![],
    ]);
    start_fishing(&mut game, 2);
    choose_fisherman(&mut game);
    drive(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::TransferActionFoodFees { .. }
            )
        })
    });
    game.state.players[0].inventory.clear();
    let before = game.clone();
    assert!(
        game.apply("stale-fishing-transfer", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn e_fishing_workers_nonzero_fisherman_all_recipient_payments_are_atomic() {
    let mut game = fixture([
        vec![],
        vec![CardId::Woodcutter, CardId::FishingRod, CardId::Raft],
        vec![CardId::Academic, CardId::Farmer, CardId::Canoe],
        vec![CardId::Fisherman],
        vec![CardId::FishTrap, CardId::LandingNet],
    ]);
    game.state.current_player = Some(3);
    for player in &mut game.state.players {
        player.inventory.clear();
    }
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == "fishing")
        .unwrap()
        .accumulation = goods(&[(Good::Food, 3)]);
    game.apply(
        "nonzero-fish-place",
        Command::Place {
            player: 3,
            worker: 0,
            space: "fishing".into(),
        },
    )
    .unwrap();
    drive(&mut game, |g| g.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.player, 3);
    let choice = timing
        .choices
        .iter()
        .find(|c| c.source_card == CardId::Fisherman)
        .unwrap();
    let TimingEffect::DoubleActionFood { food, payments } = &choice.effect else {
        panic!("Fisherman contract");
    };
    assert_eq!(*food, 3);
    assert_eq!(payments.len(), 5);
    for (recipient, count) in [(1, 2), (2, 1), (4, 2)] {
        assert_eq!(
            payments
                .iter()
                .filter(|p| p.source.user() == recipient)
                .count(),
            count
        );
    }
    game.apply(
        "nonzero-double",
        Command::ChooseEffect {
            player: 3,
            key: choice.key,
        },
    )
    .unwrap();
    drive(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::TransferActionFoodFees { .. }
            )
        })
    });
    for tamper_source in [false, true] {
        let mut stale = game.clone();
        let rounds::LifecycleEffect::TransferActionFoodFees { contract, .. } =
            &mut stale.state.lifecycle.front_mut().unwrap().effect
        else {
            panic!("transfer");
        };
        if tamper_source {
            let source = &mut contract.source;
            source.source = crate::occupation_sources::RuleSource::Physical {
                source: crate::occupation_sources::PhysicalRuleSource {
                    activation_event_id: source.activation_event_id() + 1,
                    ..source.source.physical()
                },
            };
        } else {
            let payment = contract.payments.last_mut().unwrap();
            payment.source = crate::occupation_sources::RuleSource::Physical {
                source: crate::occupation_sources::PhysicalRuleSource {
                    activation_event_id: payment.source.activation_event_id() + 1,
                    ..payment.source.physical()
                },
            };
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("stale-nonzero-payment", Command::Advance)
                .is_err()
        );
        assert_eq!(stale, before);
    }
    // The last recipient could accept one Food but cannot accept both tolls.
    // Earlier recipients must retain their inventory if aggregate validation fails.
    game.state.players[4]
        .inventory
        .insert(Good::Food, u32::MAX - 1);
    let before = game.clone();
    assert!(
        game.apply("last-recipient-overflow", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
    assert!(game.state.players[1].inventory.is_empty());
    assert!(game.state.players[2].inventory.is_empty());
    assert_eq!(game.state.players[3].inventory.get(&Good::Food), Some(&6));
    game.state.players[4].inventory.clear();
    complete(&mut game);
    for (player, food) in [(1, 2), (2, 1), (3, 1), (4, 2)] {
        assert_eq!(
            game.state.players[player].inventory.get(&Good::Food),
            Some(&food)
        );
    }
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .find(|e| {
            e.boundary.is_none()
                && matches!(
                    e.result,
                    Some(rounds::LifecycleResult::ActionFoodTransfers { .. })
                )
        })
        .unwrap();
    assert_eq!(receipt.actor, Some(3));
    let Some(rounds::LifecycleSubject::ActionFoodDouble { contract }) = &receipt.subject else {
        panic!("contract subject");
    };
    assert_eq!(
        receipt.operation.parent_event_id,
        Some(contract.source.trigger_event_id)
    );
    assert_eq!(
        contract.source.activation_event_id(),
        game.state
            .card_table
            .activation(CardId::Fisherman)
            .unwrap()
            .event_id
    );
}

#[test]
fn e_fishing_workers_unresolved_mushroom_reward_cannot_finance_fisherman() {
    for initial_food in [0, 1] {
        let mut game = fixture([
            vec![CardId::Fisherman, CardId::MushroomCollector],
            toll_cards(),
            vec![],
            vec![],
            vec![],
        ]);
        game.state.players[0].inventory = goods(&[(Good::Food, initial_food)]);
        game.state.players[1].inventory.clear();
        game.state
            .spaces
            .iter_mut()
            .find(|s| s.id == "fishing")
            .unwrap()
            .accumulation = goods(&[(Good::Food, 2), (Good::Wood, 1)]);
        game.apply(
            "reward-financing-place",
            Command::Place {
                player: 0,
                worker: 0,
                space: "fishing".into(),
            },
        )
        .unwrap();
        drive(&mut game, |g| {
            g.timing_observation().is_some_and(|t| {
                t.choices
                    .iter()
                    .any(|c| c.source_card == CardId::MushroomCollector)
            })
        });
        let timing = game.timing_observation().unwrap();
        assert_eq!(
            timing
                .choices
                .iter()
                .any(|c| c.source_card == CardId::Fisherman),
            initial_food == 1
        );
        if initial_food == 0 {
            assert_eq!(
                game.action_food_double_payments(0, 2),
                Err(RuleError::InsufficientGoods)
            );
        }
        let mushroom = timing
            .choices
            .iter()
            .find(|c| c.source_card == CardId::MushroomCollector)
            .unwrap();
        game.apply(
            "select-mushroom-reward",
            Command::ChooseEffect {
                player: 0,
                key: mushroom.key,
            },
        )
        .unwrap();
        assert_eq!(
            game.state.players[0]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            initial_food
        );
        if initial_food == 0 {
            assert_eq!(
                game.action_food_double_payments(0, 2),
                Err(RuleError::InsufficientGoods)
            );
        } else {
            assert_eq!(game.action_food_double_payments(0, 2).unwrap().len(), 5);
            choose_fisherman(&mut game);
        }
        complete(&mut game);
        assert_eq!(
            game.state.players[0].inventory.get(&Good::Food),
            Some(&if initial_food == 0 { 4 } else { 2 })
        );
        assert_eq!(
            game.state.players[1]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0),
            if initial_food == 0 { 0 } else { 5 }
        );
    }
}

#[test]
fn e_fishing_workers_fisherman_preserves_take_facts_and_non_fishing_exclusion() {
    let mut game = fixture([vec![CardId::Fisherman], vec![], vec![], vec![], vec![]]);
    start_fishing(&mut game, 2);
    choose_fisherman(&mut game);
    complete(&mut game);
    let event = game
        .state
        .trace
        .iter()
        .find(|event| event.stage == Stage::GoodsTakeAfter)
        .unwrap();
    let context = rule_actions::TimingContext::from_work(event, game.state.round, None).unwrap();
    let value = serde_json::to_value(context).unwrap();
    assert_eq!(value["taken"]["food"], 2);
    assert_eq!(value["taken_from_action_space"]["food"], 2);
    let mut game = fixture([vec![CardId::Fisherman], vec![], vec![], vec![], vec![]]);
    game.apply(
        "not-fishing",
        Command::Place {
            player: 0,
            worker: 0,
            space: "day_laborer".into(),
        },
    )
    .unwrap();
    complete(&mut game);
    assert!(
        !game
            .state
            .trace
            .iter()
            .flat_map(|event| &event.goods)
            .any(|bundle| !bundle.base)
    );
    let mut game = fixture([vec![CardId::Fisherman], vec![], vec![], vec![], vec![]]);
    let fishing = game
        .state
        .spaces
        .iter_mut()
        .find(|space| space.id == "fishing")
        .unwrap();
    fishing.accumulation = goods(&[(Good::Wood, 5)]);
    fishing.immediate = goods(&[(Good::Food, 7)]);
    game.apply(
        "fishing-without-physical-food",
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    )
    .unwrap();
    complete(&mut game);
    assert!(
        !game
            .state
            .trace
            .iter()
            .flat_map(|event| &event.goods)
            .any(|bundle| !bundle.base)
    );
}
fn return_toll(game: &mut Game) {
    let prepared = game
        .state
        .card_table
        .prepare_play(
            1,
            CardId::MadonnaStatue,
            &Inventory::new(),
            CostChoice::ReturnImprovements {
                cards: vec![CardId::FishingRod, CardId::Raft],
            },
            None,
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
}
#[test]
fn e_fishing_workers_returned_improvement_stops_future_toll_and_stale_contract() {
    for chosen in [false, true] {
        let mut game = fixture_with_unplayed(
            [
                vec![CardId::Fisherman],
                vec![
                    CardId::Woodcutter,
                    CardId::FishingRod,
                    CardId::Raft,
                    CardId::MadonnaStatue,
                ],
                vec![],
                vec![],
                vec![],
            ],
            &[CardId::MadonnaStatue],
        );
        start_fishing(&mut game, 2);
        assert_eq!(game.action_food_double_payments(0, 2).unwrap().len(), 2);
        let food_before = game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0);
        if chosen {
            choose_fisherman(&mut game);
        }
        return_toll(&mut game);
        if chosen {
            drive(&mut game, |g| {
                g.state.lifecycle.front().is_some_and(|step| {
                    matches!(
                        step.effect,
                        rounds::LifecycleEffect::TransferActionFoodFees { .. }
                    )
                })
            });
            let before = game.clone();
            assert!(game.apply("stale-returned-toll", Command::Advance).is_err());
            assert_eq!(game, before);
        } else {
            assert!(game.action_food_double_payments(0, 2).unwrap().is_empty());
            choose_fisherman(&mut game);
            complete(&mut game);
            assert_eq!(
                game.state.players[0].inventory.get(&Good::Food),
                Some(&(food_before + 4))
            );
        }
    }
}

#[test]
fn e_fishing_workers_ratcatcher_stale_placement_handoff_and_returns() {
    let mut game = fixture([vec![CardId::Ratcatcher], vec![], vec![], vec![], vec![]]);
    game.state.players[1].workers = vec![None; 3];
    game.state.round = 9;
    game.state.current_player = Some(1);
    game.apply(
        "before-restriction",
        Command::Place {
            player: 1,
            worker: 2,
            space: "fishing".into(),
        },
    )
    .unwrap();
    game.apply("place-before", Command::Advance).unwrap();
    game.state.round = 10;
    let before = game.clone();
    assert!(
        game.apply("stale-worker-qualification", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);

    let mut game = fixture([vec![CardId::Ratcatcher], vec![], vec![], vec![], vec![]]);
    game.state.round = 10;
    for player in &mut game.state.players {
        player.workers = vec![Some("grain_seeds".into()); 3];
    }
    game.state.players[0].workers[0] = None;
    game.state.players[1].workers[2] = None;
    game.state.players[2].workers[0] = None;
    game.apply(
        "handoff-fishing",
        Command::Place {
            player: 0,
            worker: 0,
            space: "fishing".into(),
        },
    )
    .unwrap();
    complete(&mut game);
    assert_eq!(game.state.current_player, Some(2));
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert_eq!(game.state.players[1].workers[2], None);
    let operation = game.operation("worker-return", None).unwrap();
    Game::queue_operation(
        &mut game.state.lifecycle,
        Phase::ReturnHome,
        10,
        &operation,
        Some(1),
        rounds::LifecycleEffect::ReturnWorker {
            player: 1,
            worker: WorkerRef::Family { index: 0 },
        },
    );
    complete(&mut game);
    assert!(game.worker_availability(1, 0).unwrap().is_available());
    assert!(!game.worker_availability(1, 2).unwrap().is_available());
    game.state.round = 11;
    assert!(game.worker_availability(1, 2).unwrap().is_available());
}

fn drive(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..2000 {
        if stop(game) {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
            && game.state.phase == Phase::Work
        {
            [
                "p5_wood_4",
                "p5_clay_3",
                "reed_bank",
                "clay_pit",
                "fishing",
                "day_laborer",
                "grain_seeds",
                "p5_reed_stone_wood",
                "p5_build_room_or_traveling_players",
                "starting_player",
            ]
            .iter()
            .find_map(|space| {
                actions
                    .iter()
                    .find(|action| matches!(action,Command::Place {space:id,..} if id==space))
            })
            .cloned()
            .or_else(|| game.recommend())
            .unwrap_or_else(|| {
                panic!(
                    "no worker progress in round {}: {actions:?}",
                    game.state.round
                )
            })
        } else {
            game.recommend()
                .unwrap_or_else(|| panic!("no resolution progress: {actions:?}"))
        };
        game.apply(&format!("fishing-driver-{}", game.ledger.len()), command)
            .unwrap();
    }
    panic!("focused Fishing/worker operation did not reach its boundary");
}
fn turn(game: &mut Game, round: u8, player: usize) {
    drive(game, |g| {
        g.state.round == round
            && g.state.phase == Phase::Work
            && g.state.current_player == Some(player)
            && g.state.pending.is_none()
            && g.state.lifecycle.is_empty()
    });
}
fn ordinary_move(game: &mut Game, space: &str) {
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command,Command::Place {space:id,..} if id==space))
        .unwrap_or_else(|| panic!("no normal placement in {space}: {:?}", game.legal_actions()));
    game.apply(&format!("ordinary-place-{}", game.ledger.len()), command)
        .unwrap();
    drive(game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.stage == Stage::ActionChoice)
            || g.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::Fisherman)
            })
            || (g.state.pending.is_none() && g.state.lifecycle.is_empty())
    });
}
fn ordinary_play(game: &mut Game, space: &str, card: CardId) {
    ordinary_move(game, space);
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| matches!(command,Command::ChooseCard {card:id,..} if *id==card))
        .unwrap();
    game.apply(&format!("ordinary-card-{}", game.ledger.len()), command)
        .unwrap();
    complete(game);
}

fn ratcatcher_history_turn(game: &mut Game, round: u8, reserved_space: &str) {
    for _ in 0..10_000 {
        if game.state.round == round
            && game.state.phase == Phase::Work
            && game.state.current_player == Some(1)
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            return;
        }
        let actions = game.legal_actions();
        let command = if game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
        {
            [
                "p5_wood_4",
                "p5_clay_3",
                "forest",
                "clay_pit",
                "day_laborer",
                "grain_seeds",
                "reed_bank",
                "fishing",
                "p5_reed_stone_wood",
                "p5_build_room_or_traveling_players",
                "starting_player",
            ]
            .iter()
            .filter(|space| game.state.round != round || **space != reserved_space)
            .find_map(|space| {
                actions.iter().find(
                    |command| matches!(command, Command::Place { space: id, .. } if id == space),
                )
            })
            .cloned()
            .expect("ordinary resource placement keeps the reserved route open")
        } else {
            game.recommend().expect("normal history continuation")
        };
        game.apply(&format!("rat-history-{}", game.ledger.len()), command)
            .unwrap();
    }
    panic!("normal Ratcatcher history did not reach round {round}");
}

#[test]
fn e_fishing_workers_ratcatcher_accepted_history_restricted_rounds_save_replay_and_undo() {
    use crate::worker_availability::{WorkerAvailability, WorkerRestrictionSource};
    let seed = (0..20_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::E], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Fisherman)
                && hands[0].contains(&CardId::Ratcatcher)
                && hands[1].contains(&CardId::FishingRod)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
    ordinary_play(&mut game, "occupation", CardId::Fisherman);
    turn(&mut game, 1, 1);
    ordinary_move(&mut game, "p5_wood_4");
    complete(&mut game);
    turn(&mut game, 1, 0);
    ordinary_play(
        &mut game,
        "p5_occupation_or_family_growth",
        CardId::Ratcatcher,
    );
    turn(&mut game, 1, 1);
    ordinary_play(&mut game, "starting_player", CardId::FishingRod);
    ratcatcher_history_turn(&mut game, 2, "p5_wood_4");
    ordinary_move(&mut game, "p5_wood_4");
    complete(&mut game);
    ratcatcher_history_turn(&mut game, 2, "reed_bank");
    ordinary_move(&mut game, "reed_bank");
    complete(&mut game);
    ratcatcher_history_turn(&mut game, 3, "reed_bank");
    ordinary_move(&mut game, "reed_bank");
    complete(&mut game);
    ratcatcher_history_turn(&mut game, 3, "build_rooms_or_stables");
    ordinary_move(&mut game, "build_rooms_or_stables");
    game.apply(
        "rat-history-build-room",
        Command::ChooseFarm {
            construction_payment: None,
            decline_hedge_keeper: false,
            wood_substitution: None,
            wood_carver: None,
            player: 1,
            plan: farm::FarmPlan::Build {
                rooms: vec![farm::CellId::try_from(2).unwrap()],
                stables: vec![],
            },
            room_costs: vec![cards::RoomCostChoice::Ordinary],
            renovation_cost: None,
        },
    )
    .unwrap();
    complete(&mut game);
    assert_eq!(game.state.players[1].farm.room_count(), 3);
    ratcatcher_history_turn(&mut game, 7, "family_growth_then_minor");
    ordinary_move(&mut game, "family_growth_then_minor");
    assert_eq!(game.state.players[1].workers.len(), 3);
    assert!(game.state.players[1].newborns.contains(&2));
    assert_eq!(
        game.worker_availability(1, 2).unwrap(),
        WorkerAvailability::Placed {
            space: "family_growth_then_minor".into(),
        }
    );
    game.apply(
        "rat-history-decline-minor",
        Command::FinishAction { player: 1 },
    )
    .unwrap();
    complete(&mut game);
    let activation = game
        .state
        .card_table
        .activation(CardId::Ratcatcher)
        .unwrap()
        .event_id;
    for round in [10, 11, 12, 13] {
        ratcatcher_history_turn(&mut game, round, "day_laborer");
        let expected = if [10, 12].contains(&round) {
            WorkerAvailability::CardRestricted {
                source: WorkerRestrictionSource {
                    card: CardId::Ratcatcher,
                    owner: 0,
                    activation_event_id: activation,
                },
            }
        } else {
            WorkerAvailability::Available
        };
        assert_eq!(game.state.players[1].workers.len(), 3);
        assert_eq!(game.worker_availability(1, 2).unwrap(), expected);
        assert!(game.has_unplaced_worker(1));
        assert_eq!(game.observe(1).unwrap().worker_availability[1][2], expected);
        assert_eq!(
            game.observe_bot(1).unwrap().worker_availability[1][2],
            expected
        );
        assert_eq!(
            game.legal_actions().iter().any(|command| matches!(
                command,
                Command::Place {
                    player: 1,
                    worker: 2,
                    ..
                }
            )),
            ![10, 12].contains(&round)
        );
        let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored, game);
        let replay = game.record().replay().unwrap();
        replay.validate().unwrap();
        assert_eq!(replay.game().state, game.state);
        assert_eq!(replay.record(), game.record());
        if [10, 12].contains(&round) {
            // Exercise Undo on its own accepted-history branch: the forward
            // record intentionally omits Undo and preserves no allocator gaps.
            let mut attempt = game.clone();
            let before = game.state.clone();
            let record_before = game.record();
            let command = Command::Place {
                player: 1,
                worker: 0,
                space: "day_laborer".into(),
            };
            assert!(game.legal_actions().contains(&command));
            attempt
                .apply(&format!("rat-history-placement-{round}"), command)
                .unwrap();
            complete(&mut attempt);
            attempt
                .apply(
                    &format!("rat-history-undo-{round}"),
                    Command::Undo { player: 1 },
                )
                .unwrap();
            assert_eq!(attempt.state, before);
            assert_eq!(attempt.record(), record_before);
            assert_eq!(attempt.worker_availability(1, 2).unwrap(), expected);
            attempt.validate().unwrap();
        }
    }
}

#[test]
fn e_fishing_workers_real_hand_save_retry_undo_and_public_record() {
    let seed = (0..20_000)
        .find(|&seed| {
            let hands = setup::deal_cards_from_pool(seed, &[Deck::E], None)
                .unwrap()
                .hands;
            hands[0].contains(&CardId::Fisherman)
                && hands[0].contains(&CardId::Ratcatcher)
                && hands[1].contains(&CardId::FishingRod)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::E]).unwrap();
    turn(&mut game, 1, 0);
    ordinary_play(&mut game, "occupation", CardId::Fisherman);
    turn(&mut game, 1, 1);
    ordinary_move(&mut game, "p5_wood_4");
    complete(&mut game);
    turn(&mut game, 1, 0);
    ordinary_play(
        &mut game,
        "p5_occupation_or_family_growth",
        CardId::Ratcatcher,
    );
    turn(&mut game, 1, 1);
    ordinary_play(&mut game, "starting_player", CardId::FishingRod);
    turn(&mut game, 2, 1);
    ordinary_move(&mut game, "day_laborer");
    complete(&mut game);
    turn(&mut game, 2, 0);
    let before = game.clone();
    ordinary_move(&mut game, "fishing");
    let choice = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::Fisherman)
        .unwrap();
    let command = Command::ChooseEffect {
        player: 0,
        key: choice.key,
    };
    let mut bot = game.clone();
    assert!(bot.legal_actions().contains(&command));
    bot.apply_bot("bot-double-fishing", command.clone())
        .unwrap();
    complete(&mut bot);
    let completed_bot = bot.clone();
    bot.apply_bot("bot-double-fishing", command.clone())
        .unwrap();
    assert_eq!(
        bot, completed_bot,
        "completed retry cannot repeat bonus or tolls"
    );
    assert_eq!(
        bot.apply_bot("bot-fish-undo", Command::Undo { player: 0 }),
        Err(RuleError::BotUndoForbidden)
    );
    assert_eq!(bot, completed_bot);
    assert!(
        bot.apply("human-bot-fish-undo", Command::Undo { player: 0 })
            .is_err()
    );
    assert_eq!(bot, completed_bot);
    let saved_bot: Game = serde_json::from_str(&serde_json::to_string(&bot).unwrap()).unwrap();
    saved_bot.validate().unwrap();
    assert_eq!(saved_bot, bot);
    let bot_replay = bot.record().replay().unwrap();
    bot_replay.validate().unwrap();
    assert_eq!(bot_replay.record(), bot.record());
    assert_eq!(bot_replay.game().state, bot.state);
    game.apply("double-fishing", command.clone()).unwrap();
    let selected = game.clone();
    game.apply("double-fishing", command).unwrap();
    assert_eq!(game, selected);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let mut tampered = restored.clone();
    tampered
        .state
        .pending
        .as_mut()
        .unwrap()
        .action_food_double
        .as_mut()
        .unwrap()
        .food += 1;
    assert!(tampered.validate().is_err());
    drive(&mut restored, |g| {
        g.state.lifecycle.iter().any(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::TransferActionFoodFees { .. }
            )
        })
    });
    let settlement: Game =
        serde_json::from_str(&serde_json::to_string(&restored).unwrap()).unwrap();
    settlement.validate().unwrap();
    complete(&mut restored);
    let recipient_food = before.state.players[1]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    assert_eq!(
        restored.state.players[1].inventory.get(&Good::Food),
        Some(&(recipient_food + 1))
    );
    restored
        .apply("undo-fishing-contract", Command::Undo { player: 0 })
        .unwrap();
    assert_eq!(restored.state, before.state);
    complete(&mut game);
    assert_eq!(
        bot.state, game.state,
        "Human and Bot resolve the same bonus and transfers"
    );
    let replay = game.record().replay().unwrap();
    let mut replay_view = replay.game().observe_bot(0).unwrap();
    let mut live_view = game.observe_bot(0).unwrap();
    // Public record replay deliberately executes without human undo affordances.
    replay_view.undo_barrier_warning = None;
    live_view.undo_barrier_warning = None;
    let replay_value = serde_json::to_value(replay_view).unwrap();
    let live_value = serde_json::to_value(live_view).unwrap();
    let different: Vec<_> = live_value
        .as_object()
        .unwrap()
        .keys()
        .filter(|key| replay_value[*key] != live_value[*key])
        .collect();
    assert!(
        different.is_empty(),
        "public replay differs in {different:?}"
    );
}

#[test]
fn e_fishing_workers_committed_tolls_survive_grocer_during_trickster() {
    for initial_food in [3, 5] {
        for grocer_owner in [0, 2] {
            let mut hands = [
                vec![CardId::Fisherman, CardId::Trickster],
                toll_cards(),
                vec![],
                vec![],
                vec![],
            ];
            hands[grocer_owner].push(CardId::Grocer);
            let mut game = fixture(hands);
            game.state.players[0].inventory = goods(&[(Good::Food, initial_food)]);
            if grocer_owner != 0 {
                game.state.players[grocer_owner].inventory = goods(&[(Good::Food, 2)]);
            }
            let recipient_food = game.state.players[1]
                .inventory
                .get(&Good::Food)
                .copied()
                .unwrap_or(0);
            start_fishing(&mut game, 1);
            choose_fisherman(&mut game);
            let at_trickster = |g: &Game| {
                g.timing_observation().is_some_and(|t| {
                    t.choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::Trickster)
                })
            };
            drive(&mut game, at_trickster);
            let activation = game
                .state
                .card_table
                .activation(CardId::Grocer)
                .unwrap()
                .event_id;
            let purchase = Command::ChooseEffect {
                player: grocer_owner,
                key: BoundaryKey::Ability {
                    instance_id: activation,
                    ability_index: 0,
                },
            };
            let mut purchases = 0;
            for index in 0..2 {
                let before = game.clone();
                if !game
                    .legal_actions_for(grocer_owner)
                    .unwrap()
                    .contains(&purchase)
                {
                    assert!(
                        game.apply(&format!("pledged-grocer-{index}"), purchase.clone())
                            .is_err()
                    );
                    assert_eq!(
                        game, before,
                        "reserved toll funds cannot be spent atomically"
                    );
                    break;
                }
                game.apply(&format!("pledged-grocer-{index}"), purchase.clone())
                    .unwrap();
                if grocer_owner == 0 && initial_food == 5 && index == 0 {
                    drive(&mut game, |g| {
                        matches!(
                            g.state.lifecycle.front().map(|step| &step.effect),
                            Some(crate::rounds::LifecycleEffect::PayAbility { .. })
                        )
                    });
                    let saved = serde_json::to_string(&game).unwrap();
                    let restored: Game = serde_json::from_str(&saved).unwrap();
                    assert_eq!(restored, game);
                    let mut tampered = restored;
                    let crate::rounds::LifecycleEffect::PayAbility { goods, .. } =
                        &mut tampered.state.lifecycle.front_mut().unwrap().effect
                    else {
                        panic!("expected Grocer payment body");
                    };
                    *goods = crate::goods(&[(Good::Food, 3)]);
                    let before = tampered.clone();
                    assert_eq!(
                        tampered.apply("pledged-grocer-tampered-body", Command::Advance),
                        Err(RuleError::InsufficientGoods)
                    );
                    assert_eq!(tampered, before);
                }
                drive(&mut game, at_trickster);
                purchases += 1;
            }
            // The pending mandatory reward cannot finance a purchase. Surplus
            // Food and another player's inventory remain freely spendable.
            complete(&mut game);
            assert_eq!(
                purchases,
                if grocer_owner == 0 && initial_food == 3 {
                    0
                } else {
                    2
                }
            );
            assert_eq!(
                game.state.players[1].inventory[&Good::Food],
                recipient_food + 5
            );
            assert_eq!(
                game.state.players[0].inventory[&Good::Food],
                if grocer_owner == 0 {
                    1
                } else {
                    initial_food - 2
                }
            );
        }
    }
}
