//! Deferred original receipts retain their action identity through returning home.
use super::*;
use crate::rounds::LifecycleStep;
use crate::rule_actions::EffectOption;
use std::collections::VecDeque;

fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("mail-test-{}", game.ledger.len()), command.clone())
        .unwrap_or_else(|error| panic!("{command:?}: {error}"));
}
fn step(game: &Game) -> Command {
    if game.housing_observation().is_some() {
        return game.recommend().unwrap();
    }
    let actions = game.legal_actions();
    for predicate in [
        |command: &Command| matches!(command, Command::FinishTiming { .. }),
        |command: &Command| {
            matches!(
                command,
                Command::FinishAction { .. } | Command::FinishBake { .. }
            )
        },
        |command: &Command| matches!(command, Command::Advance),
        |command: &Command| {
            matches!(
                command,
                Command::ChooseEffect { .. } | Command::ChooseEffectOption { .. }
            )
        },
    ] {
        if let Some(command) = actions.iter().find(|command| predicate(command)) {
            return command.clone();
        }
    }
    if let Some(command) = actions.iter().find(
        |command| matches!(command, Command::Place { player: 1, space, .. } if space == "fishing"),
    ) {
        return command.clone();
    }
    for space in [
        "day_laborer",
        "grain_seeds",
        "clay_pit",
        "reed_bank",
        "p5_wood_4",
        "p5_clay_3",
        "p5_reed_stone_wood",
        "fishing",
        "forest",
        "starting_player",
    ] {
        if let Some(command) = actions
            .iter()
            .find(|command| matches!(command, Command::Place { space: id, .. } if id == space))
        {
            return command.clone();
        }
    }
    game.recommend()
        .expect("short Mail flow has a continuation")
}
fn until(game: &mut Game, condition: impl Fn(&Game) -> bool) {
    for _ in 0..600 {
        if condition(game) {
            return;
        }
        apply(game, step(game));
    }
    panic!("Mail flow did not reach expected boundary");
}
fn finish_action(game: &mut Game) {
    until(game, |game| {
        game.state.pending.is_none() && game.state.lifecycle.is_empty()
    });
}
fn activate(game: &mut Game, owner: usize, card: CardId) {
    let prepared = game
        .state
        .card_table
        .prepare_play_with_conditions(
            owner,
            card,
            &game.state.players[owner].inventory,
            cards::CostChoice::Resources,
            game.card_play_conditions(owner, Some(0)),
            1,
        )
        .unwrap();
    let id = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, id).unwrap();
}
fn fixture(actor_cards: &[CardId], accumulation: Inventory, immediate: Inventory) -> Game {
    let mut game = Game::new(9137, 1).unwrap();
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0].push(CardId::MailCoachDriver);
    hands[1].extend_from_slice(actor_cards);
    game.state.card_table = CardTable::new(hands).unwrap();
    activate(&mut game, 0, CardId::MailCoachDriver);
    for &card in actor_cards {
        activate(&mut game, 1, card);
    }
    game.state.players[1].inventory.clear();
    let space = game
        .state
        .spaces
        .iter_mut()
        .find(|space| space.id == "forest")
        .unwrap();
    space.accumulation = accumulation;
    space.immediate = immediate;
    game
}
fn take(game: &mut Game) {
    apply(
        game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    finish_action(game);
}
fn seller_and_wood_buyer(accumulation: Inventory, immediate: Inventory) -> Game {
    let mut game = fixture(&[CardId::ResourceSeller], accumulation, immediate);
    game.state.card_table = CardTable::new([
        vec![CardId::MailCoachDriver],
        vec![CardId::ResourceSeller],
        vec![CardId::WoodBuyer],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [
        (0, CardId::MailCoachDriver),
        (1, CardId::ResourceSeller),
        (2, CardId::WoodBuyer),
    ] {
        activate(&mut game, owner, card);
    }
    game.state.players[2].inventory = goods(&[(Good::Food, 1)]);
    game
}
fn begin_receipts(game: &mut Game) {
    let mut queue: VecDeque<LifecycleStep> = VecDeque::new();
    game.queue_mail_coach_receipts(&mut queue, 1).unwrap();
    game.state.lifecycle = queue;
    game.refresh_lifecycle_state();
}
fn received_ids(game: &Game) -> Vec<u64> {
    game.state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(
                    event.result,
                    Some(LifecycleResult::DeferredActionReceipt { .. })
                )
        })
        .map(|event| event.operation.event_id)
        .collect()
}
fn assert_receipt_boundaries(game: &Game, id: u64) {
    let events: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.operation.event_id == id)
        .collect();
    assert_eq!(
        events
            .iter()
            .map(|event| event.boundary)
            .collect::<Vec<_>>(),
        vec![Some(Boundary::Before), None, Some(Boundary::After)]
    );
    assert!(events.iter().all(|event| event.actor == Some(1)));
}

#[test]
fn z_mail_mixed_food_split_keeps_take_facts_and_card_income_immediate() {
    let original = goods(&[(Good::Wood, 3), (Good::Food, 1)]);
    let mut game = fixture(
        &[CardId::Woodcutter],
        original.clone(),
        goods(&[(Good::Clay, 2)]),
    );
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    let originals = game.state.pending.as_ref().unwrap().bundles.clone();
    finish_action(&mut game);
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Food, 1), (Good::Wood, 1)])
    );
    let held = game.deferred_action_receipts();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].bundles.len(), 2);
    assert_eq!(held[0].bundles[0].goods, goods(&[(Good::Wood, 3)]));
    assert_eq!(held[0].bundles[0].bundle_id, originals[0].bundle_id);
    assert_eq!(
        held[0].bundles[0].receive_event_id,
        originals[0].receive_event_id
    );
    assert_eq!(
        held[0].bundles[0].from,
        GoodsSource::ActionSpace {
            space: "forest".into()
        }
    );
    assert_eq!(held[0].bundles[1].from, GoodsSource::GeneralStock);
    let take = game
        .state
        .trace
        .iter()
        .find(|event| event.actor == 1 && event.stage == Stage::GoodsTakeAfter)
        .unwrap();
    assert_eq!(take.goods, originals);
    let mut full = original;
    add_goods(&mut full, &goods(&[(Good::Clay, 2)]));
    assert!(game.state.trace.iter().any(|event| {
        event.actor == 1
            && event
                .action_use
                .as_ref()
                .is_some_and(|fact| fact.taken == full)
    }));
    let food = game
        .state
        .trace
        .iter()
        .find(|event| event.actor == 1 && event.stage == Stage::GoodsReceiveBody)
        .unwrap();
    assert_eq!(food.goods[0].goods, goods(&[(Good::Food, 1)]));
    let food_receive_id = food.goods[0].receive_event_id;
    assert_ne!(food_receive_id, originals[0].receive_event_id);
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, goods, .. }) if source.card() == CardId::Woodcutter && goods == &crate::goods(&[(Good::Wood, 1)]))));
    begin_receipts(&mut game);
    until(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Food, 1), (Good::Wood, 4), (Good::Clay, 2)])
    );
    let ids = received_ids(&game);
    assert_eq!(ids.len(), 2);
    assert_eq!(ids.iter().copied().collect::<BTreeSet<_>>().len(), 2);
    assert!(!ids.contains(&food_receive_id));
    for id in ids {
        assert_receipt_boundaries(&game, id);
    }
}

#[test]
fn z_mail_home_delivers_all_bodies_before_reactions_and_housing() {
    let mut game = fixture(
        &[CardId::MarketWoman],
        goods(&[(Good::Sheep, 2)]),
        goods(&[(Good::Vegetable, 1)]),
    );
    take(&mut game);
    assert!(game.state.players[1].inventory.is_empty());
    assert!(game.housing_observation().is_none());
    let held = game.deferred_action_receipts()[0].clone();
    begin_receipts(&mut game);
    until(&mut game, |game| game.housing_observation().is_some());
    let housing = game.housing_observation().unwrap();
    assert_eq!(housing.player, 1);
    assert_eq!(housing.cause.event_id, held.bundles[0].receive_event_id);
    assert_eq!(
        game.state.players[1].inventory.get(&Good::Vegetable),
        Some(&1)
    );
    assert_eq!(received_ids(&game).len(), 2);
    assert!(game.deferred_action_receipts().is_empty());
    assert!(!game.state.players[1].inventory.contains_key(&Good::Grain));
    apply(
        &mut game,
        Command::ChooseHousing {
            player: 1,
            plan: housing.recommended,
        },
    );
    until(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Grain), Some(&2));
    for bundle in &held.bundles {
        assert_receipt_boundaries(&game, bundle.receive_event_id);
        let after = game
            .state
            .lifecycle_trace
            .iter()
            .find(|event| {
                event.operation.event_id == bundle.receive_event_id
                    && event.boundary == Some(Boundary::After)
            })
            .unwrap();
        assert_eq!(after.action_cause, Some(held.cause));
        assert_eq!(
            after.operation.parent_event_id,
            Some(held.cause.action_event_id)
        );
        let context = serde_json::to_value(
            crate::rule_actions::TimingContext::from_lifecycle(after).unwrap(),
        )
        .unwrap();
        assert_eq!(context["action_space"], "forest");
        assert_eq!(
            context["goods_receipt"]["goods"],
            serde_json::to_value(&bundle.goods).unwrap()
        );
        assert_eq!(
            context["goods_receipt"]["from"],
            serde_json::to_value(&bundle.from).unwrap()
        );
        assert_eq!(
            context["goods_receipt"]["cause"],
            serde_json::to_value(cards::GoodsReceiptCause::Action).unwrap()
        );
    }
    let first_after = game
        .state
        .lifecycle_trace
        .iter()
        .position(|event| {
            event.operation.event_id == held.bundles[0].receive_event_id
                && event.boundary == Some(Boundary::After)
        })
        .unwrap();
    for id in received_ids(&game) {
        assert!(
            game.state
                .lifecycle_trace
                .iter()
                .position(|event| event.operation.event_id == id && event.boundary.is_none())
                .unwrap()
                < first_after
        );
    }
}

#[test]
fn z_mail_resource_seller_uses_original_action_aggregate_on_first_after_only() {
    let mut game = fixture(
        &[CardId::ResourceSeller],
        goods(&[(Good::Clay, 1)]),
        goods(&[(Good::Wood, 1), (Good::Reed, 1)]),
    );
    take(&mut game);
    assert!(game.state.players[1].inventory.is_empty());
    let activation = game
        .state
        .card_table
        .activation(CardId::ResourceSeller)
        .unwrap()
        .event_id;
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        0
    );
    let held = game.deferred_action_receipts()[0].clone();
    begin_receipts(&mut game);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::ResourceSeller)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.event_id, held.bundles[0].receive_event_id);
    assert_eq!(received_ids(&game).len(), 2);
    let choice = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::ResourceSeller)
        .unwrap();
    let gained = goods(&[(Good::Wood, 1), (Good::Clay, 1), (Good::Reed, 1)]);
    let effect = serde_json::to_value(&choice.effect).unwrap();
    let options: BTreeSet<Inventory> = serde_json::from_value(effect["options"].clone()).unwrap();
    assert!(options.contains(&gained));
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key: choice.key,
            option: EffectOption::Receive { goods: gained },
        },
    );
    until(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(
        game.source_uses(crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: activation
        }),
        3
    );
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Wood, 2), (Good::Clay, 2), (Good::Reed, 2)])
    );
    assert_eq!(game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, .. }) if source.card() == CardId::ResourceSeller)).count(), 1);
    let after = game
        .state
        .lifecycle_trace
        .iter()
        .find(|event| {
            event.operation.event_id == held.bundles[1].receive_event_id
                && event.boundary == Some(Boundary::After)
        })
        .unwrap();
    assert_eq!(
        game.deferred_action_received_aggregate(after.operation.event_id),
        Some(Inventory::new())
    );
}

#[test]
fn z_mail_saved_actual_take_retry_and_undo_restore_held_receipts() {
    let mut game = fixture(&[], goods(&[(Good::Wood, 3)]), Inventory::new());
    let checkpoint = game.clone();
    let command = Command::Place {
        player: 1,
        worker: 0,
        space: "forest".into(),
    };
    let accepted = game.apply("mail-place", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(game.apply("mail-place", command).unwrap(), accepted);
    assert_eq!(game, once);
    until(&mut game, |game| {
        !game.deferred_action_receipts().is_empty()
    });
    let held = game.deferred_action_receipts();
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(restored.deferred_action_receipts(), held);
    finish_action(&mut game);
    finish_action(&mut restored);
    assert_eq!(restored, game);
    apply(&mut restored, Command::Undo { player: 1 });
    assert_eq!(restored.state, checkpoint.state);
    assert!(restored.deferred_action_receipts().is_empty());
    assert_eq!(game.deferred_action_receipts(), held);
}

#[test]
fn z_mail_fully_purchased_first_bundle_completes_once_and_seller_uses_actual_remainder() {
    let mut game = seller_and_wood_buyer(goods(&[(Good::Wood, 1)]), goods(&[(Good::Clay, 1)]));
    let seller_activation = game
        .state
        .card_table
        .activation(CardId::ResourceSeller)
        .unwrap()
        .event_id;
    game.record_source_use(
        crate::occupation_sources::AbilityUseKey::Physical {
            activation_event_id: seller_activation,
        },
        None,
    )
    .unwrap();
    take(&mut game);
    let frozen = game.state.round_context.deferred_action_receipts[0].clone();
    let first = frozen.bundles[0].receive_event_id;
    begin_receipts(&mut game);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WoodBuyer)
        })
    });
    let purchase = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::WoodBuyer)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 2,
            key: purchase.key,
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.front().is_some_and(|step| {
            step.event.operation.event_id == first
                && step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::ReceiveDeferredActionBundle { .. }
                )
        })
    });
    assert!(
        game.deferred_action_receipts()[0].bundles[0]
            .goods
            .is_empty()
    );
    assert_eq!(game.state.round_context.deferred_action_receipts[0], frozen);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game
        .apply("mail-empty-first-body", Command::Advance)
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("mail-empty-first-body", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        restored
            .apply("mail-empty-first-body", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, restored);
    assert_eq!(received_ids(&game), vec![first]);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::ResourceSeller)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert_eq!(timing.operation.event_id, first);
    assert_eq!(received_ids(&game).len(), 2);
    assert!(game.deferred_action_receipts().is_empty());
    let seller = timing
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::ResourceSeller)
        .unwrap();
    let effect = serde_json::to_value(&seller.effect).unwrap();
    let options: BTreeSet<Inventory> = serde_json::from_value(effect["options"].clone()).unwrap();
    assert_eq!(options, [goods(&[(Good::Clay, 1)])].into_iter().collect());
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 1,
            key: seller.key,
            option: EffectOption::Receive {
                goods: goods(&[(Good::Clay, 1)]),
            },
        },
    );
    until(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Food, 1), (Good::Clay, 2)])
    );
    assert_eq!(game.state.players[2].inventory, goods(&[(Good::Wood, 1)]));
    assert_eq!(
        received_ids(&game)
            .iter()
            .filter(|&&id| id == first)
            .count(),
        1
    );
    assert_receipt_boundaries(&game, first);
    assert_eq!(game.state.round_context.deferred_action_receipts[0], frozen);
}

#[test]
fn z_mail_later_bundle_purchase_does_not_leave_a_stale_seller_aggregate() {
    let mut game = seller_and_wood_buyer(goods(&[(Good::Clay, 1)]), goods(&[(Good::Wood, 1)]));
    take(&mut game);
    let frozen = game.state.round_context.deferred_action_receipts[0].clone();
    begin_receipts(&mut game);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::WoodBuyer)
        })
    });
    assert_eq!(
        received_ids(&game),
        vec![frozen.bundles[0].receive_event_id]
    );
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Clay, 1)]));
    let purchase = game
        .timing_observation()
        .unwrap()
        .choices
        .into_iter()
        .find(|choice| choice.source_card == CardId::WoodBuyer)
        .unwrap();
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 2,
            key: purchase.key,
        },
    );
    until(&mut game, |game| {
        game.state.lifecycle.is_empty()
            || game.timing_observation().is_some_and(|timing| {
                timing
                    .choices
                    .iter()
                    .any(|choice| choice.source_card == CardId::ResourceSeller)
            })
    });
    assert!(
        game.timing_observation().is_none(),
        "Resource Seller cannot use wood purchased after the first bundle's Body"
    );
    assert_eq!(
        game.state.players[1].inventory,
        goods(&[(Good::Food, 1), (Good::Clay, 1)])
    );
    assert_eq!(game.state.players[2].inventory, goods(&[(Good::Wood, 1)]));
    assert_eq!(received_ids(&game).len(), 2);
    assert!(game.deferred_action_receipts().is_empty());
    assert_eq!(game.state.round_context.deferred_action_receipts[0], frozen);
}

#[test]
fn z_mail_normal_e_z_deal_actual_home_save_retry_undo_public_record() {
    let mut game = Game::with_decks(4, 0, vec![cards::Deck::E, cards::Deck::Z]).unwrap();
    assert!(
        game.state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::MailCoachDriver)
    );
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |game| {
        game.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::MailCoachDriver,
                    ..
                }
            )
        })
    });
    let play = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::MailCoachDriver,
                    ..
                }
            )
        })
        .unwrap();
    apply(&mut game, play);
    finish_action(&mut game);
    assert_eq!(game.state.current_player, Some(1));
    apply(
        &mut game,
        Command::Place {
            player: 1,
            worker: 0,
            space: "forest".into(),
        },
    );
    finish_action(&mut game);
    assert!(!game.state.players[1].inventory.contains_key(&Good::Wood));
    let forest = game.deferred_action_receipts()[0].clone();
    let mut last_placement = None;
    for _ in 0..600 {
        if game.state.phase == Phase::ReturnHome
            && game.state.lifecycle.front().is_some_and(|step| {
                step.event.operation.event_id == forest.bundles[0].receive_event_id
            })
        {
            break;
        }
        let command = step(&game);
        if let Command::Place { player, .. } = &command {
            last_placement = Some((*player, game.clone()));
        }
        apply(&mut game, command);
    }
    assert_eq!(game.state.phase, Phase::ReturnHome);
    assert!(
        game.state
            .players
            .iter()
            .all(|player| player.workers.iter().all(Option::is_none))
    );
    assert!(!game.state.players[1].inventory.contains_key(&Good::Wood));
    let returned: BTreeSet<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| event.operation.target == "worker-return" && event.boundary.is_none())
        .map(|event| event.operation.event_id)
        .collect();
    assert_eq!(returned.len(), 10);
    for id in returned {
        assert_eq!(
            game.state
                .lifecycle_trace
                .iter()
                .filter(|event| event.operation.event_id == id)
                .map(|event| event.boundary)
                .collect::<Vec<_>>(),
            vec![Some(Boundary::Before), None, Some(Boundary::After)]
        );
    }
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    restored.validate().unwrap();
    let receipt = game.apply("mail-home-before", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("mail-home-before", Command::Advance).unwrap(),
        receipt
    );
    assert_eq!(game, once);
    assert_eq!(
        restored
            .apply("mail-home-before", Command::Advance)
            .unwrap(),
        receipt
    );
    let body = game.apply("mail-home-body", Command::Advance).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("mail-home-body", Command::Advance).unwrap(),
        body
    );
    assert_eq!(game, once);
    assert_eq!(
        restored.apply("mail-home-body", Command::Advance).unwrap(),
        body
    );
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&3));
    until(&mut game, |game| game.deferred_action_receipts().is_empty());
    until(&mut restored, |game| {
        game.deferred_action_receipts().is_empty()
    });
    assert_eq!(game, restored);
    assert_eq!(game.state.players[1].inventory.get(&Good::Wood), Some(&3));
    assert_eq!(
        received_ids(&game)
            .iter()
            .filter(|&&id| id == forest.bundles[0].receive_event_id)
            .count(),
        1
    );
    let (actor, checkpoint) = last_placement.unwrap();
    apply(&mut restored, Command::Undo { player: actor });
    assert_eq!(restored.state, checkpoint.state);
    assert_eq!(
        restored.deferred_action_receipts(),
        checkpoint.deferred_action_receipts()
    );
    assert!(!restored.deferred_action_receipts().is_empty());
    restored.validate().unwrap();
    assert_eq!(
        restored.record().replay().unwrap().game().state,
        restored.state
    );
    until(&mut game, |game| {
        game.state.round == 2
            && game.state.phase == Phase::Work
            && game.state.pending.is_none()
            && game.state.lifecycle.is_empty()
    });
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert_eq!(replay.game().state, game.state);
    assert_eq!(replay.record(), record);
}

#[test]
fn resource_lender_replaces_the_mail_coach_receipt_when_the_goods_arrive() {
    let card = CardId::ResourceLender;
    let mut game = fixture(
        &[card],
        goods(&[(Good::Wood, 1)]),
        goods(&[(Good::Clay, 1), (Good::Food, 1)]),
    );
    take(&mut game);
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 1)]));
    assert!(game.state.card_table.reservations().next().is_none());
    begin_receipts(&mut game);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == card)
        })
    });
    let key = game.timing_observation().unwrap().choices[0].key;
    for good in [Good::Wood, Good::Wood, Good::Clay, Good::Wood] {
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 1,
                key,
                option: crate::rule_actions::EffectOption::LendActionResource { good },
            },
        );
    }
    until(&mut game, |game| game.state.lifecycle.is_empty());
    assert_eq!(game.state.players[1].inventory, goods(&[(Good::Food, 1)]));
    assert_eq!(received_ids(&game).len(), 2);
    let scheduled: Vec<_> = game
        .state
        .card_table
        .reservations()
        .filter(|reservation| reservation.source == card)
        .map(|reservation| (reservation.round, reservation.goods.clone()))
        .collect();
    assert_eq!(
        scheduled,
        [
            (2, goods(&[(Good::Wood, 1)])),
            (3, goods(&[(Good::Clay, 1)])),
            (4, goods(&[(Good::Wood, 1)])),
        ]
    );
}
