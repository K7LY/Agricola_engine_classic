use super::*;
use crate::card_animals::{CardAnimalHolding, CardAnimalState};
use crate::farm::FarmPlan;
use crate::occupation_sources::{BorrowedRuleSource, LeaseExpiry, OccupationLease, RuleSource};
fn leased(card: CardId) -> (Game, OccupationLease) {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::JackOfAllTrades],
        vec![card],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    for (owner, played) in [(0, CardId::JackOfAllTrades), (1, card)] {
        let ready = game
            .state
            .card_table
            .prepare_play(
                owner,
                played,
                &Inventory::new(),
                CostChoice::Resources,
                Some(0),
                1,
            )
            .unwrap();
        let id = game.allocate_id().unwrap();
        game.state.card_table.commit_play(ready, id).unwrap();
    }
    let lease = OccupationLease {
        source: BorrowedRuleSource {
            jack: game
                .state
                .card_table
                .physical_rule_source(0, CardId::JackOfAllTrades)
                .unwrap(),
            copied: game.state.card_table.physical_rule_source(1, card).unwrap(),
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
    (game, lease)
}
#[test]
fn cz_jack_storage_borrowed_forester_is_a_usable_independent_site() {
    let (game, _) = leased(CardId::Forester);
    assert_eq!(game.active_card_cultivations(0).len(), 1);
    let plan = FarmPlan::Sow {
        plantings: vec![farm::Planting {
            site: SowSite::Card {
                card: CardId::Forester,
                slot: 0,
            },
            crop: farm::Crop::Wood,
        }],
    };
    let (_, _, body) = game
        .plan_farm_crop_body(0, &game.state.players[0].farm, &plan, None)
        .unwrap();
    assert_eq!(body.unwrap().card_crops.goods(), goods(&[(Good::Wood, 3)]));
    assert!(game.state.players[1].card_crops.goods().is_empty());
}
#[test]
fn cz_jack_storage_expiry_removes_only_borrowed_goods_and_forester_stacks() {
    let (mut game, lease) = leased(CardId::Forester);
    let physical = RuleSource::Physical {
        source: lease.source.copied,
    };
    game.state.card_animal_states.extend([
        CardAnimalState {
            source: physical,
            holding: CardAnimalHolding::StoredGoods {
                goods: goods(&[(Good::Wood, 2)]),
            },
        },
        CardAnimalState {
            source: lease.rule_source(),
            holding: CardAnimalHolding::StoredGoods {
                goods: goods(&[(Good::Wood, 7)]),
            },
        },
    ]);
    for (player, source) in [(1, physical), (0, lease.rule_source())] {
        game.state.players[player]
            .card_crops
            .sow(source, 0, farm::Crop::Wood, 0)
            .unwrap();
    }
    game.record_source_use(lease.rule_source().use_key(), Some(lease.expiry.event_id()))
        .unwrap();
    let uses = game.state.source_ability_uses.clone();
    let owner = game.state.players[1].card_crops.clone();
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored, game,
        "source-qualified stacks survive nested Game JSON"
    );
    game.clear_expired_borrowed_goods();
    assert_eq!(game, restored, "live lease cleanup is a no-op");
    game.state.card_table.expire_occupation_lease(lease.expiry);
    game.clear_expired_borrowed_goods();
    assert_eq!(game.state.card_animal_states.len(), 1);
    assert_eq!(game.state.card_animal_states[0].source, physical);
    assert!(game.state.players[0].card_crops.goods().is_empty());
    assert_eq!(game.state.players[1].card_crops, owner);
    assert_eq!(game.state.source_ability_uses, uses);
    let once = game.clone();
    game.clear_expired_borrowed_goods();
    assert_eq!(
        game, once,
        "cleanup retries converge without touching persistent history"
    );
}
#[test]
fn cz_jack_storage_lease_replacement_drops_only_old_borrower_crop() {
    let (mut game, first) = leased(CardId::Forester);
    let old = game.state.players[0]
        .card_crops
        .sow(first.rule_source(), 0, farm::Crop::Wood, 0)
        .unwrap();
    let second = OccupationLease {
        source: BorrowedRuleSource {
            event_id: game.allocate_id().unwrap(),
            ..first.source
        },
        ..first
    };
    game.state
        .card_table
        .install_occupation_lease(second)
        .unwrap();
    game.clear_expired_borrowed_goods();
    let new = game.state.players[0]
        .card_crops
        .sow(second.rule_source(), 0, farm::Crop::Wood, 0)
        .unwrap();
    assert_ne!(
        old, new,
        "the local stack ID is never reused even for the same physical card"
    );
    assert!(game.validate_crop_source(0, old).is_err());
    game.validate_crop_source(0, new).unwrap();
    assert_eq!(
        first.rule_source().use_key(),
        second.rule_source().use_key()
    );
}
#[test]
fn cz_jack_storage_veterinarian_bags_are_initial_per_lease_and_keep_owner_progress() {
    let (mut game, first) = leased(CardId::Veterinarian);
    let physical = RuleSource::Physical {
        source: first.source.copied,
    };
    game.initialize_veterinarian(physical);
    if let CardAnimalHolding::DrawBag { bag } = &mut game.state.card_animal_states[0].holding {
        bag.apply_draw(&[0, 1]).unwrap();
        assert_eq!(bag.total(), 8);
    } else {
        panic!("veterinarian bag");
    }
    game.initialize_veterinarian(first.rule_source());
    game.initialize_veterinarian(first.rule_source());
    assert_eq!(
        game.state.card_animal_states.len(),
        2,
        "initialization is idempotent"
    );
    assert!(
        matches!(game.state.card_animal_states[1].holding, CardAnimalHolding::DrawBag { bag } if bag.total() == 9)
    );
    let second = OccupationLease {
        source: BorrowedRuleSource {
            event_id: game.allocate_id().unwrap(),
            ..first.source
        },
        ..first
    };
    game.state
        .card_table
        .install_occupation_lease(second)
        .unwrap();
    game.initialize_veterinarian(second.rule_source());
    assert_eq!(game.state.card_animal_states.len(), 2);
    assert_eq!(
        game.state.card_animal_states[1].source,
        second.rule_source()
    );
    assert!(
        matches!(game.state.card_animal_states[0].holding, CardAnimalHolding::DrawBag { bag } if bag.total() == 8)
    );
    assert!(
        matches!(game.state.card_animal_states[1].holding, CardAnimalHolding::DrawBag { bag } if bag.total() == 9)
    );
}
#[test]
fn cz_jack_storage_facedown_source_invalidates_borrowed_holdings() {
    let (mut game, lease) = leased(CardId::Tanner);
    game.state.card_animal_states.push(CardAnimalState {
        source: lease.rule_source(),
        holding: CardAnimalHolding::StoredConverted {
            animals: goods(&[(Good::Boar, 3)]),
        },
    });
    let cause = game.allocate_id().unwrap();
    game.state
        .card_table
        .deactivate_occupation(
            1,
            CardId::Tanner,
            lease.source.copied.activation_event_id,
            cause,
        )
        .unwrap();
    game.clear_expired_borrowed_goods();
    assert!(game.state.card_animal_states.is_empty());
}
#[test]
fn cz_jack_storage_borrowed_conversion_keeps_physical_owner_storage_separate() {
    let (mut game, lease) = leased(CardId::Tanner);
    let physical = RuleSource::Physical {
        source: lease.source.copied,
    };
    game.state.card_animal_states.push(CardAnimalState {
        source: physical,
        holding: CardAnimalHolding::StoredConverted {
            animals: goods(&[(Good::Boar, 2)]),
        },
    });
    let ready = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Fireplace2,
            &goods(&[(Good::Clay, 2)]),
            CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(ready, activation)
        .unwrap();
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    game.state.lifecycle.clear();
    game.begin_attempt(0);
    game.state.players[0].inventory = goods(&[(Good::Boar, 1)]);
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|r| r.input_per_unit.contains_key(&Good::Boar))
        .unwrap();
    game.apply(
        "borrowed-tanner-convert",
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 1,
        },
    )
    .unwrap();
    let mut selected = false;
    let mut checked_body = false;
    for i in 0..150 {
        if let Some(step) = game.state.lifecycle.front()
            && step.event.boundary.is_none()
            && let rounds::LifecycleEffect::CardAnimals {
                source, movement, ..
            } = &step.effect
        {
            let source = source.clone();
            let movement = movement.clone();
            assert_eq!(source.key, lease.rule_source().boundary_key(0));
            for fault in 0..3 {
                let mut stale = game.clone();
                let actor = if fault == 2 { 1 } else { 0 };
                if fault < 2 {
                    stale.state.card_table.expire_occupation_lease(lease.expiry);
                    if fault == 1 {
                        let next = OccupationLease {
                            source: BorrowedRuleSource {
                                event_id: stale.allocate_id().unwrap(),
                                ..lease.source
                            },
                            ..lease
                        };
                        stale
                            .state
                            .card_table
                            .install_occupation_lease(next)
                            .unwrap();
                    }
                }
                let before = stale.clone();
                assert!(stale.move_card_animals(actor, &source, &movement).is_err());
                assert_eq!(stale, before);
            }
            let accepted = game
                .apply("borrowed-tanner-storage-body", Command::Advance)
                .unwrap();
            let once = game.clone();
            assert_eq!(
                game.apply("borrowed-tanner-storage-body", Command::Advance)
                    .unwrap(),
                accepted
            );
            assert_eq!(game, once);
            checked_body = true;
        }
        if game
            .state
            .card_animal_states
            .iter()
            .any(|s| s.source == lease.rule_source())
        {
            break;
        }
        let command = if let Some(timing) = game.timing_observation() {
            if let Some(choice) = timing
                .choices
                .iter()
                .find(|choice| choice.source_card == CardId::Tanner)
            {
                assert_eq!(timing.player, 0);
                assert_eq!(choice.key, lease.rule_source().boundary_key(0));
                selected = true;
                Command::ChooseEffectOption {
                    player: timing.player,
                    key: choice.key,
                    option: EffectOption::StoreConvertedAnimals { amount: 1 },
                }
            } else {
                Command::FinishTiming {
                    player: timing.player,
                }
            }
        } else {
            game.recommend().unwrap()
        };
        game.apply(&format!("borrowed-tanner-{i}"), command)
            .unwrap();
    }
    assert!(selected);
    assert!(checked_body);
    assert_eq!(game.state.card_animal_states.len(), 2);
    assert_eq!(
        game.state.card_animal_states[0].holding,
        CardAnimalHolding::StoredConverted {
            animals: goods(&[(Good::Boar, 2)])
        }
    );
    assert_eq!(game.state.card_animal_states[1].source, lease.rule_source());
    assert_eq!(
        game.state.card_animal_states[1].holding,
        CardAnimalHolding::StoredConverted {
            animals: goods(&[(Good::Boar, 1)])
        }
    );
    assert!(!game.state.players[0].inventory.contains_key(&Good::Boar));
    let restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(restored, game);
    let history = game.state.conversion_usage.clone();
    let received = game.state.players[0].inventory.clone();
    let owner = game.state.players[1].clone();
    let receipts = game.state.lifecycle_trace.clone();
    game.state.card_table.expire_occupation_lease(lease.expiry);
    game.clear_expired_borrowed_goods();
    assert_eq!(game.state.card_animal_states.len(), 1);
    assert_eq!(game.state.conversion_usage, history);
    assert_eq!(game.state.players[0].inventory, received);
    assert_eq!(game.state.players[1], owner);
    assert_eq!(game.state.lifecycle_trace, receipts);
}
#[test]
fn cz_jack_storage_end_points_ignore_borrowed_marker_but_keep_physical_marker() {
    let (mut game, lease) = leased(CardId::Tanner);
    game.state.card_animal_states.extend([
        CardAnimalState {
            source: lease.rule_source(),
            holding: CardAnimalHolding::StoredConverted {
                animals: goods(&[(Good::Boar, 99)]),
            },
        },
        CardAnimalState {
            source: RuleSource::Physical {
                source: lease.source.copied,
            },
            holding: CardAnimalHolding::StoredConverted {
                animals: goods(&[(Good::Boar, 2)]),
            },
        },
    ]);
    let scores = game.calculate_outcome().scores;
    assert_eq!(scores[0].cards, 0);
    assert_eq!(
        scores[1].cards, 1,
        "the physical owner reads only their own real marker"
    );
}
#[test]
fn cz_jack_storage_prepared_conversion_rejects_a_reacquired_lease_before_body() {
    let (mut game, first) = leased(CardId::Butcher);
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    game.state.lifecycle.clear();
    game.begin_attempt(0);
    game.state.players[0].inventory = goods(&[(Good::Boar, 1)]);
    let recipe_index = cards::card(CardId::Butcher)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Boar))
        .unwrap();
    game.apply(
        "borrowed-butcher-prepare",
        Command::ConvertCardBatch {
            player: 0,
            selections: vec![CardConversionSelection {
                card: CardId::Butcher,
                recipe_index,
                units: 1,
            }],
        },
    )
    .unwrap();
    for index in 0..40 {
        if game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(
                    step.effect,
                    rounds::LifecycleEffect::ConvertCardBatch { .. }
                )
        }) {
            break;
        }
        let command = game
            .timing_observation()
            .map_or(Command::Advance, |timing| Command::FinishTiming {
                player: timing.player,
            });
        game.apply(&format!("borrowed-butcher-boundary-{index}"), command)
            .unwrap();
    }
    assert!(game.state.lifecycle.front().is_some_and(|step| {
        step.event.boundary.is_none()
            && matches!(
                step.effect,
                rounds::LifecycleEffect::ConvertCardBatch { .. }
            )
    }));
    for replace in [false, true] {
        let mut stale = game.clone();
        stale.state.card_table.expire_occupation_lease(first.expiry);
        if replace {
            let next = OccupationLease {
                source: BorrowedRuleSource {
                    event_id: stale.allocate_id().unwrap(),
                    ..first.source
                },
                ..first
            };
            stale
                .state
                .card_table
                .install_occupation_lease(next)
                .unwrap();
            assert_eq!(next.rule_source().use_key(), first.rule_source().use_key());
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("stale-borrowed-butcher-body", Command::Advance)
                .is_err()
        );
        assert_eq!(stale, before);
    }
    let owner = game.state.players[1].clone();
    let accepted = game
        .apply("borrowed-butcher-body", Command::Advance)
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("borrowed-butcher-body", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    assert_eq!(game.state.players[1], owner);
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    assert_eq!(
        restored
            .apply("borrowed-butcher-body", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(restored, game);
    let trace = game.state.lifecycle_trace.clone();
    let uses = game.state.conversion_usage.clone();
    game.state.card_table.expire_occupation_lease(first.expiry);
    game.clear_expired_borrowed_goods();
    assert_eq!(game.state.players[0].inventory, goods(&[(Good::Food, 2)]));
    assert_eq!(game.state.players[1], owner);
    assert_eq!(game.state.lifecycle_trace, trace);
    assert_eq!(game.state.conversion_usage, uses);
}

#[test]
fn cz_jack_storage_veterinarian_actual_draw_uses_borrower_bag_and_exact_live_lease() {
    let (mut game, first) = leased(CardId::Veterinarian);
    let physical = RuleSource::Physical {
        source: first.source.copied,
    };
    game.initialize_veterinarian(physical);
    if let CardAnimalHolding::DrawBag { bag } = &mut game.state.card_animal_states[0].holding {
        bag.apply_draw(&[0, 1]).unwrap();
    }
    game.initialize_veterinarian(first.rule_source());
    game.state.lifecycle.clear();
    game.state.phase = Phase::RoundStart;
    game.state.round = 2;
    let operation = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::RoundStart,
        2,
        &operation,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    ));
    game.begin_attempt(0);
    for index in 0..180 {
        if game.state.lifecycle.front().is_some_and(|step| {
            step.event.boundary.is_none()
                && matches!(&step.effect, rounds::LifecycleEffect::DrawAnimals { player: 0, source }
                    if source.source == first.rule_source())
        }) {
            break;
        }
        let command = game.recommend().expect("Veterinarian continuation");
        game.apply(&format!("borrowed-veterinarian-before-{index}"), command)
            .unwrap();
    }
    let source = match &game.state.lifecycle.front().unwrap().effect {
        rounds::LifecycleEffect::DrawAnimals { player: 0, source } => source.clone(),
        _ => panic!("borrowed Veterinarian draw Body was not reached"),
    };
    assert_eq!(source.source, first.rule_source());
    assert_eq!(source.key, first.rule_source().boundary_key(0));
    for fault in 0..3 {
        let mut stale = game.clone();
        if fault < 2 {
            stale.state.card_table.expire_occupation_lease(first.expiry);
            if fault == 1 {
                let renewed = OccupationLease {
                    source: BorrowedRuleSource {
                        event_id: stale.allocate_id().unwrap(),
                        ..first.source
                    },
                    ..first
                };
                stale
                    .state
                    .card_table
                    .install_occupation_lease(renewed)
                    .unwrap();
            }
        }
        let before = stale.clone();
        let player = if fault == 2 { 1 } else { 0 };
        assert!(stale.draw_veterinarian(player, &source).is_err());
        assert_eq!(stale, before);
    }
    let owner_bag = game
        .state
        .card_animal_states
        .iter()
        .find(|state| state.source == physical)
        .unwrap()
        .clone();
    let owner = game.state.players[1].clone();
    let mut expected_stream = game.state.card_random;
    let mut expected_bag = veterinarian::VeterinarianBag::initial();
    let expected = expected_bag
        .apply_draw(&expected_stream.draw_indices(9, 2).unwrap())
        .unwrap();
    let mut restored: Game = serde_json::from_str(&serde_json::to_string(&game).unwrap()).unwrap();
    let accepted = game
        .apply("borrowed-veterinarian-draw-body", Command::Advance)
        .unwrap();
    assert_eq!(
        restored
            .apply("borrowed-veterinarian-draw-body", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(restored, game);
    let once = game.clone();
    assert_eq!(
        game.apply("borrowed-veterinarian-draw-body", Command::Advance)
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(game.state.card_random, expected_stream);
    assert_eq!(game.state.players[1], owner);
    assert_eq!(
        game.state
            .card_animal_states
            .iter()
            .find(|state| state.source == physical),
        Some(&owner_bag)
    );
    assert!(game.state.card_animal_states.iter().any(|state| {
        state.source == first.rule_source()
            && matches!(state.holding, CardAnimalHolding::DrawBag { bag } if bag == expected_bag)
    }));
    assert!(game.state.lifecycle_trace.iter().any(|event| {
        event.boundary.is_none() && event.actor == Some(0)
            && matches!(&event.result, Some(LifecycleResult::AnimalDraw { source: actual, drawn, kept })
                if actual == &source && (*drawn, *kept) == expected)
    }));
}
