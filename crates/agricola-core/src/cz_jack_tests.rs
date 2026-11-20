use super::*;
use crate::occupation_sources::{
    AbilityUseKey, BorrowedRuleSource, LeaseExpiry, OccupationLease, PhysicalRuleSource, RuleSource,
};
#[test]
fn cz_jack_rule_source_separates_the_user_from_the_physical_owner() {
    let jack = PhysicalRuleSource {
        card: CardId::try_from(107003).unwrap(),
        owner: 0,
        activation_event_id: 10,
    };
    let copied = PhysicalRuleSource {
        card: CardId::FarmSteward,
        owner: 2,
        activation_event_id: 20,
    };
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack,
            copied,
            event_id: 31,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 30 },
    };
    let source = lease.rule_source();
    assert_eq!(source.user(), 0);
    assert_eq!(source.physical(), copied);
    assert_eq!(
        source.activation_event_id(),
        20,
        "the original physical activation remains truthful"
    );
    assert_eq!(source.card(), CardId::FarmSteward);
    assert_eq!(
        source.use_key(),
        AbilityUseKey::Borrowed {
            jack_activation_event_id: 10,
            card: CardId::FarmSteward
        }
    );
}
#[test]
fn cz_jack_use_history_survives_a_new_lease_without_consuming_the_original_history() {
    let jack = PhysicalRuleSource {
        card: CardId::try_from(107003).unwrap(),
        owner: 0,
        activation_event_id: 10,
    };
    let copied = PhysicalRuleSource {
        card: CardId::FarmSteward,
        owner: 2,
        activation_event_id: 20,
    };
    let first = OccupationLease {
        source: BorrowedRuleSource {
            jack,
            copied,
            event_id: 31,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 30 },
    };
    let second = OccupationLease {
        source: BorrowedRuleSource {
            event_id: 51,
            ..first.source
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 50 },
    };
    assert_eq!(
        first.rule_source().use_key(),
        second.rule_source().use_key()
    );
    assert_ne!(
        first.rule_source().use_key(),
        RuleSource::Physical { source: copied }.use_key()
    );
    let another = OccupationLease {
        source: BorrowedRuleSource {
            copied: PhysicalRuleSource {
                card: CardId::Farmer,
                ..copied
            },
            ..first.source
        },
        ..first
    };
    assert_ne!(
        first.rule_source().use_key(),
        another.rule_source().use_key()
    );
}
#[test]
fn cz_jack_lease_proof_rejects_self_minor_and_zero_id_at_the_boundary() {
    let jack = PhysicalRuleSource {
        card: CardId::try_from(107003).unwrap(),
        owner: 0,
        activation_event_id: 10,
    };
    let copied = PhysicalRuleSource {
        card: CardId::FarmSteward,
        owner: 2,
        activation_event_id: 20,
    };
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack,
            copied,
            event_id: 31,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 30 },
    };
    assert!(lease.validate().is_ok());
    for invalid in [
        OccupationLease {
            source: BorrowedRuleSource {
                copied: PhysicalRuleSource { owner: 0, ..copied },
                ..lease.source
            },
            ..lease
        },
        OccupationLease {
            source: BorrowedRuleSource {
                copied: PhysicalRuleSource {
                    card: CardId::GoosePond,
                    ..copied
                },
                ..lease.source
            },
            ..lease
        },
        OccupationLease {
            source: BorrowedRuleSource {
                event_id: 0,
                ..lease.source
            },
            ..lease
        },
        OccupationLease {
            source: BorrowedRuleSource {
                copied: PhysicalRuleSource {
                    card: CardId::NetFisherman,
                    ..copied
                },
                ..lease.source
            },
            ..lease
        },
        OccupationLease {
            expiry: LeaseExpiry::HarvestPhaseEnd { event_id: 0 },
            ..lease
        },
    ] {
        assert!(invalid.validate().is_err());
    }
}
#[test]
fn cz_jack_shared_usage_ledger_keeps_borrowed_and_physical_histories_independent() {
    let mut game = Game::new(41, 0).unwrap();
    let physical = AbilityUseKey::Physical {
        activation_event_id: 20,
    };
    let borrowed = AbilityUseKey::Borrowed {
        jack_activation_event_id: 10,
        card: CardId::FarmSteward,
    };
    let other = AbilityUseKey::Borrowed {
        jack_activation_event_id: 10,
        card: CardId::Farmer,
    };
    game.record_source_use(borrowed, Some(30)).unwrap();
    assert_eq!(game.source_uses(physical), 0);
    assert_eq!(game.source_uses(borrowed), 1);
    assert_eq!(game.source_uses(other), 0);
    assert!(game.source_used_in_turn(borrowed, Some(30)));
    assert!(!game.source_used_in_turn(physical, Some(30)));
    assert!(game.source_used_in_round(borrowed));
    game.record_source_use(physical, Some(40)).unwrap();
    assert_eq!(game.source_uses(physical), 1);
    assert_eq!(game.source_uses(borrowed), 1);
    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        saved.state.source_ability_uses,
        game.state.source_ability_uses
    );
}

#[test]
fn cz_jack_table_rule_sources_require_live_physical_ownership() {
    let mut table =
        CardTable::new([vec![CardId::Academic], vec![], vec![], vec![], vec![]]).unwrap();
    let stock = Inventory::new();
    let ready = table
        .prepare_play_with_conditions(
            0,
            CardId::Academic,
            &stock,
            CostChoice::Resources,
            crate::card_table::CardPlayConditions {
                occupation_food_cost: Some(0),
                ..Default::default()
            },
            1,
        )
        .unwrap();
    table.commit_play(ready, 10).unwrap();
    let source = table.rule_source(0, CardId::Academic).unwrap();
    assert_eq!(source.user(), 0);
    assert!(table.rule_source_live(source));
    assert!(table.rule_source(1, CardId::Academic).is_none());
    assert!(!table.rule_source_live(RuleSource::Physical {
        source: PhysicalRuleSource {
            card: CardId::Academic,
            owner: 1,
            activation_event_id: 10
        }
    }));
    table
        .deactivate_occupation(0, CardId::Academic, 10, 11)
        .unwrap();
    assert!(!table.rule_source_live(source));
    assert!(table.rule_source(0, CardId::Academic).is_none());
}

#[test]
fn cz_jack_receipt_keeps_the_lease_proof_and_borrower_history() {
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: PhysicalRuleSource {
                card: CardId::JackOfAllTrades,
                owner: 0,
                activation_event_id: 10,
            },
            copied: PhysicalRuleSource {
                card: CardId::FarmSteward,
                owner: 2,
                activation_event_id: 20,
            },
            event_id: 31,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 30 },
    };
    let receipt = rule_actions::AbilityReceiptSource {
        key: lease.rule_source().boundary_key(0),
        source: lease.rule_source(),
        trigger_event_id: 32,
    };
    assert_eq!(receipt.source.user(), 0);
    assert_eq!(receipt.source.physical().owner, 2);
    assert_eq!(
        receipt.source.use_key(),
        AbilityUseKey::Borrowed {
            jack_activation_event_id: 10,
            card: CardId::FarmSteward
        }
    );
    let restored: rule_actions::AbilityReceiptSource =
        serde_json::from_str(&serde_json::to_string(&receipt).unwrap()).unwrap();
    assert!((receipt) == (restored), "complete test state changed");
}

fn activate_table(table: &mut CardTable, owner: usize, card: CardId, event: u64) {
    let prepared = table
        .prepare_play(
            owner,
            card,
            &goods(&[(Good::Food, 20)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    table.commit_play(prepared, event).unwrap();
}
fn source_table() -> CardTable {
    let mut table = CardTable::new([
        vec![CardId::Farmer, CardId::JackOfAllTrades, CardId::Academic],
        vec![],
        vec![CardId::FarmSteward],
        vec![],
        vec![],
    ])
    .unwrap();
    activate_table(&mut table, 0, CardId::Farmer, 10);
    activate_table(&mut table, 2, CardId::FarmSteward, 20);
    table
}
#[test]
fn cz_jack_successful_play_discards_prior_occupations_and_the_next_success_discards_jack() {
    let mut table = source_table();
    let prepared = table
        .prepare_play(
            0,
            CardId::JackOfAllTrades,
            &goods(&[(Good::Food, 20)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    assert!(
        table.owned(0).unwrap().contains(&CardId::Farmer),
        "preparing does not discard a physical card"
    );
    table.commit_play(prepared, 30).unwrap();
    assert_eq!(table.occupation_count(0).unwrap(), 1);
    assert!(table.owned(0).unwrap().contains(&CardId::JackOfAllTrades));
    assert!(!table.owned(0).unwrap().contains(&CardId::Farmer));
    assert!(table.activation(CardId::Farmer).is_none());
    assert!(table.owned(2).unwrap().contains(&CardId::FarmSteward));
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: table.physical_rule_source(2, CardId::FarmSteward).unwrap(),
            event_id: 41,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 40 },
    };
    table.install_occupation_lease(lease).unwrap();
    let academic = table
        .prepare_play(
            0,
            CardId::Academic,
            &goods(&[(Good::Food, 20)]),
            CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    assert!(table.occupation_lease().is_some());
    table.commit_play(academic, 50).unwrap();
    assert!(!table.owned(0).unwrap().contains(&CardId::JackOfAllTrades));
    assert!(table.occupation_lease().is_none());
    assert_eq!(
        table.occupation_count(0).unwrap(),
        1,
        "only the new physical occupation remains counted"
    );
    assert_eq!(
        table.played_cards().count(),
        4,
        "successful history retains physical cards that left play"
    );
    table.validate().unwrap();
}
#[test]
fn cz_jack_table_lease_is_an_overlay_and_invalidates_when_the_source_turns_face_down() {
    let mut table = source_table();
    activate_table(&mut table, 0, CardId::JackOfAllTrades, 30);
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: table.physical_rule_source(2, CardId::FarmSteward).unwrap(),
            event_id: 41,
        },
        expiry: LeaseExpiry::HarvestPhaseEnd { event_id: 40 },
    };
    table.install_occupation_lease(lease).unwrap();
    assert!(!table.owned(0).unwrap().contains(&CardId::FarmSteward));
    assert!(table.rule_cards(0).unwrap().contains(&CardId::FarmSteward));
    assert_eq!(table.occupation_count(0).unwrap(), 1);
    let source = table.rule_source(0, CardId::FarmSteward).unwrap();
    assert_eq!(source, lease.rule_source());
    assert!(table.rule_source_live(source));
    let before = table.clone();
    assert!(
        table
            .install_occupation_lease(OccupationLease {
                source: BorrowedRuleSource {
                    copied: PhysicalRuleSource {
                        activation_event_id: 21,
                        ..lease.source.copied
                    },
                    ..lease.source
                },
                ..lease
            })
            .is_err()
    );
    assert!((table) == (before), "complete test state changed");
    let restored: CardTable =
        serde_json::from_str(&serde_json::to_string(&table).unwrap()).unwrap();
    assert!((restored) == (table), "complete test state changed");
    table
        .deactivate_occupation(2, CardId::FarmSteward, 20, 51)
        .unwrap();
    assert!(table.occupation_lease().is_none());
    assert!(!table.rule_source_live(source));
    assert!(table.rule_source(0, CardId::FarmSteward).is_none());
}

fn progress_jack(game: &mut Game) {
    let command = if let Some(timing) = game.timing_observation() {
        timing
            .choices
            .iter()
            .find(|c| c.execution == abilities::Execution::Mandatory)
            .map(|c| Command::ChooseEffect {
                player: timing.player,
                key: c.key,
            })
            .unwrap_or(Command::FinishTiming {
                player: timing.player,
            })
    } else {
        game.recommend().unwrap_or(Command::Advance)
    };
    game.apply(&format!("jack-progress-{}", game.ledger.len()), command)
        .unwrap();
}
#[test]
fn cz_jack_borrowed_after_receipt_uses_the_borrowers_actual_action() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![CardId::ClayWorker],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, CardId::JackOfAllTrades), (2, CardId::ClayWorker)] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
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
                .physical_rule_source(2, CardId::ClayWorker)
                .unwrap(),
            event_id: game.allocate_id().unwrap(),
        },
        expiry: LeaseExpiry::WorkTurnEnd {
            event_id: game.allocate_id().unwrap(),
        },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    game.apply(
        "jack-take-wood",
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    )
    .unwrap();
    let mut found = false;
    for _ in 0..100 {
        if let Some(timing) = game.timing_observation()
            && let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::ClayWorker)
        {
            assert_eq!(timing.player, 0);
            found = true;
            game.apply(
                "jack-clay-receipt",
                Command::ChooseEffect {
                    player: 0,
                    key: choice.key,
                },
            )
            .unwrap();
            break;
        }
        if game.state.pending.is_none() {
            break;
        }
        progress_jack(&mut game);
    }
    assert!(
        found,
        "the copied owner-take ability must use the borrower's action"
    );
    for _ in 0..100 {
        if game.state.lifecycle_trace.iter().any(|event| {
            matches!(&event.result,
            Some(LifecycleResult::AbilityReceipt {source,..}) if source.source==lease.rule_source())
        }) {
            break;
        }
        progress_jack(&mut game);
    }
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert!(!game.state.players[2].inventory.contains_key(&Good::Clay));
}

#[test]
fn cz_jack_food_payment_starts_the_lease_once_and_the_actual_turn_closes_it() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![CardId::ClayWorker],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, card) in [(0, CardId::JackOfAllTrades), (2, CardId::ClayWorker)] {
        let prepared = game
            .state
            .card_table
            .prepare_play(
                owner,
                card,
                &game.state.players[owner].inventory,
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let event = game.allocate_id().unwrap();
        game.state.card_table.commit_play(prepared, event).unwrap();
    }
    let starting_food = game.state.players[0].inventory[&Good::Food];
    game.apply(
        "jack-place",
        Command::Place {
            player: 0,
            worker: 0,
            space: "forest".into(),
        },
    )
    .unwrap();
    let key = loop {
        if let Some(timing) = game.timing_observation()
            && let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::JackOfAllTrades)
        {
            break choice.key;
        }
        assert!(
            game.state.pending.is_some(),
            "Jack needs an offer before the action is resolved"
        );
        progress_jack(&mut game);
    };
    game.apply(
        "jack-borrow",
        Command::ChooseEffectOption {
            player: 0,
            key,
            option: rule_actions::EffectOption::BorrowOccupation {
                owner: 2,
                card: CardId::ClayWorker,
            },
        },
    )
    .unwrap();
    assert!(
        game.state.card_table.occupation_lease().is_none(),
        "selecting does not pay or start a lease"
    );
    let mut saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let lease = loop {
        if let Some(lease) = game.state.card_table.occupation_lease() {
            break lease;
        }
        progress_jack(&mut game);
        progress_jack(&mut saved);
        assert!((game) == (saved), "complete test state changed");
    };
    assert_eq!(
        game.state.players[0].inventory[&Good::Food],
        starting_food - 1
    );
    for viewer in 0..PLAYER_COUNT {
        assert_eq!(
            game.observe(viewer).unwrap().cards.occupation_lease,
            Some(lease)
        );
    }
    assert_eq!(
        lease.expiry,
        LeaseExpiry::WorkTurnEnd {
            event_id: game.state.pending.as_ref().unwrap().work_turn_event_id
        }
    );
    assert_eq!(
        game.source_uses(
            RuleSource::Physical {
                source: lease.source.jack
            }
            .use_key()
        ),
        1
    );
    while game.state.pending.is_some() {
        progress_jack(&mut game);
    }
    assert!(game.state.card_table.occupation_lease().is_none());
    assert_eq!(game.state.players[0].inventory.get(&Good::Clay), Some(&1));
    assert_eq!(
        game.source_uses(
            RuleSource::Physical {
                source: lease.source.copied
            }
            .use_key()
        ),
        0
    );
}

#[test]
fn cz_jack_binding_a_real_turn_preserves_the_same_rule_source_identity() {
    let mut table = source_table();
    activate_table(&mut table, 0, CardId::JackOfAllTrades, 30);
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: table.physical_rule_source(2, CardId::FarmSteward).unwrap(),
            event_id: 41,
        },
        expiry: LeaseExpiry::NextWorkTurn {
            work_phase_event_id: 40,
            actor: 1,
        },
    };
    table.install_occupation_lease(lease).unwrap();
    let source = table.rule_source(0, CardId::FarmSteward).unwrap();
    table.bind_occupation_lease_turn(40, 1, 50);
    assert_eq!(
        table.occupation_lease().unwrap().expiry,
        LeaseExpiry::WorkTurnEnd { event_id: 50 }
    );
    assert!(
        table.rule_source_live(source),
        "binding a future turn must not change the lease's source identity"
    );
    assert_eq!(table.rule_source(0, CardId::FarmSteward), Some(source));
    assert!(
        table
            .expire_occupation_lease(LeaseExpiry::WorkTurnEnd { event_id: 49 })
            .is_none()
    );
    assert!(table.rule_source_live(source));
    assert!(
        table
            .expire_occupation_lease(LeaseExpiry::WorkTurnEnd { event_id: 50 })
            .is_some()
    );
    assert!(!table.rule_source_live(source));
}

#[test]
fn cz_jack_conversion_limits_do_not_consume_the_original_owners_allowance() {
    let mut game = Game::new(41, 0).unwrap();
    let physical = PhysicalRuleSource {
        card: CardId::Cabinetmaker,
        owner: 2,
        activation_event_id: 20,
    };
    let first = RuleSource::Borrowed {
        source: BorrowedRuleSource {
            jack: PhysicalRuleSource {
                card: CardId::JackOfAllTrades,
                owner: 0,
                activation_event_id: 10,
            },
            copied: physical,
            event_id: 31,
        },
    };
    let second = RuleSource::Borrowed {
        source: BorrowedRuleSource {
            event_id: 51,
            ..match first {
                RuleSource::Borrowed { source } => source,
                _ => unreachable!(),
            }
        },
    };
    let original = RuleSource::Physical { source: physical };
    let limit = cards::Limit::InputPerOpportunity { maximum: 2 };
    game.record_conversion_usage(
        crate::mooch::ConversionSource::Owned { source: first },
        0,
        limit,
        Some(30),
        1,
    )
    .unwrap();
    assert_eq!(
        game.conversion_used_input(
            crate::mooch::ConversionSource::Owned { source: original },
            0,
            limit,
            Some(30)
        ),
        0
    );
    assert_eq!(
        game.conversion_used_input(
            crate::mooch::ConversionSource::Owned { source: second },
            0,
            limit,
            Some(30)
        ),
        1
    );
    game.record_conversion_usage(
        crate::mooch::ConversionSource::Owned { source: original },
        0,
        limit,
        Some(30),
        1,
    )
    .unwrap();
    assert_eq!(
        game.conversion_used_input(
            crate::mooch::ConversionSource::Owned { source: original },
            0,
            limit,
            Some(30)
        ),
        1
    );
    assert_eq!(
        game.conversion_used_input(
            crate::mooch::ConversionSource::Owned { source: second },
            0,
            limit,
            Some(30)
        ),
        1
    );
    let saved: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(saved.state.conversion_usage, game.state.conversion_usage);
}

#[test]
fn cz_jack_borrowed_farm_steward_qualifies_without_room_and_keeps_independent_use_history() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = source_table();
    activate_table(&mut game.state.card_table, 0, CardId::JackOfAllTrades, 30);
    let (farm, _) = game.state.players[0]
        .farm
        .plan(crate::farm::FarmPlan::Renovate {
            route: crate::farm::RenovationRoute::NextMaterial,
        })
        .unwrap();
    game.state.players[0].farm = farm;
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
                .physical_rule_source(2, CardId::FarmSteward)
                .unwrap(),
            event_id: 41,
        },
        expiry: LeaseExpiry::WorkTurnEnd { event_id: 40 },
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    assert_eq!(game.family_growth_capacity(0, true), 1);
    game.record_source_use(lease.rule_source().use_key(), Some(40))
        .unwrap();
    assert_eq!(game.family_growth_capacity(0, true), 0);
    game.state.card_table.expire_occupation_lease(lease.expiry);
    game.state
        .card_table
        .install_occupation_lease(OccupationLease {
            source: BorrowedRuleSource {
                event_id: 51,
                ..lease.source
            },
            expiry: LeaseExpiry::WorkTurnEnd { event_id: 50 },
        })
        .unwrap();
    assert_eq!(game.family_growth_capacity(0, true), 0);
    assert_eq!(
        game.source_uses(
            RuleSource::Physical {
                source: lease.source.copied
            }
            .use_key()
        ),
        0
    );
}

#[test]
fn cz_jack_family_singers_earns_one_point_and_the_actual_placement_survives_expiry() {
    let singers = CardId::try_from(105009).unwrap();
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![singers],
        vec![],
        vec![],
    ])
    .unwrap();
    activate_table(&mut game.state.card_table, 0, CardId::JackOfAllTrades, 10);
    activate_table(&mut game.state.card_table, 2, singers, 20);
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
                .physical_rule_source(2, singers)
                .unwrap(),
            event_id: game.allocate_id().unwrap(),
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
    game.apply(
        "jack-singers",
        Command::PlacePersonOnCard {
            player: 0,
            worker: WorkerRef::Family { index: 0 },
            card: singers,
        },
    )
    .unwrap();
    for _ in 0..50 {
        if game.state.lifecycle.is_empty() {
            break;
        }
        progress_jack(&mut game);
    }
    assert!(game.state.card_table.occupation_lease().is_none());
    let physical = lease.source.copied;
    let placed_source = game
        .state
        .card_table
        .successful_plays()
        .find(|played| {
            played.owner == physical.owner
                && played.card == physical.card
                && played.event_id == physical.activation_event_id
        })
        .unwrap();
    assert_eq!(
        game.person_on_card(0, WorkerRef::Family { index: 0 }),
        Some(placed_source)
    );
    assert!(game.state.lifecycle_trace.iter().any(|event|matches!(event.result,Some(LifecycleResult::CardWorkerPlacement {source,bonus_points:1,..}) if source==lease.rule_source())));
    assert!(
        !game
            .person_availability(0, WorkerRef::Family { index: 0 })
            .unwrap()
            .is_available()
    );
    assert!(
        game.person_on_card(2, WorkerRef::Family { index: 0 })
            .is_none()
    );
}

fn copied_choice_fixture(card: CardId, hand: Vec<CardId>, space: &str) -> (Game, RuleSource) {
    let mut game = Game::new(41, 0).unwrap();
    if !game.state.spaces.iter().any(|action| action.id == space) {
        game.state.round = game.scheduled_space_round(space).unwrap();
        for id in game.round_order[..usize::from(game.state.round)]
            .iter()
            .cloned()
        {
            if !game.state.spaces.iter().any(|action| action.id == id) {
                game.state.spaces.push(round_space(&id));
            }
        }
    }
    let mut hands = std::array::from_fn(|_| vec![]);
    hands[0] = [vec![CardId::JackOfAllTrades], hand].concat();
    hands[2] = vec![card];
    game.state.card_table = CardTable::new(hands).unwrap();
    activate_table(&mut game.state.card_table, 0, CardId::JackOfAllTrades, 30);
    activate_table(&mut game.state.card_table, 2, card, 31);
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
    game.apply(
        "copied-choice-place",
        Command::Place {
            player: 0,
            worker: 0,
            space: space.into(),
        },
    )
    .unwrap();
    for _ in 0..100 {
        if game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        {
            break;
        }
        progress_jack(&mut game);
    }
    (game, lease.rule_source())
}

#[test]
fn cz_jack_student_draw_keeps_the_live_borrowed_source_until_the_final_card_payment() {
    let (mut game, source) =
        copied_choice_fixture(CardId::PerpetualStudent, vec![CardId::Chief], "occupation");
    let choice = game
        .legal_actions()
        .into_iter()
        .find(|c| matches!(c, Command::ChooseRandomOccupation { .. }))
        .expect("borrowed Student offers a real draw");
    game.apply("copied-student-draw", choice).unwrap();
    for _ in 0..100 {
        if game
            .state
            .pending
            .as_ref()
            .is_some_and(|p| p.random_occupation.is_some())
        {
            break;
        }
        progress_jack(&mut game);
    }
    let selection = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .random_occupation
        .as_ref()
        .unwrap();
    assert_eq!(selection.student_source, source);
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!((game) == (restored), "complete test state changed");
    let pending = game.state.pending.as_ref().unwrap();
    game.validate_random_occupation(pending).unwrap();
    game.state
        .card_table
        .expire_occupation_lease(game.state.card_table.occupation_lease().unwrap().expiry);
    assert!(
        game.validate_random_occupation(game.state.pending.as_ref().unwrap())
            .is_err(),
        "an expired lease cannot pay the prepared occupation"
    );
}

#[test]
fn cz_jack_salesman_permission_retains_its_exact_lease_and_independent_use_key() {
    let (mut game, source) = copied_choice_fixture(
        CardId::TravelingSalesman,
        vec![CardId::Guest],
        "major_or_minor",
    );
    let command = Command::ChooseImprovementReplacement {
        player: 0,
        opportunity_index: 0,
    };
    assert!(game.legal_actions().contains(&command));
    game.apply("copied-salesman-permission", command).unwrap();
    let plan = game
        .state
        .pending
        .as_ref()
        .unwrap()
        .original_improvements
        .as_ref()
        .unwrap();
    assert_eq!(plan.source, source);
    assert_ne!(
        source.use_key(),
        RuleSource::Physical {
            source: source.physical()
        }
        .use_key()
    );
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert!((game) == (restored), "complete test state changed");
    game.state
        .card_table
        .expire_occupation_lease(game.state.card_table.occupation_lease().unwrap().expiry);
    let before = game.clone();
    assert!(
        game.apply(
            "expired-salesman",
            Command::ChooseCard {
                player: 0,
                card: CardId::Guest,
                cost: CostChoice::Resources
            }
        )
        .is_err()
    );
    assert!((game) == (before), "complete test state changed");
}

fn finish_normal_jack_action(game: &mut Game) {
    for _ in 0..120 {
        if game.state.pending.is_none() && game.state.lifecycle.is_empty() {
            return;
        }
        progress_jack(game);
    }
    panic!("normal action did not finish");
}
fn play_normal_jack_occupation(game: &mut Game, player: usize, card: CardId, space: &str) {
    game.apply(
        &format!("normal-place-{player}"),
        Command::Place {
            player,
            worker: 0,
            space: space.into(),
        },
    )
    .unwrap();
    for _ in 0..100 {
        if game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        {
            break;
        }
        progress_jack(game);
    }
    let choice = game
        .card_choices_for_card_at(player, space, card)
        .into_iter()
        .next()
        .expect("dealt occupation is playable normally");
    game.apply(&format!("normal-play-{player}"), choice)
        .unwrap();
    finish_normal_jack_action(game);
}
#[test]
fn cz_jack_normal_e_cz_deal_plays_borrows_saves_retries_undoes_and_replays_public_record() {
    let decks = vec![cards::Deck::E, cards::Deck::Cz];
    let seed = 72;
    let dealt = setup::deal_cards_from_pool(seed, &decks, None).unwrap();
    assert!(dealt.hands[0].contains(&CardId::JackOfAllTrades));
    assert!(dealt.hands[2].contains(&CardId::Woodcutter));
    let mut game = Game::with_decks(seed, 0, decks).unwrap();
    play_normal_jack_occupation(&mut game, 0, CardId::JackOfAllTrades, "occupation");
    game.apply(
        "normal-player1",
        Command::Place {
            player: 1,
            worker: 0,
            space: "day_laborer".into(),
        },
    )
    .unwrap();
    finish_normal_jack_action(&mut game);
    play_normal_jack_occupation(
        &mut game,
        2,
        CardId::Woodcutter,
        "p5_occupation_or_family_growth",
    );
    for (player, space) in [(3, "grain_seeds"), (4, "fishing")] {
        game.apply(
            &format!("normal-player{player}"),
            Command::Place {
                player,
                worker: 0,
                space: space.into(),
            },
        )
        .unwrap();
        finish_normal_jack_action(&mut game);
    }
    assert_eq!(game.state.current_player, Some(0));
    game.apply(
        "normal-jack-forest",
        Command::Place {
            player: 0,
            worker: 1,
            space: "forest".into(),
        },
    )
    .unwrap();
    let key = loop {
        if let Some(timing) = game.timing_observation()
            && let Some(choice) = timing
                .choices
                .iter()
                .find(|c| c.source_card == CardId::JackOfAllTrades)
        {
            break choice.key;
        }
        progress_jack(&mut game);
    };
    let choice = Command::ChooseEffectOption {
        player: 0,
        key,
        option: rule_actions::EffectOption::BorrowOccupation {
            owner: 2,
            card: CardId::Woodcutter,
        },
    };
    let transition = game.apply("normal-jack-borrow", choice.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("normal-jack-borrow", choice).unwrap(),
        transition
    );
    assert!((game) == (once), "complete test state changed");
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    finish_normal_jack_action(&mut game);
    finish_normal_jack_action(&mut restored);
    assert!((game) == (restored), "complete test state changed");
    assert_eq!(game.state.players[0].inventory.get(&Good::Wood), Some(&4));
    assert_eq!(
        game.state.players[2].inventory.get(&Good::Wood),
        None,
        "copied worker's gain belongs only to its user"
    );
    assert!(game.state.card_table.occupation_lease().is_none());
    game.validate().unwrap();
    let record = game.record();
    let replay = record.replay().unwrap();
    assert!(
        (replay.game().state) == (game.state),
        "complete test state changed"
    );
    assert_eq!(replay.record(), record);
    game.apply("normal-jack-undo", Command::Undo { player: 0 })
        .unwrap();
    assert!(!game.state.players[0].inventory.contains_key(&Good::Wood));
    assert_eq!(
        game.source_uses(
            RuleSource::Physical {
                source: game
                    .state
                    .card_table
                    .physical_rule_source(0, CardId::JackOfAllTrades)
                    .unwrap()
            }
            .use_key()
        ),
        0
    );
    game.validate().unwrap();
}

#[test]
fn cz_jack_end_work_acrobat_moves_the_borrowers_real_person_with_the_same_live_lease() {
    let (mut game, source) = copied_choice_fixture(
        CardId::Acrobat,
        vec![],
        "p5_build_room_or_traveling_players",
    );
    for player in 0..PLAYER_COUNT {
        for worker in 0..game.state.players[player].workers.len() {
            if (player, worker) != (0, 0) {
                game.state.players[player].workers[worker] =
                    Some(format!("finished-{player}-{worker}"));
            }
        }
    }
    let mut lease = game.state.card_table.occupation_lease().unwrap();
    lease.expiry = LeaseExpiry::WorkPhaseEnd {
        event_id: game.state.round_context.work_id,
    };
    game.state
        .card_table
        .install_occupation_lease(lease)
        .unwrap();
    game.apply(
        "copied-acrobat-players",
        Command::ChooseTravelingPlayers { player: 0 },
    )
    .unwrap();
    finish_normal_jack_action(&mut game);
    let command = Command::MoveFamily {
        player: 0,
        worker: 0,
        source: CardId::Acrobat,
        space: "plow_field".into(),
    };
    assert!(
        game.legal_actions().contains(&command),
        "borrowed Acrobat: phase {:?}, window {:?}, lease {:?}, actions {:?}",
        game.state.phase,
        game.state.round_context.work_movements,
        game.state.card_table.occupation_lease(),
        game.legal_actions()
    );
    let mut stale = game.clone();
    stale.state.card_table.expire_occupation_lease(lease.expiry);
    let before = stale.clone();
    assert!(
        stale
            .apply("expired-acrobat-move", command.clone())
            .is_err()
    );
    assert!((stale) == (before), "complete test state changed");
    let transition = game.apply("copied-acrobat-move", command.clone()).unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("copied-acrobat-move", command).unwrap(),
        transition
    );
    assert!((game) == (once), "complete test state changed");
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    finish_normal_jack_action(&mut game);
    finish_normal_jack_action(&mut restored);
    assert!((game) == (restored), "complete test state changed");
    assert_eq!(
        game.state.players[0].workers[0].as_deref(),
        Some("plow_field")
    );
    let fact = game
        .state
        .trace
        .iter()
        .find_map(|entry| {
            entry
                .action_use
                .as_ref()
                .and_then(|use_fact| use_fact.movement.as_ref())
        })
        .unwrap();
    assert_eq!(fact.source, source);
    assert_eq!(game.state.players[0].farm.fields().len(), 1);
}

#[test]
fn cz_jack_expired_animal_tamer_rehouses_real_receipts_without_borrowed_capacity() {
    let mut game = Game::new(41, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![],
        vec![CardId::AnimalTamer],
        vec![],
        vec![],
    ])
    .unwrap();
    activate_table(&mut game.state.card_table, 0, CardId::JackOfAllTrades, 30);
    activate_table(&mut game.state.card_table, 2, CardId::AnimalTamer, 31);
    game.apply(
        "pet-sheep",
        Command::Place {
            player: 0,
            worker: 0,
            space: "sheep".into(),
        },
    )
    .unwrap();
    finish_normal_jack_action(&mut game);
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    game.state.current_player = Some(0);
    let operation = game.operation("goods-pay", None).unwrap();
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
                .physical_rule_source(2, CardId::AnimalTamer)
                .unwrap(),
            event_id: operation.event_id,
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
    game.apply(
        "pet-boar-place",
        Command::Place {
            player: 0,
            worker: 1,
            space: "p5_take_animals".into(),
        },
    )
    .unwrap();
    for _ in 0..100 {
        if game.state.lifecycle.is_empty()
            && game
                .state
                .pending
                .as_ref()
                .is_some_and(|p| p.stage == Stage::ActionChoice)
        {
            break;
        }
        progress_jack(&mut game);
    }
    game.apply(
        "pet-boar-choice",
        Command::ChooseAnimal {
            player: 0,
            choice: animal_actions::AnimalChoice::Boar,
        },
    )
    .unwrap();
    for _ in 0..150 {
        if game.state.card_table.occupation_lease().is_none() {
            break;
        }
        progress_jack(&mut game);
    }
    assert!(game.state.card_table.occupation_lease().is_none());
    let housing = game
        .housing_observation()
        .expect("capacity loss opens the ordinary housing decision");
    assert_eq!(housing.player, 0);
    assert_eq!(housing.owned.values().sum::<u32>(), 2);
    assert_eq!(housing.recommended.released.values().sum::<u32>(), 1);
    assert!(game.state.players[0].housing_pending);
    game.apply(
        "pet-settle",
        Command::ChooseHousing {
            player: 0,
            plan: housing.recommended,
        },
    )
    .unwrap();
    for _ in 0..20 {
        if !game.state.players[0].housing_pending {
            break;
        }
        progress_jack(&mut game);
    }
    assert!(!game.state.players[0].housing_pending);
    assert_eq!(
        game.state.players[0]
            .inventory
            .iter()
            .filter(|(good, _)| matches!(good, Good::Sheep | Good::Boar | Good::Cattle))
            .map(|(_, n)| n)
            .sum::<u32>(),
        1
    );
}

#[test]
fn cz_jack_saved_use_key_rejects_zero_ids_and_nonborrowable_card_histories() {
    for invalid in [
        serde_json::json!({"kind":"physical","activation_event_id":0}),
        serde_json::json!({"kind":"borrowed","jack_activation_event_id":0,"card":101176}),
        serde_json::json!({"kind":"borrowed","jack_activation_event_id":10,"card":101025}),
        serde_json::json!({"kind":"borrowed","jack_activation_event_id":10,"card":101248}),
    ] {
        assert!(serde_json::from_value::<AbilityUseKey>(invalid).is_err());
    }
    let key = AbilityUseKey::Borrowed {
        jack_activation_event_id: 10,
        card: CardId::Woodcutter,
    };
    assert_eq!(
        serde_json::from_value::<AbilityUseKey>(serde_json::to_value(key).unwrap()).unwrap(),
        key
    );
}
