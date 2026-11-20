use super::*;
#[test]
fn k_veterinarian_printed_contract() {
    let id = CardId::try_from(101304).unwrap();
    let d = cards::card(id).expect("Veterinarian must execute");
    assert_eq!(d.cost, cards::CardCost::OccupationActionFee);
    assert_eq!(d.prerequisite, cards::Prerequisite::None);
    assert_eq!(d.printed_points, 0);
    assert_eq!(cards::metadata(id).min_players, Some(4));
    assert_eq!(d.abilities[0].execution, abilities::Execution::Mandatory);
}

use crate::veterinarian::VeterinarianBag;
fn apply(game: &mut Game, command: Command) {
    game.apply(&format!("vet-{}", game.ledger.len()), command)
        .unwrap();
}
fn until(game: &mut Game, stop: impl Fn(&Game) -> bool) {
    for _ in 0..180 {
        if stop(game) {
            return;
        }
        let action = game.recommend().expect("resolution continues");
        apply(game, action);
    }
    panic!("Veterinarian boundary was not reached");
}
fn fixture(seed: u64) -> Game {
    fixture_with_cards(seed, &[])
}
fn fixture_with_cards(seed: u64, extra: &[CardId]) -> Game {
    let mut game = Game::new(seed, 0).unwrap();
    game.state.card_table = CardTable::new([
        std::iter::once(CardId::Veterinarian)
            .chain(extra.iter().copied())
            .collect(),
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Veterinarian,
            &Inventory::new(),
            cards::CostChoice::Resources,
            Some(0),
            1,
        )
        .unwrap();
    let activation = game.allocate_id().unwrap();
    game.state
        .card_table
        .commit_play(prepared, activation)
        .unwrap();
    game.initialize_veterinarian(
        game.state
            .card_table
            .rule_source(0, CardId::Veterinarian)
            .unwrap(),
    );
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
    game
}
fn bag(game: &Game) -> VeterinarianBag {
    let card_animals::CardAnimalHolding::DrawBag { bag } = game.state.card_animal_states[0].holding
    else {
        panic!()
    };
    bag
}
fn before_draw(game: &mut Game) {
    until(game, |g| {
        g.state.lifecycle.front().is_some_and(|s| {
            matches!(s.effect, rounds::LifecycleEffect::DrawAnimals { .. })
                && s.event.boundary.is_none()
        })
    });
}
#[test]
fn k_veterinarian_all_ordered_pairs_are_weighted_without_replacement() {
    let mut outcomes = BTreeMap::<Option<Good>, u32>::new();
    for first in 0..9 {
        for second in 0..9 {
            if first == second {
                continue;
            }
            let mut bag = VeterinarianBag::initial();
            let (_, kept) = bag.apply_draw(&[first, second]).unwrap();
            *outcomes.entry(kept).or_default() += 1;
            assert_eq!(bag.total(), 9 - u32::from(kept.is_some()));
        }
    }
    assert_eq!(
        outcomes,
        [
            (None, 52),
            (Some(Good::Sheep), 12),
            (Some(Good::Boar), 6),
            (Some(Good::Cattle), 2)
        ]
        .into_iter()
        .collect()
    );
    let mut bag = VeterinarianBag::initial();
    for _ in 0..3 {
        bag.apply_draw(&[0, 1]).unwrap();
    }
    for _ in 0..2 {
        bag.apply_draw(&[1, 2]).unwrap();
    }
    bag.apply_draw(&[2, 3]).unwrap();
    assert_eq!(bag.total(), 3);
    for indices in [[0, 1], [1, 2], [2, 0]] {
        assert_eq!(bag.apply_draw(&indices).unwrap().1, None);
        assert_eq!(bag.total(), 3);
    }
    let before = bag;
    assert!(bag.apply_draw(&[0, 0]).is_err());
    assert_eq!(bag, before);
    for value in [
        serde_json::json!({"sheep":0,"boar":3,"cattle":2}),
        serde_json::json!({"sheep":5,"boar":3,"cattle":2}),
        serde_json::json!({"sheep":4,"boar":3,"cattle":0}),
    ] {
        assert!(serde_json::from_value::<VeterinarianBag>(value).is_err());
    }
}
#[test]
fn k_veterinarian_actual_body_save_retry_warning_undo_and_different_returns() {
    let mut seen = BTreeSet::new();
    for seed in 0..80 {
        let mut game = fixture(seed);
        let original = bag(&game);
        let rng = game.state.card_random;
        before_draw(&mut game);
        assert_eq!(game.state.card_random, rng);
        assert_eq!(bag(&game), original);
        assert!(game.undo.is_some());
        assert!(
            game.undo_barrier_warning()
                .unwrap()
                .contains("draws randomly")
        );
        let mut restored: Game =
            serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
        let mut expected_stream = rng;
        let mut expected_bag = original;
        let expected_outcome = expected_bag
            .apply_draw(&expected_stream.draw_indices(original.total(), 2).unwrap())
            .unwrap();
        let draw_source = match &game.state.lifecycle.front().unwrap().effect {
            rounds::LifecycleEffect::DrawAnimals { source, .. } => source.clone(),
            _ => unreachable!(),
        };
        let accepted = game.apply("vet-real-draw", Command::Advance).unwrap();
        assert_eq!(game.state.card_random, expected_stream);
        assert_eq!(bag(&game), expected_bag);
        let once = game.clone();
        assert_eq!(
            game.apply("vet-real-draw", Command::Advance).unwrap(),
            accepted
        );
        assert_eq!(game, once);
        assert_eq!(
            restored.apply("vet-real-draw", Command::Advance).unwrap(),
            accepted
        );
        assert_eq!(game, restored);
        assert!(game.undo.is_none());
        let after = game.clone();
        assert!(game.apply("vet-undo", Command::Undo { player: 0 }).is_err());
        assert_eq!(game, after);
        let event = game.state.lifecycle_trace.last().unwrap();
        let rounds::LifecycleResult::AnimalDraw { drawn, kept, .. } = event.result.clone().unwrap()
        else {
            panic!()
        };
        assert_eq!((drawn, kept), expected_outcome);
        let draw_operation = event.operation.clone();
        assert_eq!(
            draw_operation.parent_event_id,
            Some(draw_source.trigger_event_id)
        );
        assert_eq!(kept.is_some(), drawn[0] == drawn[1]);
        seen.insert(kept);
        assert_eq!(bag(&game).total(), 9 - u32::from(kept.is_some()));
        if let Some(animal) = kept {
            assert!(!game.state.players[0].inventory.contains_key(&animal));
            until(&mut game, |g| {
                matches!(
                    g.state.lifecycle.front().map(|step| &step.effect),
                    Some(rounds::LifecycleEffect::ReceiveAbility { .. })
                )
            });
            let receipt = game.state.lifecycle.front().unwrap();
            assert_eq!(
                receipt.event.operation.parent_event_id,
                Some(draw_operation.event_id)
            );
            let rounds::LifecycleEffect::ReceiveAbility {
                source,
                from,
                goods,
                ..
            } = &receipt.effect
            else {
                unreachable!()
            };
            assert_eq!(source, &draw_source);
            assert_eq!(from, &GoodsSource::GeneralStock);
            assert_eq!(goods, &crate::goods(&[(animal, 1)]));
            let mut queued_saved: Game =
                serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
            let accepted = game.apply("vet-queued-receipt", Command::Advance).unwrap();
            let once = game.clone();
            assert_eq!(
                game.apply("vet-queued-receipt", Command::Advance).unwrap(),
                accepted
            );
            assert_eq!(game, once);
            assert_eq!(
                queued_saved
                    .apply("vet-queued-receipt", Command::Advance)
                    .unwrap(),
                accepted
            );
            until(&mut game, |g| g.housing_observation().is_some());
            until(&mut queued_saved, |g| g.housing_observation().is_some());
            assert_eq!(game, queued_saved);
            assert_eq!(game.state.players[0].inventory.get(&animal), Some(&1));
            assert!(game.state.lifecycle_trace.iter().any(|e|matches!(&e.result,Some(rounds::LifecycleResult::AbilityReceipt{source,from,goods,..}) if source.card()==CardId::Veterinarian&&*from==GoodsSource::GeneralStock&&goods==&crate::goods(&[(animal,1)]))));
        } else {
            assert_eq!(bag(&game), original);
            assert!(
                game.state.players[0].inventory.values().all(|&n| n == 0)
                    || !animal_actions::has_animals(&game.state.players[0].inventory)
            );
        }
        if seen.len() == 4 {
            break;
        }
    }
    assert_eq!(seen.len(), 4);
}
#[test]
fn k_veterinarian_source_and_bag_failure_does_not_draw_or_close_undo() {
    let mut game = fixture(7);
    before_draw(&mut game);
    let source = match &game.state.lifecycle.front().unwrap().effect {
        rounds::LifecycleEffect::DrawAnimals { source, .. } => source.clone(),
        _ => panic!(),
    };
    let before = game.clone();
    let mut wrong = source.clone();
    wrong.source = crate::occupation_sources::RuleSource::Physical {
        source: crate::occupation_sources::PhysicalRuleSource {
            activation_event_id: wrong.activation_event_id() + 1,
            ..wrong.source.physical()
        },
    };
    assert!(game.draw_veterinarian(0, &wrong).is_err());
    assert_eq!(game, before);
    game.state.card_animal_states.clear();
    let before = game.clone();
    assert!(game.apply("missing-bag-body", Command::Advance).is_err());
    assert_eq!(game, before);
}

#[test]
fn k_veterinarian_normal_k_hand_save_retry_undo_and_public_record() {
    let card = CardId::Veterinarian;
    let seed = (0..200)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&card)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    let before = game.state.clone();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions()
            .iter()
            .any(|c| matches!(c, Command::ChooseCard { card: id, .. } if *id == card))
    });
    let command = Command::ChooseCard {
        player: 0,
        card,
        cost: cards::CostChoice::Resources,
    };
    let mut restored: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    let accepted = game
        .apply("veterinarian-normal-play", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("veterinarian-normal-play", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        restored.apply("veterinarian-normal-play", command).unwrap(),
        accepted
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    until(&mut restored, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    assert_eq!(game, restored);
    assert!(game.state.card_table.owned(0).unwrap().contains(&card));
    assert_eq!(bag(&game), VeterinarianBag::initial());
    assert_eq!(game.state.card_random, before.card_random);
    assert!(!game.state.lifecycle_trace.iter().any(|event| matches!(
        event.result,
        Some(rounds::LifecycleResult::AnimalDraw { .. })
    )));
    game.validate().unwrap();
    restored.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    apply(&mut game, Command::Undo { player: 0 });
    assert_eq!(game.state, before);
}

#[test]
fn k_veterinarian_normal_round_start_draw_public_replay_and_hidden_stream() {
    let seed = (0..200)
        .find(|&seed| {
            setup::deal_cards_from_pool(seed, &[Deck::K], None)
                .unwrap()
                .hands[0]
                .contains(&CardId::Veterinarian)
        })
        .unwrap();
    let mut game = Game::with_decks(seed, 0, vec![Deck::K]).unwrap();
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "occupation".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|c| {
            matches!(
                c,
                Command::ChooseCard {
                    card: CardId::Veterinarian,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Veterinarian,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.pending.is_none() && g.state.lifecycle.is_empty()
    });
    for _ in 0..350 {
        if game
            .state
            .lifecycle_trace
            .iter()
            .any(|e| matches!(e.result, Some(rounds::LifecycleResult::AnimalDraw { .. })))
        {
            break;
        }
        let legal = game.legal_actions();
        let action=legal.iter().find(|c|matches!(c,Command::Place{space,..} if game.state.spaces.iter().any(|s|s.id==*space&&!s.accumulation.is_empty()))).cloned()
     .or_else(||legal.iter().find(|c|matches!(c,Command::FinishTiming{..})).cloned()).or_else(||game.recommend()).expect("bounded first round continues");
        apply(&mut game, action);
    }
    assert_eq!(game.state.round, 2);
    assert!(
        game.state
            .lifecycle_trace
            .iter()
            .any(|e| matches!(e.result, Some(rounds::LifecycleResult::AnimalDraw { .. })))
    );
    until(&mut game, |g| {
        g.state.phase == Phase::Work && g.state.lifecycle.is_empty() && g.state.pending.is_none()
    });
    game.validate().unwrap();
    assert_eq!(game.record().replay().unwrap().game().state, game.state);
    let observer = serde_json::to_value(game.observe(1).unwrap()).unwrap();
    fn assert_private_stream(value: &serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                for (key, value) in fields {
                    assert!(!["card_random", "seed", "state"].contains(&key.as_str()));
                    assert_private_stream(value);
                }
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    assert_private_stream(value);
                }
            }
            _ => {}
        }
    }
    assert_private_stream(&observer);
}
#[test]
fn k_veterinarian_same_draw_can_be_cooked_before_housing_and_bag_is_not_live_stock() {
    let seed = (0..80)
        .find(|&seed| {
            let mut rng = card_random::CardRandomStream::new(seed);
            let mut bag = VeterinarianBag::initial();
            bag.apply_draw(&rng.draw_indices(9, 2).unwrap())
                .unwrap()
                .1
                .is_some()
        })
        .unwrap();
    let mut game = fixture(seed);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            CardId::Fireplace2,
            &goods(&[(Good::Clay, 100)]),
            cards::CostChoice::Resources,
            None,
            1,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    before_draw(&mut game);
    apply(&mut game, Command::Advance);
    until(&mut game, |g| g.housing_observation().is_some());
    let animal = [Good::Sheep, Good::Boar, Good::Cattle]
        .into_iter()
        .find(|animal| game.state.players[0].inventory.contains_key(animal))
        .unwrap();
    assert_eq!(bag(&game).total(), 8);
    assert_eq!(game.state.players[0].inventory.get(&animal), Some(&1));
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|r| r.input_per_unit.contains_key(&animal))
        .unwrap();
    let before = game.state.players[0]
        .inventory
        .get(&Good::Food)
        .copied()
        .unwrap_or(0);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 1,
        },
    );
    until(&mut game, |g| {
        !g.state.players[0].inventory.contains_key(&animal)
    });
    assert!(!game.state.players[0].inventory.contains_key(&animal));
    assert!(
        game.state.players[0]
            .inventory
            .get(&Good::Food)
            .copied()
            .unwrap_or(0)
            > before
    );
    assert_eq!(bag(&game).total(), 8);
}

fn activate(game: &mut Game, card: CardId) {
    let fee = (cards::metadata(card).kind == cards::CardKind::Occupation).then_some(0);
    let prepared = game
        .state
        .card_table
        .prepare_play(
            0,
            card,
            &game.state.players[0].inventory,
            cards::CostChoice::Resources,
            fee,
            game.state.round,
        )
        .unwrap();
    let event = game.allocate_id().unwrap();
    game.state.card_table.commit_play(prepared, event).unwrap();
    game.initialize_veterinarian(game.state.card_table.rule_source(0, card).unwrap());
}

#[test]
fn k_veterinarian_actual_draw_body_rejects_lost_source_and_invalid_bag_before_rng() {
    let mut checkpoint = fixture(7);
    before_draw(&mut checkpoint);
    for fault in 0..7 {
        let mut stale = checkpoint.clone();
        match fault {
            0 | 1 => {
                stale.state.card_table = CardTable::new(std::array::from_fn(|owner| {
                    if owner == 0 && fault == 1 {
                        vec![CardId::Veterinarian]
                    } else {
                        vec![]
                    }
                }))
                .unwrap();
                if fault == 1 {
                    activate(&mut stale, CardId::Veterinarian);
                }
            }
            2 => stale.state.card_animal_states.clear(),
            3 => {
                stale.state.card_animal_states[0].source =
                    crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            card: CardId::TenantFarmer,
                            ..stale.state.card_animal_states[0].source.physical()
                        },
                    }
            }
            4 => {
                stale.state.card_animal_states[0].source =
                    crate::occupation_sources::RuleSource::Physical {
                        source: crate::occupation_sources::PhysicalRuleSource {
                            activation_event_id: stale.state.card_animal_states[0]
                                .source
                                .activation_event_id()
                                + 1,
                            ..stale.state.card_animal_states[0].source.physical()
                        },
                    }
            }
            5 => {
                stale.state.card_animal_states[0].holding =
                    card_animals::CardAnimalHolding::StoredConverted {
                        animals: goods(&[(Good::Sheep, 4), (Good::Boar, 3), (Good::Cattle, 2)]),
                    }
            }
            6 => {
                let rounds::LifecycleEffect::DrawAnimals { player, .. } =
                    &mut stale.state.lifecycle.front_mut().unwrap().effect
                else {
                    unreachable!()
                };
                *player = 1;
            }
            _ => unreachable!(),
        }
        let before = stale.clone();
        assert!(
            stale
                .apply("invalid-vet-draw-body", Command::Advance)
                .is_err(),
            "fault={fault}"
        );
        assert_eq!(stale, before, "fault={fault}");
        assert_eq!(stale.state.card_random, checkpoint.state.card_random);
        assert!(stale.undo.is_some());
    }
    let mut invalid_wire = serde_json::to_value(&checkpoint).unwrap();
    invalid_wire["state"]["card_animal_states"][0]["holding"]["bag"]["sheep"] =
        serde_json::json!(0);
    let before = checkpoint.clone();
    assert!(serde_json::from_value::<Game>(invalid_wire).is_err());
    assert_eq!(checkpoint, before);
}

#[test]
fn k_veterinarian_same_activation_initialization_preserves_depleted_bag_and_rng() {
    let mut game = fixture(7);
    let source = game
        .state
        .card_table
        .rule_source(0, CardId::Veterinarian)
        .unwrap();
    let mut depleted = bag(&game);
    depleted.apply_draw(&[0, 1]).unwrap();
    game.state.card_animal_states[0].holding =
        card_animals::CardAnimalHolding::DrawBag { bag: depleted };
    let before = game.clone();
    game.initialize_veterinarian(source);
    game.initialize_veterinarian(source);
    assert_eq!(game, before);
    assert_eq!(bag(&game).total(), 8);
}

#[test]
fn k_veterinarian_bag_markers_do_not_satisfy_live_animal_rules_or_tenant_repayment() {
    let mut game = fixture_with_cards(7, &[CardId::TenantFarmer, CardId::LampOil, CardId::Manure]);
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 30),
        (Good::Clay, 30),
        (Good::Reed, 30),
        (Good::Stone, 30),
        (Good::Food, 30),
    ]);
    activate(&mut game, CardId::TenantFarmer);
    game.state.lifecycle.clear();
    game.state.phase = Phase::Work;
    game.state.current_player = Some(0);
    assert_eq!(bag(&game).total(), 9);
    assert_eq!(game.card_farm_facts(0).total_animals, 0);
    assert!(
        game.eligible_breeding(0, rounds::BreedingScope::Normal)
            .is_empty()
    );
    assert!(game.state.players[0].housing.is_empty());
    for card in [CardId::LampOil, CardId::Manure] {
        assert!(game.state.card_table.hand(0).unwrap().contains(&card));
        assert!(
            game.card_choices_for_card_at(0, "starting_player", card)
                .is_empty()
        );
    }
    assert!(game.during_ability_choices().is_empty());
    assert_eq!(game.calculate_outcome().scores[0].cards, -3);
    let with_bag = game.calculate_outcome();
    let mut no_markers = game.clone();
    no_markers.state.card_animal_states.clear();
    assert_eq!(no_markers.calculate_outcome(), with_bag);
    game.state.players[0].inventory.insert(Good::Sheep, 1);
    game.state.players[0].housing = vec![farm::AnimalPlacement {
        pen: farm::AnimalPen::House {},
        animal: farm::Animal::Sheep,
        count: 1,
    }];
    assert!(
        game.during_ability_choices()
            .iter()
            .any(|command| matches!(command,
        Command::ChooseEffectOption { option: EffectOption::ReturnAnimals { animals }, .. }
            if animals == &vec![Good::Sheep]))
    );
}

#[test]
fn k_veterinarian_only_real_drawn_boar_can_cook_and_claim_conversion_markers() {
    let seed = (0..200)
        .find(|&seed| {
            let mut stream = card_random::CardRandomStream::new(seed);
            let mut bag = VeterinarianBag::initial();
            bag.apply_draw(&stream.draw_indices(9, 2).unwrap())
                .unwrap()
                .1
                == Some(Good::Boar)
        })
        .unwrap();
    let mut game = fixture_with_cards(seed, &[CardId::Tanner, CardId::BasinMaker, CardId::Pelts]);
    game.state.players[0].inventory =
        goods(&[(Good::Wood, 30), (Good::Clay, 30), (Good::Food, 30)]);
    for card in [
        CardId::Fireplace2,
        CardId::Tanner,
        CardId::BasinMaker,
        CardId::Pelts,
    ] {
        activate(&mut game, card);
    }
    game.state.players[0].inventory = goods(&[(Good::Wood, 2)]);
    before_draw(&mut game);
    apply(&mut game, Command::Advance);
    until(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), Some(&1));
    assert_eq!(bag(&game).total(), 8);
    let recipe_index = cards::card(CardId::Fireplace2)
        .unwrap()
        .conversions
        .iter()
        .position(|recipe| recipe.input_per_unit.contains_key(&Good::Boar))
        .unwrap();
    let before = game.clone();
    assert!(
        game.apply(
            "cook-bag-marker",
            Command::ConvertCard {
                player: 0,
                card: CardId::Fireplace2,
                recipe_index,
                units: 2
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::ConvertCard {
            player: 0,
            card: CardId::Fireplace2,
            recipe_index,
            units: 1,
        },
    );
    until(&mut game, |g| g.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    let tanner = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Tanner)
        .unwrap();
    assert_eq!(
        tanner.effect,
        TimingEffect::StoreConvertedAnimals {
            animal: Good::Boar,
            maximum: 1
        }
    );
    let tanner_key = tanner.key;
    assert!(
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == CardId::BasinMaker
                && choice.effect
                    == TimingEffect::StoreConversionGoods {
                        good: Good::Wood,
                        maximum: 2
                    })
    );
    let before = game.clone();
    assert!(
        game.apply(
            "claim-bag-boar",
            Command::ChooseEffectOption {
                player: 0,
                key: tanner_key,
                option: EffectOption::StoreConvertedAnimals { amount: 2 }
            }
        )
        .is_err()
    );
    assert_eq!(game, before);
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: tanner_key,
            option: EffectOption::StoreConvertedAnimals { amount: 1 },
        },
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Pelts)
        })
    });
    let timing = game.timing_observation().unwrap();
    assert!(
        timing
            .choices
            .iter()
            .all(|choice| choice.source_card != CardId::BasinMaker)
    );
    let pelts = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Pelts)
        .unwrap();
    assert_eq!(
        pelts.effect,
        TimingEffect::StoreConversionGoods {
            good: Good::Food,
            maximum: 1
        }
    );
    apply(
        &mut game,
        Command::ChooseEffectOption {
            player: 0,
            key: pelts.key,
            option: EffectOption::StoreConversionGoods { amount: 1 },
        },
    );
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory.get(&Good::Boar), None);
    assert_eq!(game.state.players[0].inventory.get(&Good::Food), Some(&1));
    assert_eq!(bag(&game).total(), 8);
    assert!(
        !game
            .state
            .card_animal_states
            .iter()
            .any(|state| state.source.card() == CardId::BasinMaker)
    );
}

#[test]
fn k_veterinarian_animal_handler_can_resolve_first_in_the_same_round_start() {
    let mut game = fixture_with_cards(7, &[CardId::AnimalHandler]);
    activate(&mut game, CardId::AnimalHandler);
    game.state.round = 7;
    for step in &mut game.state.lifecycle {
        step.event.round = 7;
    }
    let stream = game.state.card_random;
    until(&mut game, |g| g.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    assert!(
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == CardId::Veterinarian)
    );
    let handler = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::AnimalHandler)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: handler,
        },
    );
    until(&mut game, |g| g.housing_observation().is_some());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    assert_eq!(game.state.card_random, stream);
    let plan = game.housing_observation().unwrap().recommended;
    apply(&mut game, Command::ChooseHousing { player: 0, plan });
    before_draw(&mut game);
    apply(&mut game, Command::Advance);
    until(&mut game, |g| g.state.lifecycle.is_empty());
    let receipt = game
        .state
        .lifecycle_trace
        .iter()
        .position(|event| {
            event.boundary.is_none()
                && matches!(&event.result, Some(LifecycleResult::CardReceipt { source_card, .. })
            if *source_card == CardId::AnimalHandler)
        })
        .unwrap();
    let draw = game
        .state
        .lifecycle_trace
        .iter()
        .position(|event| {
            event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::AnimalDraw { .. }))
        })
        .unwrap();
    assert!(receipt < draw);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::AnimalDraw { .. })))
            .count(),
        1
    );
}

#[test]
fn k_veterinarian_scholar_play_joins_the_remaining_round_start_without_on_play_draw() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Scholar, CardId::Veterinarian],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory.insert(Good::Food, 10);
    activate(&mut game, CardId::Scholar);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::DirectToStone,
        })
        .unwrap()
        .0;
    game.state.round = 2;
    game.state.phase = Phase::RoundStart;
    let round = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::RoundStart,
        2,
        &round,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    ));
    until(&mut game, |g| g.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    let scholar = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Scholar)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: scholar,
        },
    );
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Veterinarian,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Veterinarian)
    });
    assert_eq!(bag(&game), VeterinarianBag::initial());
    assert!(
        !game
            .state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result, Some(LifecycleResult::AnimalDraw { .. })))
    );
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::Veterinarian)
        })
    });
    let timing = game.timing_observation().unwrap();
    let veterinarian = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Veterinarian)
        .unwrap();
    assert_eq!(veterinarian.execution, abilities::Execution::Optional);
    let command = Command::ChooseEffect {
        player: 0,
        key: veterinarian.key,
    };
    let mut saved: Game = serde_json::from_value(serde_json::to_value(&game).unwrap()).unwrap();
    assert_eq!(saved, game);
    let mut declined = game.clone();
    apply(&mut declined, Command::FinishTiming { player: 0 });
    until(&mut declined, |g| g.state.lifecycle.is_empty());
    assert_eq!(bag(&declined), VeterinarianBag::initial());
    assert_eq!(declined.state.card_random, game.state.card_random);
    assert!(
        !declined
            .state
            .lifecycle_trace
            .iter()
            .any(|event| matches!(event.result, Some(LifecycleResult::AnimalDraw { .. })))
    );
    declined.state.round = 3;
    declined.state.phase = Phase::RoundStart;
    let later_round = declined.operation("round", None).unwrap();
    declined
        .state
        .lifecycle
        .push_back(rounds::LifecycleStep::new(
            Phase::RoundStart,
            3,
            &later_round,
            Some(Boundary::Start),
            None,
            rounds::LifecycleEffect::None,
        ));
    until(&mut declined, |g| g.timing_observation().is_some());
    assert_eq!(
        declined
            .timing_observation()
            .unwrap()
            .choices
            .iter()
            .find(|choice| choice.source_card == CardId::Veterinarian)
            .unwrap()
            .execution,
        abilities::Execution::Mandatory
    );
    let mut undone = game.clone();
    apply(&mut undone, Command::Undo { player: 0 });
    assert!(
        !undone
            .state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::Veterinarian)
    );
    assert!(
        undone
            .state
            .card_table
            .hand(0)
            .unwrap()
            .contains(&CardId::Veterinarian)
    );
    assert!(undone.state.card_animal_states.is_empty());
    let accepted = game
        .apply("scholar-new-round-start", command.clone())
        .unwrap();
    let once = game.clone();
    assert_eq!(
        game.apply("scholar-new-round-start", command.clone())
            .unwrap(),
        accepted
    );
    assert_eq!(game, once);
    assert_eq!(
        saved.apply("scholar-new-round-start", command).unwrap(),
        accepted
    );
    assert_eq!(saved, game);
    before_draw(&mut game);
    apply(&mut game, Command::Advance);
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.round, 2);
    assert_eq!(
        game.state
            .lifecycle_trace
            .iter()
            .filter(|event| event.boundary.is_none()
                && matches!(event.result, Some(LifecycleResult::AnimalDraw { .. })))
            .count(),
        1
    );
}

#[test]
fn k_veterinarian_scholar_also_admits_a_new_storehouse_clerk_round_start_binding() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Scholar, CardId::StorehouseClerk],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[(Good::Food, 10), (Good::Stone, 5)]);
    activate(&mut game, CardId::Scholar);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::DirectToStone,
        })
        .unwrap()
        .0;
    game.state.round = 2;
    game.state.phase = Phase::RoundStart;
    let round = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::RoundStart,
        2,
        &round,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    ));
    until(&mut game, |g| g.timing_observation().is_some());
    let timing = game.timing_observation().unwrap();
    let scholar = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Scholar)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: scholar,
        },
    );
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::StorehouseClerk,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::StorehouseClerk)
    });
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&5));
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::StorehouseClerk)
        })
    });
    let timing = game.timing_observation().unwrap();
    let clerk = timing
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::StorehouseClerk)
        .unwrap();
    assert_eq!(clerk.execution, abilities::Execution::Optional);
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: clerk.key,
        },
    );
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory.get(&Good::Stone), Some(&6));
    assert!(game.state.lifecycle_trace.iter().any(|event| event.boundary.is_none() && event.round == 2
        && matches!(&event.result, Some(LifecycleResult::AbilityReceipt { source, goods, .. })
            if source.card() == CardId::StorehouseClerk && source.trigger_event_id == round.event_id
                && goods == &crate::goods(&[(Good::Stone, 1)]))));
}

#[test]
fn k_veterinarian_uses_the_stream_after_actual_broom_and_student_and_keeps_it_private() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![
            CardId::Veterinarian,
            CardId::PerpetualStudent,
            CardId::Broom,
            CardId::Woodcutter,
            CardId::ClayMixer,
            CardId::Mendicant,
        ],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory = goods(&[
        (Good::Wood, 30),
        (Good::Clay, 30),
        (Good::Stone, 30),
        (Good::Reed, 30),
        (Good::Food, 30),
    ]);
    activate(&mut game, CardId::Veterinarian);
    activate(&mut game, CardId::PerpetualStudent);
    let mut expected_stream = game.state.card_random;
    apply(
        &mut game,
        Command::Place {
            player: 0,
            worker: 0,
            space: "starting_player".into(),
        },
    );
    until(&mut game, |g| {
        g.legal_actions().iter().any(|command| {
            matches!(
                command,
                Command::ChooseCard {
                    card: CardId::Broom,
                    ..
                }
            )
        })
    });
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::Broom,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(step.effect, rounds::LifecycleEffect::RedrawMinorHand { .. })
                && step.event.boundary.is_none()
        })
    });
    let candidates = match &game.state.lifecycle.front().unwrap().effect {
        rounds::LifecycleEffect::RedrawMinorHand { candidates, .. } => candidates.clone(),
        _ => unreachable!(),
    };
    let expected_hand: BTreeSet<_> = expected_stream
        .draw_indices(candidates.len() as u32, 7)
        .unwrap()
        .into_iter()
        .map(|index| candidates[index as usize])
        .collect();
    apply(&mut game, Command::Advance);
    assert_eq!(game.state.card_random, expected_stream);
    let minors: BTreeSet<_> = game
        .state
        .card_table
        .hand(0)
        .unwrap()
        .iter()
        .copied()
        .filter(|card| cards::metadata(*card).kind == cards::CardKind::MinorImprovement)
        .collect();
    assert_eq!(minors, expected_hand);
    crate::e_crop_tests::drive(&mut game, |g| {
        g.state.current_player == Some(0)
            && g.state.lifecycle.is_empty()
            && g.state.pending.is_none()
    });
    let occupation = game
        .legal_actions()
        .into_iter()
        .find(|command| {
            matches!(command,
        Command::Place { player: 0, space, .. } if space == "occupation")
        })
        .unwrap();
    apply(&mut game, occupation);
    until(&mut game, |g| {
        g.legal_actions()
            .contains(&Command::ChooseRandomOccupation {
                player: 0,
                cost: cards::CostChoice::Resources,
            })
    });
    let candidates = game.random_occupation_candidates(0).unwrap();
    let expected_occupation = candidates[expected_stream
        .draw_indices(candidates.len() as u32, 1)
        .unwrap()[0] as usize];
    apply(
        &mut game,
        Command::ChooseRandomOccupation {
            player: 0,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state.lifecycle.front().is_some_and(|step| {
            matches!(
                step.effect,
                rounds::LifecycleEffect::DrawRandomOccupation { .. }
            ) && step.event.boundary.is_none()
        })
    });
    apply(&mut game, Command::Advance);
    assert_eq!(game.state.card_random, expected_stream);
    until(&mut game, |g| {
        g.state.lifecycle.is_empty() && g.state.pending.is_none()
    });
    assert!(
        game.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&expected_occupation)
    );
    game.state.round = 2;
    game.state.phase = Phase::RoundStart;
    let round = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::RoundStart,
        2,
        &round,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    ));
    before_draw(&mut game);
    let mut expected_bag = VeterinarianBag::initial();
    let expected = expected_bag
        .apply_draw(&expected_stream.draw_indices(9, 2).unwrap())
        .unwrap();
    apply(&mut game, Command::Advance);
    assert_eq!(game.state.card_random, expected_stream);
    assert_eq!(bag(&game), expected_bag);
    let draw = game.state.lifecycle_trace.last().unwrap();
    assert!(
        matches!(&draw.result, Some(LifecycleResult::AnimalDraw { drawn, kept, .. })
        if (*drawn, *kept) == expected)
    );
    let public = game.visible_lifecycle_trace(1);
    assert!(
        public
            .iter()
            .any(|event| event.operation == draw.operation && event.result == draw.result)
    );
    assert!(
        public
            .iter()
            .filter(|event| event.operation.target == "card-random-draw"
                && matches!(
                    event.subject,
                    Some(rounds::LifecycleSubject::MinorHandRedraw { .. })
                ))
            .all(|event| event.result.is_none())
    );
    let observation = serde_json::to_string(&game.observe(1).unwrap()).unwrap();
    for hidden in ["\"card_random\":", "\"seed\":", "\"state\":"] {
        assert!(!observation.contains(hidden));
    }
}

#[test]
fn k_veterinarian_ordinary_late_activation_does_not_refresh_a_frozen_round_window() {
    let mut game = fixture_with_cards(7, &[CardId::StorehouseClerk]);
    game.state.players[0].inventory.insert(Good::Stone, 5);
    until(&mut game, |g| g.timing_observation().is_some());
    activate(&mut game, CardId::StorehouseClerk);
    let timing = game.timing_observation().unwrap();
    assert!(
        timing
            .choices
            .iter()
            .any(|choice| choice.source_card == CardId::Veterinarian)
    );
    assert!(
        timing
            .choices
            .iter()
            .all(|choice| choice.source_card != CardId::StorehouseClerk)
    );
}

#[test]
fn k_veterinarian_scholar_admits_animal_handler_current_round_reservation() {
    let mut game = Game::new(7, 0).unwrap();
    game.state.card_table = CardTable::new([
        vec![CardId::Scholar, CardId::AnimalHandler],
        vec![],
        vec![],
        vec![],
        vec![],
    ])
    .unwrap();
    game.state.players[0].inventory.insert(Good::Food, 10);
    activate(&mut game, CardId::Scholar);
    game.state.players[0].farm = game.state.players[0]
        .farm
        .plan(farm::FarmPlan::Renovate {
            route: farm::RenovationRoute::DirectToStone,
        })
        .unwrap()
        .0;
    game.state.round = 7;
    game.state.phase = Phase::RoundStart;
    let round = game.operation("round", None).unwrap();
    game.state.lifecycle.push_back(rounds::LifecycleStep::new(
        Phase::RoundStart,
        7,
        &round,
        Some(Boundary::Start),
        None,
        rounds::LifecycleEffect::None,
    ));
    until(&mut game, |g| g.timing_observation().is_some());
    let scholar = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::Scholar)
        .unwrap()
        .key;
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: scholar,
        },
    );
    apply(
        &mut game,
        Command::ChooseCard {
            player: 0,
            card: CardId::AnimalHandler,
            cost: cards::CostChoice::Resources,
        },
    );
    until(&mut game, |g| {
        g.state
            .card_table
            .owned(0)
            .unwrap()
            .contains(&CardId::AnimalHandler)
    });
    assert!(!game.state.players[0].inventory.contains_key(&Good::Sheep));
    assert_eq!(game.state.card_table.due(7).unwrap().len(), 1);
    until(&mut game, |g| {
        g.timing_observation().is_some_and(|timing| {
            timing
                .choices
                .iter()
                .any(|choice| choice.source_card == CardId::AnimalHandler)
        })
    });
    let handler = game
        .timing_observation()
        .unwrap()
        .choices
        .iter()
        .find(|choice| choice.source_card == CardId::AnimalHandler)
        .unwrap()
        .clone();
    assert_eq!(handler.execution, abilities::Execution::Optional);
    apply(
        &mut game,
        Command::ChooseEffect {
            player: 0,
            key: handler.key,
        },
    );
    until(&mut game, |g| g.state.lifecycle.is_empty());
    assert_eq!(game.state.players[0].inventory.get(&Good::Sheep), Some(&1));
    let receipts: Vec<_> = game.state.lifecycle_trace.iter().filter(|event| event.boundary.is_none() && event.round == 7 && matches!(&event.result, Some(LifecycleResult::CardReceipt { source_card, trigger_event_id, goods, .. }) if *source_card == CardId::AnimalHandler && *trigger_event_id == round.event_id && goods == &crate::goods(&[(Good::Sheep, 1)]))).collect();
    assert_eq!(receipts.len(), 1);
    assert_eq!(game.state.card_table.due(10).unwrap().len(), 1);
    assert_eq!(game.state.card_table.due(14).unwrap().len(), 1);
}
