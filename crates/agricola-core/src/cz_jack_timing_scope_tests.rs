use super::*;
use crate::occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease};

#[track_caller]
fn apply(game: &mut Game, command: Command) {
    let summary = format!("{command:?}");
    if let Err(error) = game.apply(&format!("jack-scope-{}", game.ledger.len()), command) {
        panic!("{summary}: {error}");
    }
}

fn progress(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        Command::FinishTiming {
            player: timing.player,
        }
    } else if let Some(housing) = game.housing_observation() {
        Command::ChooseHousing {
            player: housing.player,
            plan: housing.recommended,
        }
    } else {
        game.recommend().expect("the harvest continues")
    };
    apply(game, command);
}

fn until(game: &mut Game, ready: impl Fn(&Game) -> bool) {
    for _ in 0..240 {
        if ready(game) {
            return;
        }
        progress(game);
    }
    panic!("the harvest did not reach its next decision");
}

fn pasture(game: &mut Game, player: usize, cells: &[farm::CellId]) {
    let mut edge_counts = BTreeMap::new();
    for cell in cells {
        for edge in cell.edges() {
            *edge_counts.entry(edge).or_insert(0) += 1;
        }
    }
    game.state.players[player].farm = game.state.players[player]
        .farm
        .plan(farm::FarmPlan::Fence {
            edges: edge_counts
                .into_iter()
                .filter_map(|(edge, count)| (count == 1).then_some(edge))
                .collect(),
        })
        .unwrap()
        .0;
}

fn purchase_birth_receipt(game: &mut Game, receipt: u64) -> Vec<usize> {
    let mut owners = vec![];
    for _ in 0..240 {
        if game.state.round > 4 && game.state.lifecycle.is_empty() {
            return owners;
        }
        if let Some(timing) = game.timing_observation()
            && let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::BigBacker)
        {
            assert_eq!(timing.operation.event_id, receipt);
            assert_eq!(timing.boundary, Boundary::After);
            assert!(matches!(&choice.effect,
                TimingEffect::BuyReceivedAnimal { seller: 2, animals }
                if animals == &vec![Good::Sheep]));
            owners.push(timing.player);
            apply(
                game,
                Command::ChooseEffectOption {
                    player: timing.player,
                    key: choice.key,
                    option: EffectOption::BuyReceivedAnimal {
                        animal: Good::Sheep,
                    },
                },
            );
        } else {
            progress(game);
        }
    }
    panic!("birth purchases did not settle");
}

#[test]
fn big_backer_birth_receipt_source_scope_offers_each_source_once_in_owner_order() {
    let mut game = Game::new(105_001, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![CardId::BigBacker],
        vec![CardId::Shepherd],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [
        (0, CardId::JackOfAllTrades),
        (1, CardId::BigBacker),
        (2, CardId::Shepherd),
    ] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &Inventory::new(),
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
    let seller_cells = [1, 2, 3].map(|x| farm::CellId::new(x, 1).unwrap());
    pasture(&mut game, 2, &seller_cells);
    pasture(&mut game, 0, &[farm::CellId::new(1, 1).unwrap()]);
    game.state.players[2].housing = vec![farm::AnimalPlacement {
        pen: farm::AnimalPen::Pasture {
            anchor: seller_cells[0],
        },
        animal: farm::Animal::Sheep,
        count: 4,
    }];
    for player in &mut game.state.players {
        player.inventory = goods(&[(Good::Food, 10)]);
        player.workers.fill(Some("forest".into()));
    }
    game.state.players[2].inventory.insert(Good::Sheep, 4);
    game.state.round = 4;
    game.state.phase = Phase::WorkPhaseComplete;
    game.state.current_player = None;
    until(&mut game, |game| {
        game.breeding_observation()
            .is_some_and(|breeding| breeding.player == 2)
    });
    let breeding = game
        .state
        .lifecycle
        .front()
        .unwrap()
        .event
        .operation
        .event_id;
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game
                .state
                .card_table
                .physical_rule_source(1, CardId::BigBacker)
                .unwrap(),
            event_id: game.allocate_id().unwrap(),
        },
        expiry: LeaseExpiry::HarvestPhaseEnd { event_id: breeding },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    let birth = game
        .breeding_choices(2)
        .into_iter()
        .find(|command| {
            matches!(command,
            Command::ChooseBreeding { offspring, .. }
            if offspring == &goods(&[(Good::Sheep, 2)]))
        })
        .expect("Shepherd's two lambs fit with all four parents");
    apply(&mut game, birth);
    until(&mut game, |game| {
        game.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::BigBacker)
        })
    });
    assert_eq!(game.timing_observation().unwrap().player, 1);
    assert_eq!(game.state.players[2].inventory.get(&Good::Sheep), Some(&6));
    assert_eq!(game.state.players[2].housing[0].count, 6);
    let receipt = game.timing_observation().unwrap().operation.event_id;
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| {
                event.boundary.is_none()
                    && event.operation.event_id == receipt
                    && matches!(&event.result,
                Some(LifecycleResult::AnimalReceipt { goods: received, .. })
                if received == &goods(&[(Good::Sheep, 2)]))
            })
            .count(),
        1
    );
    let before_food = [0, 1, 2].map(|player| game.state.players[player].inventory[&Good::Food]);
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(
        game == restored,
        "the complete source-scoped decision survives save/load"
    );
    let owners = purchase_birth_receipt(&mut game, receipt);
    let restored_owners = purchase_birth_receipt(&mut restored, receipt);
    assert!(game == restored, "saved birth purchases settle identically");
    assert_eq!(
        owners,
        vec![1, 0],
        "each qualified source gets one opportunity, with the physical owner first"
    );
    assert_eq!(restored_owners, owners);
    let purchases: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter_map(|event| {
            if event.boundary.is_none()
                && let Some(LifecycleResult::AnimalReceiptPurchase { source, .. }) = &event.result
                && source.trigger_event_id == receipt
            {
                Some(source.source)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        purchases,
        vec![
            crate::occupation_sources::RuleSource::Physical {
                source: lease.source.copied
            },
            lease.rule_source(),
        ]
    );
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[1].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.players[2].inventory.get(&Good::Sheep), Some(&4));
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        before_food[0] - 2
    );
    assert_eq!(
        game.state.players[1].inventory[&Good::Food],
        before_food[1] - 2
    );
    assert_eq!(
        game.state.players[2].inventory[&Good::Food],
        before_food[2] + 4
    );
}

#[test]
fn copied_stone_carrier_advance_preserves_actual_action_cause_through_paid_settlement() {
    stone_carrier_advance_through_earliest_paid_settlement(true);
}

#[test]
fn physical_stone_carrier_advance_preserves_actual_action_cause_through_earliest_paid_settlement() {
    stone_carrier_advance_through_earliest_paid_settlement(false);
}

fn stone_carrier_advance_through_earliest_paid_settlement(borrowed: bool) {
    let mut game = Game::new(7, 0).unwrap();
    let activations = if borrowed {
        vec![
            (0, CardId::JackOfAllTrades),
            (1, CardId::ClassicStoneCarrier),
        ]
    } else {
        vec![(0, CardId::ClassicStoneCarrier)]
    };
    let mut hands = std::array::from_fn(|_| vec![]);
    for &(owner, card) in &activations {
        hands[owner].push(card);
    }
    game.state.card_table = CardTable::new(hands).unwrap();
    for (owner, card) in activations {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &Inventory::new(),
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
    game.state.players[0].inventory = goods(&[(Good::Food, 4)]);
    let other_player = game.state.players[1].clone();
    let food_after_borrow = 4 - u32::from(borrowed);
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "p5_reed_stone_wood".into(),
        },
    );
    if borrowed {
        until(&mut game, |game| {
            game.timing_observation().is_some_and(|timing| {
                timing.operation.target == "action-use"
                    && timing.boundary == Boundary::Before
                    && timing
                        .choices
                        .iter()
                        .any(|choice| choice.source_card == CardId::JackOfAllTrades)
            })
        });
        let jack = game
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::JackOfAllTrades)
            .unwrap()
            .key;
        apply(
            &mut game,
            Command::ChooseEffectOption {
                player: 0,
                key: jack,
                option: EffectOption::BorrowOccupation {
                    owner: 1,
                    card: CardId::ClassicStoneCarrier,
                },
            },
        );
        until(&mut game, |game| {
            game.state.card_table.occupation_lease().is_some()
        });
    }
    let lease = game.state.card_table.occupation_lease();
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::ClassicStoneCarrier)
        .unwrap();
    let claim = Command::ChooseEffect {
        player: 0,
        key: source.boundary_key(0),
    };
    until(&mut game, |game| game.legal_actions().contains(&claim));
    assert!(game.during_ability_choices().contains(&claim));
    let cause = game.action_receipt_facts().unwrap().cause;
    assert_eq!(
        game.action_receipt_facts().unwrap().goods.taken[&Good::Stone],
        1
    );
    if let Some(lease) = lease {
        assert_eq!(
            lease.expiry,
            LeaseExpiry::WorkTurnEnd {
                event_id: cause.work_turn_event_id
            }
        );
    }
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        food_after_borrow
    );
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert!(
        game == restored,
        "the actual advance decision survives save/load"
    );
    let accepted = game.apply("copied-stone-claim", claim.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("copied-stone-claim", claim.clone()).unwrap(),
        accepted
    );
    assert!(game == once, "retry does not duplicate the Stone advance");
    assert_eq!(
        restored.apply("copied-stone-claim", claim).unwrap(),
        accepted
    );
    let payment = Command::ChooseEffectOption {
        player: 0,
        key: source.boundary_key(1),
        option: EffectOption::SettleActionAdvance { pay_fee: true },
    };
    for current in [&mut game, &mut restored] {
        until(current, |game| game.legal_actions().contains(&payment));
        let facts = current.action_receipt_facts().unwrap();
        assert_eq!(facts.cause, cause);
        let advance = facts.advance.unwrap();
        assert_eq!(advance.source.source, source);
        assert!(advance.fee_due());
        let settlement_source = AbilityReceiptSource {
            key: source.boundary_key(1),
            ..advance.source.clone()
        };
        assert_eq!(
            facts.goods.received,
            goods(&[(Good::Stone, 1), (Good::Reed, 1)])
        );
        let pending = current
            .state
            .pending
            .as_ref()
            .unwrap()
            .worker_action()
            .unwrap();
        let mut remaining = Inventory::new();
        for bundle in pending.bundles.iter().skip(pending.received_count) {
            add_goods(&mut remaining, &bundle.goods);
        }
        assert_eq!(remaining, goods(&[(Good::Stone, 1), (Good::Wood, 1)]));
        assert_eq!(
            current.state.players[0].inventory,
            goods(&[
                (Good::Food, food_after_borrow),
                (Good::Stone, 1),
                (Good::Reed, 1)
            ])
        );
        apply(current, payment.clone());
        let payment_body = current
            .state
            .lifecycle
            .iter()
            .find(|step| {
                matches!(
                    step.effect,
                    rounds::LifecycleEffect::SettleActionAdvance { .. }
                )
            })
            .expect("the chosen fee queues its actual payment body");
        assert!(matches!(&payment_body.effect,
            rounds::LifecycleEffect::SettleActionAdvance { source: actual, pay_fee: true, .. }
            if actual == &settlement_source));
        assert!(matches!(&payment_body.event.subject,
            Some(LifecycleSubject::AbilityPayment { source: actual, goods: paid })
            if actual == &settlement_source && paid == &goods(&[(Good::Food, 1)])));
        until(current, |game| {
            game.state.pending.is_none() && game.state.lifecycle.is_empty()
        });
    }
    assert!(game == restored, "saved advance and fee settle identically");
    assert_eq!(
        game.state.players[0].inventory,
        goods(&[
            (Good::Food, food_after_borrow - 1),
            (Good::Stone, 2),
            (Good::Wood, 1),
            (Good::Reed, 1)
        ])
    );
    assert!(
        game.state.players[1] == other_player,
        "another player pays and receives nothing"
    );
    if let Some(lease) = lease {
        let physical = crate::occupation_sources::RuleSource::Physical {
            source: lease.source.copied,
        };
        assert_eq!(game.source_uses(physical.use_key()), 0);
    }
    assert_eq!(game.source_uses(source.use_key()), 1);
    let receipts: Vec<_> = game
        .state
        .lifecycle_trace
        .iter()
        .filter(|event| {
            event.boundary.is_none()
                && matches!(&event.result,
                Some(LifecycleResult::AbilityReceipt { source: actual, goods: received, .. })
                if actual.source == source && received == &goods(&[(Good::Stone, 1)]))
        })
        .collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].action_cause, Some(cause));
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.boundary.is_none()
            && event.actor == Some(0)
            && event.action_cause == Some(cause)
            && matches!(&event.result,
                Some(LifecycleResult::Payment { goods: paid }) if paid == &goods(&[(Good::Food, 1)]))
    }));
}
