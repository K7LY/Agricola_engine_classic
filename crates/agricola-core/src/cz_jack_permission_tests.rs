use super::*;
use crate::occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("jack-permission-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if stop(game) {
            return;
        }
        let command = if let Some(timing) = game.timing_observation() {
            Command::FinishTiming {
                player: timing.player,
            }
        } else {
            game.legal_actions()
                .into_iter()
                .find(|c| matches!(c, Command::Advance | Command::FinishAction { .. }))
                .expect("mechanical permission continuation")
        };
        apply(game, command);
    }
    panic!("bounded permission continuation");
}
fn fixture(card: CardId) -> (Game, OccupationLease) {
    let mut game = Game::new(12, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades, CardId::SleepingCorner],
        vec![],
        vec![card],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, id) in [(0, CardId::JackOfAllTrades), (2, card)] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                id,
                &goods(&[(Good::Food, 20)]),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    let event_id = game.allocate_id().unwrap();
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game.state.card_table.physical_rule_source(2, card).unwrap(),
            event_id,
        },
        expiry: LeaseExpiry::NextWorkTurn {
            work_phase_event_id: game.state.round_context.work_id,
            actor: 0,
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    (game, lease)
}
#[test]
fn cz_jack_permission_borrowed_occupied_space_quotes_the_real_user_and_lease() {
    let (mut game, lease) = fixture(CardId::FieldWarden);
    game.state.players[2].workers[0] = Some("plow_field".into());
    let permission = game
        .placement_permission(0, WorkerRef::Family { index: 0 }, "plow_field")
        .expect("borrowed Field Warden permits another household's occupation")
        .unwrap();
    let json = serde_json::to_value(permission).unwrap();
    assert_eq!(json["kind"], "borrowed");
    assert_eq!(json["source"]["event_id"], lease.source.event_id);
    assert_eq!(json["source"]["jack"]["owner"], 0);
    assert_eq!(json["source"]["copied"]["owner"], 2);
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::JackOfAllTrades)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::FieldWarden)
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::WorkerPlaceBody)
            && g.state.lifecycle.is_empty()
    });
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let reply = game
        .apply("borrowed-placement-body", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("borrowed-placement-body", Command::Advance)
            .unwrap(),
        reply
    );
    assert_eq!(
        restored
            .apply("borrowed-placement-body", Command::Advance)
            .unwrap(),
        reply
    );
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].workers[0], Some("plow_field".into()));
}
#[test]
fn cz_jack_permission_reacquiring_the_same_activation_cannot_reuse_an_old_place_quote() {
    let (mut game, lease) = fixture(CardId::FieldWarden);
    game.state.players[2].workers[0] = Some("plow_field".into());
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "plow_field".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::WorkerPlaceBody)
            && g.state.lifecycle.is_empty()
    });
    let replacement = OccupationLease {
        source: BorrowedRuleSource {
            event_id: game.allocate_id().unwrap(),
            ..lease.source
        },
        expiry: lease.expiry,
    };
    game.state
        .card_table
        .install_occupation_lease(replacement)
        .unwrap();
    let before = game.clone();
    assert!(game.apply("old-permit", Command::Advance).is_err());
    assert_eq!(game, before);
    assert!(game.state.players[0].workers[0].is_none());
}
#[test]
fn cz_jack_permission_chamberlain_borrowing_uses_early_spaces_without_owning_publication() {
    let (mut game, lease) = fixture(CardId::Chamberlain);
    game.state.round = 11;
    game.state.spaces = fixed_spaces();
    for id in game.round_order.iter().take(11) {
        game.state.spaces.push(round_space(id));
    }
    let physical = action_spaces::CardActionSpaceRef {
        card: CardId::Chamberlain,
        owner: 2,
        activation_event_id: lease.source.copied.activation_event_id,
    };
    assert_eq!(game.early_round_source(), Some(physical));
    assert!(
        game.quote_future_rounds(
            action_spaces::CardActionSpaceRef {
                owner: 0,
                ..physical
            },
            Some(future_rounds::StageFiveOrder::PlowThenGrowth)
        )
        .is_none()
    );
    let parent = game.allocate_id().unwrap();
    game.request_future_rounds(physical, parent, None).unwrap();
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: 2,
            order: future_rounds::StageFiveOrder::PlowThenGrowth,
        },
    );
    until(&mut game, |g| g.state.lifecycle.is_empty());
    // This fixture has no enclosing RoundStart; resume its ordinary work order.
    game.start_work_turn_order();
    let permission = game
        .placement_permission(
            0,
            WorkerRef::Family { index: 0 },
            "family_growth_without_room",
        )
        .expect("borrowed Chamberlain grants real later-round access")
        .unwrap();
    let json = serde_json::to_value(permission).unwrap();
    assert_eq!(json["kind"], "borrowed");
    assert_eq!(json["source"]["copied"]["owner"], 2);
    assert!(
        game.placement_permission(
            1,
            WorkerRef::Family { index: 0 },
            "family_growth_without_room"
        )
        .is_err()
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].workers.len(), 3);
}

#[test]
fn cz_jack_permission_borrowed_additional_space_benefit_keeps_physical_owner_and_fee_source() {
    let (mut game, lease) = fixture(CardId::MasterForester);
    game.create_card_action_space(
        2,
        CardId::MasterForester,
        lease.source.copied.activation_event_id,
    )
    .unwrap();
    let space = game
        .state
        .spaces
        .iter_mut()
        .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
        .unwrap();
    space.accumulation = goods(&[(Good::Wood, 2)]);
    let physical = action_spaces::CardActionSpaceRef {
        card: CardId::MasterForester,
        owner: 2,
        activation_event_id: lease.source.copied.activation_event_id,
    };
    assert_eq!(
        space.source,
        action_spaces::ActionSpaceSource::Card { source: physical }
    );
    assert!(
        game.action_space_fee(0, action_spaces::MASTER_FORESTER_SPACE)
            .unwrap()
            .is_none(),
        "a live copied ongoing owner benefit exempts its user"
    );
    assert!(
        game.action_space_fee(2, action_spaces::MASTER_FORESTER_SPACE)
            .unwrap()
            .is_none()
    );
    let fee = game
        .action_space_fee(1, action_spaces::MASTER_FORESTER_SPACE)
        .unwrap()
        .unwrap();
    assert_eq!(fee.source, physical);
    assert_eq!(fee.goods, goods(&[(Good::Food, 2)]));
    assert!(!occupation_sources::borrowable(CardId::Tavern));
    assert!(!occupation_sources::borrowable(CardId::Bureaucrat));
    let initial = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: action_spaces::MASTER_FORESTER_SPACE.into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::GoodsTakeBody)
            && g.state.lifecycle.is_empty()
    });
    let mut stale = game.clone();
    let renewed = OccupationLease {
        source: BorrowedRuleSource {
            event_id: stale.allocate_id().unwrap(),
            ..lease.source
        },
        expiry: lease.expiry,
    };
    stale
        .state
        .card_table
        .install_occupation_lease(renewed)
        .unwrap();
    let before = stale.clone();
    assert!(
        stale
            .apply("stale-owner-exemption", Command::Advance)
            .is_err()
    );
    assert_eq!(stale, before);
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
    assert_eq!(
        game.state
            .spaces
            .iter()
            .filter(|space| space.id == action_spaces::MASTER_FORESTER_SPACE)
            .count(),
        1
    );
    assert!(
        game.state
            .spaces
            .iter()
            .find(|space| space.id == action_spaces::MASTER_FORESTER_SPACE)
            .unwrap()
            .accumulation
            .is_empty()
    );
    assert!(
        game.state
            .card_table
            .owned(2)
            .unwrap()
            .contains(&CardId::MasterForester)
    );
    assert!(
        !game
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::MasterForester)
    );
    let completed: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| {
            event.actor == 0
                && event.space == action_spaces::MASTER_FORESTER_SPACE
                && event.stage == Stage::ActionUseAfter
        })
        .collect();
    assert_eq!(completed.len(), 1);
    let completed = completed[0];
    let operation = completed.operation.as_ref().unwrap();
    assert_eq!(operation.target, "action-use");
    assert_eq!(
        operation.parent_event_id,
        Some(completed.work_turn.event_id)
    );
    let cause = completed.action_cause.unwrap();
    assert_eq!(cause.player, 0);
    assert_eq!(cause.action_event_id, operation.event_id);
    assert_eq!(cause.work_turn_event_id, completed.work_turn.event_id);
    let fact = completed.action_use.as_ref().unwrap();
    assert_eq!(
        fact.placement.unwrap().worker,
        WorkerRef::Family { index: 0 }
    );
    assert_eq!(
        fact.card_space_visit,
        Some(action_spaces::CardActionSpaceVisit {
            source: physical,
            visitor: WorkerIdentity::Family { index: 0 },
        })
    );
    assert_eq!(fact.additional_space_owner_rule, Some(lease.rule_source()));
    assert_eq!(fact.taken, goods(&[(Good::Wood, 2)]));
    assert_eq!(fact.received, goods(&[(Good::Wood, 2)]));
    let placements: Vec<_> = game
        .state
        .trace
        .iter()
        .filter(|event| event.stage == Stage::WorkerPlaceBody && event.action_cause == Some(cause))
        .collect();
    assert_eq!(placements.len(), 1);
    assert_eq!(placements[0].actor, 0);
    assert_eq!(placements[0].space, action_spaces::MASTER_FORESTER_SPACE);
    assert_eq!(
        placements[0].operation.as_ref().unwrap().target,
        "worker-place"
    );
    assert_eq!(
        placements[0].operation.as_ref().unwrap().parent_event_id,
        Some(completed.work_turn.event_id)
    );
    assert_eq!(
        placements[0].action_use.as_ref().unwrap().placement,
        fact.placement
    );
    for (stage, target) in [
        (Stage::GoodsTakeBody, "goods-take"),
        (Stage::GoodsReceiveBody, "goods-receive"),
    ] {
        let bodies: Vec<_> = game
            .state
            .trace
            .iter()
            .filter(|event| event.stage == stage && event.action_cause == Some(cause))
            .collect();
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0].actor, 0);
        assert_eq!(bodies[0].operation.as_ref().unwrap().target, target);
        assert_eq!(
            bodies[0].operation.as_ref().unwrap().parent_event_id,
            Some(operation.event_id)
        );
        assert_eq!(bodies[0].goods.len(), 1);
        assert_eq!(bodies[0].goods[0].goods, goods(&[(Good::Wood, 2)]));
        assert_eq!(
            bodies[0].goods[0].from,
            GoodsSource::ActionSpace {
                space: action_spaces::MASTER_FORESTER_SPACE.into(),
            }
        );
    }
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, initial);
}

#[test]
fn cz_jack_permission_early_access_and_occupied_access_keep_independent_lease_proofs() {
    let (mut game, lease) = fixture(CardId::Chamberlain);
    let cells = vec![
        farm::CellId::new(4, 2).unwrap(),
        farm::CellId::new(3, 2).unwrap(),
    ];
    game.state.players[0].farm = farm::Farm::new()
        .plan(farm::FarmPlan::Plow {
            cells: cells.clone(),
            source: ploughs::PlowSource::Ordinary,
        })
        .unwrap()
        .0
        .plan(farm::FarmPlan::Sow {
            plantings: cells
                .into_iter()
                .map(|cell| farm::Planting {
                    site: cell.into(),
                    crop: farm::Crop::Grain,
                })
                .collect(),
        })
        .unwrap()
        .0;
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            0,
            CardId::SleepingCorner,
            &goods(&[(Good::Wood, 1)]),
            CostChoice::Resources,
            game.card_play_conditions(0, None),
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    let facts = game.card_farm_facts(0);
    game.state
        .card_table
        .commit_play_with_farm(prepared, event, facts, cards::CardPlayTiming::Ordinary)
        .unwrap();
    game.state.round = 11;
    game.state.spaces = fixed_spaces();
    for id in game.round_order.iter().take(11) {
        game.state.spaces.push(round_space(id));
    }
    let physical = action_spaces::CardActionSpaceRef {
        card: CardId::Chamberlain,
        owner: 2,
        activation_event_id: lease.source.copied.activation_event_id,
    };
    let parent = game.allocate_id().unwrap();
    game.request_future_rounds(physical, parent, None).unwrap();
    apply(
        &mut game,
        Command::ChooseFutureRoundOrder {
            player: 2,
            order: future_rounds::StageFiveOrder::PlowThenGrowth,
        },
    );
    until(&mut game, |g| g.state.lifecycle.is_empty());
    game.start_work_turn_order();
    game.state.players[2].workers[0] = Some("family_growth_without_room".into());
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "family_growth_without_room".into(),
        },
    );
    until(&mut game, |g| {
        g.state
            .pending
            .as_ref()
            .is_some_and(|p| p.stage == Stage::WorkerPlaceBody)
            && g.state.lifecycle.is_empty()
    });
    assert!(
        matches!(game.state.pending.as_ref().unwrap().placement_permission,Some(stored_goods::PlacementPermission::SourceAccess(occupation_sources::RuleSource::Physical {source})) if source.card==CardId::SleepingCorner)
    );
    let renewed = OccupationLease {
        source: BorrowedRuleSource {
            event_id: game.allocate_id().unwrap(),
            ..lease.source
        },
        expiry: lease.expiry,
    };
    game.state
        .card_table
        .install_occupation_lease(renewed)
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply("stale-independent-early-access", Command::Advance)
            .is_err()
    );
    assert_eq!(game, before);
}

#[test]
fn cz_jack_permission_actual_before_borrow_freezes_the_new_space_exemption() {
    let (mut game, lease) = fixture(CardId::MasterForester);
    game.state
        .card_table
        .expire_occupation_lease(lease.expiry)
        .unwrap();
    game.create_card_action_space(
        2,
        CardId::MasterForester,
        lease.source.copied.activation_event_id,
    )
    .unwrap();
    game.state
        .spaces
        .iter_mut()
        .find(|s| s.id == action_spaces::MASTER_FORESTER_SPACE)
        .unwrap()
        .accumulation = goods(&[(Good::Wood, 2)]);
    let food = game.state.players[0].inventory[&Good::Food];
    let owner_food = game.state.players[2].inventory[&Good::Food];
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: action_spaces::MASTER_FORESTER_SPACE.into(),
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::JackOfAllTrades)
        })
    });
    let key = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: CardId::MasterForester,
            },
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].inventory[&Good::Food], food - 1);
    assert_eq!(game.state.players[2].inventory[&Good::Food], owner_food);
    assert_eq!(game.state.players[0].inventory[&Good::Wood], 2);
    assert!(game.state.trace.iter().any(|event|event.stage==Stage::ActionUseAfter && event.action_use.as_ref().is_some_and(|fact|matches!(fact.additional_space_owner_rule,Some(occupation_sources::RuleSource::Borrowed {source}) if source.copied.card==CardId::MasterForester && source.copied.owner==2))));
}

#[test]
fn cz_jack_permission_single_conversion_body_keeps_the_selected_lease() {
    let (mut game, lease) = fixture(CardId::ClaySeller);
    game.state.players[0].inventory = goods(&[(Good::Clay, 2)]);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::ClaySeller,
            recipe_index: 1,
            units: 1,
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none() && step.event.operation.target == "goods-convert"
        })
    });
    let mut stale = game.clone();
    let renewed = OccupationLease {
        source: BorrowedRuleSource {
            event_id: stale.allocate_id().unwrap(),
            ..lease.source
        },
        expiry: lease.expiry,
    };
    stale
        .state
        .card_table
        .install_occupation_lease(renewed)
        .unwrap();
    let before = stale.clone();
    assert!(
        stale
            .apply("stale-single-conversion-body", Command::Advance)
            .is_err()
    );
    assert_eq!(stale, before);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let reply = game
        .apply("live-single-conversion-body", Command::Advance)
        .unwrap();
    assert_eq!(
        game.apply("live-single-conversion-body", Command::Advance)
            .unwrap(),
        reply
    );
    assert_eq!(
        restored
            .apply("live-single-conversion-body", Command::Advance)
            .unwrap(),
        reply
    );
    assert_eq!(game, restored);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Reed, 1)]));
    assert_eq!(game.state.players[2].inventory, goods(&[(Good::Food, 3)]));
    assert_eq!(game.state.players[0].workers, vec![None, None]);
}

#[test]
fn cz_jack_permission_same_cost_renewal_cannot_authorize_prepared_farm_payment_or_body() {
    let (mut game, _) = fixture(CardId::Carpenter);
    game.state.players[0].inventory = goods(&[(Good::Wood, 5), (Good::Reed, 2)]);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "build_rooms_or_stables".into(),
        },
    );
    until(&mut game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::ActionChoice && game.state.lifecycle.is_empty()
        })
    });
    let command = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseFarm {
            plan: farm::FarmPlan::Build { rooms, stables }, room_costs, ..
        } if rooms.len() == 1 && stables.is_empty()
            && room_costs.as_slice() == [cards::RoomCostChoice::Card { card: CardId::Carpenter }])
        })
        .expect("the copied Carpenter supplies its actual room cost");
    let independent = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command, Command::ChooseFarm {
            plan: farm::FarmPlan::Build { rooms, stables }, room_costs, ..
        } if rooms.len() == 1 && stables.is_empty()
            && room_costs.as_slice() == [cards::RoomCostChoice::Ordinary])
        })
        .expect("ordinary full-price construction remains an independent choice");
    let mut ordinary = game.clone();
    apply(&mut ordinary, independent);
    until(&mut ordinary, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::PaymentBody && game.state.lifecycle.is_empty()
        })
    });
    assert!(
        ordinary
            .state
            .pending
            .as_ref()
            .unwrap()
            .farm_fact()
            .unwrap()
            .borrowed_modifier_source
            .is_none()
    );
    let expiry = ordinary.state.card_table.occupation_lease().unwrap().expiry;
    ordinary
        .state
        .card_table
        .expire_occupation_lease(expiry)
        .unwrap();
    apply(&mut ordinary, Command::Advance);
    assert!(ordinary.state.players[0].inventory.is_empty());

    apply(&mut game, command);
    until(&mut game, |game| {
        game.state.pending.as_ref().is_some_and(|pending| {
            pending.stage == Stage::PaymentBody && game.state.lifecycle.is_empty()
        })
    });
    let selected = game.state.card_table.occupation_lease().unwrap();
    assert_eq!(
        game.state
            .pending
            .as_ref()
            .unwrap()
            .farm_fact()
            .unwrap()
            .borrowed_modifier_source,
        Some(selected.source)
    );
    for paid in [false, true] {
        let mut stale = game.clone();
        if paid {
            apply(&mut stale, Command::Advance);
            until(&mut stale, |game| {
                game.state.pending.as_ref().is_some_and(|pending| {
                    pending.stage == Stage::FarmBody && game.state.lifecycle.is_empty()
                })
            });
        }
        let renewed = OccupationLease {
            source: BorrowedRuleSource {
                event_id: stale.allocate_id().unwrap(),
                ..selected.source
            },
            expiry: selected.expiry,
        };
        stale
            .state
            .card_table
            .install_occupation_lease(renewed)
            .unwrap();
        assert_eq!(
            stale
                .room_build_cost(
                    0,
                    &stale.state.players[0].farm,
                    cards::RoomCostChoice::Card {
                        card: CardId::Carpenter
                    },
                    None
                )
                .unwrap(),
            goods(&[(Good::Wood, 3), (Good::Reed, 2)])
        );
        let before = stale.clone();
        assert!(
            stale
                .apply("stale-same-cost-farm-source", Command::Advance)
                .is_err()
        );
        assert_eq!(stale, before);
        assert_eq!(stale.state.players[0].farm.room_count(), 2);
        assert_eq!(
            stale.state.players[0].inventory,
            if paid {
                goods(&[(Good::Wood, 2)])
            } else {
                goods(&[(Good::Wood, 5), (Good::Reed, 2)])
            }
        );
    }
    until(&mut game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
    assert_eq!(game.state.players[0].farm.room_count(), 3);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Wood, 2)]));
}
